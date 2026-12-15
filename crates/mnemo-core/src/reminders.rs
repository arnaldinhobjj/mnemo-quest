//! Review reminders: a system notification when objects in the memory palace or quick
//! checks from earlier lessons are due for review and Mnemo is not the window in front. At most one about every day, so a long
//! review backlog doesn't nag. The setting and when the last one went out are kept in
//! `reminders.json` next to the palace.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE: &str = "reminders.json";

/// Least time between two reminders (seconds): about once a day.
pub const MIN_GAP: u64 = 20 * 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminders {
    /// Send reminders at all (on unless the learner turns them off).
    #[serde(default = "on")]
    pub enabled: bool,
    /// When the last reminder went out (seconds since the epoch; 0 = never).
    #[serde(default)]
    pub last_sent: u64,
}

fn on() -> bool {
    true
}

impl Default for Reminders {
    fn default() -> Self {
        Self {
            enabled: true,
            last_sent: 0,
        }
    }
}

impl Reminders {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the settings in `dir`; a missing or unreadable file gives the defaults.
    pub fn load(dir: &Path) -> Reminders {
        std::fs::read_to_string(Self::path(dir))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    /// Whether to send a reminder now: on, something due, Mnemo not in front (the learner
    /// can already see the badge), and none sent in the last [`MIN_GAP`].
    pub fn should_send(&self, due: usize, focused: bool, now: u64) -> bool {
        self.enabled && due > 0 && !focused && now.saturating_sub(self.last_sent) >= MIN_GAP
    }

    /// The notification's title and body for `objects` due in the palace and `checks`
    /// quick checks due in the deck.
    pub fn message(objects: usize, checks: usize) -> (String, String) {
        Self::message_for(objects, checks, 0)
    }

    /// [`Self::message`] when some of what is due in the deck are memory cards.
    pub fn message_for(objects: usize, checks: usize, cards: usize) -> (String, String) {
        if cards > 0 {
            let deck = crate::checks::due_words(checks, cards);
            let body = if objects == 0 && checks + cards == 1 {
                format!("{deck} is due. A minute now keeps it for months.")
            } else if objects == 0 {
                format!("{deck} are due. A minute now keeps them for months.")
            } else {
                format!(
                    "{deck} and {objects} palace object{} are due. A few minutes now keeps \
them for months.",
                    if objects == 1 { "" } else { "s" }
                )
            };
            return ("Time for a quick review".to_string(), body);
        }
        let count = |n: usize, one: &str, many: &str| {
            if n == 1 {
                format!("1 {one}")
            } else {
                format!("{n} {many}")
            }
        };
        if checks == 0 {
            return (
                "Time to walk your memory palace".to_string(),
                format!(
                    "{} due for review. A short walk now keeps {} for longer.",
                    count(objects, "object is", "objects are"),
                    if objects == 1 { "it" } else { "them" },
                ),
            );
        }
        let body = if objects == 0 {
            format!(
                "{} due. A minute now keeps {} for months.",
                count(checks, "quick check is", "quick checks are"),
                if checks == 1 { "it" } else { "them" },
            )
        } else {
            format!(
                "{} and {} are due. A few minutes now keeps them for months.",
                count(checks, "quick check", "quick checks"),
                count(objects, "palace object", "palace objects"),
            )
        };
        ("Time for a quick review".to_string(), body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_about_once_a_day_and_only_in_the_background() {
        let now = 10 * MIN_GAP;
        let mut r = Reminders::default();
        assert!(r.should_send(3, false, now));
        assert!(!r.should_send(0, false, now), "nothing due");
        assert!(!r.should_send(3, true, now), "Mnemo is in front");
        r.last_sent = now - MIN_GAP + 1;
        assert!(!r.should_send(3, false, now), "sent less than a day ago");
        r.last_sent = now - MIN_GAP;
        assert!(r.should_send(3, false, now));
        r.enabled = false;
        assert!(!r.should_send(3, false, now), "turned off");
    }

    #[test]
    fn saves_loads_and_defaults_on() {
        let dir = std::env::temp_dir().join(format!("mnemo-reminders-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Reminders::load(&dir), Reminders::default());
        assert!(Reminders::load(&dir).enabled);
        let r = Reminders {
            enabled: false,
            last_sent: 42,
        };
        r.save(&dir).unwrap();
        assert_eq!(Reminders::load(&dir), r);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_message_names_what_is_due() {
        assert_eq!(
            Reminders::message(1, 0),
            (
                "Time to walk your memory palace".to_string(),
                "1 object is due for review. A short walk now keeps it for longer.".to_string()
            )
        );
        assert_eq!(
            Reminders::message(0, 3),
            (
                "Time for a quick review".to_string(),
                "3 quick checks are due. A minute now keeps them for months.".to_string()
            )
        );
        assert_eq!(
            Reminders::message(0, 1).1,
            "1 quick check is due. A minute now keeps it for months."
        );
        assert_eq!(
            Reminders::message_for(0, 0, 1).1,
            "1 memory card is due. A minute now keeps it for months."
        );
        assert_eq!(
            Reminders::message_for(2, 1, 3).1,
            "1 quick check and 3 memory cards and 2 palace objects are due. A few minutes \
now keeps them for months."
        );
        assert_eq!(
            Reminders::message(1, 2).1,
            "2 quick checks and 1 palace object are due. A few minutes now keeps them for months."
        );
    }
}
