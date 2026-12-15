//! Finding out what the learner already knows before a lesson. When a chat opens with a
//! lesson at Working depth or deeper on a subject with nothing recorded, the first reply
//! teaches nothing yet: it holds a ```` ```diagnose ```` block with one or two questions in
//! the shape of a quick check. The chat shows them as a card headed **Before we start**;
//! the learner picks an option or **I don't know yet** for each (or skips them), and the
//! answers go back as one plain message ("Before we start:" and a line per question), so
//! Claude can pitch the lesson: full guidance for a beginner, the gaps only for someone
//! who knows part of it, the harder parts for someone who knows the basics.
//!
//! Prior knowledge decides which way of teaching works (the expertise-reversal finding in
//! `docs/research`), and a question shows it where a self-rating does not. These answers
//! are not evidence of learning and are not kept for reviews: nothing was taught yet, so
//! a miss here is not a mistake.
//!
//! What was answered is not stored separately: it is the learner's next message.

use crate::quiz::{self, Quiz};
use crate::Depth;

/// Most questions asked before a lesson.
pub const MAX_QUESTIONS: usize = 2;

/// The first line of the learner's answers.
pub const HEADING: &str = "Before we start:";

/// The learner's message for skipping the questions.
pub const SKIP: &str = "Skip the questions and teach me from the start.";

/// How an answer line says the learner doesn't know yet.
const DONT_KNOW: &str = "I don't know yet";

/// The questions asked before a lesson.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    pub questions: Vec<Quiz>,
}

/// One answer on the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// The option with this index.
    Option(usize),
    /// "I don't know yet": an honest answer, and the most useful one for a beginner.
    DontKnow,
}

/// Where Claude starts the lesson after the answers (the teaching block's `start`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// New to it, or the level is unknown: full guidance from the ground up.
    Basics,
    /// Knows part of it: teach what was missing.
    Gaps,
    /// Knows the basics: go on to the harder parts with less guidance.
    Ahead,
}

impl Start {
    pub const ALL: [Start; 3] = [Start::Basics, Start::Gaps, Start::Ahead];

    /// The name in the teaching block. Never rename one: saved chats use them.
    pub fn key(self) -> &'static str {
        match self {
            Start::Basics => "basics",
            Start::Gaps => "gaps",
            Start::Ahead => "ahead",
        }
    }

    pub fn from_key(key: &str) -> Option<Start> {
        Start::ALL.into_iter().find(|s| s.key() == key.trim())
    }

    /// How the lesson is pitched, in the learner's words (reads after "Explained … ·").
    pub fn label(self) -> &'static str {
        match self {
            Start::Basics => "starting from the basics",
            Start::Gaps => "filling the gaps in what you know",
            Start::Ahead => "skipping the basics you already know",
        }
    }
}

/// Reads the JSON in a ```` ```diagnose ```` block: `questions`, each in the shape of a
/// quick check. A question that doesn't hold up or repeats another is dropped, and at most
/// [`MAX_QUESTIONS`] are kept; `None` when none is left.
pub fn parse_block(json: &str) -> Option<Diagnosis> {
    #[derive(serde::Deserialize)]
    struct Raw {
        questions: Vec<serde_json::Value>,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let mut questions: Vec<Quiz> = Vec::new();
    for q in &raw.questions {
        let Some(mut q) = quiz::parse_block(&q.to_string()) else {
            continue;
        };
        // Asked once, before the lesson: no other versions.
        q.variants.clear();
        let new = questions
            .iter()
            .all(|o| !o.question.eq_ignore_ascii_case(&q.question));
        if new && questions.len() < MAX_QUESTIONS {
            questions.push(q);
        }
    }
    (!questions.is_empty()).then_some(Diagnosis { questions })
}

/// Whether a learner's message answers the questions asked before a lesson.
pub fn is_answer(message: &str) -> bool {
    message.trim_start().starts_with(HEADING)
}

/// Whether a learner's message skips them.
pub fn skipped(message: &str) -> bool {
    message.trim() == SKIP
}

impl Diagnosis {
    /// The learner's message for these picks, one per question: the heading, then a
    /// numbered line each ("1. “Two”", "2. I don't know yet").
    pub fn answer_message(&self, picks: &[Pick]) -> String {
        let mut out = HEADING.to_string();
        for (k, (q, pick)) in self.questions.iter().zip(picks).enumerate() {
            out.push_str(&match pick {
                Pick::Option(i) if *i < q.options.len() => {
                    format!("\n{}. “{}”", k + 1, q.options[*i].text)
                }
                _ => format!("\n{}. {DONT_KNOW}", k + 1),
            });
        }
        out
    }

    /// The pick for each question in a learner's message, if it answers these questions.
    /// A question with no line, or with a line that names none of its options, reads as
    /// "I don't know yet".
    pub fn read(&self, message: &str) -> Option<Vec<Pick>> {
        let rest = message.trim_start().strip_prefix(HEADING)?;
        let mut picks = vec![Pick::DontKnow; self.questions.len()];
        for line in rest.lines() {
            let Some((n, answer)) = line.trim().split_once(". ") else {
                continue;
            };
            let Some(k) = n.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) else {
                continue;
            };
            let Some(q) = self.questions.get(k) else {
                continue;
            };
            let answer = answer
                .trim()
                .trim_start_matches('“')
                .trim_end_matches('”')
                .trim();
            if let Some(i) = q
                .options
                .iter()
                .position(|o| o.text.eq_ignore_ascii_case(answer))
            {
                picks[k] = Pick::Option(i);
            }
        }
        Some(picks)
    }

    /// How many of the picks are right.
    pub fn right(&self, picks: &[Pick]) -> usize {
        self.questions
            .iter()
            .zip(picks)
            .filter(|(q, p)| matches!(p, Pick::Option(i) if q.is_right(*i)))
            .count()
    }

    /// What to tell Claude about the answers: each question with what was picked, whether
    /// it was right and which misconception a wrong pick shows. Facts only; how to pitch
    /// the lesson from them is Claude's call (the prompt's "Before a lesson").
    pub fn note(&self, picks: &[Pick]) -> String {
        let mut lines = vec![format!(
            "The learner answered the questions asked before the lesson ({} of {} right). \
They have not been taught this yet, so nothing here is a mistake:",
            self.right(picks),
            self.questions.len()
        )];
        for (k, q) in self.questions.iter().enumerate() {
            let right = &q.options[q.answer].text;
            lines.push(match picks.get(k) {
                Some(Pick::Option(i)) if q.is_right(*i) => {
                    format!("{}. \"{}\": picked \"{right}\": right.", k + 1, q.question)
                }
                Some(Pick::Option(i)) if *i < q.options.len() => format!(
                    "{}. \"{}\": picked \"{}\": not right (that option shows: {}). The right \
answer is \"{right}\".",
                    k + 1,
                    q.question,
                    q.options[*i].text,
                    q.options[*i].why
                ),
                _ => format!(
                    "{}. \"{}\": said they don't know yet (the answer is \"{right}\").",
                    k + 1,
                    q.question
                ),
            });
        }
        lines.push(
            "Pitch the lesson by these answers and give the teaching block its `start`.".into(),
        );
        lines.join("\n")
    }
}

/// What to tell Claude when the learner skipped the questions.
pub fn skip_note() -> String {
    "The learner skipped the questions asked before the lesson, so their level is unknown: \
explain first, from the basics, in small steps (`start`: `basics`). Do not ask them again."
        .into()
}

/// Whether a learner's message could open a lesson that is worth diagnosing first: the
/// first message of a chat, at Working depth or deeper. Whether it really starts a lesson,
/// and on a subject that is new to the learner, is for Claude to judge from [`context`].
pub fn applies(depth: Depth, first_message: bool) -> bool {
    first_message && depth >= Depth::Working
}

/// What Claude is told with a message that [`applies`]: the facts the "Before a lesson"
/// rule turns on. `subjects` are the subjects ideas are recorded for; `ideas` is whether
/// any idea is recorded at all (older ones may have no subject).
pub fn context(depth: Depth, subjects: &[&str], ideas: bool) -> String {
    let recorded = match (subjects.is_empty(), ideas) {
        (false, _) => format!(
            "ideas are recorded for these subjects: {}",
            subjects.join("; ")
        ),
        (true, true) => "the ideas recorded so far are listed below".to_string(),
        (true, false) => "nothing is recorded for this learner yet".to_string(),
    };
    format!(
        "This message opens a new chat at {depth} depth ({recorded}). If it starts a lesson on \
a subject with no ideas recorded, ask before teaching: reply with the `diagnose` block, as \
\"Before a lesson\" says."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: &str = r#"{"questions": [
        {"question": "How many times does the crank turn in one four-stroke cycle?",
         "options": [{"text": "Once", "why": "That is one down and one up: two strokes."},
                     {"text": "Twice", "why": "Right: four strokes, two per turn."},
                     {"text": "Four times", "why": "That counts strokes as turns."}],
         "answer": 1,
         "variants": [{"question": "Other?", "options": [{"text": "a"}, {"text": "b"}], "answer": 0}]},
        {"question": "What opens an engine's valves?",
         "options": [{"text": "The camshaft's lobes", "why": "Right."},
                     {"text": "The spark plug", "why": "It only lights the mixture."}],
         "answer": 0},
        {"question": "A third one?", "options": [{"text": "a"}, {"text": "b"}], "answer": 0}
    ]}"#;

    #[test]
    fn reads_one_or_two_questions() {
        let d = parse_block(BLOCK).unwrap();
        assert_eq!(d.questions.len(), MAX_QUESTIONS, "the third is dropped");
        assert!(d.questions[0].variants.is_empty(), "asked once only");
        assert_eq!(d.questions[1].options.len(), 2);

        // A broken or repeated question is dropped; the other still stands.
        let d = parse_block(
            r#"{"questions": [{"question": "Q?", "options": [{"text": "a"}], "answer": 0},
               {"question": "Real?", "options": [{"text": "a"}, {"text": "b"}], "answer": 1},
               {"question": "real?", "options": [{"text": "c"}, {"text": "d"}], "answer": 0}]}"#,
        )
        .unwrap();
        assert_eq!(d.questions.len(), 1);
        assert_eq!(d.questions[0].question, "Real?");

        assert!(parse_block(r#"{"questions": []}"#).is_none());
        assert!(parse_block("not json").is_none());
    }

    #[test]
    fn answers_are_a_plain_message_that_reads_back() {
        let d = parse_block(BLOCK).unwrap();
        let picks = [Pick::Option(2), Pick::DontKnow];
        let m = d.answer_message(&picks);
        assert_eq!(m, "Before we start:\n1. “Four times”\n2. I don't know yet");
        assert!(is_answer(&m));
        assert_eq!(d.read(&m).unwrap(), picks);
        assert_eq!(d.right(&picks), 0);

        let both = [Pick::Option(1), Pick::Option(0)];
        let m = d.answer_message(&both);
        assert_eq!(d.read(&m).unwrap(), both);
        assert_eq!(d.right(&both), 2);

        // A missing or unknown line reads as "I don't know yet"; another message as nothing.
        assert_eq!(
            d.read("Before we start:\n2. “the SPARK plug”").unwrap(),
            [Pick::DontKnow, Pick::Option(1)]
        );
        assert_eq!(
            d.read("Before we start:\n1. “Seven”\n9. “Twice”").unwrap(),
            [Pick::DontKnow, Pick::DontKnow]
        );
        assert!(d.read("My answer: “Twice”").is_none());
        assert!(!is_answer(SKIP) && skipped(SKIP) && !skipped("Skip"));
    }

    #[test]
    fn claude_is_told_what_each_answer_shows() {
        let d = parse_block(BLOCK).unwrap();
        let note = d.note(&[Pick::Option(2), Pick::Option(0)]);
        assert!(note.starts_with(
            "The learner answered the questions asked before the lesson (1 of 2 right)."
        ));
        assert!(note.contains(
            "picked \"Four times\": not right (that option shows: That counts strokes as \
turns.). The right answer is \"Twice\"."
        ));
        assert!(note.contains("picked \"The camshaft's lobes\": right."));
        assert!(note.ends_with("give the teaching block its `start`."));

        let note = d.note(&[Pick::DontKnow, Pick::DontKnow]);
        assert!(note.contains("(0 of 2 right)"));
        assert!(note.contains("said they don't know yet (the answer is \"Twice\")."));
        assert!(skip_note().contains("level is unknown") && skip_note().contains("`basics`"));
    }

    #[test]
    fn asked_only_when_a_deeper_lesson_opens_a_chat() {
        assert!(applies(Depth::Working, true));
        assert!(applies(Depth::Mastery, true));
        assert!(!applies(Depth::Overview, true), "short lessons just start");
        assert!(
            !applies(Depth::Deep, false),
            "never in the middle of a chat"
        );

        let c = context(Depth::Working, &["Biology", "Physics"], true);
        assert!(c.starts_with("This message opens a new chat at Working depth"));
        assert!(c.contains("ideas are recorded for these subjects: Biology; Physics"));
        assert!(c.contains("`diagnose` block"));
        assert!(context(Depth::Deep, &[], false).contains("nothing is recorded"));
        assert!(context(Depth::Deep, &[], true).contains("listed below"));
    }

    #[test]
    fn start_keys_round_trip() {
        for s in Start::ALL {
            assert_eq!(Start::from_key(s.key()), Some(s));
            assert!(!s.label().is_empty());
        }
        assert_eq!(Start::from_key(" gaps "), Some(Start::Gaps));
        assert_eq!(Start::from_key("expert"), None);
    }
}
