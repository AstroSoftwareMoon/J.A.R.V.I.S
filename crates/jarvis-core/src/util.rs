//! Small cross-platform helpers.

use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// Truncate to `max` characters (not bytes), adding an ellipsis.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

pub fn expand_tilde(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~") {
        if let Some(home) = directories::BaseDirs::new().map(|b| b.home_dir().to_path_buf()) {
            return home.join(rest.trim_start_matches(['/', '\\']));
        }
    }
    PathBuf::from(p)
}

pub fn os_label() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "linux") {
        "Linux"
    } else {
        "Unix"
    }
}

/// Is an executable available on PATH?
pub fn which(cmd: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else { return false };
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into()).split(';').map(|s| s.to_lowercase()).collect()
    } else {
        vec![String::new()]
    };
    std::env::split_paths(&paths).any(|dir| {
        exts.iter().any(|ext| {
            let p = dir.join(format!("{cmd}{ext}"));
            p.is_file()
        })
    })
}

/// Escape a string for a single-quoted PowerShell literal.
pub fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Escape a string for an AppleScript double-quoted literal.
pub fn applescript_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[derive(Debug, Clone)]
pub struct CmdOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CmdOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    pub fn combined(&self, max: usize) -> String {
        let mut s = String::new();
        if !self.stdout.trim().is_empty() {
            s.push_str(self.stdout.trim_end());
        }
        if !self.stderr.trim().is_empty() {
            if !s.is_empty() {
                s.push('\n');
            }
            s.push_str("[stderr] ");
            s.push_str(self.stderr.trim_end());
        }
        truncate(&s, max)
    }
}

/// Run a program, optionally feeding stdin, with a timeout.
pub async fn run(program: &str, args: &[&str], stdin: Option<&str>, timeout: Duration) -> Result<CmdOutput> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: do not flash console windows from the GUI.
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().with_context(|| format!("cannot start `{program}`"))?;
    if let (Some(input), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(input.as_bytes()).await.ok();
        drop(pipe);
    }
    let out = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .with_context(|| format!("`{program}` timed out after {}s", timeout.as_secs()))??;
    Ok(CmdOutput {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Run a full shell command line (`sh -c` / PowerShell).
pub async fn run_shell(command: &str, cwd: Option<&str>, timeout: Duration) -> Result<CmdOutput> {
    let mut cmd = if cfg!(windows) {
        let mut c = tokio::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-Command", command]);
        c
    } else {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", command]);
        c
    };
    if let Some(dir) = cwd.filter(|d| !d.is_empty()) {
        cmd.current_dir(expand_tilde(dir));
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let child = cmd.spawn().context("cannot start shell")?;
    let out = tokio::time::timeout(timeout, child.wait_with_output())
        .await
        .with_context(|| format!("command timed out after {}s", timeout.as_secs()))??;
    Ok(CmdOutput {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Start a program without waiting for it.
pub fn spawn_detached(program: &str, args: &[&str]) -> Result<()> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd.spawn().with_context(|| format!("cannot start `{program}`"))?;
    Ok(())
}

/// Very small HTML → text converter, good enough for feeding pages to an LLM.
pub fn html_to_text(html: &str) -> String {
    use regex::Regex;
    use std::sync::OnceLock;
    static RE: OnceLock<[Regex; 5]> = OnceLock::new();
    let re = RE.get_or_init(|| {
        [
            Regex::new(r"(?is)<(script|style|noscript|svg|head)[^>]*>.*?</(script|style|noscript|svg|head)>").unwrap(),
            Regex::new(r"(?is)<!--.*?-->").unwrap(),
            Regex::new(r"(?i)<(br|/p|/div|/li|/h[1-6]|/tr|/section|/article)[^>]*>").unwrap(),
            Regex::new(r"(?s)<[^>]+>").unwrap(),
            Regex::new(r"[ \t\r\f]+").unwrap(),
        ]
    });
    let s = re[0].replace_all(html, " ");
    let s = re[1].replace_all(&s, " ");
    let s = re[2].replace_all(&s, "\n");
    let s = re[3].replace_all(&s, " ");
    let s = decode_entities(&s);
    let s = re[4].replace_all(&s, " ");
    let mut out = String::new();
    let mut blank = 0;
    for line in s.lines() {
        let l = line.trim();
        if l.is_empty() {
            blank += 1;
            if blank == 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank = 0;
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

pub fn decode_entities(s: &str) -> String {
    let mut s = s
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'");
    // Numeric entities.
    let re = regex::Regex::new(r"&#(x?)([0-9a-fA-F]+);").unwrap();
    s = re
        .replace_all(&s, |c: &regex::Captures| {
            let radix = if c[1].is_empty() { 10 } else { 16 };
            u32::from_str_radix(&c[2], radix).ok().and_then(char::from_u32).map(|ch| ch.to_string()).unwrap_or_default()
        })
        .into_owned();
    s
}

pub fn human_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

pub fn human_duration(secs: u64) -> String {
    let d = secs / 86_400;
    let h = (secs % 86_400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h {m}m")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m {}s", secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_to_text_strips_markup() {
        let t = html_to_text(
            "<html><head><title>x</title></head><body><script>bad()</script><h1>Hola&nbsp;mundo</h1><p>Tony &amp; Pepper</p></body></html>",
        );
        assert!(t.contains("Hola mundo"));
        assert!(t.contains("Tony & Pepper"));
        assert!(!t.contains("bad()"));
    }

    #[test]
    fn truncate_counts_chars() {
        assert_eq!(truncate("añoñoño", 3), "año…");
        assert_eq!(truncate("abc", 3), "abc");
    }
}
