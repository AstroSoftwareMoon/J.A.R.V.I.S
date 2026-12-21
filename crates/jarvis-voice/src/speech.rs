//! Text helpers for speech: markdown cleanup, sentence chunking for
//! low-latency streaming TTS, and wake-word detection.

use jarvis_core::Lang;

/// Strip markdown / URLs / code so the synthesizer reads naturally.
pub fn clean_for_speech(text: &str, lang: Lang) -> String {
    let code_note = match lang {
        Lang::Es => " (le dejo el código en pantalla) ",
        Lang::En => " (I've put the code on screen) ",
    };
    let link_word = match lang {
        Lang::Es => "enlace",
        Lang::En => "link",
    };
    let mut out = String::with_capacity(text.len());
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            if !in_code {
                out.push_str(code_note);
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        let l = line.trim_start_matches(['#', '>', ' ']);
        let l = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).unwrap_or(l);
        out.push_str(l);
        out.push(' ');
    }
    // [text](url) → text
    let mut s = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close) = chars[i..].iter().position(|&c| c == ']').map(|p| p + i) {
                if chars.get(close + 1) == Some(&'(') {
                    if let Some(end) = chars[close..].iter().position(|&c| c == ')').map(|p| p + close) {
                        s.extend(&chars[i + 1..close]);
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        s.push(chars[i]);
        i += 1;
    }
    // Bare URLs and inline code / emphasis markers.
    let words: Vec<String> = s
        .split_whitespace()
        .map(|w| {
            if w.starts_with("http://") || w.starts_with("https://") {
                link_word.to_string()
            } else {
                w.replace(['*', '`', '_', '|'], "")
            }
        })
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ")
}

/// Accumulates streamed text and yields complete sentences as soon as they
/// are available, so speech can start before the model finishes.
#[derive(Default)]
pub struct SentenceBuffer {
    buf: String,
    in_code: bool,
    code_announced: bool,
}

impl SentenceBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, delta: &str) -> Vec<String> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        loop {
            if self.in_code {
                match self.buf.find("```") {
                    Some(end) => {
                        let rest = self.buf[end + 3..].to_string();
                        // Skip the rest of the fence line.
                        self.buf = rest.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or_default();
                        self.in_code = false;
                    }
                    None => {
                        // Keep only a small tail in case a fence is split across deltas.
                        let keep = self.buf.len().saturating_sub(3);
                        let keep = (0..=keep).rev().find(|&i| self.buf.is_char_boundary(i)).unwrap_or(0);
                        self.buf.drain(..keep);
                        return out;
                    }
                }
                continue;
            }
            if let Some(start) = self.buf.find("```") {
                let before = self.buf[..start].to_string();
                if !before.trim().is_empty() {
                    out.push(before.trim().to_string());
                }
                if !self.code_announced {
                    out.push("```".into());
                    self.code_announced = true;
                }
                self.buf = self.buf[start + 3..].to_string();
                self.in_code = true;
                continue;
            }
            match find_boundary(&self.buf) {
                Some(end) => {
                    let sentence: String = self.buf[..end].trim().to_string();
                    self.buf = self.buf[end..].to_string();
                    if !sentence.is_empty() {
                        out.push(sentence);
                    }
                }
                None => return out,
            }
        }
    }

    /// Whatever is left at the end of the turn.
    pub fn flush(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        self.in_code = false;
        self.code_announced = false;
        let rest = rest.trim();
        (!rest.is_empty()).then(|| rest.to_string())
    }
}

/// Byte index just after a sentence terminator followed by whitespace.
fn find_boundary(s: &str) -> Option<usize> {
    let mut prev: Option<char> = None;
    let mut chars = s.char_indices().peekable();
    let mut len = 0usize;
    while let Some((i, c)) = chars.next() {
        len += 1;
        let next = chars.peek().map(|(_, n)| *n);
        let terminator = matches!(c, '.' | '!' | '?' | '…' | ';') || (c == ':' && len > 60);
        if c == '\n' && len > 1 {
            return Some(i + 1);
        }
        if terminator {
            if let Some(n) = next {
                // Avoid splitting "3.5" or "Sr." style abbreviations mid-word.
                let digit_around = prev.map(|p| p.is_ascii_digit()).unwrap_or(false) && n.is_ascii_digit();
                if n.is_whitespace() && !digit_around && len >= 12 {
                    return Some(i + c.len_utf8());
                }
            }
        }
        prev = Some(c);
    }
    None
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}

/// If the transcript addresses the assistant ("Jarvis, ¿qué hora es?"),
/// return the command part (possibly empty when only the name was said).
pub fn extract_command(transcript: &str, wake_word: &str, aliases: &[String]) -> Option<String> {
    // Whisper sometimes spells the name out.
    let transcript = &transcript.replace("J.A.R.V.I.S.", "Jarvis").replace("J.A.R.V.I.S", "Jarvis");
    let norm = normalize(transcript);
    let words: Vec<&str> = norm.split_whitespace().collect();
    let wake: Vec<String> = std::iter::once(normalize(wake_word).trim().to_string())
        .chain(aliases.iter().map(|a| normalize(a).trim().to_string()))
        .filter(|w| !w.is_empty())
        .collect();
    // Wake word must appear among the first 4 words ("Oye Jarvis…", "Hey Jarvis…").
    let pos = words.iter().take(4).position(|w| wake.iter().any(|k| w == k))?;
    // Map back to the original transcript: drop the same number of words.
    let original_words: Vec<&str> = transcript.split_whitespace().collect();
    let rest = original_words.get(pos + 1..).unwrap_or(&[]).join(" ");
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_punctuation() || c == '¿' || c == '¡' || c.is_whitespace());
    // Keep opening ¿/¡ if the remainder is a question/exclamation.
    let rest =
        if transcript.contains('¿') && rest.ends_with('?') && !rest.starts_with('¿') { format!("¿{rest}") } else { rest.to_string() };
    Some(rest.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_streamed_sentences() {
        let mut b = SentenceBuffer::new();
        let mut got = Vec::new();
        for d in ["Buenos días, se", "ñor. La temperatura es de 21.5 grados", " en Bogotá! ¿Desea algo más?", " Fin"] {
            got.extend(b.push(d));
        }
        got.extend(b.flush());
        assert_eq!(got, vec!["Buenos días, señor.", "La temperatura es de 21.5 grados en Bogotá!", "¿Desea algo más?", "Fin"]);
    }

    #[test]
    fn code_blocks_are_not_spoken() {
        let mut b = SentenceBuffer::new();
        let mut got = Vec::new();
        for d in ["Aquí lo tiene:\n```rust\nfn main() {", "}\n```\nListo, señor."] {
            got.extend(b.push(d));
        }
        got.extend(b.flush());
        assert_eq!(got, vec!["Aquí lo tiene:", "```", "Listo, señor."]);
    }

    #[test]
    fn cleans_markdown() {
        let s = clean_for_speech("**Hecho**. Vea [la web](https://x.y) o https://a.b\n- punto", Lang::Es);
        assert_eq!(s, "Hecho. Vea la web o enlace punto");
    }

    #[test]
    fn wake_word_detection() {
        let aliases = vec!["yarvis".to_string()];
        assert_eq!(extract_command("Jarvis, ¿qué hora es?", "jarvis", &aliases).as_deref(), Some("¿qué hora es?"));
        assert_eq!(extract_command("Oye Yarvis abre Spotify", "jarvis", &aliases).as_deref(), Some("abre Spotify"));
        assert_eq!(extract_command("J.A.R.V.I.S., pon música", "jarvis", &aliases).as_deref(), Some("pon música"));
        assert_eq!(extract_command("Jarvis.", "jarvis", &aliases).as_deref(), Some(""));
        assert_eq!(extract_command("hoy hace sol", "jarvis", &aliases), None);
    }
}
