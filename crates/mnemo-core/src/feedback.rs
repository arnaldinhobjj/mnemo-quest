//! Teaching it back (the Feynman technique): the learner explains an idea in their own
//! words, and Claude answers with a ```` ```feedback ```` block saying what they got right,
//! what is missing and what is mixed up, then fixes the most important gap.
//!
//! The learner's explanation is an ordinary message that starts with a heading line
//! ("Teaching it back · <concept>"), so the chat shows it and Claude reads it as typed.

use serde::Deserialize;

/// How a teach-back message starts, before the concept.
pub const HEADING: &str = "Teaching it back · ";

/// The learner's message for explaining `concept` back as `text`.
pub fn message(concept: &str, text: &str) -> String {
    format!("{HEADING}{}\n\n{}", concept.trim(), text.trim())
}

/// The concept and the explanation, if `message` is a teach-back.
pub fn read(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix(HEADING)?;
    let (concept, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((concept.trim(), body.trim()))
}

/// How well the explanation holds up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Right and complete enough to teach someone else.
    Solid,
    /// The core is there, with gaps or a mix-up.
    Partial,
    /// The core idea is missing or wrong.
    NotYet,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Level::Solid => "Solid",
            Level::Partial => "Getting there",
            Level::NotYet => "Not yet",
        }
    }
}

/// Claude's feedback on one explanation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feedback {
    pub concept: String,
    pub level: Level,
    /// Points they got right, in their terms.
    pub right: Vec<String>,
    /// Points they left out that matter.
    pub missing: Vec<String>,
    /// Things they said that are wrong or confused.
    pub mixed_up: Vec<String>,
}

fn clean_list(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(200).collect())
        .take(5)
        .collect()
}

/// Reads a level as Claude writes it: "solid", "partial" (or "getting there"), "not_yet".
pub fn parse_level(s: &str) -> Option<Level> {
    match s.trim().to_lowercase().replace(['-', ' '], "_").as_str() {
        "solid" => Some(Level::Solid),
        "partial" | "getting_there" => Some(Level::Partial),
        "not_yet" | "notyet" => Some(Level::NotYet),
        _ => None,
    }
}

/// Reads the JSON in a ```` ```feedback ```` block.
pub fn parse_block(json: &str) -> Option<Feedback> {
    #[derive(Deserialize)]
    struct Raw {
        #[serde(default)]
        concept: String,
        level: String,
        #[serde(default)]
        right: Vec<String>,
        #[serde(default)]
        missing: Vec<String>,
        #[serde(default)]
        mixed_up: Vec<String>,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let level = parse_level(&raw.level)?;
    let f = Feedback {
        concept: raw.concept.trim().chars().take(80).collect(),
        level,
        right: clean_list(raw.right),
        missing: clean_list(raw.missing),
        mixed_up: clean_list(raw.mixed_up),
    };
    (!(f.right.is_empty() && f.missing.is_empty() && f.mixed_up.is_empty())).then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_round_trips() {
        let m = message(" Half speed ", "The cam turns half as fast.\nBecause…");
        assert_eq!(
            m,
            "Teaching it back · Half speed\n\nThe cam turns half as fast.\nBecause…"
        );
        assert_eq!(
            read(&m),
            Some(("Half speed", "The cam turns half as fast.\nBecause…"))
        );
        assert_eq!(read("Why is the sky blue?"), None);
    }

    #[test]
    fn reads_the_block() {
        let f = parse_block(
            r#"{"concept": "Half speed", "level": "partial",
                "right": ["Cam turns half as fast", " "],
                "missing": ["Why: one opening per four-stroke cycle"],
                "mixed_up": []}"#,
        )
        .unwrap();
        assert_eq!(f.level, Level::Partial);
        assert_eq!(f.right, ["Cam turns half as fast"]);
        assert_eq!(f.missing.len(), 1);
        assert!(f.mixed_up.is_empty());
        assert_eq!(
            parse_block(r#"{"level": "not yet", "mixed_up": ["x"]}"#).map(|f| f.level),
            Some(Level::NotYet)
        );
        assert!(parse_block(r#"{"level": "great", "right": ["x"]}"#).is_none());
        assert!(
            parse_block(r#"{"level": "solid"}"#).is_none(),
            "says nothing"
        );
    }
}
