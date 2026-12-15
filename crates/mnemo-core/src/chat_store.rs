//! Saved conversations: every main chat is kept as one JSON file, so past chats can be listed,
//! reopened and deleted. Files live in a single folder (`~/Mnemo/Chats` in the app), named
//! `<id>.chat.json`, and are written atomically (to a temporary file, then renamed) so a
//! crash never leaves half a chat on disk.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::chat::Conversation;

const SUFFIX: &str = ".chat.json";

/// One saved conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedChat {
    /// File-name-safe id, unique per chat (see [`new_id`]).
    pub id: String,
    /// Seconds since the Unix epoch.
    pub created: u64,
    pub updated: u64,
    /// Project the chat was held in, if any (for display only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// A title the user gave the chat; without one it is named after its first question.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub conversation: Conversation,
}

impl SavedChat {
    pub fn new(id: String, conversation: Conversation, project: Option<String>) -> Self {
        let now = now_secs();
        Self {
            id,
            created: now,
            updated: now,
            project,
            title: None,
            conversation,
        }
    }

    /// The custom title if there is one, else the first question.
    pub fn title(&self) -> String {
        self.title
            .clone()
            .unwrap_or_else(|| self.conversation.title())
    }
}

/// Cleans up a title typed by the user: one line, trimmed, at most 80 characters. `None`
/// for an empty title, which means "name it after the first question" again.
pub fn clean_title(title: &str) -> Option<String> {
    let t: String = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect();
    (!t.is_empty()).then_some(t)
}

/// What the list of past chats shows, without loading every message.
#[derive(Debug, Clone, PartialEq)]
pub struct ChatSummary {
    pub id: String,
    pub title: String,
    pub updated: u64,
    pub messages: usize,
    pub project: Option<String>,
    /// Every message's text, and a lowercased copy for search.
    originals: Vec<String>,
    haystack: Vec<String>,
}

/// Where a search matched a chat.
#[derive(Debug, Clone, PartialEq)]
pub enum Match {
    Title,
    /// In a message: a short piece of text around the first match.
    Message(String),
}

impl ChatSummary {
    /// Whether every word of `query` appears in the title or the messages (case-insensitive),
    /// and where. An empty query matches everything.
    pub fn search(&self, query: &str) -> Option<Match> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Some(Match::Title);
        }
        let title = self.title.to_lowercase();
        let found = |w: &String| {
            title.contains(w.as_str()) || self.haystack.iter().any(|m| m.contains(w.as_str()))
        };
        if !words.iter().all(found) {
            return None;
        }
        if words.iter().all(|w| title.contains(w.as_str())) {
            return Some(Match::Title);
        }
        // Show the first message that contains a word missing from the title.
        let word = words.iter().find(|w| !title.contains(w.as_str()))?;
        let (i, text) = self
            .haystack
            .iter()
            .enumerate()
            .find(|(_, m)| m.contains(word.as_str()))?;
        Some(Match::Message(snippet(&self.originals[i], text, word)))
    }
}

/// About 70 characters of `original` around the first `word` (found in `lower`, its
/// lowercase copy), on one line, with "…" where it was cut.
fn snippet(original: &str, lower: &str, word: &str) -> String {
    let chars: Vec<char> = original.chars().collect();
    let lower_chars: Vec<char> = lower.chars().collect();
    let word_chars: Vec<char> = word.chars().collect();
    // Lowercasing can change length for a few characters; fall back to the start then.
    let at = if chars.len() == lower_chars.len() {
        lower_chars
            .windows(word_chars.len().max(1))
            .position(|w| w == word_chars.as_slice())
            .unwrap_or(0)
    } else {
        0
    };
    // Widen to whole words: start after a space, end before one.
    let mut start = at.saturating_sub(30);
    if start > 0 {
        while start < at && !chars[start - 1].is_whitespace() {
            start += 1;
        }
    }
    let mut end = (at + word_chars.len() + 40).min(chars.len());
    while end < chars.len() && end > at + word_chars.len() && !chars[end].is_whitespace() {
        end -= 1;
    }
    let piece: String = chars[start..end].iter().collect();
    let piece = piece.split_whitespace().collect::<Vec<_>>().join(" ");
    let piece = piece.replace(['*', '`', '#'], "");
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        piece,
        if end < chars.len() { "…" } else { "" }
    )
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A new chat id from the current time, e.g. `1764770000123`: milliseconds since the epoch,
/// bumped past any id already used in `dir`, so ids sort by creation time.
pub fn new_id(dir: &Path) -> String {
    let mut ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    while path_for(dir, &ms.to_string()).exists() {
        ms += 1;
    }
    ms.to_string()
}

fn path_for(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}{SUFFIX}"))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn bad_id(id: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, format!("bad chat id {id:?}"))
}

/// Saves a chat, stamping `updated`. A reply still streaming is saved as stopped, so a chat
/// reopened after a crash never shows a reply that will never finish.
pub fn save(dir: &Path, chat: &mut SavedChat) -> io::Result<PathBuf> {
    if !valid_id(&chat.id) {
        return Err(bad_id(&chat.id));
    }
    std::fs::create_dir_all(dir)?;
    chat.updated = now_secs();
    let mut stored = chat.clone();
    stored.conversation.end_reply(true);
    write(dir, &stored)?;
    Ok(path_for(dir, &chat.id))
}

/// Gives a saved chat a new title (`None` names it after its first question again). The chat
/// keeps its place in the list: renaming doesn't count as an update.
pub fn rename(dir: &Path, id: &str, title: Option<String>) -> io::Result<()> {
    let mut chat = load(dir, id)?;
    chat.title = title;
    write(dir, &chat)
}

fn write(dir: &Path, chat: &SavedChat) -> io::Result<()> {
    let json = serde_json::to_string_pretty(chat).map_err(io::Error::other)?;
    let tmp = dir.join(format!(".{}{SUFFIX}.tmp", chat.id));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path_for(dir, &chat.id))
}

pub fn load(dir: &Path, id: &str) -> io::Result<SavedChat> {
    if !valid_id(id) {
        return Err(bad_id(id));
    }
    let text = std::fs::read_to_string(path_for(dir, id))?;
    serde_json::from_str(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

pub fn delete(dir: &Path, id: &str) -> io::Result<()> {
    if !valid_id(id) {
        return Err(bad_id(id));
    }
    std::fs::remove_file(path_for(dir, id))
}

/// Every saved chat in `dir`, most recently updated first. Unreadable files are skipped.
pub fn list(dir: &Path) -> Vec<ChatSummary> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<ChatSummary> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(SUFFIX)?;
            let chat = load(dir, id).ok()?;
            let originals: Vec<String> = chat
                .conversation
                .messages
                .iter()
                .map(|m| m.text.clone())
                .collect();
            Some(ChatSummary {
                id: chat.id.clone(),
                title: chat.title(),
                updated: chat.updated,
                messages: chat.conversation.messages.len(),
                project: chat.project,
                haystack: originals.iter().map(|t| t.to_lowercase()).collect(),
                originals,
            })
        })
        .collect();
    out.sort_by(|a, b| b.updated.cmp(&a.updated).then(b.id.cmp(&a.id)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mnemo-chat-store-{name}-{}-{}",
            std::process::id(),
            now_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn chat(question: &str, reply: &str) -> Conversation {
        let mut c = Conversation::default();
        c.push_user(question);
        c.start_reply();
        c.append(reply);
        c.end_reply(false);
        c
    }

    #[test]
    fn saves_lists_loads_and_deletes() {
        let dir = temp_dir("round-trip");
        assert!(list(&dir).is_empty(), "a missing folder lists nothing");

        let id = new_id(&dir);
        let mut first = SavedChat::new(id.clone(), chat("What is a cam?", "A shaped lobe."), None);
        save(&dir, &mut first).unwrap();
        let back = load(&dir, &id).unwrap();
        assert_eq!(back, first);

        let id2 = new_id(&dir);
        assert_ne!(id, id2);
        let mut second = SavedChat::new(
            id2.clone(),
            chat("How do gears work?", "Teeth mesh."),
            Some("Engines".into()),
        );
        save(&dir, &mut second).unwrap();

        let all = list(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, id2, "newest first");
        assert_eq!(all[0].title, "How do gears work?");
        assert_eq!(all[0].messages, 2);
        assert_eq!(all[0].project.as_deref(), Some("Engines"));

        delete(&dir, &id).unwrap();
        assert_eq!(list(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_streaming_reply_is_saved_as_stopped() {
        let dir = temp_dir("streaming");
        let mut c = Conversation::default();
        c.push_user("Explain");
        c.start_reply();
        c.append("Half a");
        let id = new_id(&dir);
        let mut saved = SavedChat::new(id.clone(), c, None);
        save(&dir, &mut saved).unwrap();
        // The chat in memory keeps streaming; the copy on disk is stopped.
        assert!(saved.conversation.is_streaming());
        let back = load(&dir, &id).unwrap();
        assert!(!back.conversation.is_streaming());
        assert!(back.conversation.messages[1].stopped);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_ids_that_could_escape_the_folder() {
        let dir = temp_dir("ids");
        for id in ["", "../x", "a/b", "a.b"] {
            assert!(load(&dir, id).is_err());
            assert!(delete(&dir, id).is_err());
        }
        let mut bad = SavedChat::new("../evil".into(), Conversation::default(), None);
        assert!(save(&dir, &mut bad).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_files_that_are_not_chats() {
        let dir = temp_dir("junk");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), "hi").unwrap();
        std::fs::write(dir.join("broken.chat.json"), "{ not json").unwrap();
        assert!(list(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_keeps_the_chat_in_place() {
        let dir = temp_dir("rename");
        let id = new_id(&dir);
        let mut c = SavedChat::new(id.clone(), chat("What is a cam?", "A lobe."), None);
        save(&dir, &mut c).unwrap();
        let before = load(&dir, &id).unwrap().updated;
        rename(&dir, &id, clean_title("  Cams\n and   valves ")).unwrap();
        let back = load(&dir, &id).unwrap();
        assert_eq!(back.title.as_deref(), Some("Cams and valves"));
        assert_eq!(back.updated, before, "renaming doesn't move it up the list");
        assert_eq!(list(&dir)[0].title, "Cams and valves");
        // An empty title goes back to the first question.
        rename(&dir, &id, clean_title("   ")).unwrap();
        assert_eq!(list(&dir)[0].title, "What is a cam?");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_finds_titles_and_message_text() {
        let dir = temp_dir("search");
        for (q, a) in [
            (
                "What is a cam?",
                "A shaped lobe that pushes a **valve** open.",
            ),
            (
                "How do gears work?",
                "Teeth mesh, and the ratio sets the speed.",
            ),
        ] {
            let mut c = SavedChat::new(new_id(&dir), chat(q, a), None);
            save(&dir, &mut c).unwrap();
        }
        let all = list(&dir);
        let hits = |q: &str| -> Vec<String> {
            all.iter()
                .filter(|c| c.search(q).is_some())
                .map(|c| c.title.clone())
                .collect()
        };
        assert_eq!(hits("").len(), 2);
        assert_eq!(hits("GEARS"), vec!["How do gears work?"]);
        assert_eq!(hits("valve"), vec!["What is a cam?"]);
        assert_eq!(
            hits("cam valve"),
            vec!["What is a cam?"],
            "every word must match"
        );
        assert!(hits("piston").is_empty());
        let cam = all.iter().find(|c| c.title == "What is a cam?").unwrap();
        assert_eq!(cam.search("cam"), Some(Match::Title));
        match cam.search("valve") {
            Some(Match::Message(s)) => {
                assert!(s.contains("valve open"), "{s}");
                assert!(!s.contains('*'), "Markdown stripped: {s}");
            }
            other => panic!("expected a message match, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn snippets_cut_at_whole_words() {
        let text = "The crankshaft turns the up and down motion of every piston into rotation, \
                    and the flywheel smooths out the pulses between the power strokes.";
        let s = snippet(text, &text.to_lowercase(), "flywheel");
        assert!(s.starts_with('…') && s.ends_with('…'), "{s}");
        let inner = s.trim_matches('…');
        for word in inner.split_whitespace() {
            assert!(
                text.split_whitespace().any(|w| w == word),
                "“{word}” is a cut word in {s}"
            );
        }
        assert!(inner.contains("flywheel"));
    }
}
