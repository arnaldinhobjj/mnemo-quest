//! "Put these in order" quick checks: the learner puts the steps of a process, a sequence
//! of events or a chain of cause and effect in the right order. Ordering tests how the
//! parts of an idea connect, which a single fact can't: knowing each stroke of an engine is
//! not the same as knowing that compression must come before power.
//!
//! Claude writes a ```` ```order ```` block with the steps in the right order:
//!
//! ```json
//! {"prompt": "Put the four strokes in the order they happen.",
//!  "steps": ["Intake", "Compression", "Power", "Exhaust"],
//!  "why": "The mixture has to be drawn in and squeezed before it can burn."}
//! ```
//!
//! The app shuffles them, the learner taps them into place, and the answer is an ordinary
//! message ("My order: Intake → Power → …") that [`Order::read`] reads back.

use serde::{Deserialize, Serialize};

/// How a learner's message answering an ordering check starts.
pub const ANSWER_PREFIX: &str = "My order: ";

/// Between steps in the answer message.
pub const SEP: &str = " → ";

/// Ends an answer given after the hint, which places the first step.
pub const HINT_SUFFIX: &str = " · first step given";

/// Fewest and most steps in a check.
pub const MIN_STEPS: usize = 3;
pub const MAX_STEPS: usize = 7;

/// An ordering check; `steps` are in the right order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Order {
    pub prompt: String,
    pub steps: Vec<String>,
    #[serde(default)]
    pub why: String,
}

/// Reads a ```` ```order ```` block; None unless it has 3 to 7 distinct steps.
pub fn parse_block(json: &str) -> Option<Order> {
    let raw: Order = serde_json::from_str(json.trim()).ok()?;
    let steps: Vec<String> = raw
        .steps
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let distinct = steps
        .iter()
        .enumerate()
        .all(|(i, s)| !steps[..i].iter().any(|t| t.eq_ignore_ascii_case(s)));
    let prompt = raw.prompt.trim().to_string();
    if prompt.is_empty() || !distinct || !(MIN_STEPS..=MAX_STEPS).contains(&steps.len()) {
        return None;
    }
    Some(Order {
        prompt,
        steps,
        why: raw.why.trim().to_string(),
    })
}

impl Order {
    /// The steps in a shuffled order (indices into `steps`), never the right one.
    pub fn shuffled(&self, seed: u64) -> Vec<usize> {
        let n = self.steps.len();
        let mut order: Vec<usize> = (0..n).collect();
        let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
        for i in (1..n).rev() {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            order.swap(i, (x % (i as u64 + 1)) as usize);
        }
        if order.iter().enumerate().all(|(i, &k)| i == k) {
            order.rotate_left(1);
        }
        order
    }

    /// A stable seed for this check, so its shuffled steps don't move between redraws.
    pub fn seed(&self) -> u64 {
        self.prompt
            .bytes()
            .chain(self.steps.iter().flat_map(|s| s.bytes()))
            .fold(0xCBF2_9CE4_8422_2325, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3)
            })
    }

    /// The learner's message for an order (indices into `steps`).
    /// The learner's answer message, marked when the first step was given as a hint.
    pub fn answer_message(&self, order: &[usize], hinted: bool) -> String {
        let names: Vec<&str> = order.iter().map(|&k| self.steps[k].as_str()).collect();
        format!(
            "{ANSWER_PREFIX}{}{}",
            names.join(SEP),
            if hinted { HINT_SUFFIX } else { "" }
        )
    }

    /// Whether an answer message was given after the hint.
    pub fn hinted(message: &str) -> bool {
        message.trim_end().ends_with(HINT_SUFFIX)
    }

    /// The order a learner's message gives, if it answers this check with every step once.
    pub fn read(&self, message: &str) -> Option<Vec<usize>> {
        let rest = message.trim().strip_prefix(ANSWER_PREFIX)?;
        let rest = rest.strip_suffix(HINT_SUFFIX).unwrap_or(rest);
        let mut order = Vec::new();
        for name in rest.split(SEP) {
            let k = self
                .steps
                .iter()
                .position(|s| s.eq_ignore_ascii_case(name.trim()))?;
            if order.contains(&k) {
                return None;
            }
            order.push(k);
        }
        (order.len() == self.steps.len()).then_some(order)
    }

    /// How many steps are in their right place.
    pub fn in_place(order: &[usize]) -> usize {
        order.iter().enumerate().filter(|(i, &k)| *i == k).count()
    }

    /// Whether the order is exactly right.
    pub fn is_right(&self, order: &[usize]) -> bool {
        order.len() == self.steps.len() && Self::in_place(order) == order.len()
    }

    /// The first two steps put the wrong way round (earlier, later), as indices into
    /// `steps`: the mix-up most worth explaining.
    pub fn mix_up(order: &[usize]) -> Option<(usize, usize)> {
        for i in 0..order.len() {
            for j in i + 1..order.len() {
                if order[i] > order[j] {
                    return Some((order[j], order[i]));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strokes() -> Order {
        parse_block(
            r#"{"prompt": "Put the strokes in order.",
                "steps": ["Intake", "Compression", "Power", "Exhaust"], "why": "W."}"#,
        )
        .unwrap()
    }

    #[test]
    fn parses_only_sensible_blocks() {
        let o = strokes();
        assert_eq!(o.steps.len(), 4);
        assert_eq!(o.why, "W.");
        assert!(parse_block(r#"{"prompt": "P", "steps": ["a", "b"]}"#).is_none());
        assert!(parse_block(r#"{"prompt": "P", "steps": ["a", "b", "A"]}"#).is_none());
        assert!(parse_block(r#"{"prompt": "", "steps": ["a", "b", "c"]}"#).is_none());
        let eight = r#"{"prompt": "P", "steps": ["a","b","c","d","e","f","g","h"]}"#;
        assert!(parse_block(eight).is_none());
        assert!(parse_block("not json").is_none());
    }

    #[test]
    fn shuffles_into_a_wrong_order_that_stays_put() {
        let o = strokes();
        for seed in 0..50 {
            let s = o.shuffled(seed);
            let mut sorted = s.clone();
            sorted.sort();
            assert_eq!(sorted, [0, 1, 2, 3]);
            assert!(!o.is_right(&s), "seed {seed}");
        }
        assert_eq!(o.shuffled(o.seed()), strokes().shuffled(strokes().seed()));
    }

    #[test]
    fn answers_round_trip_and_grade() {
        let o = strokes();
        let msg = o.answer_message(&[0, 2, 1, 3], false);
        assert_eq!(msg, "My order: Intake → Power → Compression → Exhaust");
        assert_eq!(o.read(&msg), Some(vec![0, 2, 1, 3]));
        assert!(!Order::hinted(&msg));
        // After the hint that places the first step.
        let hinted = o.answer_message(&[0, 2, 1, 3], true);
        assert_eq!(
            hinted,
            "My order: Intake → Power → Compression → Exhaust · first step given"
        );
        assert_eq!(o.read(&hinted), Some(vec![0, 2, 1, 3]));
        assert!(Order::hinted(&hinted));
        assert_eq!(o.read("my order: x"), None);
        assert_eq!(o.read("My order: Intake → Intake → Power → Exhaust"), None);
        assert_eq!(o.read("My order: Intake → Power"), None);
        assert_eq!(Order::in_place(&[0, 2, 1, 3]), 2);
        assert!(!o.is_right(&[0, 2, 1, 3]));
        assert!(o.is_right(&[0, 1, 2, 3]));
        assert_eq!(Order::mix_up(&[0, 2, 1, 3]), Some((1, 2)));
        assert_eq!(Order::mix_up(&[3, 0, 1, 2]), Some((0, 3)));
        assert_eq!(Order::mix_up(&[0, 1, 2, 3]), None);
    }
}
