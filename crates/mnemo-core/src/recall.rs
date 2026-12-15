//! Wrapping up a chat with free recall. Before stopping, the learner asks to be tested on
//! every idea the chat covered; Claude asks them to write what they remember of each
//! without looking back, then answers with a ```` ```recall ```` block grading each idea.
//! Pulling ideas out of memory strengthens them far more than reading them again.
//!
//! The request is an ordinary message that starts with a heading line ("Wrap up · 3
//! ideas"), so the chat shows it and Claude reads it as typed.

use crate::feedback::{parse_level, Level};
use serde::Deserialize;

/// How a wrap-up message starts.
pub const HEADING: &str = "Wrap up · ";

/// Most ideas asked about in one wrap-up.
pub const MAX_IDEAS: usize = 8;

/// The learner's message asking to recall `ideas` (the chat's concepts, in order).
pub fn message(ideas: &[String]) -> String {
    let ideas = &ideas[..ideas.len().min(MAX_IDEAS)];
    format!(
        "{HEADING}{} idea{}\n\nBefore we stop, test me on what this chat covered: {}. Ask me \
to write down what I remember of each in my own words, without looking back, and don't \
explain anything until I've tried.",
        ideas.len(),
        if ideas.len() == 1 { "" } else { "s" },
        ideas.join("; ")
    )
}

/// The count line ("3 ideas") and the rest, if `message` is a wrap-up request.
pub fn read(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix(HEADING)?;
    let (count, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((count.trim(), body.trim()))
}

/// How well one idea was recalled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub concept: String,
    pub level: Level,
    /// One short line: what they had, or what was missing.
    pub note: String,
}

/// Claude's grading of a wrap-up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recall {
    pub items: Vec<Item>,
}

impl Recall {
    /// How many ideas were recalled solidly.
    pub fn solid(&self) -> usize {
        self.items
            .iter()
            .filter(|i| i.level == Level::Solid)
            .count()
    }
}

/// Reads the JSON in a ```` ```recall ```` block: `{"ideas": [{"concept", "level",
/// "note"}]}`. Ideas without a concept or a known level are dropped; `None` if none is left.
pub fn parse_block(json: &str) -> Option<Recall> {
    #[derive(Deserialize)]
    struct RawItem {
        concept: String,
        level: String,
        #[serde(default)]
        note: String,
    }
    #[derive(Deserialize)]
    struct Raw {
        ideas: Vec<RawItem>,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let clean = |s: &str, max: usize| -> String {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(max)
            .collect()
    };
    let items: Vec<Item> = raw
        .ideas
        .iter()
        .filter_map(|i| {
            let concept = clean(&i.concept, 80);
            (!concept.is_empty()).then_some(())?;
            Some(Item {
                concept,
                level: parse_level(&i.level)?,
                note: clean(&i.note, 200),
            })
        })
        .take(MAX_IDEAS)
        .collect();
    (!items.is_empty()).then_some(Recall { items })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_round_trips() {
        let m = message(&["Cam lobes".into(), "Half speed".into()]);
        assert!(m.starts_with("Wrap up · 2 ideas\n\nBefore we stop"));
        assert!(m.contains("Cam lobes; Half speed"));
        let (count, body) = read(&m).unwrap();
        assert_eq!(count, "2 ideas");
        assert!(body.starts_with("Before we stop"));
        assert!(message(&["A".into()]).starts_with("Wrap up · 1 idea\n"));
        let many: Vec<String> = (0..12).map(|i| format!("Idea {i}")).collect();
        assert!(message(&many).starts_with("Wrap up · 8 ideas"));
        assert_eq!(read("Hello"), None);
    }

    #[test]
    fn reads_the_block() {
        let r = parse_block(
            r#"{"ideas": [
                {"concept": "Cam lobes", "level": "solid", "note": "All there."},
                {"concept": "Half  speed", "level": "partial", "note": "Missed why."},
                {"concept": "", "level": "solid"},
                {"concept": "Valves", "level": "great"},
                {"concept": "Firing order", "level": "not yet"}
            ]}"#,
        )
        .unwrap();
        let got: Vec<(&str, Level)> = r
            .items
            .iter()
            .map(|i| (i.concept.as_str(), i.level))
            .collect();
        assert_eq!(
            got,
            [
                ("Cam lobes", Level::Solid),
                ("Half speed", Level::Partial),
                ("Firing order", Level::NotYet)
            ]
        );
        assert_eq!(r.solid(), 1);
        assert_eq!(parse_block(r#"{"ideas": []}"#), None);
        assert_eq!(parse_block("nope"), None);
    }
}
