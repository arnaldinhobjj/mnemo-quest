//! The AI team: an orchestrator that hands each learner message to the specialist that
//! fits it best, checks what comes back, and sends it back when something is wrong.
//!
//! This module is the part with no network in it: who the specialists are, how the
//! orchestrator's two answers are read (`route`: who gets the message; `check`: whether the
//! draft stands), the note kept on a reply about how it was made, and the settings (which
//! AI each role uses, and where the learner's local AI is). The requests and the thread
//! that runs them are in the app's `team.rs`.
//!
//! The loop cannot run on: a reply is sent back at most [`MAX_REDOS`] times, and an answer
//! from the orchestrator that cannot be read counts as "the draft stands".

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The most times one reply is sent back to a specialist. With the first draft that makes
/// at most three drafts and two checks for one learner message.
pub const MAX_REDOS: u32 = 2;

/// The AIs the orchestrator can hand a message to. Each one is the tutor's instructions
/// plus a brief for its job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Specialist {
    /// Explains ideas and answers questions. The default when unsure.
    #[default]
    Tutor,
    /// Writes checks of understanding.
    Examiner,
    /// Makes memory cards.
    Cards,
    /// Responds to the learner's own work: answers, teach-backs, tries, hints.
    Coach,
}

impl Specialist {
    pub const ALL: [Specialist; 4] = [
        Specialist::Tutor,
        Specialist::Examiner,
        Specialist::Cards,
        Specialist::Coach,
    ];

    /// The word the orchestrator uses for it.
    pub fn key(self) -> &'static str {
        match self {
            Specialist::Tutor => "tutor",
            Specialist::Examiner => "examiner",
            Specialist::Cards => "cards",
            Specialist::Coach => "coach",
        }
    }

    /// The name the learner sees.
    pub fn name(self) -> &'static str {
        match self {
            Specialist::Tutor => "Tutor",
            Specialist::Examiner => "Quiz maker",
            Specialist::Cards => "Card maker",
            Specialist::Coach => "Coach",
        }
    }

    /// What it does, for the learner.
    pub fn job(self) -> &'static str {
        match self {
            Specialist::Tutor => "Explains ideas and answers questions",
            Specialist::Examiner => "Writes quick checks, blanks and ordering questions",
            Specialist::Cards => "Makes memory cards",
            Specialist::Coach => "Responds to your answers, tries and teach-backs",
        }
    }

    /// Reads the orchestrator's word for a specialist, forgiving case and near names.
    pub fn from_key(word: &str) -> Option<Specialist> {
        let w = word.trim().to_lowercase();
        Specialist::ALL
            .into_iter()
            .find(|s| w == s.key() || w == s.name().to_lowercase())
            .or(match w.as_str() {
                "quiz" | "quizzer" | "quiz_maker" | "checks" => Some(Specialist::Examiner),
                "card" | "card_maker" | "flashcards" => Some(Specialist::Cards),
                "teacher" | "explainer" => Some(Specialist::Tutor),
                "feedback" | "marker" => Some(Specialist::Coach),
                _ => None,
            })
    }
}

/// The orchestrator's decision on who answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub to: Specialist,
    /// Why, in a sentence (may be empty).
    pub why: String,
}

/// The JSON object in a reply: from the first `{` to the last `}`, whatever is around it
/// (a fenced block, a sentence).
fn json_in(reply: &str) -> Option<serde_json::Value> {
    let start = reply.find('{')?;
    let end = reply.rfind('}')?;
    (end > start)
        .then(|| serde_json::from_str(&reply[start..=end]).ok())
        .flatten()
}

fn one_line(s: &str, max: usize) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > max {
        line.chars().take(max).collect::<String>() + "…"
    } else {
        line
    }
}

/// Reads the orchestrator's `route` answer. It always gives a route: an answer that cannot
/// be read, or that names nobody, goes to the tutor.
pub fn read_route(reply: &str) -> Route {
    if let Some(v) = json_in(reply) {
        if let Some(to) = v["to"].as_str().and_then(Specialist::from_key) {
            return Route {
                to,
                why: one_line(v["why"].as_str().unwrap_or_default(), 160),
            };
        }
    }
    // A model that answered in words: take the one specialist it names, if only one.
    let lower = reply.to_lowercase();
    let mut named = Specialist::ALL
        .into_iter()
        .filter(|s| lower.contains(s.key()));
    match (named.next(), named.next()) {
        (Some(to), None) => Route {
            to,
            why: String::new(),
        },
        _ => Route {
            to: Specialist::Tutor,
            why: String::new(),
        },
    }
}

/// What the orchestrator made of a draft.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Check {
    /// The draft stands.
    pub ok: bool,
    /// Who should fix it (`None`: the one who wrote it).
    pub to: Option<Specialist>,
    /// What is wrong and how to fix it, the most serious first.
    pub issues: Vec<String>,
}

/// The most issues passed back to a specialist.
const MAX_ISSUES: usize = 4;

/// Reads the orchestrator's `check` answer. A draft is sent back only on a clear "redo"
/// with at least one issue; anything else, an unreadable answer included, lets it stand, so
/// a confused orchestrator can never keep a reply going round.
pub fn read_check(reply: &str) -> Check {
    let passed = Check {
        ok: true,
        ..Check::default()
    };
    let Some(v) = json_in(reply) else {
        return passed;
    };
    let verdict = v["verdict"].as_str().unwrap_or_default().to_lowercase();
    let issues: Vec<String> = v["issues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i.as_str())
        .map(|i| one_line(i, 300))
        .filter(|i| !i.is_empty())
        .take(MAX_ISSUES)
        .collect();
    if !matches!(verdict.as_str(), "redo" | "revise") || issues.is_empty() {
        return passed;
    }
    Check {
        ok: false,
        to: v["to"].as_str().and_then(Specialist::from_key),
        issues,
    }
}

/// How a reply was made, kept with it in the chat.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Note {
    /// Who wrote the reply that is shown.
    pub by: Specialist,
    /// Why the orchestrator chose them.
    #[serde(default)]
    pub why: String,
    /// How many times it was sent back.
    #[serde(default)]
    pub redos: u32,
    /// What the orchestrator found the last time it sent it back.
    #[serde(default)]
    pub issues: Vec<String>,
    /// The shown reply passed the orchestrator's check.
    #[serde(default)]
    pub passed: bool,
    /// Why there was no check, when it could not be made.
    #[serde(default)]
    pub unchecked: Option<String>,
}

impl Note {
    /// One line under the reply: "Orchestrator → Quiz maker · checked, nothing to fix".
    pub fn line(&self) -> String {
        let outcome = if self.unchecked.is_some() {
            "not checked".to_string()
        } else {
            match (self.redos, self.passed) {
                (0, true) => "checked, nothing to fix".to_string(),
                // Stopped, failed or declined before a check: only who wrote it.
                (0, false) => return format!("Orchestrator → {}", self.by.name()),
                (1, true) => "sent back once, then passed".to_string(),
                (n, true) => format!("sent back {n} times, then passed"),
                (n, false) if n >= MAX_REDOS => {
                    format!("sent back {n} times, the limit: this is the last version")
                }
                (1, false) => "sent back once".to_string(),
                (n, false) => format!("sent back {n} times"),
            }
        };
        format!("Orchestrator → {} · {outcome}", self.by.name())
    }
}

/// Which AI a role uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ai {
    /// Whatever the chat's model picker says.
    #[default]
    Chat,
    Opus,
    Sonnet,
    Haiku,
    /// The learner's local AI.
    Local,
}

impl Ai {
    pub const ALL: [Ai; 5] = [Ai::Chat, Ai::Opus, Ai::Sonnet, Ai::Haiku, Ai::Local];
}

impl std::fmt::Display for Ai {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Ai::Chat => "Same as the chat",
            Ai::Opus => "Claude Opus 5.5",
            Ai::Sonnet => "Claude Sonnet 5.5",
            Ai::Haiku => "Claude Haiku 5.5",
            Ai::Local => "Local AI",
        })
    }
}

/// A seat on the team: the orchestrator or one of its specialists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Orchestrator,
    Specialist(Specialist),
}

impl Role {
    pub const ALL: [Role; 5] = [
        Role::Orchestrator,
        Role::Specialist(Specialist::Tutor),
        Role::Specialist(Specialist::Examiner),
        Role::Specialist(Specialist::Cards),
        Role::Specialist(Specialist::Coach),
    ];

    pub fn name(self) -> &'static str {
        match self {
            Role::Orchestrator => "Orchestrator",
            Role::Specialist(s) => s.name(),
        }
    }

    pub fn job(self) -> &'static str {
        match self {
            Role::Orchestrator => "Picks who answers, then checks the answer",
            Role::Specialist(s) => s.job(),
        }
    }
}

/// The learner's AI settings, kept in `ai.json` in the settings folder: the local AI and
/// the team.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Settings {
    /// The local server's address; empty means the default (Ollama's).
    #[serde(default)]
    pub local_url: String,
    /// The local model to use; empty until the learner picks one.
    #[serde(default)]
    pub local_model: String,
    /// The AI last picked in the composer's model list, to start with it next time:
    /// `opus`, `sonnet`, `haiku` or `local`; empty until the learner picks one.
    #[serde(default)]
    pub chat_model: String,
    /// Whether messages go through the orchestrator.
    #[serde(default)]
    pub team: bool,
    #[serde(default)]
    pub orchestrator: Ai,
    #[serde(default)]
    pub tutor: Ai,
    #[serde(default)]
    pub examiner: Ai,
    #[serde(default)]
    pub cards: Ai,
    #[serde(default)]
    pub coach: Ai,
}

impl Settings {
    pub fn ai(&self, role: Role) -> Ai {
        match role {
            Role::Orchestrator => self.orchestrator,
            Role::Specialist(Specialist::Tutor) => self.tutor,
            Role::Specialist(Specialist::Examiner) => self.examiner,
            Role::Specialist(Specialist::Cards) => self.cards,
            Role::Specialist(Specialist::Coach) => self.coach,
        }
    }

    pub fn set_ai(&mut self, role: Role, ai: Ai) {
        *match role {
            Role::Orchestrator => &mut self.orchestrator,
            Role::Specialist(Specialist::Tutor) => &mut self.tutor,
            Role::Specialist(Specialist::Examiner) => &mut self.examiner,
            Role::Specialist(Specialist::Cards) => &mut self.cards,
            Role::Specialist(Specialist::Coach) => &mut self.coach,
        } = ai;
    }

    /// Whether a local model has been chosen.
    pub fn local_ready(&self) -> bool {
        !self.local_model.trim().is_empty()
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join("ai.json")
    }

    pub fn load(dir: &Path) -> Settings {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(".ai.json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_are_read_and_fall_back_to_the_tutor() {
        let r = read_route(
            "```route\n{\"to\": \"examiner\", \"why\": \"They asked to\\nbe tested.\"}\n```",
        );
        assert_eq!(r.to, Specialist::Examiner);
        assert_eq!(r.why, "They asked to be tested.");
        assert_eq!(read_route("{\"to\":\"Card maker\"}").to, Specialist::Cards);
        assert_eq!(read_route("{\"to\":\"quiz\"}").to, Specialist::Examiner);
        // Words instead of JSON: one name is taken, two are not.
        assert_eq!(
            read_route("I'd send this to the coach.").to,
            Specialist::Coach
        );
        assert_eq!(read_route("tutor or coach?").to, Specialist::Tutor);
        assert_eq!(read_route("{\"to\":\"wizard\"}").to, Specialist::Tutor);
        assert_eq!(read_route("").to, Specialist::Tutor);
    }

    #[test]
    fn a_draft_is_sent_back_only_on_a_clear_redo() {
        let c = read_check(
            "```check\n{\"verdict\": \"redo\", \"to\": \"tutor\", \"issues\": [\"The ratio is 2:1, \
not 3:1.\", \"\", \"b\", \"c\", \"d\", \"e\"]}\n```",
        );
        assert!(!c.ok);
        assert_eq!(c.to, Some(Specialist::Tutor));
        assert_eq!(c.issues.len(), MAX_ISSUES);
        assert_eq!(c.issues[0], "The ratio is 2:1, not 3:1.");

        assert!(read_check("```check\n{\"verdict\": \"ok\"}\n```").ok);
        // A redo with nothing to fix, an unknown verdict and an unreadable answer all let
        // the draft stand.
        assert!(read_check("{\"verdict\": \"redo\", \"issues\": []}").ok);
        assert!(read_check("{\"verdict\": \"maybe\", \"issues\": [\"x\"]}").ok);
        assert!(read_check("Looks wrong to me, do it again!").ok);
        assert!(read_check("").ok);
        // Nobody named: the writer fixes it.
        let c = read_check("{\"verdict\":\"redo\",\"issues\":[\"x\"]}");
        assert_eq!((c.ok, c.to), (false, None));
    }

    #[test]
    fn a_note_reads_as_one_line() {
        let mut n = Note {
            by: Specialist::Examiner,
            passed: true,
            ..Note::default()
        };
        assert_eq!(
            n.line(),
            "Orchestrator → Quiz maker · checked, nothing to fix"
        );
        n.redos = 1;
        assert_eq!(
            n.line(),
            "Orchestrator → Quiz maker · sent back once, then passed"
        );
        n.redos = MAX_REDOS;
        n.passed = false;
        assert_eq!(
            n.line(),
            "Orchestrator → Quiz maker · sent back 2 times, the limit: this is the last version"
        );
        assert_eq!(Note::default().line(), "Orchestrator → Tutor");
        n.unchecked = Some("offline".into());
        assert_eq!(n.line(), "Orchestrator → Quiz maker · not checked");
        // Old chats have no note, and a note survives saving.
        let json = serde_json::to_string(&n).unwrap();
        assert_eq!(serde_json::from_str::<Note>(&json).unwrap(), n);
        assert_eq!(
            serde_json::from_str::<Note>("{\"by\":\"coach\"}")
                .unwrap()
                .by,
            Specialist::Coach
        );
    }

    #[test]
    fn settings_default_to_off_and_keep_each_seat() {
        let dir = std::env::temp_dir().join(format!("mnemo-ai-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Settings::load(&dir);
        assert!(!s.team && !s.local_ready());
        assert!(Role::ALL.iter().all(|r| s.ai(*r) == Ai::Chat));
        s.team = true;
        s.local_model = "llama3.2".into();
        s.set_ai(Role::Orchestrator, Ai::Haiku);
        s.set_ai(Role::Specialist(Specialist::Cards), Ai::Local);
        s.save(&dir).unwrap();
        let again = Settings::load(&dir);
        assert_eq!(again, s);
        assert_eq!(again.ai(Role::Specialist(Specialist::Cards)), Ai::Local);
        assert_eq!(again.ai(Role::Specialist(Specialist::Tutor)), Ai::Chat);
        // A file from an older version, or a broken one, still loads.
        std::fs::write(Settings::path(&dir), "{\"team\": true}").unwrap();
        assert!(Settings::load(&dir).team);
        std::fs::write(Settings::path(&dir), "not json").unwrap();
        assert_eq!(Settings::load(&dir), Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_chat_model_is_kept_and_older_files_still_load() {
        let dir = std::env::temp_dir().join(format!("mnemo-ai-chat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = Settings {
            chat_model: "local".into(),
            local_model: "llama3.2".into(),
            ..Settings::default()
        };
        s.save(&dir).unwrap();
        assert_eq!(Settings::load(&dir).chat_model, "local");
        std::fs::write(
            Settings::path(&dir),
            r#"{"local_model":"qwen3:8b","team":true}"#,
        )
        .unwrap();
        let old = Settings::load(&dir);
        assert!(old.chat_model.is_empty() && old.team && old.local_ready());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
