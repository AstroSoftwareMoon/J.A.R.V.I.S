//! File tools.

use super::*;
use crate::util;
use serde_json::json;

pub(super) fn register(r: &mut ToolRegistry) {
    r.add(Arc::new(ReadFile));
    r.add(Arc::new(WriteFile));
    r.add(Arc::new(ListDir));
}

/// Files that usually hold secrets (hidden files and folders, keys, app data).
/// Symlinks are resolved so a harmless-looking link cannot dodge the check.
fn is_private(path: &std::path::Path) -> bool {
    const WORDS: [&str; 13] = [
        "appdata",
        "application support",
        "keychain",
        "id_rsa",
        "id_ed25519",
        ".pem",
        ".key",
        ".kdbx",
        "password",
        "credential",
        "secret",
        "token",
        "/etc/shadow",
    ];
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    [path, real.as_path()].iter().any(|p| {
        let low = p.to_string_lossy().to_lowercase();
        let hidden = p.components().any(|c| matches!(c, std::path::Component::Normal(n) if n.to_string_lossy().starts_with('.')));
        hidden || WORDS.iter().any(|w| low.contains(w))
    })
}

struct ReadFile;

#[async_trait]
impl Tool for ReadFile {
    fn name(&self) -> String {
        "read_file".into()
    }
    fn description(&self) -> String {
        "Read a text file from disk (supports ~ for home).".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"path": {"type": "string"}, "max_chars": {"type": "integer", "description": "Default 20000"}}), &["path"])
    }
    fn risk(&self, args: &Value) -> Risk {
        if is_private(&util::expand_tilde(&arg_str(args, "path").unwrap_or_default())) {
            Risk::Sensitive
        } else {
            Risk::Safe
        }
    }
    fn describe_call(&self, args: &Value) -> String {
        format!("read {}", arg_str(args, "path").unwrap_or_default())
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let path = util::expand_tilde(&req_str(&args, "path")?);
        let max = arg_f64(&args, "max_chars").unwrap_or(20000.0).max(100.0) as usize;
        match tokio::fs::read(&path).await {
            Ok(bytes) => Ok(ToolOutput::text(util::truncate(&String::from_utf8_lossy(&bytes), max))),
            Err(e) => Ok(ToolOutput::error(format!("{}: {e}", path.display()))),
        }
    }
}

struct WriteFile;

#[async_trait]
impl Tool for WriteFile {
    fn name(&self) -> String {
        "write_file".into()
    }
    fn description(&self) -> String {
        "Create or overwrite a text file (or append to it). Parent folders are created.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"path": {"type": "string"}, "content": {"type": "string"}, "append": {"type": "boolean"}}), &["path", "content"])
    }
    fn risk(&self, _args: &Value) -> Risk {
        Risk::Sensitive
    }
    fn describe_call(&self, args: &Value) -> String {
        let content = arg_str(args, "content").unwrap_or_default();
        format!(
            "{} {}\n({} chars)\n{}",
            if arg_bool(args, "append").unwrap_or(false) { "append →" } else { "write →" },
            arg_str(args, "path").unwrap_or_default(),
            content.chars().count(),
            util::truncate(&content, 400)
        )
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let path = util::expand_tilde(&req_str(&args, "path")?);
        let content = arg_str(&args, "content").unwrap_or_default();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            tokio::fs::create_dir_all(parent).await?;
        }
        if arg_bool(&args, "append").unwrap_or(false) {
            use tokio::io::AsyncWriteExt;
            let mut f = tokio::fs::OpenOptions::new().create(true).append(true).open(&path).await?;
            f.write_all(content.as_bytes()).await?;
        } else {
            tokio::fs::write(&path, &content).await?;
        }
        Ok(ToolOutput::text(format!("wrote {} bytes to {}", content.len(), path.display())))
    }
}

struct ListDir;

#[async_trait]
impl Tool for ListDir {
    fn name(&self) -> String {
        "list_dir".into()
    }
    fn description(&self) -> String {
        "List the entries of a directory with sizes. Common folders: ~, ~/Desktop, ~/Documents, ~/Downloads.".into()
    }
    fn schema(&self) -> Value {
        schema(json!({"path": {"type": "string"}}), &["path"])
    }
    async fn call(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        let path = util::expand_tilde(&arg_str(&args, "path").unwrap_or_else(|| "~".into()));
        let mut rd = match tokio::fs::read_dir(&path).await {
            Ok(r) => r,
            Err(e) => return Ok(ToolOutput::error(format!("{}: {e}", path.display()))),
        };
        let mut entries = Vec::new();
        while let Some(e) = rd.next_entry().await? {
            let meta = e.metadata().await.ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            entries.push((is_dir, e.file_name().to_string_lossy().into_owned(), size));
        }
        entries.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        let total = entries.len();
        let lines: Vec<String> = entries
            .into_iter()
            .take(300)
            .map(|(d, n, s)| if d { format!("[dir]  {n}/") } else { format!("       {n}  ({})", util::human_bytes(s)) })
            .collect();
        Ok(ToolOutput::text(format!("{} ({} entries)\n{}", path.display(), total, lines.join("\n"))))
    }
}

#[cfg(test)]
mod tests {
    use super::is_private;
    use std::path::Path;

    #[test]
    fn secrets_need_authorization() {
        assert!(is_private(Path::new("/home/u/.ssh/id_ed25519")));
        assert!(is_private(Path::new("/home/u/proyecto/.env")));
        assert!(!is_private(Path::new("/home/u/Documents/notas.md")));
    }
}
