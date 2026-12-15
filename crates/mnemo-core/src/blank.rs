//! Fill-in-the-blank quick checks: the learner types the missing word instead of picking
//! it from a list. Producing an answer from memory (recall) builds stronger memories than
//! recognising it among options, so these suit an idea after its first multiple-choice
//! check went well.
//!
//! Claude writes a ```` ```blank ```` block:
//!
//! ```json
//! {"prompt": "The camshaft turns at ___ the crankshaft's speed.",
//!  "answers": ["half", "1/2", "0.5"],
//!  "why": "Each valve opens once every two crank turns."}
//! ```
//!
//! The app grades the typed answer itself ([`Blank::grade`]): accepted answers match
//! without case, punctuation or a leading article, numbers match by value, and a small typo
//! counts as right (flagged, so Claude can mention the spelling).

use serde::{Deserialize, Serialize};

/// How a learner's message answering a blank starts.
pub const ANSWER_PREFIX: &str = "Filled in: ";

/// Ends an answer given after the hint (`Blank::hint`).
pub const HINT_SUFFIX: &str = " · with a hint";

/// The message for "I don't know yet": an honest gap, not a wrong guess.
pub const DONT_KNOW: &str = "Filled in: I don't know yet";

/// Most accepted answers kept.
pub const MAX_ANSWERS: usize = 8;

/// A fill-in-the-blank check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blank {
    /// The sentence, with the gap written as `___`.
    pub prompt: String,
    /// Accepted answers; the first is the one shown.
    pub answers: Vec<String>,
    /// Why the answer is what it is, shown once answered.
    pub why: String,
    /// For a worked solution with one step left out (a ```` ```complete ```` block): the
    /// problem, then the steps shown before and after the one with the gap (`prompt`).
    /// Empty for a plain fill-in-the-blank, and left out of the stored deck then.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<String>,
}

/// Most steps a worked solution may show.
pub const MAX_STEPS: usize = 8;

/// How a typed answer did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Right,
    /// Right but misspelt (one or two letters off).
    Close,
    Wrong,
    /// The learner said they don't know yet.
    DontKnow,
}

impl Grade {
    /// Right or close enough.
    pub fn counts(self) -> bool {
        matches!(self, Grade::Right | Grade::Close)
    }
}

#[derive(Deserialize)]
struct Raw {
    prompt: String,
    #[serde(default)]
    answers: Vec<String>,
    #[serde(default)]
    answer: Option<String>,
    #[serde(default)]
    why: String,
}

/// Reads a ```` ```blank ```` block; None unless it has a gap and an answer.
pub fn parse_block(json: &str) -> Option<Blank> {
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let prompt = raw.prompt.trim().to_string();
    gap(&prompt)?;
    let mut answers: Vec<String> = Vec::new();
    for a in raw.answer.into_iter().chain(raw.answers) {
        let a = a.trim().to_string();
        if !a.is_empty() && !answers.iter().any(|b| normal(b) == normal(&a)) {
            answers.push(a);
        }
    }
    answers.truncate(MAX_ANSWERS);
    if answers.is_empty() {
        return None;
    }
    Some(Blank {
        prompt,
        answers,
        why: raw.why.trim().to_string(),
        task: String::new(),
        before: Vec::new(),
        after: Vec::new(),
    })
}

/// Reads a ```` ```complete ```` block: a worked solution with one step left out, the
/// middle stage between a full worked example and a whole problem.
///
/// ```json
/// {"task": "The crank turns 600 times. How often does each intake valve open?",
///  "steps": ["A four-stroke cycle takes 2 crank turns.",
///            "So 600 crank turns are ___ cycles.",
///            "Each intake valve opens once per cycle: 300 times."],
///  "answers": ["300"], "why": "600 ÷ 2 = 300."}
/// ```
///
/// None unless it has a task, two to [`MAX_STEPS`] steps and exactly one gap among them.
pub fn parse_complete(json: &str) -> Option<Blank> {
    #[derive(Deserialize)]
    struct RawComplete {
        task: String,
        steps: Vec<String>,
        #[serde(default)]
        answers: Vec<String>,
        #[serde(default)]
        answer: Option<String>,
        #[serde(default)]
        why: String,
    }
    let raw: RawComplete = serde_json::from_str(json.trim()).ok()?;
    let task = raw.task.trim().to_string();
    let steps: Vec<String> = raw
        .steps
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let gaps: Vec<usize> = (0..steps.len())
        .filter(|&i| gap(&steps[i]).is_some())
        .collect();
    if task.is_empty() || !(2..=MAX_STEPS).contains(&steps.len()) || gaps.len() != 1 {
        return None;
    }
    let at = gaps[0];
    let one = serde_json::json!({
        "prompt": steps[at],
        "answers": raw.answer.into_iter().chain(raw.answers).collect::<Vec<_>>(),
        "why": raw.why,
    });
    let mut b = parse_block(&one.to_string())?;
    b.task = task;
    b.before = steps[..at].to_vec();
    b.after = steps[at + 1..].to_vec();
    Some(b)
}

/// Where the gap is: the byte range of the first run of three or more underscores.
fn gap(prompt: &str) -> Option<std::ops::Range<usize>> {
    let start = prompt.find("___")?;
    let len = prompt[start..].chars().take_while(|&c| c == '_').count();
    Some(start..start + len)
}

impl Blank {
    /// Whether it is a worked solution with a step to complete, not a single sentence.
    pub fn is_complete(&self) -> bool {
        !self.task.is_empty()
    }

    /// The text before and after the gap.
    pub fn parts(&self) -> (&str, &str) {
        match gap(&self.prompt) {
            Some(r) => (&self.prompt[..r.start], &self.prompt[r.end..]),
            None => (&self.prompt, ""),
        }
    }

    /// The sentence with `fill` in the gap.
    pub fn filled(&self, fill: &str) -> String {
        let (a, b) = self.parts();
        format!("{a}{fill}{b}")
    }

    /// How `typed` does against the accepted answers.
    pub fn grade(&self, typed: &str) -> Grade {
        let t = normal(typed);
        if t.is_empty() {
            return Grade::DontKnow;
        }
        if self.answers.iter().any(|a| {
            let a = normal(a);
            a == t || matches!((number(&a), number(&t)), (Some(x), Some(y)) if (x - y).abs() < 1e-9)
        }) {
            return Grade::Right;
        }
        // A typo: one letter off in a word of four or more, two in one of eight or more.
        // Numbers must be exact.
        let close = self.answers.iter().any(|a| {
            let a = normal(a);
            let n = a.chars().count();
            let allowed = match n {
                0..=3 => 0,
                4..=7 => 1,
                _ => 2,
            };
            number(&a).is_none() && allowed > 0 && distance(&a, &t) <= allowed
        });
        if close {
            Grade::Close
        } else {
            Grade::Wrong
        }
    }

    /// The learner's answer message, marked when they took the hint first.
    pub fn answer_message(typed: &str, hinted: bool) -> String {
        format!(
            "{ANSWER_PREFIX}“{}”{}",
            typed.trim(),
            if hinted { HINT_SUFFIX } else { "" }
        )
    }

    /// Whether an answer message was given after the hint.
    pub fn hinted(message: &str) -> bool {
        message.trim_end().ends_with(HINT_SUFFIX)
    }

    /// A hint that narrows the answer without giving it: its first letter and how long it
    /// is ("Starts with “c”, 11 letters"), or only how many words or digits when the first
    /// letter would give too much away (a short word, a number).
    pub fn hint(&self) -> String {
        let answer = self.answers[0].trim();
        let plural = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        if number(answer).is_some() {
            let digits = answer.chars().filter(char::is_ascii_digit).count();
            return format!("A number with {}", plural(digits, "digit"));
        }
        let words = answer.split_whitespace().count();
        let letters = answer.chars().filter(|c| c.is_alphanumeric()).count();
        let first = answer.chars().next().map(|c| c.to_lowercase().to_string());
        match first {
            Some(first) if words > 1 => {
                format!("Starts with “{first}”, {}", plural(words, "word"))
            }
            Some(first) if letters > 3 => {
                format!("Starts with “{first}”, {}", plural(letters, "letter"))
            }
            _ => plural(letters, "letter"),
        }
    }

    /// What the learner typed, if `message` answers a blank: `Some(None)` for "I don't
    /// know yet".
    pub fn typed(message: &str) -> Option<Option<&str>> {
        if message.trim() == DONT_KNOW {
            return Some(None);
        }
        let rest = message.strip_prefix(ANSWER_PREFIX)?;
        let rest = rest.trim_end();
        let rest = rest.strip_suffix(HINT_SUFFIX).unwrap_or(rest);
        Some(Some(
            rest.trim()
                .trim_start_matches('“')
                .trim_end_matches('”')
                .trim(),
        ))
    }
}

/// Lower case, letters, digits and the characters of numbers only, single spaces, no
/// leading article.
fn normal(s: &str) -> String {
    let kept: String = s
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '/' | '-') {
                c
            } else {
                ' '
            }
        })
        .collect();
    let words: Vec<&str> = kept
        .split_whitespace()
        .map(|w| w.trim_matches(|c| c == '.' || c == '-'))
        .filter(|w| !w.is_empty())
        .collect();
    let words = match words.first() {
        Some(&("the" | "a" | "an")) if words.len() > 1 => &words[1..],
        _ => &words[..],
    };
    words.join(" ")
}

/// A number written as `12`, `0.5`, `1/2` or `-3`.
fn number(s: &str) -> Option<f64> {
    if let Some((a, b)) = s.split_once('/') {
        let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        return (b != 0.0).then(|| a / b);
    }
    s.parse().ok()
}

/// Edit distance between two short strings, counting two swapped neighbouring letters as
/// one edit (the commonest typo).
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut best = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = best;
        }
    }
    d[a.len()][b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worked_solution_with_one_step_left_out() {
        let json = r#"{"task": "The crank turns 600 times. How often does each intake valve open?",
            "steps": ["A four-stroke cycle takes 2 crank turns.", " So 600 crank turns are ___ cycles. ",
                      "Each intake valve opens once per cycle: 300 times."],
            "answers": ["300", "three hundred"], "why": "600 ÷ 2 = 300."}"#;
        let b = parse_complete(json).unwrap();
        assert!(b.is_complete());
        assert_eq!(b.prompt, "So 600 crank turns are ___ cycles.");
        assert_eq!(b.before, ["A four-stroke cycle takes 2 crank turns."]);
        assert_eq!(b.after.len(), 1);
        assert_eq!(b.grade("300"), Grade::Right);
        // Stored with its steps; a plain blank stores none of these keys.
        let stored = serde_json::to_string(&b).unwrap();
        assert_eq!(serde_json::from_str::<Blank>(&stored).unwrap(), b);
        let plain = parse_block(r#"{"prompt": "A ___ b", "answers": ["x"]}"#).unwrap();
        assert!(!plain.is_complete());
        assert!(!serde_json::to_string(&plain).unwrap().contains("task"));
        // No gap, two gaps, one step or no task: not a check.
        assert!(parse_complete(&json.replace("___", "300")).is_none());
        assert!(parse_complete(&json.replace("2 crank", "___ crank")).is_none());
        assert!(parse_complete(r#"{"task": "T", "steps": ["a ___"], "answers": ["x"]}"#).is_none());
        assert!(parse_complete(&json.replace(
            "The crank turns 600 times. How often does each intake valve open?",
            " "
        ))
        .is_none());
    }

    fn cam() -> Blank {
        parse_block(
            r#"{"prompt": "The camshaft turns at ___ the crankshaft's speed.",
                "answers": ["half", "1/2", "Half", "one half"],
                "why": "Each valve opens once every two crank turns."}"#,
        )
        .unwrap()
    }

    #[test]
    fn parses_a_gap_and_answers() {
        let b = cam();
        assert_eq!(b.answers, ["half", "1/2", "one half"], "duplicates dropped");
        assert_eq!(
            b.parts(),
            ("The camshaft turns at ", " the crankshaft's speed.")
        );
        assert_eq!(
            b.filled("half"),
            "The camshaft turns at half the crankshaft's speed."
        );
        assert!(parse_block(r#"{"prompt": "No gap here", "answers": ["x"]}"#).is_none());
        assert!(parse_block(r#"{"prompt": "A ___ gap", "answers": []}"#).is_none());
        let single = parse_block(r#"{"prompt": "______ is it", "answer": "This"}"#).unwrap();
        assert_eq!(single.parts(), ("", " is it"));
    }

    #[test]
    fn grades_typed_answers_kindly_but_honestly() {
        let b = cam();
        assert_eq!(b.grade("Half"), Grade::Right);
        assert_eq!(b.grade("  half. "), Grade::Right);
        assert_eq!(b.grade("0.5"), Grade::Right, "numbers match by value");
        assert_eq!(b.grade("2/4"), Grade::Right);
        assert_eq!(
            b.grade("hlaf"),
            Grade::Close,
            "two swapped letters are one typo"
        );
        assert_eq!(b.grade("hall"), Grade::Close);
        assert_eq!(b.grade("hl"), Grade::Wrong);
        assert_eq!(b.grade("one hafl"), Grade::Close);
        assert_eq!(b.grade("double"), Grade::Wrong);
        assert_eq!(b.grade(""), Grade::DontKnow);
        let stroke =
            parse_block(r#"{"prompt": "The ___ stroke", "answers": ["compression"]}"#).unwrap();
        assert_eq!(stroke.grade("the compresion"), Grade::Close);
        assert_eq!(stroke.grade("combustion"), Grade::Wrong);
        let n = parse_block(r#"{"prompt": "___ strokes", "answers": ["4"]}"#).unwrap();
        assert_eq!(n.grade("5"), Grade::Wrong, "numbers must be exact");
    }

    #[test]
    fn hints_narrow_the_answer_without_giving_it() {
        let hint = |answers: &str| {
            parse_block(&format!(
                r#"{{"prompt": "It is ___.", "answers": {answers}}}"#
            ))
            .unwrap()
            .hint()
        };
        assert_eq!(hint(r#"["Compression"]"#), "Starts with “c”, 11 letters");
        assert_eq!(hint(r#"["top dead centre"]"#), "Starts with “t”, 3 words");
        // A short word or a number: the first letter would give it away.
        assert_eq!(hint(r#"["cam"]"#), "3 letters");
        assert_eq!(hint(r#"["4"]"#), "A number with 1 digit");
        assert_eq!(hint(r#"["1500"]"#), "A number with 4 digits");
    }

    #[test]
    fn answer_messages_round_trip() {
        let m = Blank::answer_message(" half ", false);
        assert_eq!(m, "Filled in: “half”");
        assert_eq!(Blank::typed(&m), Some(Some("half")));
        assert!(!Blank::hinted(&m));
        let h = Blank::answer_message("compression", true);
        assert_eq!(h, "Filled in: “compression” · with a hint");
        assert_eq!(Blank::typed(&h), Some(Some("compression")));
        assert!(Blank::hinted(&h));
        assert_eq!(Blank::typed(DONT_KNOW), Some(None));
        assert_eq!(Blank::typed("My answer: “b”"), None);
    }
}
