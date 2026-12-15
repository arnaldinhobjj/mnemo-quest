//! Coming back: on which days the learner practised from memory, and how that compares
//! with the weekly rhythm that works (three short sittings a week).
//!
//! What counts is a day with a review, not a lesson read: answering a quick check, a
//! refresher or a wrap-up on an idea that had been out of sight for an hour or more
//! (a spaced review, mixed practice, a refresher), or walking the memory palace. It is
//! worked out from what is already stored (each idea's evidence and each palace object's
//! last walk), so nothing new is saved.
//!
//! Days are 24-hour windows counted back from now, not calendar days: the app has no time
//! zone, and "the last 7 days" reads the same either way.

use crate::mastery::{Concepts, Evidence};
use crate::palace::{Palace, DAY};

/// Days a week with a review that the You tab aims for.
pub const TARGET: usize = 3;

/// The days shown: the last week.
pub const DAYS: usize = 7;

/// How long an idea must have been out of sight for an answer on it to be a review.
pub const REVIEW_REST: u64 = crate::practice::RESTED;

/// When the learner answered from memory: every quick check or recall on an idea that had
/// rested [`REVIEW_REST`] or more, and every palace object's last walk.
pub fn review_times(concepts: &Concepts, palace: &Palace) -> Vec<u64> {
    let mut times: Vec<u64> = concepts
        .by_recent()
        .into_iter()
        .flat_map(|c| c.seen.iter())
        .filter(|s| matches!(s.evidence, Evidence::Check { .. } | Evidence::Recall { .. }))
        .filter(|s| s.rested >= REVIEW_REST)
        .map(|s| s.at)
        .collect();
    times.extend(
        palace
            .houses
            .iter()
            .flat_map(|h| h.items.iter())
            .map(|i| i.recall.last)
            .filter(|&t| t > 0),
    );
    times
}

/// When each memory card was last reviewed: a card marked from memory is a review too.
pub fn card_times(deck: &crate::checks::Deck) -> Vec<u64> {
    deck.cards
        .iter()
        .filter(|c| c.check.is_flash() && c.recall.last > 0)
        .map(|c| c.recall.last)
        .collect()
}

/// The last [`DAYS`] days, oldest first (the last one is today): whether each had a
/// review.
pub fn week(times: &[u64], now: u64) -> [bool; DAYS] {
    let mut days = [false; DAYS];
    for &t in times {
        if t > now {
            continue;
        }
        let back = ((now - t) / DAY) as usize;
        if back < DAYS {
            days[DAYS - 1 - back] = true;
        }
    }
    days
}

/// One line on the week: how many days had a review, and what to aim for.
pub fn summary(days: &[bool; DAYS]) -> String {
    let n = days.iter().filter(|d| **d).count();
    let today = days[DAYS - 1];
    match n {
        0 => format!(
            "No reviews in the last {DAYS} days. A few minutes on {TARGET} days a week is \
what keeps ideas from slipping."
        ),
        n if n >= TARGET => format!(
            "You came back on {n} of the last {DAYS} days. That's the rhythm that makes \
ideas last."
        ),
        n => {
            let left = TARGET - n;
            let days_word = if left == 1 { "day" } else { "days" };
            let when = if today { "" } else { " Today could be one." };
            format!(
                "You came back on {n} of the last {DAYS} days. {left} more {days_word} \
this week makes {TARGET}.{when}"
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palace::{House, Item, Object, Recall};

    fn right() -> Option<Evidence> {
        Some(Evidence::Check {
            right: true,
            guessed: false,
            helped: false,
            sure: false,
        })
    }

    #[test]
    fn counts_answers_after_a_rest_and_palace_walks() {
        let now = 100 * DAY;
        let mut cs = Concepts::default();
        // Checked in its lesson today: not a review.
        cs.record("Lesson", Some("a"), right(), now - 500);
        // Checked in its lesson six days ago (not a review), then again three days later
        // from memory (a review, three days ago).
        cs.record("Old", Some("b"), right(), now - 6 * DAY);
        cs.record("Old", Some("b"), right(), now - 3 * DAY - 60);
        let mut palace = Palace::default();
        let item = |last: u64| Item {
            title: "Radio waves".into(),
            image: String::new(),
            object: Object::default(),
            content: String::new(),
            created: 0,
            chat: None,
            first_title: String::new(),
            recall: Recall {
                last,
                ..Recall::default()
            },
        };
        palace.houses.push(House {
            topic: "Engines".into(),
            style: 0,
            created: 0,
            items: vec![item(now - 5 * DAY - 60), item(0)],
        });
        let times = review_times(&cs, &palace);
        assert_eq!(times.len(), 2, "{times:?}");
        let days = week(&times, now);
        assert_eq!(days, [false, true, false, true, false, false, false]);
        assert_eq!(
            summary(&days),
            "You came back on 2 of the last 7 days. 1 more day this week makes 3. \
Today could be one."
        );
    }

    #[test]
    fn the_summary_follows_the_target() {
        assert!(summary(&[false; DAYS]).starts_with("No reviews in the last 7 days."));
        let mut days = [false; DAYS];
        days[DAYS - 1] = true;
        assert_eq!(
            summary(&days),
            "You came back on 1 of the last 7 days. 2 more days this week makes 3."
        );
        days[0] = true;
        days[3] = true;
        assert!(summary(&days).ends_with("That's the rhythm that makes ideas last."));
        // Older than a week, or in the future: not counted.
        assert_eq!(week(&[1, 10 * DAY + 5], 10 * DAY), [false; DAYS]);
    }
}
