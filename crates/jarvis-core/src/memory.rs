//! Long-term memory (facts about the user) and conversation persistence.

use crate::llm::{Message, Part};
use anyhow::Result;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fact {
    pub id: u64,
    pub text: String,
    pub created: DateTime<Local>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct MemoryStore {
    pub facts: Vec<Fact>,
    next_id: u64,
    #[serde(skip)]
    dir: PathBuf,
}

impl MemoryStore {
    pub fn load(dir: PathBuf) -> Self {
        let path = dir.join("memory.json");
        let mut store: MemoryStore = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        store.dir = dir;
        store.next_id = store.next_id.max(store.facts.iter().map(|f| f.id + 1).max().unwrap_or(1));
        store
    }

    fn save(&self) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        std::fs::write(self.dir.join("memory.json"), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn add(&mut self, text: &str) -> Result<u64> {
        let text = text.trim();
        if let Some(existing) = self.facts.iter().find(|f| f.text.eq_ignore_ascii_case(text)) {
            return Ok(existing.id);
        }
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.facts.push(Fact { id, text: text.to_string(), created: Local::now() });
        self.save()?;
        Ok(id)
    }

    pub fn remove(&mut self, id: u64) -> Result<bool> {
        let before = self.facts.len();
        self.facts.retain(|f| f.id != id);
        let removed = self.facts.len() != before;
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    /// Keyword search, best matches first.
    pub fn search(&self, query: &str) -> Vec<&Fact> {
        let words: Vec<String> = normalize(query).split_whitespace().filter(|w| w.len() > 2).map(str::to_string).collect();
        if words.is_empty() {
            return self.facts.iter().rev().take(20).collect();
        }
        let mut scored: Vec<(usize, &Fact)> = self
            .facts
            .iter()
            .map(|f| {
                let t = normalize(&f.text);
                (words.iter().filter(|w| t.contains(w.as_str())).count(), f)
            })
            .filter(|(s, _)| *s > 0)
            .collect();
        scored.sort_by_key(|s| std::cmp::Reverse(s.0));
        scored.into_iter().map(|(_, f)| f).collect()
    }

    /// Facts formatted for the system prompt.
    pub fn prompt_block(&self, max: usize) -> String {
        self.facts.iter().rev().take(max).map(|f| format!("- [#{}] {}", f.id, f.text)).collect::<Vec<_>>().join("\n")
    }

    // ----- Conversation persistence -----

    pub fn load_history(&self) -> Vec<Message> {
        std::fs::read_to_string(self.dir.join("history.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save_history(&self, history: &[Message]) {
        // Strip heavy image payloads before persisting.
        let light: Vec<Message> = history
            .iter()
            .map(|m| Message {
                role: m.role,
                parts: m
                    .parts
                    .iter()
                    .map(|p| match p {
                        Part::Image { .. } => Part::Text { text: "[image]".into() },
                        Part::ToolResult { id, name, content, is_error, .. } => Part::ToolResult {
                            id: id.clone(),
                            name: name.clone(),
                            content: crate::util::truncate(content, 2000),
                            is_error: *is_error,
                            image: None,
                        },
                        other => other.clone(),
                    })
                    .collect(),
            })
            .collect();
        if std::fs::create_dir_all(&self.dir).is_ok() {
            if let Ok(s) = serde_json::to_string(&light) {
                let _ = std::fs::write(self.dir.join("history.json"), s);
            }
        }
    }
}

fn normalize(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_search_remove() {
        let dir = std::env::temp_dir().join(format!("jarvis-mem-test-{}", std::process::id()));
        let mut m = MemoryStore::load(dir.clone());
        let id = m.add("El café favorito del señor es el espresso doble").unwrap();
        m.add("Pepper's birthday is in May").unwrap();
        assert_eq!(m.search("cafe favorito")[0].id, id);
        assert!(m.remove(id).unwrap());
        assert_eq!(MemoryStore::load(dir.clone()).facts.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
