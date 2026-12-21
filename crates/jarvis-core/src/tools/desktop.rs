//! Desktop tools: open things, notifications, clipboard, screenshots, media keys, timers.

use super::*;
use crate::events::AgentEvent;
use crate::util;
use serde_json::json;
use std::time::Duration;

pub(super) fn register(r: &mut ToolRegistry) {
    r.add(Arc::new(Open));
    r.add(Arc::new(Notify));
    r.add(Arc::new(Clipboard));
    r.add(Arc::new(Screenshot));
    r.add(Arc::new(MediaControl));
    r.add(Arc::new(SetTimer));
}

fn looks_like_url(s: &str) -> bool {
    let l = s.to_lowercase();
    l.starts_with("http://")
        || l.starts_with("https://")
        || l.starts_with("mailto:")
        || l.starts_with("file://")
        || (l.starts_with("www.") && !l.contains(' '))
}

/// Open a URL, a file/folder or launch an application by name.
pub async fn open_target(target: &str) -> Result<String> {
    let target = target.trim();
    if looks_like_url(target) {
        let url = if target.to_lowercase().starts_with("www.") { format!("https://{target}") } else { target.to_string() };
        open::that_detached(&url)?;
        return Ok(format!("opened {url}"));
    }
    let path = util::expand_tilde(target);
    if path.exists() {
        open::that_detached(&path)?;
        return Ok(format!("opened {}", path.display()));
    }
    // Treat as application name.
    if cfg!(target_os = "macos") {
        let out = util::run("open", &["-a", target], None, Duration::from_secs(15)).await?;
        if out.success() {
            return Ok(format!("launched {target}"));
        }
        anyhow::bail!("could not open application `{target}`: {}", out.combined(300));
    } else if cfg!(windows) {
        let script = format!("Start-Process {}", util::ps_quote(target));
        let out = util::run("powershell", &["-NoProfile", "-Command", &script], None, Duration::from_secs(15)).await?;
        if out.success() {
            return Ok(format!("launched {target}"));
        }
        anyhow::bail!("could not open application `{target}`: {}", out.combined(300));
    } else {
        let lower = target.to_lowercase();
        let candidates = [lower.replace(' ', "-"), lower.replace(' ', ""), lower.clone(), target.to_string()];
        for c in &candidates {
            if util::which(c) {
                util::spawn_detached(c, &[])?;
                return Ok(format!("launched {c}"));
            }
        }
        for c in &candidates {
            if util::which("gtk-launch") && util::spawn_detached("gtk-launch", &[c]).is_ok() {
                return Ok(format!("launched {c} via gtk-launch"));
            }
        }
        anyhow::bail!("application `{target}` not found on PATH")
    }
}

struct Open;

#[async_trait]
impl Tool for Open {
    fn name(&self) -> String {
        "open".into()
    }
    fn description(&self) -> String {
        "Open a URL in the default browser, open a file/folder with its default app, or launch an \
         application by name (e.g. 'firefox', 'Spotify', 'code', 'calculator'). For web searches in the \
         browser use https://www.google.com/search?q=… ; for YouTube https://www.youtube.com/results?search_query=…"
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({"target": {"type": "string", "description": "URL, path or application name"}}), &["target"])
    }
    fn risk(&self, args: &Value) -> Risk {
        // Only web pages open freely: "opening" a local file may execute it.
        let t = arg_str(args, "target").unwrap_or_default().trim().to_lowercase();
        if t.starts_with("https://") || t.starts_with("http://") || (t.starts_with("www.") && !t.contains(' ')) {
            Risk::Safe
        } else {
            Risk::Sensitive
        }
    }
    fn describe_call(&self, args: &Value) -> String {
        format!("open {}", arg_str(args, "target").unwrap_or_default())
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let target = req_str(&args, "target")?;
        match open_target(&target).await {
            Ok(msg) => Ok(ToolOutput::text(msg)),
            Err(e) => Ok(ToolOutput::error(e.to_string())),
        }
    }
}

/// Show a desktop notification (best effort, never fails loudly).
pub async fn notify(title: &str, body: &str) -> Result<()> {
    let t = Duration::from_secs(15);
    if cfg!(target_os = "macos") {
        let script = format!("display notification {} with title {}", util::applescript_quote(body), util::applescript_quote(title));
        util::run("osascript", &["-e", &script], None, t).await?;
    } else if cfg!(windows) {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $n=New-Object System.Windows.Forms.NotifyIcon; \
             $n.Icon=[System.Drawing.SystemIcons]::Information; $n.Visible=$true; \
             $n.ShowBalloonTip(8000,{},{},[System.Windows.Forms.ToolTipIcon]::Info); Start-Sleep 8; $n.Dispose()",
            util::ps_quote(title),
            util::ps_quote(body)
        );
        util::spawn_detached("powershell", &["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])?;
    } else if util::which("notify-send") {
        util::run("notify-send", &["-a", "J.A.R.V.I.S.", title, body], None, t).await?;
    } else {
        anyhow::bail!("notify-send not available");
    }
    Ok(())
}

struct Notify;

#[async_trait]
impl Tool for Notify {
    fn name(&self) -> String {
        "notify".into()
    }
    fn description(&self) -> String {
        "Show a desktop notification.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"title": {"type": "string"}, "body": {"type": "string"}}), &["title", "body"])
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let title = arg_str(&args, "title").unwrap_or_else(|| "J.A.R.V.I.S.".into());
        let body = arg_str(&args, "body").unwrap_or_default();
        match notify(&title, &body).await {
            Ok(()) => Ok(ToolOutput::text("notification shown")),
            Err(e) => Ok(ToolOutput::error(e.to_string())),
        }
    }
}

struct Clipboard;

#[async_trait]
impl Tool for Clipboard {
    fn name(&self) -> String {
        "clipboard".into()
    }
    fn description(&self) -> String {
        "Read the text currently in the clipboard, or copy text into it.".into()
    }
    fn schema(&self) -> Value {
        schema(
            json!({"action": {"type": "string", "enum": ["read", "write"]}, "text": {"type": "string", "description": "Text to copy (write)"}}),
            &["action"],
        )
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let action = req_str(&args, "action")?;
        let text = arg_str(&args, "text");
        let res = tokio::task::spawn_blocking(move || -> Result<String> {
            let mut cb = arboard::Clipboard::new()?;
            if action == "write" {
                let t = text.unwrap_or_default();
                cb.set_text(t.clone())?;
                // On X11/Wayland the clipboard owner must stay alive: keep a
                // background thread serving it for a while.
                #[cfg(target_os = "linux")]
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(120));
                    drop(cb);
                });
                Ok(format!("copied {} characters", t.chars().count()))
            } else {
                Ok(util::truncate(&cb.get_text()?, 8000))
            }
        })
        .await?;
        match res {
            Ok(t) => Ok(ToolOutput::text(t)),
            Err(e) => Ok(ToolOutput::error(format!("clipboard error: {e}"))),
        }
    }
}

struct Screenshot;

#[async_trait]
impl Tool for Screenshot {
    fn name(&self) -> String {
        "screenshot".into()
    }
    fn description(&self) -> String {
        "Capture the user's screen and look at it (vision). Use when the user asks what is on screen, \
         for help with an error they are seeing, or to read something displayed."
            .into()
    }
    fn schema(&self) -> Value {
        schema(json!({}), &[])
    }
    async fn call(&self, _args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        match crate::media::capture_screen().await {
            Ok(img) => {
                let _ = ctx.events.send(AgentEvent::ToolImage { name: "screenshot".into(), image: img.clone() });
                Ok(ToolOutput { text: "Screenshot captured (attached).".into(), image: Some(img), is_error: false })
            }
            Err(e) => Ok(ToolOutput::error(e.to_string())),
        }
    }
}

struct MediaControl;

#[async_trait]
impl Tool for MediaControl {
    fn name(&self) -> String {
        "media_control".into()
    }
    fn description(&self) -> String {
        "Control media playback and system volume: play_pause, next, previous, volume_up, volume_down, \
         mute (toggle), set_volume (0-100)."
            .into()
    }
    fn schema(&self) -> Value {
        schema(
            json!({
                "action": {"type": "string", "enum": ["play_pause", "next", "previous", "volume_up", "volume_down", "mute", "set_volume"]},
                "level": {"type": "integer", "description": "0-100 for set_volume"}
            }),
            &["action"],
        )
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let action = req_str(&args, "action")?;
        let level = arg_f64(&args, "level").unwrap_or(50.0).clamp(0.0, 100.0) as u32;
        let cmd = media_command(&action, level)?;
        let out = util::run_shell(&cmd, None, Duration::from_secs(20)).await?;
        if out.success() {
            Ok(ToolOutput::text(format!("{action} ok")))
        } else {
            Ok(ToolOutput::error(format!("{action} failed: {}", out.combined(400))))
        }
    }
}

fn media_command(action: &str, level: u32) -> Result<String> {
    Ok(if cfg!(windows) {
        let key = |code: u32, times: u32| {
            format!("$w=New-Object -ComObject WScript.Shell; 1..{times} | ForEach-Object {{ $w.SendKeys([char]{code}) }}")
        };
        match action {
            "play_pause" => key(179, 1),
            "next" => key(176, 1),
            "previous" => key(177, 1),
            "volume_up" => key(175, 5),
            "volume_down" => key(174, 5),
            "mute" => key(173, 1),
            "set_volume" => format!("{}; {}", key(174, 50), key(175, level / 2)),
            _ => anyhow::bail!("unknown media action"),
        }
    } else if cfg!(target_os = "macos") {
        let player = "if application \"Spotify\" is running then tell application \"Spotify\" to {} else tell application \"Music\" to {}";
        let p = |verb: &str| format!("osascript -e '{}'", player.replace("{}", verb));
        match action {
            "play_pause" => p("playpause"),
            "next" => p("next track"),
            "previous" => p("previous track"),
            "volume_up" => "osascript -e 'set volume output volume ((output volume of (get volume settings)) + 10)'".into(),
            "volume_down" => "osascript -e 'set volume output volume ((output volume of (get volume settings)) - 10)'".into(),
            "mute" => "osascript -e 'set volume output muted (not (output muted of (get volume settings)))'".into(),
            "set_volume" => format!("osascript -e 'set volume output volume {level}'"),
            _ => anyhow::bail!("unknown media action"),
        }
    } else {
        match action {
            "play_pause" => "playerctl play-pause".into(),
            "next" => "playerctl next".into(),
            "previous" => "playerctl previous".into(),
            "volume_up" => "pactl set-sink-volume @DEFAULT_SINK@ +10% || amixer -q set Master 10%+".into(),
            "volume_down" => "pactl set-sink-volume @DEFAULT_SINK@ -10% || amixer -q set Master 10%-".into(),
            "mute" => "pactl set-sink-mute @DEFAULT_SINK@ toggle || amixer -q set Master toggle".into(),
            "set_volume" => format!("pactl set-sink-volume @DEFAULT_SINK@ {level}% || amixer -q set Master {level}%"),
            _ => anyhow::bail!("unknown media action"),
        }
    })
}

struct SetTimer;

#[async_trait]
impl Tool for SetTimer {
    fn name(&self) -> String {
        "set_timer".into()
    }
    fn description(&self) -> String {
        "Set a timer / reminder. When it fires, J.A.R.V.I.S. announces the message aloud and shows a \
         notification. Provide the delay in seconds (convert minutes/hours yourself)."
            .into()
    }
    fn schema(&self) -> Value {
        schema(
            json!({"seconds": {"type": "number"}, "message": {"type": "string", "description": "What to remind (in the user's language)"}}),
            &["seconds", "message"],
        )
    }
    async fn call(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let secs = arg_f64(&args, "seconds").ok_or_else(|| anyhow::anyhow!("missing seconds"))?.max(1.0);
        let message = req_str(&args, "message")?;
        let events = ctx.events.clone();
        let lang = ctx.lang();
        let msg = message.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs_f64(secs)).await;
            let title = crate::i18n::tr(lang, "misc.reminder");
            let _ = notify(&format!("J.A.R.V.I.S. — {title}"), &msg).await;
            let _ = events.send(AgentEvent::Announce(msg));
        });
        let when = chrono::Local::now() + chrono::Duration::milliseconds((secs * 1000.0) as i64);
        Ok(ToolOutput::text(format!("timer set for {} (fires at {})", util::human_duration(secs as u64), when.format("%H:%M:%S"))))
    }
}
