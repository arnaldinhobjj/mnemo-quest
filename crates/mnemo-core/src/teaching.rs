//! Adaptive teaching: when the learner doesn't understand, Mnemo explains the same idea a
//! different way (a song, a story, an abstract rule, a picture…) until it lands, and
//! remembers which ways tend to work for this learner.
//!
//! Each reply from Claude ends with a small ```` ```teaching ```` block naming the concept
//! it is teaching, the approach it used, and how the learner's last message read
//! (confused, partly, understood). From those notes the app works out, per concept, which
//! approaches were tried and whether they landed, and keeps a tally per approach across
//! all chats in `~/Mnemo/Learner/learner.json`. Both go back to Claude with every request.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// One way of explaining an idea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Approach {
    Analogy,
    Picture,
    Steps,
    Examples,
    Story,
    Song,
    Abstract,
    HandsOn,
    Questions,
    Contrast,
    Basics,
}

impl Approach {
    pub const ALL: [Approach; 11] = [
        Approach::Analogy,
        Approach::Picture,
        Approach::Steps,
        Approach::Examples,
        Approach::Story,
        Approach::Song,
        Approach::Abstract,
        Approach::HandsOn,
        Approach::Questions,
        Approach::Contrast,
        Approach::Basics,
    ];

    /// The word used in the ```` ```teaching ```` block.
    pub fn key(self) -> &'static str {
        match self {
            Approach::Analogy => "analogy",
            Approach::Picture => "picture",
            Approach::Steps => "steps",
            Approach::Examples => "examples",
            Approach::Story => "story",
            Approach::Song => "song",
            Approach::Abstract => "abstract",
            Approach::HandsOn => "hands_on",
            Approach::Questions => "questions",
            Approach::Contrast => "contrast",
            Approach::Basics => "basics",
        }
    }

    pub fn from_key(key: &str) -> Option<Approach> {
        let k = key.trim().to_lowercase().replace(['-', ' '], "_");
        Approach::ALL.into_iter().find(|a| a.key() == k)
    }

    /// How the app names it after "Explained", "Explain it" or "Try".
    pub fn label(self) -> &'static str {
        match self {
            Approach::Analogy => "with an analogy",
            Approach::Picture => "with a picture",
            Approach::Steps => "step by step",
            Approach::Examples => "with examples",
            Approach::Story => "as a story",
            Approach::Song => "as a song",
            Approach::Abstract => "as an abstract rule",
            Approach::HandsOn => "hands-on",
            Approach::Questions => "through questions",
            Approach::Contrast => "by contrast",
            Approach::Basics => "from the basics",
        }
    }

    /// What it means, for Claude.
    pub fn how(self) -> &'static str {
        match self {
            Approach::Analogy => {
                "compare it to one everyday thing the learner already knows, map each part of \
the analogy onto the real thing, and say where the analogy stops working"
            }
            Approach::Picture => {
                "make it visible: a teaching animation if one fits, the 3D model (what to \
explode, run or select, and what to watch), or a small text diagram in a code block"
            }
            Approach::Steps => {
                "break it into small numbered steps, one change per step, saying what causes \
each next step"
            }
            Approach::Examples => {
                "two or three concrete, worked examples from different settings, going from \
simple to less simple, then the idea they share"
            }
            Approach::Story => {
                "a short story with a character (it may be the part or particle itself) who \
goes through the process, so cause and effect become plot"
            }
            Approach::Song => {
                "an original short song: two verses of 4 lines and a chorus of 2 to 4 lines \
that holds the key fact, with a strong, regular rhythm and rhymes, written as a \
blockquote with one line of lyrics per line; give it a title and say \
the beat (for example \"clap on every second word\") or name a traditional public-domain \
tune it fits (Twinkle Twinkle Little Star, Frère Jacques, Row Row Row Your Boat, Old \
MacDonald); never copy or parody a copyrighted song; after it, one line saying which \
lines carry which facts"
            }
            Approach::Abstract => {
                "the general rule or pattern without a concrete case: the structure, the \
variables and how they relate (a formula, symbols or a small diagram of relations), then \
other places the same pattern appears"
            }
            Approach::HandsOn => {
                "a small thing to do now: in the 3D model (run it slowly, explode it, select a \
part, follow one cylinder) or on paper or with things at hand, then what they should notice"
            }
            Approach::Questions => {
                "guide them with short questions, one at a time, each building on their last \
answer, so they reach the idea themselves; ask only the first question, then wait"
            }
            Approach::Contrast => {
                "show what it is by what it is not: compare it with the thing it is most often \
mixed up with, side by side, and the one difference that matters"
            }
            Approach::Basics => {
                "find the earlier idea it depends on that they may be missing, check or teach \
that first in a few lines, then come back to this idea in smaller pieces"
            }
        }
    }
}

impl std::fmt::Display for Approach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let l = self.label();
        let mut c = l.chars();
        match c.next() {
            Some(first) => write!(f, "{}{}", first.to_uppercase(), c.as_str()),
            None => Ok(()),
        }
    }
}

/// How the learner's message read, as Claude judged it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    /// A new question, or nothing to judge yet.
    New,
    Confused,
    Partly,
    Understood,
}

impl Signal {
    fn from_key(key: &str) -> Option<Signal> {
        match key.trim().to_lowercase().as_str() {
            "new" | "" => Some(Signal::New),
            "confused" | "lost" | "stuck" => Some(Signal::Confused),
            "partly" | "partial" | "half" => Some(Signal::Partly),
            "understood" | "got_it" | "got it" => Some(Signal::Understood),
            _ => None,
        }
    }
}

/// What one reply says about its teaching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The idea being taught, named the same way while it is the same idea.
    pub concept: String,
    pub approach: Approach,
    /// How the learner's message (the one this reply answers) read.
    pub learner: Signal,
    /// Ideas this one rests on (prerequisites), by the names Claude uses for them.
    pub builds_on: Vec<String>,
    /// The subject the idea belongs to ("Physics", "Engineering"), tidied by
    /// [`subject_name`].
    pub subject: Option<String>,
    /// Where the lesson starts after the questions asked before it
    /// ([`crate::diagnosis`]): only on the first lesson reply after them.
    pub start: Option<crate::diagnosis::Start>,
}

/// Most prerequisites kept for one idea.
pub const MAX_BUILDS_ON: usize = 4;

/// Longest subject name kept.
pub const MAX_SUBJECT: usize = 40;

/// A subject name tidied so the same subject reads the same way every time: listed school
/// subjects and their short forms become the listed name ("maths" → "Mathematics"),
/// English keeps its own names, anything else keeps its words with a capital first letter
/// ("mechanical engineering" → "Mechanical engineering"). `None` for an empty name.
pub fn subject_name(raw: &str) -> Option<String> {
    let words = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if words.is_empty() {
        return None;
    }
    let low = words.to_lowercase();
    if low == "english" || low.starts_with("english ") {
        return Some(
            if low.contains("literature") {
                "English Literature"
            } else if low.contains("language") {
                "English Language"
            } else {
                "English"
            }
            .to_string(),
        );
    }
    if let Some(s) = crate::video::school_subject(&words) {
        return Some(s.to_string());
    }
    let mut chars = words.chars();
    let first = chars.next()?;
    Some(
        first
            .to_uppercase()
            .chain(chars)
            .take(MAX_SUBJECT)
            .collect::<String>()
            .trim_end()
            .to_string(),
    )
}

/// Reads the JSON in a ```` ```teaching ```` block.
pub fn parse_block(json: &str) -> Option<Note> {
    #[derive(Deserialize)]
    struct Raw {
        concept: String,
        approach: String,
        #[serde(default)]
        learner: Option<String>,
        #[serde(default)]
        builds_on: Vec<String>,
        #[serde(default)]
        subject: Option<String>,
        #[serde(default)]
        start: Option<String>,
    }
    let raw: Raw = serde_json::from_str(json.trim()).ok()?;
    let concept = raw.concept.split_whitespace().collect::<Vec<_>>().join(" ");
    if concept.is_empty() {
        return None;
    }
    Some(Note {
        approach: Approach::from_key(&raw.approach)?,
        learner: Signal::from_key(raw.learner.as_deref().unwrap_or("new")).unwrap_or(Signal::New),
        builds_on: {
            let mut names: Vec<String> = Vec::new();
            for b in &raw.builds_on {
                let b: String = b
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(80)
                    .collect();
                if !b.is_empty()
                    && !same(&b, &concept)
                    && !names.iter().any(|n| same(n, &b))
                    && names.len() < MAX_BUILDS_ON
                {
                    names.push(b);
                }
            }
            names
        },
        subject: raw.subject.as_deref().and_then(subject_name),
        start: raw
            .start
            .as_deref()
            .and_then(crate::diagnosis::Start::from_key),
        concept: concept.chars().take(80).collect(),
    })
}

/// Whether an approach landed, known from the learner's next message about the concept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Landed,
    Partly,
    Missed,
    /// No answer yet (the latest reply), or the learner moved on.
    Open,
}

/// One approach tried on a concept, and how it went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Try {
    pub approach: Approach,
    pub outcome: Outcome,
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// What the notes of one chat, oldest first, say about each try: the outcome of reply `k`
/// is how the learner's next message (judged in note `k + 1`) read, when it is about the
/// same concept.
pub fn outcomes(notes: &[Note]) -> Vec<Outcome> {
    (0..notes.len())
        .map(|k| match notes.get(k + 1) {
            Some(next) if same(&next.concept, &notes[k].concept) => match next.learner {
                Signal::Understood => Outcome::Landed,
                Signal::Partly => Outcome::Partly,
                Signal::Confused => Outcome::Missed,
                Signal::New => Outcome::Open,
            },
            _ => Outcome::Open,
        })
        .collect()
}

/// The approaches tried on the latest note's concept in this chat, in order.
pub fn tries(notes: &[Note]) -> Vec<Try> {
    let Some(last) = notes.last() else {
        return Vec::new();
    };
    let outcomes = outcomes(notes);
    notes
        .iter()
        .zip(outcomes)
        .filter(|(n, _)| same(&n.concept, &last.concept))
        .map(|(n, outcome)| Try {
            approach: n.approach,
            outcome,
        })
        .collect()
}

/// What happened with the latest concept in earlier chats: the way that made it land, and
/// the ways that didn't (from `mastery::Concept::{landed_way, missed_ways}`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Past {
    pub landed: Option<Approach>,
    pub missed: Vec<Approach>,
}

/// The approaches not yet tried on the latest concept, the ones that worked best for this
/// learner first.
pub fn untried(notes: &[Note], learner: &Learner) -> Vec<Approach> {
    untried_with(notes, learner, &Past::default())
}

/// [`untried`], also using what happened with this concept before: the way that made it
/// land comes first, and the ways that didn't come last.
pub fn untried_with(notes: &[Note], learner: &Learner, past: &Past) -> Vec<Approach> {
    let tried: Vec<Approach> = tries(notes).iter().map(|t| t.approach).collect();
    let mut rest: Vec<Approach> = Approach::ALL
        .into_iter()
        .filter(|a| !tried.contains(a))
        .collect();
    let rank = |a: &Approach| {
        if past.landed == Some(*a) {
            0
        } else if past.missed.contains(a) {
            2
        } else {
            1
        }
    };
    rest.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then(learner.score(*b).total_cmp(&learner.score(*a)))
    });
    rest
}

/// How often each approach landed for this learner, across every chat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Learner {
    #[serde(default)]
    pub approaches: BTreeMap<Approach, Tally>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tally {
    pub tried: u32,
    pub landed: u32,
    pub partly: u32,
}

const FILE: &str = "learner.json";

impl Learner {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the profile in `dir`; a missing or unreadable file gives an empty one.
    pub fn load(dir: &Path) -> Learner {
        crate::store::load_json(&Self::path(dir))
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    /// Counts how the try before the latest note went, now that the latest note says how
    /// the learner took it. Returns true if anything was counted.
    pub fn learn(&mut self, notes: &[Note]) -> bool {
        let n = notes.len();
        if n < 2 {
            return false;
        }
        let outcome = outcomes(notes)[n - 2];
        let t = self.approaches.entry(notes[n - 2].approach).or_default();
        match outcome {
            Outcome::Open => return false,
            Outcome::Landed => t.landed += 1,
            Outcome::Partly => t.partly += 1,
            Outcome::Missed => {}
        }
        t.tried += 1;
        true
    }

    /// How well an approach works for this learner, 0 to 1, with a neutral start (0.5) so a
    /// single try doesn't decide it.
    pub fn score(&self, a: Approach) -> f32 {
        let t = self.approaches.get(&a).copied().unwrap_or_default();
        (t.landed as f32 + 0.5 * t.partly as f32 + 1.0) / (t.tried as f32 + 2.0)
    }
}

/// How an outcome is worded for Claude and in Activity.
pub fn outcome_words(o: Outcome) -> &'static str {
    match o {
        Outcome::Landed => "landed",
        Outcome::Partly => "partly landed",
        Outcome::Missed => "did not land",
        Outcome::Open => "no answer yet",
    }
}

/// The teaching part of the request's context: what was tried on the current concept in
/// this chat and what works for this learner. Empty when there is nothing to say.
pub fn context(notes: &[Note], learner: &Learner) -> String {
    context_with(notes, learner, &Past::default())
}

/// [`context`], ranking the untried approaches with what happened to this concept before.
pub fn context_with(notes: &[Note], learner: &Learner, past: &Past) -> String {
    let mut out = String::new();
    if let Some(last) = notes.last() {
        let tries = tries(notes);
        let list: Vec<String> = tries
            .iter()
            .map(|t| format!("{} ({})", t.approach.key(), outcome_words(t.outcome)))
            .collect();
        out.push_str(&format!(
            "Teaching so far in this chat. Latest concept: \"{}\". Approaches used on it, in \
order: {}.",
            last.concept,
            list.join(", ")
        ));
        let missed = tries
            .iter()
            .filter(|t| t.outcome == Outcome::Missed)
            .count();
        if missed >= 2 {
            out.push_str(&format!(
                " {missed} approaches have not landed: if the learner is still lost, check \
the basics it rests on, or ask which way they would like."
            ));
        }
        let next: Vec<&str> = untried_with(notes, learner, past)
            .into_iter()
            .take(4)
            .map(Approach::key)
            .collect();
        out.push_str(&format!(
            " Not yet tried on it, most promising first: {}.",
            next.join(", ")
        ));
    }
    let mut known: Vec<(Approach, Tally)> = learner
        .approaches
        .iter()
        .filter(|(_, t)| t.tried > 0)
        .map(|(a, t)| (*a, *t))
        .collect();
    if !known.is_empty() {
        known.sort_by(|a, b| learner.score(b.0).total_cmp(&learner.score(a.0)));
        let list: Vec<String> = known
            .iter()
            .map(|(a, t)| format!("{} {} of {}", a.key(), t.landed, t.tried))
            .collect();
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&format!(
            "How often each approach has landed for this learner (all chats, best first; \
a record of what has worked so far, to break ties between ways that suit the idea): {}.",
            list.join(", ")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(concept: &str, a: Approach, l: Signal) -> Note {
        Note {
            concept: concept.into(),
            approach: a,
            learner: l,
            builds_on: Vec::new(),
            subject: None,
            start: None,
        }
    }

    #[test]
    fn reads_and_tidies_the_subject() {
        let n =
            parse_block(r#"{"concept": "Cam timing", "approach": "steps", "subject": " maths "}"#)
                .unwrap();
        assert_eq!(n.subject.as_deref(), Some("Mathematics"));
        let n = parse_block(r#"{"concept": "X", "approach": "steps"}"#).unwrap();
        assert_eq!(n.subject, None);
        let n = parse_block(r#"{"concept": "X", "approach": "steps", "subject": "  "}"#).unwrap();
        assert_eq!(n.subject, None);
        assert_eq!(
            subject_name("Physical Education (PE)").as_deref(),
            Some("Physical Education")
        );
        assert_eq!(subject_name("english lit").as_deref(), Some("English"));
        assert_eq!(
            subject_name("English  Literature").as_deref(),
            Some("English Literature")
        );
        assert_eq!(
            subject_name("mechanical   engineering").as_deref(),
            Some("Mechanical engineering")
        );
        assert_eq!(
            subject_name(&"x".repeat(90)).map(|s| s.chars().count()),
            Some(MAX_SUBJECT)
        );
    }

    #[test]
    fn reads_what_an_idea_builds_on() {
        let n = parse_block(
            r#"{"concept": "Cam timing", "approach": "steps", "builds_on": ["The four-stroke  cycle", "cam timing", "", "the four-stroke cycle", "Crank", "Valves", "Lobes", "Springs"]}"#,
        )
        .unwrap();
        assert_eq!(
            n.builds_on,
            ["The four-stroke cycle", "Crank", "Valves", "Lobes"],
            "itself, blanks and repeats dropped; at most four"
        );
        let n = parse_block(r#"{"concept": "X", "approach": "steps"}"#).unwrap();
        assert!(n.builds_on.is_empty());
    }

    #[test]
    fn reads_the_block() {
        let n = parse_block(
            r#"{"concept": "  Half-speed  camshaft ", "approach": "Song", "learner": "confused"}"#,
        )
        .unwrap();
        assert_eq!(n.concept, "Half-speed camshaft");
        assert_eq!(n.approach, Approach::Song);
        assert_eq!(n.learner, Signal::Confused);
        let n = parse_block(r#"{"concept": "x", "approach": "hands-on"}"#).unwrap();
        assert_eq!((n.approach, n.learner), (Approach::HandsOn, Signal::New));
        assert!(parse_block(r#"{"concept": "x", "approach": "interpretive dance"}"#).is_none());
        assert!(parse_block(r#"{"concept": " ", "approach": "song"}"#).is_none());
        for a in Approach::ALL {
            assert_eq!(Approach::from_key(a.key()), Some(a));
        }
        assert_eq!(Approach::Song.to_string(), "As a song");
    }

    #[test]
    fn follows_each_concept_and_its_outcomes() {
        use Approach::*;
        use Signal::*;
        let notes = [
            note("Lift", Analogy, New),
            note("Four strokes", Analogy, New),
            note("four strokes", Picture, Confused),
            note("Four strokes", Song, Partly),
            note("Four strokes", Story, Understood),
        ];
        assert_eq!(
            outcomes(&notes),
            [
                Outcome::Open,
                Outcome::Missed,
                Outcome::Partly,
                Outcome::Landed,
                Outcome::Open
            ]
        );
        let t = tries(&notes);
        assert_eq!(
            t.iter().map(|t| t.approach).collect::<Vec<_>>(),
            [Analogy, Picture, Song, Story]
        );
        let rest = untried(&notes, &Learner::default());
        assert!(!rest.contains(&Song) && rest.contains(&Abstract) && rest.len() == 7);
    }

    #[test]
    fn learns_what_works_for_this_learner() {
        use Approach::*;
        use Signal::*;
        let mut l = Learner::default();
        let mut notes = vec![note("C", Abstract, New)];
        assert!(!l.learn(&notes));
        notes.push(note("C", Song, Confused));
        assert!(l.learn(&notes));
        notes.push(note("C", Steps, Understood));
        assert!(l.learn(&notes));
        assert_eq!(l.approaches[&Abstract].tried, 1);
        assert_eq!(l.approaches[&Song].landed, 1);
        assert!(l.score(Song) > l.score(Analogy) && l.score(Analogy) > l.score(Abstract));
        // Untried approaches come best-first for this learner.
        let fresh = [note("D", Steps, New)];
        assert_eq!(untried(&fresh, &l)[0], Song);
        assert_eq!(*untried(&fresh, &l).last().unwrap(), Abstract);
        // What happened with this concept before outranks the general tally: the way that
        // landed first, the ones that didn't last.
        let past = Past {
            landed: Some(Abstract),
            missed: vec![Song],
        };
        let ranked = untried_with(&fresh, &l, &past);
        assert_eq!(ranked[0], Abstract);
        assert_eq!(*ranked.last().unwrap(), Song);
        assert!(context_with(&fresh, &l, &past).contains("most promising first: abstract,"));

        let c = context(&notes, &l);
        assert!(c.contains("\"C\""), "{c}");
        assert!(c.contains("abstract (did not land), song (landed), steps (no answer yet)"));
        assert!(c.contains("song 1 of 1") && c.contains("abstract 0 of 1"));
        assert!(context(&[], &Learner::default()).is_empty());

        let dir = std::env::temp_dir().join(format!("mnemo-learner-{}", std::process::id()));
        l.save(&dir).unwrap();
        assert_eq!(Learner::load(&dir), l);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn asks_to_check_basics_after_two_misses() {
        use Approach::*;
        use Signal::*;
        let notes = [
            note("C", Analogy, New),
            note("C", Picture, Confused),
            note("C", Song, Confused),
        ];
        assert!(context(&notes, &Learner::default()).contains("2 approaches have not landed"));
    }
}
