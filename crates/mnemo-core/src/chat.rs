//! The main chat (PLAN.md §11): one conversation between the learner and Mnemo. Part side
//! chats (§8.3) are kept elsewhere and never mix with this one.

use serde::{Deserialize, Serialize};

/// Longest conversation title, taken from the first question.
const TITLE_CHARS: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speaker {
    User,
    Mnemo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub speaker: Speaker,
    /// Markdown for Mnemo's replies, plain text for the user's messages.
    pub text: String,
    /// True while a reply is still streaming in.
    #[serde(default)]
    pub streaming: bool,
    /// True if the user stopped the reply before it finished.
    #[serde(default)]
    pub stopped: bool,
    /// How the AI team made this reply (who wrote it, what the orchestrator's check found);
    /// `None` for a reply made without the team.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<crate::team::Note>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Conversation {
    pub messages: Vec<ChatMessage>,
}

/// Whether a learner message starts with a heading line (a teach-back, a refresher, a
/// wrap-up, mixed practice or the answers given before a lesson): such a message is named
/// by that line alone.
pub fn headed(text: &str) -> bool {
    crate::feedback::read(text).is_some()
        || crate::mastery::read_refresher(text).is_some()
        || crate::recall::read(text).is_some()
        || crate::practice::read(text).is_some()
        || crate::diagnosis::is_answer(text)
}

impl Conversation {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// The first question, shortened, or "New chat".
    pub fn title(&self) -> String {
        let Some(first) = self.messages.iter().find(|m| m.speaker == Speaker::User) else {
            return "New chat".into();
        };
        // A teach-back or a refresher is titled by its heading line alone.
        let text = if headed(&first.text) {
            first.text.lines().next().unwrap_or_default()
        } else {
            first.text.as_str()
        };
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.chars().count() <= TITLE_CHARS {
            line
        } else {
            let cut: String = line.chars().take(TITLE_CHARS).collect();
            // End on a whole word where possible.
            let cut = match cut.rfind(' ') {
                Some(i) if i > TITLE_CHARS / 2 => cut[..i].to_string(),
                _ => cut,
            };
            format!("{}…", cut.trim_end_matches([',', '.', ';', ':']))
        }
    }

    pub fn push_user(&mut self, text: impl Into<String>) {
        self.messages.push(ChatMessage {
            speaker: Speaker::User,
            text: text.into(),
            streaming: false,
            stopped: false,
            team: None,
        });
    }

    /// Starts an empty Mnemo reply that streams in with [`Conversation::append`].
    pub fn start_reply(&mut self) {
        self.messages.push(ChatMessage {
            speaker: Speaker::Mnemo,
            text: String::new(),
            streaming: true,
            stopped: false,
            team: None,
        });
    }

    /// Adds streamed text to the reply in progress. Ignored if no reply is streaming.
    pub fn append(&mut self, chunk: &str) {
        if let Some(m) = self.streaming_reply() {
            m.text.push_str(chunk);
        }
    }

    /// Marks the reply in progress as finished (or stopped by the user).
    pub fn end_reply(&mut self, stopped: bool) {
        if let Some(m) = self.streaming_reply() {
            m.streaming = false;
            m.stopped = stopped;
        }
    }

    /// Drops message `index` and everything after it, to edit that message and ask again.
    pub fn truncate(&mut self, index: usize) {
        self.messages.truncate(index);
    }

    pub fn is_streaming(&self) -> bool {
        self.messages.last().is_some_and(|m| m.streaming)
    }

    /// Empties the reply in progress, for a new draft to stream in its place.
    pub fn restart_reply(&mut self) {
        if let Some(m) = self.streaming_reply() {
            m.text.clear();
        }
    }

    /// The team's note on the reply in progress, to fill in as the team works.
    pub fn team_note(&mut self) -> Option<&mut crate::team::Note> {
        self.streaming_reply()
            .map(|m| m.team.get_or_insert_with(Default::default))
    }

    fn streaming_reply(&mut self) -> Option<&mut ChatMessage> {
        self.messages.last_mut().filter(|m| m.streaming)
    }
}

/// Splits text into chunks of one word plus the whitespace after it, so a reply can be
/// streamed word by word. Joining the chunks gives back the original text.
pub fn word_chunks(text: &str) -> Vec<&str> {
    let mut chunks = Vec::new();
    let mut start = 0;
    let mut in_space = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            in_space = true;
        } else if in_space {
            chunks.push(&text[start..i]);
            start = i;
            in_space = false;
        }
    }
    if start < text.len() {
        chunks.push(&text[start..]);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_comes_from_the_first_question() {
        let mut c = Conversation::default();
        assert_eq!(c.title(), "New chat");
        c.push_user("  How does a\n four-stroke engine work? ");
        assert_eq!(c.title(), "How does a four-stroke engine work?");
        let mut long = Conversation::default();
        long.push_user(
            "Explain why the camshaft turns at half the speed of the crankshaft in detail",
        );
        let t = long.title();
        assert!(t.ends_with('…'));
        assert!(t.chars().count() <= TITLE_CHARS + 1);
        assert!(t.starts_with("Explain why the camshaft turns at half"));
        let mut headed = Conversation::default();
        headed.push_user("Refresher · Valve overlap\n\nI was shaky on it last time.");
        assert_eq!(headed.title(), "Refresher · Valve overlap");
    }

    #[test]
    fn replies_stream_and_end() {
        let mut c = Conversation::default();
        c.append("ignored");
        c.push_user("hi");
        c.start_reply();
        assert!(c.is_streaming());
        c.append("Hello ");
        c.append("there");
        c.end_reply(true);
        let last = c.messages.last().unwrap();
        assert_eq!(last.text, "Hello there");
        assert!(!last.streaming && last.stopped);
        assert!(!c.is_streaming());
        // Nothing streams once the reply has ended.
        c.append(" more");
        assert_eq!(c.messages.last().unwrap().text, "Hello there");
    }

    #[test]
    fn word_chunks_round_trip() {
        let text = "**Bold** text,\n\n- a list  item\n";
        let chunks = word_chunks(text);
        assert_eq!(chunks.concat(), text);
        assert_eq!(chunks[0], "**Bold** ");
        assert!(word_chunks("").is_empty());
    }

    #[test]
    fn truncate_drops_the_message_and_what_follows() {
        let mut c = Conversation::default();
        c.push_user("one");
        c.start_reply();
        c.append("reply");
        c.end_reply(false);
        c.push_user("two");
        c.truncate(2);
        assert_eq!(c.messages.len(), 2);
        c.truncate(0);
        assert!(c.is_empty());
        c.truncate(5);
        assert!(c.is_empty());
    }
}
