//! Line-oriented streaming reader shared by SSE (Anthropic/OpenAI) and NDJSON (Ollama).

use anyhow::Result;
use futures_util::StreamExt;

/// Calls `f` for every complete line of the response body. `f` returns
/// `Ok(false)` to stop early.
pub async fn for_each_line<F>(resp: reqwest::Response, mut f: F) -> Result<()>
where
    F: FnMut(&str) -> Result<bool>,
{
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    while let Some(chunk) = stream.next().await {
        buf.extend_from_slice(&chunk?);
        while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end_matches(['\n', '\r']);
            if !f(line)? {
                return Ok(());
            }
        }
    }
    if !buf.is_empty() {
        let line = String::from_utf8_lossy(&buf).to_string();
        f(line.trim_end())?;
    }
    Ok(())
}

/// Extract the payload of an SSE `data:` line.
pub fn sse_data(line: &str) -> Option<&str> {
    line.strip_prefix("data:").map(|d| d.trim_start())
}
