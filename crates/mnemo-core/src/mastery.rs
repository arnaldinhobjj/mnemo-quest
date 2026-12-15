//! What the learner knows: every concept Mnemo has taught, with the evidence of how well it
//! is understood (how the learner took each explanation, quick checks in lessons and
//! reviews, teach-backs) and a status worked out from it: learning, shaky, landed, solid
//! or mastered. Kept across chats in `~/Mnemo/Learner/concepts.json`, shown in the
//! sidebar's **You** tab, and summarised in each request so Claude can link new ideas to
//! known ones and go back over shaky ones.
//!
//! Understanding something in a lesson is not yet having learnt it: people misjudge their
//! own learning, and an answer given straight after an explanation shows what is still in
//! mind, not what will stay. So an idea that goes right in its lesson has only *landed*.
//! It becomes *solid* on a right answer given without help once it has been out of sight
//! for about a day ([`LATER`]), and *mastered* after three of those in a row and a solid
//! teach-back (`docs/research`: a later test taken without help is the proof of learning).
//!
//! The app only records what happened; judging understanding stays with Claude (the
//! teaching block's signal, the feedback block's level) and with the quick checks.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::feedback::Level;
use crate::teaching::{subject_name, MAX_BUILDS_ON};
use crate::teaching::{Approach, Outcome, Signal};

const FILE: &str = "concepts.json";
/// Evidence kept per concept (the oldest goes first).
const KEEP: usize = 24;
/// Concepts named in a request's context.
const CONTEXT_LIMIT: usize = 12;
/// A solid concept not seen for this long is shown as due a refresher.
pub const FADING_AFTER: u64 = 21 * crate::palace::DAY;

/// How long an idea must have been out of sight before a right answer on it counts as
/// proof that it was learnt, not just still in mind: long enough to be another day for
/// most learners, and a little under the review ladder's first step, so a check that
/// comes due the day after its lesson counts.
pub const LATER: u64 = 20 * 60 * 60;

/// Proofs in a row that make an idea mastered (with a solid teach-back).
pub const MASTERY_PROOFS: usize = 3;

/// One thing that showed how well a concept is understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Evidence {
    /// How the learner took an explanation (the teaching block's signal).
    Taught { signal: TakenAs },
    /// A quick check in a lesson or a review.
    Check {
        right: bool,
        /// They said they were guessing: a right answer then shows little.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        guessed: bool,
        /// A hint ruled options out first: a right answer then shows less.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        helped: bool,
        /// They said they were sure (for calibration; `guessed` is the opposite).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sure: bool,
    },
    /// Explaining it back in their own words.
    TeachBack { level: BackLevel },
    /// Recalling it from memory: when wrapping up a chat, or in answer to a refresher's
    /// question.
    Recall { level: BackLevel },
}

/// How well the learner's confidence matches their answers: (right, all) for the quick
/// checks they said they were sure of, and for those they said they were guessing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Calibration {
    pub sure: (usize, usize),
    pub guessing: (usize, usize),
}

/// Answers needed in a group before saying anything about it.
pub const CALIBRATION_MIN: usize = 3;

impl Calibration {
    fn share((right, all): (usize, usize)) -> Option<f32> {
        (all >= CALIBRATION_MIN).then(|| right as f32 / all as f32)
    }

    pub fn is_empty(&self) -> bool {
        self.sure.1 + self.guessing.1 == 0
    }

    /// One piece of advice to the learner, once there is enough to go on.
    pub fn note(&self) -> Option<&'static str> {
        match (Self::share(self.sure), Self::share(self.guessing)) {
            (Some(s), _) if s < 0.7 => Some(
                "You're often sure of answers that turn out wrong. Before picking, ask \
yourself why each other option is wrong.",
            ),
            (_, Some(g)) if g >= 0.6 => {
                Some("Your guesses are often right: you know more than you think.")
            }
            (Some(_), _) => Some("When you're sure, you're almost always right."),
            _ => None,
        }
    }

    /// The line Claude is told, once there is enough to go on.
    pub fn context(&self) -> Option<String> {
        let sure = Self::share(self.sure);
        let guessing = Self::share(self.guessing);
        if sure.is_none() && guessing.is_none() {
            return None;
        }
        let mut line = format!(
            "How well the learner judges their own knowledge: right {} of {} times when sure, \
{} of {} when guessing.",
            self.sure.0, self.sure.1, self.guessing.0, self.guessing.1
        );
        if sure.is_some_and(|s| s < 0.7) {
            line.push_str(
                " They are often confidently wrong: ask them to justify an answer before \
confirming it.",
            );
        } else if guessing.is_some_and(|g| g >= 0.6) {
            line.push_str(" They underrate what they know: point out when they got it right.");
        }
        Some(line)
    }
}

/// [`Signal`] without `New`, which says nothing about understanding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TakenAs {
    Confused,
    Partly,
    Understood,
}

/// [`Level`], stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackLevel {
    Solid,
    Partial,
    NotYet,
}

impl From<Level> for BackLevel {
    fn from(level: Level) -> BackLevel {
        match level {
            Level::Solid => BackLevel::Solid,
            Level::Partial => BackLevel::Partial,
            Level::NotYet => BackLevel::NotYet,
        }
    }
}

impl Evidence {
    /// The evidence for a teaching signal, if it says anything.
    pub fn taught(signal: Signal) -> Option<Evidence> {
        let signal = match signal {
            Signal::New => return None,
            Signal::Confused => TakenAs::Confused,
            Signal::Partly => TakenAs::Partly,
            Signal::Understood => TakenAs::Understood,
        };
        Some(Evidence::Taught { signal })
    }

    pub fn teach_back(level: Level) -> Evidence {
        Evidence::TeachBack {
            level: BackLevel::from(level),
        }
    }

    /// The evidence for an answer given from memory to a refresher's question, as the
    /// teaching block's signal judged it (nothing for `New`).
    pub fn recalled(signal: Signal) -> Option<Evidence> {
        let level = match signal {
            Signal::New => return None,
            Signal::Understood => BackLevel::Solid,
            Signal::Partly => BackLevel::Partial,
            Signal::Confused => BackLevel::NotYet,
        };
        Some(Evidence::Recall { level })
    }

    pub fn recall(level: Level) -> Evidence {
        Evidence::Recall {
            level: BackLevel::from(level),
        }
    }

    /// Whether this is a test passed without help: a quick check answered right with no
    /// hint and no guess, or a solid teach-back or recall. How the learner took an
    /// explanation never is: saying "I get it" is not being tested.
    fn passes(self) -> bool {
        match self {
            Evidence::Taught { .. } => false,
            Evidence::Check {
                right,
                guessed,
                helped,
                ..
            } => right && !guessed && !helped,
            Evidence::TeachBack { level } | Evidence::Recall { level } => level == BackLevel::Solid,
        }
    }

    /// +1 shows understanding, 0 half, -1 not yet.
    fn sign(self) -> i8 {
        match self {
            Evidence::Taught { signal } => match signal {
                TakenAs::Understood => 1,
                TakenAs::Partly => 0,
                TakenAs::Confused => -1,
            },
            Evidence::Check {
                right,
                guessed,
                helped,
                ..
            } => match (right, guessed || helped) {
                (true, false) => 1,
                (true, true) => 0,
                (false, _) => -1,
            },
            Evidence::TeachBack { level } | Evidence::Recall { level } => match level {
                BackLevel::Solid => 1,
                BackLevel::Partial => 0,
                BackLevel::NotYet => -1,
            },
        }
    }
}

/// How one way of explaining went for one idea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WayResult {
    Landed,
    Partly,
    Missed,
}

impl WayResult {
    /// From a try's outcome; None while there is no answer yet.
    pub fn from_outcome(o: Outcome) -> Option<WayResult> {
        match o {
            Outcome::Landed => Some(WayResult::Landed),
            Outcome::Partly => Some(WayResult::Partly),
            Outcome::Missed => Some(WayResult::Missed),
            Outcome::Open => None,
        }
    }
}

/// A way of explaining tried on an idea, and how it went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Way {
    pub approach: Approach,
    pub result: WayResult,
    /// When it was judged (0 for ways kept before this was recorded).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub at: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A teach-back or wrap-up level in words, as the feedback card shows it.
fn back(level: BackLevel) -> String {
    match level {
        BackLevel::Solid => "solid",
        BackLevel::Partial => "getting there",
        BackLevel::NotYet => "not yet",
    }
    .to_string()
}

/// One line of an idea's history, for the You tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: u64,
    /// What happened, in a few words: "Quick check: right, after a hint".
    pub what: String,
    /// +1 shows understanding, 0 half, -1 not yet (as the evidence counts).
    pub sign: i8,
}

/// "just now", "5 min ago", "3 h ago", "yesterday", "4 days ago", "2 weeks ago",
/// "3 months ago": how long before `now` something happened.
pub fn ago(at: u64, now: u64) -> String {
    const HOUR: u64 = 60 * 60;
    let day = crate::palace::DAY;
    let d = now.saturating_sub(at);
    match d {
        _ if d < 60 => "just now".into(),
        _ if d < HOUR => format!("{} min ago", d / 60),
        _ if d < day => format!("{} h ago", d / HOUR),
        _ if d < 2 * day => "yesterday".into(),
        _ if d < 14 * day => format!("{} days ago", d / day),
        _ if d < 60 * day => format!("{} weeks ago", d / (7 * day)),
        _ => format!("{} months ago", d / (30 * day)),
    }
}

/// Most ways kept per concept.
pub const KEEP_WAYS: usize = 12;

/// Evidence with when it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    pub at: u64,
    /// How long the idea had been out of sight when this happened: seconds since it was
    /// last explained or an answer on it was marked (at least 1). 0 on evidence kept before
    /// this was recorded; [`Concept::rested`] then goes by the evidence before it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rested: u64,
    #[serde(flatten)]
    pub evidence: Evidence,
}

/// How well a concept is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Status {
    /// Taught, but nothing shows it has landed yet.
    Learning,
    /// Some of it is there, or it slipped after landing.
    Shaky,
    /// It went right in its lesson, but has not been answered right after a rest yet:
    /// understood, not yet shown to have been learnt.
    Landed,
    /// Answered right without help after a rest ([`LATER`]), with no miss since.
    Solid,
    /// [`MASTERY_PROOFS`] such answers in a row, and explained back well.
    Mastered,
}

impl Status {
    pub const ALL: [Status; 5] = [
        Status::Mastered,
        Status::Solid,
        Status::Landed,
        Status::Shaky,
        Status::Learning,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Status::Learning => "Learning",
            Status::Shaky => "Shaky",
            Status::Landed => "Landed",
            Status::Solid => "Solid",
            Status::Mastered => "Mastered",
        }
    }

    /// What it takes to have this status, in the learner's words.
    pub fn meaning(self) -> &'static str {
        match self {
            Status::Learning => "Taught, but it hasn't landed yet.",
            Status::Shaky => "Partly there, or it slipped.",
            Status::Landed => {
                "Made sense in its lesson. A right answer a day or more later makes it solid."
            }
            Status::Solid => "Right a day or more after you last saw it, without help.",
            Status::Mastered => "Right three times, a day or more apart, and explained back.",
        }
    }
}

/// One concept and what is known about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concept {
    /// As Claude named it the last time.
    pub name: String,
    /// The chat that last taught it, to reopen.
    #[serde(default)]
    pub chat: Option<String>,
    pub first: u64,
    pub last: u64,
    #[serde(default)]
    pub seen: Vec<Seen>,
    /// Ideas this one rests on, as Claude named them (the teaching block's `builds_on`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builds_on: Vec<String>,
    /// Ways of explaining tried on this idea, across chats, and how each went (oldest
    /// first, the last [`KEEP_WAYS`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ways: Vec<Way>,
    /// The subject it belongs to, as Claude last named it (the teaching block's `subject`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// When the idea was last put in front of the learner: an explanation of it, or an
    /// answer on it marked. 0 until then, and on concepts kept before this was recorded
    /// (set from [`Concept::last`] the next time they are touched).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shown: u64,
}

/// The ideas of one subject ([`Concepts::by_subject`]).
#[derive(Debug, Clone)]
pub struct SubjectGroup<'a> {
    /// `None` for ideas with no subject named yet.
    pub subject: Option<&'a str>,
    pub concepts: Vec<&'a Concept>,
}

impl SubjectGroup<'_> {
    /// How many of its ideas are solid or mastered.
    pub fn known(&self) -> usize {
        self.concepts
            .iter()
            .filter(|c| matches!(c.status(), Status::Solid | Status::Mastered))
            .count()
    }
}

impl Concept {
    /// What happened with this idea, newest first: each explanation and how it went,
    /// quick checks, teach-backs and wrap-ups. How the learner took an explanation is
    /// shown with the way it was explained when both were kept from the same reply.
    pub fn history(&self) -> Vec<Event> {
        let mut events: Vec<Event> = self
            .ways
            .iter()
            .filter(|w| w.at > 0)
            .map(|w| Event {
                at: w.at,
                what: format!(
                    "Explained {}: {}",
                    w.approach.label(),
                    match w.result {
                        WayResult::Landed => "landed",
                        WayResult::Partly => "partly landed",
                        WayResult::Missed => "didn't land",
                    }
                ),
                sign: match w.result {
                    WayResult::Landed => 1,
                    WayResult::Partly => 0,
                    WayResult::Missed => -1,
                },
            })
            .collect();
        for s in &self.seen {
            let what = match s.evidence {
                Evidence::Taught { signal } => {
                    // Kept with a way from the same reply: that line already says it.
                    if self
                        .ways
                        .iter()
                        .any(|w| w.at > 0 && w.at.abs_diff(s.at) <= 2)
                    {
                        continue;
                    }
                    match signal {
                        TakenAs::Understood => "An explanation made sense",
                        TakenAs::Partly => "An explanation partly made sense",
                        TakenAs::Confused => "An explanation was confusing",
                    }
                    .to_string()
                }
                Evidence::Check {
                    right,
                    guessed,
                    helped,
                    sure,
                } => format!(
                    "Quick check: {}",
                    match (right, guessed, helped, sure) {
                        (true, true, _, _) => "right, a guess",
                        (true, false, true, _) => "right, after a hint",
                        (true, ..) => "right",
                        (false, _, _, true) => "not yet (was sure)",
                        (false, ..) => "not yet",
                    }
                ),
                Evidence::TeachBack { level } => format!("Taught it back: {}", back(level)),
                Evidence::Recall { level } => format!("Recalled it from memory: {}", back(level)),
            };
            events.push(Event {
                at: s.at,
                what,
                sign: s.evidence.sign(),
            });
        }
        events.sort_by_key(|e| std::cmp::Reverse(e.at));
        events
    }

    /// The way that last made this idea land (fully, or else partly).
    pub fn landed_way(&self) -> Option<Approach> {
        let last = |r: WayResult| {
            self.ways
                .iter()
                .rev()
                .find(|w| w.result == r)
                .map(|w| w.approach)
        };
        last(WayResult::Landed).or_else(|| last(WayResult::Partly))
    }

    /// Ways that didn't land on this idea and haven't landed on it since, in the order
    /// first tried.
    pub fn missed_ways(&self) -> Vec<Approach> {
        let mut out: Vec<Approach> = Vec::new();
        for (i, w) in self.ways.iter().enumerate() {
            let later_good = self.ways[i..]
                .iter()
                .any(|v| v.approach == w.approach && v.result != WayResult::Missed);
            if w.result == WayResult::Missed && !later_good && !out.contains(&w.approach) {
                out.push(w.approach);
            }
        }
        out
    }

    /// How long the idea had been out of sight when the evidence at `i` was given.
    fn rested(&self, i: usize) -> u64 {
        let s = &self.seen[i];
        if s.rested > 0 {
            return s.rested;
        }
        // Kept before rests were recorded: the time since the evidence before it, or since
        // the idea was first taught (unless older evidence has been dropped since).
        let before = match i.checked_sub(1) {
            Some(k) => self.seen[k].at,
            None if self.seen.len() < KEEP => self.first,
            None => return 0,
        };
        s.at.saturating_sub(before)
    }

    /// Proofs of learning in a row: answers that were right without help when the idea had
    /// been out of sight for [`LATER`] or more, counted since the last miss. Each takes a
    /// sitting of its own, since marking an answer puts the idea back in sight.
    pub fn proofs(&self) -> usize {
        let since = self
            .seen
            .iter()
            .rposition(|s| s.evidence.sign() < 0)
            .map_or(0, |i| i + 1);
        (since..self.seen.len())
            .filter(|&i| self.seen[i].evidence.passes() && self.rested(i) >= LATER)
            .count()
    }

    pub fn status(&self) -> Status {
        let Some(latest) = self.seen.last() else {
            return Status::Learning;
        };
        let ever_good = self.seen.iter().any(|s| s.evidence.sign() > 0);
        match latest.evidence.sign() {
            // Going right in a lesson lands an idea; only an answer after a rest proves it.
            1 => match self.proofs() {
                0 => Status::Landed,
                n if n >= MASTERY_PROOFS && self.taught_back() == Some(BackLevel::Solid) => {
                    Status::Mastered
                }
                _ => Status::Solid,
            },
            0 => Status::Shaky,
            _ if ever_good => Status::Shaky,
            _ => Status::Learning,
        }
    }

    /// Solid or better, but not seen for a while: worth a refresher.
    pub fn fading(&self, now: u64) -> bool {
        self.status() >= Status::Solid && now.saturating_sub(self.last) > FADING_AFTER
    }

    /// How long the idea has been out of sight at `now`.
    fn out_of_sight(&self, now: u64) -> u64 {
        now.saturating_sub(if self.shown > 0 {
            self.shown
        } else {
            self.last
        })
    }

    /// Landed, and out of sight long enough that a right answer now would prove it.
    pub fn ready(&self, now: u64) -> bool {
        self.status() == Status::Landed && self.out_of_sight(now) >= LATER
    }

    /// The status as the You tab words it at `now`: "Landed today" on the day it landed.
    pub fn status_words(&self, now: u64) -> String {
        match (self.status(), self.seen.last()) {
            (Status::Landed, Some(s)) if now.saturating_sub(s.at) < crate::palace::DAY => {
                "Landed today".to_string()
            }
            (status, _) => status.label().to_string(),
        }
    }

    /// What would move the idea up a status, in the learner's words. `None` when it is
    /// mastered, or when the next step is simply to go on learning it.
    pub fn next_step(&self, now: u64) -> Option<String> {
        match self.status() {
            Status::Landed if self.out_of_sight(now) >= LATER => {
                Some("Ready: a right answer now, without help, makes it solid.".to_string())
            }
            Status::Landed => Some(
                "Next: a right answer a day or more from now, without help, makes it solid."
                    .to_string(),
            ),
            Status::Solid => {
                let more = MASTERY_PROOFS.saturating_sub(self.proofs());
                let days = format!(
                    "get it right on {more} more day{}, without help",
                    if more == 1 { "" } else { "s" }
                );
                Some(match (more, self.taught_back() == Some(BackLevel::Solid)) {
                    (0, _) => "To master it: explain it back in your own words.".to_string(),
                    (_, true) => format!("To master it: {days}."),
                    (_, false) => format!("To master it: {days}, and explain it back."),
                })
            }
            _ => None,
        }
    }

    /// Quick checks answered right, and in all.
    pub fn checks(&self) -> (usize, usize) {
        let all = self
            .seen
            .iter()
            .filter(|s| matches!(s.evidence, Evidence::Check { .. }))
            .count();
        let right = self
            .seen
            .iter()
            .filter(|s| matches!(s.evidence, Evidence::Check { right: true, .. }))
            .count();
        (right, all)
    }

    /// The latest teach-back level.
    pub fn taught_back(&self) -> Option<BackLevel> {
        self.seen.iter().rev().find_map(|s| match s.evidence {
            Evidence::TeachBack { level } => Some(level),
            _ => None,
        })
    }

    /// One short line on the evidence: "2 of 3 checks right · explained back: solid".
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        let (right, all) = self.checks();
        if all > 0 {
            parts.push(format!(
                "{right} of {all} check{} right",
                if all == 1 { "" } else { "s" }
            ));
            let count = |f: fn(bool, bool) -> bool| {
                self.seen
                    .iter()
                    .filter(|s| match s.evidence {
                        Evidence::Check {
                            right: true,
                            guessed,
                            helped,
                            ..
                        } => f(guessed, helped),
                        _ => false,
                    })
                    .count()
            };
            let guesses = count(|g, _| g);
            let hinted = count(|g, h| h && !g);
            let mut notes = Vec::new();
            if guesses > 0 {
                notes.push(format!(
                    "{guesses} {}",
                    if guesses == 1 { "a guess" } else { "guesses" }
                ));
            }
            if hinted > 0 {
                notes.push(format!("{hinted} with a hint"));
            }
            if !notes.is_empty() {
                let last = parts.last_mut().expect("just pushed");
                last.push_str(&format!(" ({})", notes.join(", ")));
            }
        }
        if let Some(level) = self.taught_back() {
            parts.push(format!(
                "explained back: {}",
                match level {
                    BackLevel::Solid => "solid",
                    BackLevel::Partial => "getting there",
                    BackLevel::NotYet => "not yet",
                }
            ));
        }
        if parts.is_empty() {
            // Each signal answers one explanation; one that landed ends the count.
            let signals: Vec<TakenAs> = self
                .seen
                .iter()
                .filter_map(|s| match s.evidence {
                    Evidence::Taught { signal } => Some(signal),
                    _ => None,
                })
                .collect();
            parts.push(match (signals.len(), signals.last()) {
                (0, _) => "Just taught".to_string(),
                (1, Some(TakenAs::Understood)) => "Got it first time".to_string(),
                (n, Some(TakenAs::Understood)) => format!("Got it after {n} explanations"),
                (n, _) => format!("Explained {} times", n + 1),
            });
        }
        parts.join(" · ")
    }
}

/// Same concept: compared without case or extra spaces.
fn key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Every concept the learner has been taught.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Concepts {
    #[serde(default)]
    pub concepts: BTreeMap<String, Concept>,
}

impl Concepts {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    pub fn load(dir: &Path) -> Concepts {
        crate::store::load_json(&Self::path(dir))
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    pub fn get(&self, name: &str) -> Option<&Concept> {
        self.concepts.get(&key(name))
    }

    /// Notes that `name` was taught in `chat`, with what it showed (if anything). Returns
    /// whether anything was recorded (an empty name records nothing).
    pub fn record(
        &mut self,
        name: &str,
        chat: Option<&str>,
        evidence: Option<Evidence>,
        now: u64,
    ) -> bool {
        let k = key(name);
        if k.is_empty() {
            return false;
        }
        let known = self.concepts.contains_key(&k);
        let c = self.concepts.entry(k).or_insert_with(|| Concept {
            name: String::new(),
            chat: None,
            first: now,
            last: now,
            seen: Vec::new(),
            builds_on: Vec::new(),
            ways: Vec::new(),
            subject: None,
            shown: 0,
        });
        c.name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if chat.is_some() {
            c.chat = chat.map(str::to_string);
        }
        // Kept before `shown` was recorded: it was last in sight when it was last touched.
        if known && c.shown == 0 {
            c.shown = c.last;
        }
        c.last = c.last.max(now);
        if let Some(evidence) = evidence {
            let since = if c.shown > 0 { c.shown } else { now };
            c.seen.push(Seen {
                at: now,
                rested: now.saturating_sub(since).max(1),
                evidence,
            });
            if c.seen.len() > KEEP {
                c.seen.remove(0);
            }
            // Marking an answer puts the idea back in front of the learner. How an
            // explanation was taken does not: the explanation itself is noted apart
            // ([`Concepts::explained`]), since a reply may only ask.
            if !matches!(evidence, Evidence::Taught { .. }) {
                c.shown = c.shown.max(now);
            }
        }
        true
    }

    /// Notes that `name` was just explained to the learner (a lesson reply on it), or that
    /// its explanation is on screen: an answer soon after shows what is still in mind, not
    /// what was learnt. Does nothing for an unknown concept.
    pub fn explained(&mut self, name: &str, now: u64) {
        if let Some(c) = self.concepts.get_mut(&key(name)) {
            c.shown = c.shown.max(now);
            c.last = c.last.max(now);
        }
    }

    /// The concepts with a status, most recently seen first.
    pub fn by_recent(&self) -> Vec<&Concept> {
        let mut all: Vec<&Concept> = self.concepts.values().collect();
        all.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.cmp(&b.name)));
        all
    }

    /// How many concepts have each status.
    pub fn counts(&self) -> BTreeMap<Status, usize> {
        let mut out = BTreeMap::new();
        for c in self.concepts.values() {
            *out.entry(c.status()).or_insert(0) += 1;
        }
        out
    }

    /// Notes what `name` builds on (newest first, at most [`MAX_BUILDS_ON`] kept).
    /// Does nothing for an unknown concept or an empty list.
    pub fn set_builds_on(&mut self, name: &str, builds_on: &[String]) {
        let Some(c) = self.concepts.get_mut(&key(name)) else {
            return;
        };
        if builds_on.is_empty() {
            return;
        }
        let mut list: Vec<String> = builds_on.to_vec();
        for old in &c.builds_on {
            if !list.iter().any(|n| key(n) == key(old)) {
                list.push(old.clone());
            }
        }
        list.truncate(MAX_BUILDS_ON);
        c.builds_on = list;
    }

    /// Notes the subject `name` belongs to (tidied with [`subject_name`]). Returns whether
    /// it changed; does nothing for an unknown concept or an empty subject.
    pub fn set_subject(&mut self, name: &str, subject: &str) -> bool {
        let Some(subject) = subject_name(subject) else {
            return false;
        };
        let Some(c) = self.concepts.get_mut(&key(name)) else {
            return false;
        };
        if c.subject.as_deref() == Some(subject.as_str()) {
            return false;
        }
        c.subject = Some(subject);
        true
    }

    /// The subject an idea belongs to: its own, or else the one most recently given to
    /// another idea from the same chat (ideas kept before subjects were named).
    pub fn subject_of<'a>(&'a self, c: &'a Concept) -> Option<&'a str> {
        if let Some(s) = c.subject.as_deref() {
            return Some(s);
        }
        let chat = c.chat.as_deref()?;
        self.concepts
            .values()
            .filter(|o| o.chat.as_deref() == Some(chat))
            .filter_map(|o| o.subject.as_deref().map(|s| (o.last, s)))
            .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(a.1)))
            .map(|(_, s)| s)
    }

    /// Every subject named so far, most recently studied first.
    pub fn subjects(&self) -> Vec<&str> {
        self.by_subject()
            .into_iter()
            .filter_map(|g| g.subject)
            .collect()
    }

    /// The ideas grouped by subject ([`Concepts::subject_of`], the same subject however
    /// it is capitalised): the most recently studied subject first and ideas with no
    /// subject last; inside each, by status (mastered first, as [`Status::ALL`]) and then
    /// most recently seen.
    pub fn by_subject(&self) -> Vec<SubjectGroup<'_>> {
        let mut groups: Vec<SubjectGroup<'_>> = Vec::new();
        for c in self.by_recent() {
            let subject = self.subject_of(c);
            let k = subject.map(key);
            match groups.iter_mut().find(|g| g.subject.map(key) == k) {
                Some(g) => g.concepts.push(c),
                None => groups.push(SubjectGroup {
                    subject,
                    concepts: vec![c],
                }),
            }
        }
        // `by_recent` put each group where its most recent idea is; the unnamed one goes last.
        groups.sort_by_key(|g| g.subject.is_none());
        let rank = |s: Status| Status::ALL.iter().position(|a| *a == s).unwrap_or(0);
        for g in &mut groups {
            g.concepts.sort_by_key(|c| rank(c.status()));
        }
        groups
    }

    /// Whether two ideas are easily confused: the same subject (however capitalised), one
    /// building on the other, or both building on the same idea.
    pub fn related(&self, a: &Concept, b: &Concept) -> bool {
        let same_subject = match (self.subject_of(a), self.subject_of(b)) {
            (Some(x), Some(y)) => key(x) == key(y),
            _ => false,
        };
        let builds = |x: &Concept, y: &Concept| x.builds_on.iter().any(|f| key(f) == key(&y.name));
        let shared = a
            .builds_on
            .iter()
            .any(|f| b.builds_on.iter().any(|g| key(f) == key(g)));
        same_subject || builds(a, b) || builds(b, a) || shared
    }

    /// What `name` builds on, each with its status (`None`: not taught yet).
    pub fn foundations(&self, name: &str) -> Vec<(String, Option<Status>)> {
        self.get(name).map_or_else(Vec::new, |c| {
            c.builds_on
                .iter()
                .map(|b| match self.get(b) {
                    Some(f) => (f.name.clone(), Some(f.status())),
                    None => (b.clone(), None),
                })
                .collect()
        })
    }

    /// The ideas that build on `name` (by their names).
    pub fn needed_by(&self, name: &str) -> Vec<&str> {
        let k = key(name);
        self.concepts
            .values()
            .filter(|c| c.builds_on.iter().any(|b| key(b) == k))
            .map(|c| c.name.as_str())
            .collect()
    }

    /// Notes how a way of explaining went on `name`. Returns whether it was recorded.
    pub fn record_way(
        &mut self,
        name: &str,
        approach: Approach,
        result: WayResult,
        now: u64,
    ) -> bool {
        if !self.record(name, None, None, now) {
            return false;
        }
        let Some(c) = self.concepts.get_mut(&key(name)) else {
            return false;
        };
        c.ways.push(Way {
            approach,
            result,
            at: now,
        });
        if c.ways.len() > KEEP_WAYS {
            c.ways.remove(0);
        }
        true
    }

    /// The way that made `name` land and the ways that didn't, for ranking the untried
    /// ones (empty when nothing is known).
    pub fn past(&self, name: &str) -> crate::teaching::Past {
        self.get(name)
            .map(|c| crate::teaching::Past {
                landed: c.landed_way(),
                missed: c.missed_ways(),
            })
            .unwrap_or_default()
    }

    /// What Claude is told about the ways tried on `name` in earlier chats: what made it
    /// land, and what didn't. Empty when nothing is known.
    pub fn ways_context(&self, name: &str) -> String {
        let Some(c) = self.get(name) else {
            return String::new();
        };
        let landed = c.landed_way();
        let missed: Vec<&str> = c
            .missed_ways()
            .into_iter()
            .filter(|a| Some(*a) != landed)
            .map(Approach::label)
            .collect();
        let missed = (!missed.is_empty()).then(|| missed.join(" or "));
        match (landed, missed) {
            (None, None) => String::new(),
            (Some(a), m) => format!(
                "What has worked for “{}” across chats: it landed explained {}{}. When \
going back over it, use that kind of way again (a fresh version, not the same words){}.",
                c.name,
                a.label(),
                m.as_ref()
                    .map(|m| format!("; it did not land explained {m}"))
                    .unwrap_or_default(),
                if m.is_some() {
                    ", and don't repeat what didn't land"
                } else {
                    ""
                }
            ),
            (None, Some(m)) => format!(
                "“{}” did not land explained {m} in earlier chats: try a different kind of \
way this time.",
                c.name
            ),
        }
    }

    /// What Claude is told about the idea being taught when what it builds on is weak:
    /// empty when nothing it rests on is known to be weak or missing.
    pub fn foundations_context(&self, name: &str) -> String {
        let found = self.foundations(name);
        let weak = |s: &Option<Status>| !matches!(s, Some(Status::Solid | Status::Mastered));
        if !found.iter().any(|(_, s)| weak(s)) {
            return String::new();
        }
        let list: Vec<String> = found
            .iter()
            .map(|(n, s)| {
                format!(
                    "{n} ({})",
                    s.map_or("not taught yet".to_string(), |s| s.label().to_lowercase())
                )
            })
            .collect();
        format!(
            "“{name}” builds on: {}. If the learner is stuck on it, the gap may be there: check \
the weakest of these first with one short question, and go back to it before going on.",
            list.join("; ")
        )
    }

    /// How often the learner is right when they say they are sure, and when guessing.
    pub fn calibration(&self) -> Calibration {
        let mut c = Calibration::default();
        for s in self.concepts.values().flat_map(|c| &c.seen) {
            if let Evidence::Check {
                right,
                guessed,
                sure,
                ..
            } = s.evidence
            {
                let tally = if sure {
                    &mut c.sure
                } else if guessed {
                    &mut c.guessing
                } else {
                    continue;
                };
                tally.0 += usize::from(right);
                tally.1 += 1;
            }
        }
        c
    }

    /// What Claude is told: the most recent concepts by status, so a lesson can build on
    /// what is known and briefly revisit what is shaky. Empty when nothing was taught yet.
    pub fn context(&self, now: u64) -> String {
        let recent: Vec<&Concept> = self.by_recent().into_iter().take(CONTEXT_LIMIT).collect();
        if recent.is_empty() {
            return String::new();
        }
        let mut lines = vec![
            "What the learner already knows (from earlier lessons; link new ideas to these. \
Landed means it made sense in its lesson but has not been answered right on a later day \
yet. When one marked shaky, fading or ready to check comes up, check it with one short \
question before building on it):"
                .to_string(),
        ];
        for status in Status::ALL {
            let names: Vec<String> = recent
                .iter()
                .filter(|c| c.status() == status)
                .map(|c| {
                    if c.fading(now) {
                        format!("{} (fading)", c.name)
                    } else if c.ready(now) {
                        format!("{} (ready to check)", c.name)
                    } else {
                        c.name.clone()
                    }
                })
                .collect();
            if !names.is_empty() {
                lines.push(format!("- {}: {}", status.label(), names.join("; ")));
            }
        }
        let subjects = self.subjects();
        if !subjects.is_empty() {
            lines.push(format!(
                "Subjects so far (give a related idea's `subject` the same name): {}.",
                subjects.join("; ")
            ));
        }
        if let Some(line) = self.calibration().context() {
            lines.push(line);
        }
        lines.join("\n")
    }

    /// Up to `limit` concepts worth going back to now, with why: shaky ones first, then
    /// landed ones ready to be proven, then fading ones, then ones left while still being
    /// learnt. Nothing seen in the last [`REVISIT_AFTER`] seconds, so a gap lets recall do
    /// its work.
    pub fn to_revisit(&self, now: u64, limit: usize) -> Vec<(&Concept, Revisit)> {
        self.to_revisit_but(now, limit, |_| false)
    }

    /// [`Concepts::to_revisit`], leaving out the landed ideas that `covered` says something
    /// else will bring back (a quick check waiting in the review deck).
    pub fn to_revisit_but(
        &self,
        now: u64,
        limit: usize,
        covered: impl Fn(&Concept) -> bool,
    ) -> Vec<(&Concept, Revisit)> {
        let mut out: Vec<(&Concept, Revisit)> = self
            .concepts
            .values()
            .filter(|c| now.saturating_sub(c.last) >= REVISIT_AFTER)
            .filter_map(|c| {
                let why = match c.status() {
                    Status::Shaky => Revisit::Shaky,
                    Status::Learning => Revisit::Unfinished,
                    Status::Landed if c.ready(now) && !covered(c) => Revisit::Unproven,
                    _ if c.fading(now) => Revisit::Fading,
                    _ => return None,
                };
                Some((c, why))
            })
            .collect();
        // Within each reason, ideas that other weak ideas build on come first: fixing a
        // foundation helps everything on top of it.
        let weak_names: Vec<String> = out.iter().map(|(c, _)| key(&c.name)).collect();
        let underpins = |c: &Concept| {
            self.concepts.values().any(|o| {
                weak_names.contains(&key(&o.name))
                    && o.builds_on.iter().any(|b| key(b) == key(&c.name))
            })
        };
        out.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then(underpins(b.0).cmp(&underpins(a.0)))
                .then(b.0.last.cmp(&a.0.last))
        });
        out.truncate(limit);
        out
    }
}

/// How long after a concept was last seen it can be offered again.
pub const REVISIT_AFTER: u64 = 12 * 3600;

/// How a refresher message starts, before the concept.
pub const REFRESHER: &str = "Refresher · ";

/// Why a concept is worth going back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Revisit {
    Shaky,
    /// Landed in its lesson and out of sight since: one answer from memory would prove it.
    Unproven,
    Fading,
    Unfinished,
}

impl Revisit {
    /// The button on the empty chat.
    pub fn action(self) -> &'static str {
        match self {
            Revisit::Shaky => "Strengthen",
            Revisit::Unproven => "Lock in",
            Revisit::Fading => "Refresh",
            Revisit::Unfinished => "Continue",
        }
    }

    /// The learner's words in the message.
    fn reason(self) -> &'static str {
        match self {
            Revisit::Shaky => "I was shaky on it last time",
            Revisit::Unproven => "It made sense last time, but I haven't been tested on it since",
            Revisit::Fading => "I haven't looked at it for a while",
            Revisit::Unfinished => "We didn't finish it last time",
        }
    }
}

/// The learner's message for going back over a concept: the heading line, then why.
pub fn refresher_message(c: &Concept, why: Revisit) -> String {
    format!(
        "{REFRESHER}{}\n\n{} ({}). Ask me first, before explaining.",
        c.name,
        why.reason(),
        c.summary().to_lowercase()
    )
}

/// The refresher message, saying which ideas build on this one when some do.
pub fn refresher_message_for(cs: &Concepts, c: &Concept, why: Revisit) -> String {
    let mut m = refresher_message(c, why);
    let on_top = cs.needed_by(&c.name);
    if let Some(first) = on_top.first() {
        m.push_str(&format!(" “{first}” builds on it."));
    }
    m
}

/// The concept and the rest of the text, if `message` is a refresher.
pub fn read_refresher(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix(REFRESHER)?;
    let (concept, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((concept.trim(), body.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_tells_what_happened_newest_first() {
        let mut cs = Concepts::default();
        let check = |right, guessed, helped, sure| {
            Some(Evidence::Check {
                right,
                guessed,
                helped,
                sure,
            })
        };
        // A reply's signal and its way come together: one line.
        cs.record("Cams", Some("c1"), Evidence::taught(Signal::Confused), 100);
        cs.record_way("Cams", Approach::Analogy, WayResult::Missed, 101);
        cs.record("Cams", None, check(true, false, true, false), 200);
        cs.record("Cams", None, check(false, false, false, true), 300);
        cs.record("Cams", None, check(true, true, false, false), 350);
        cs.record("Cams", None, Some(Evidence::teach_back(Level::Solid)), 400);
        cs.record("Cams", None, Evidence::taught(Signal::Understood), 500);
        cs.record("Cams", None, Some(Evidence::recall(Level::Partial)), 600);
        let mut c = cs.get("cams").unwrap().clone();
        // A way kept before ways had times is not placed on the timeline.
        c.ways.insert(
            0,
            Way {
                approach: Approach::Song,
                result: WayResult::Landed,
                at: 0,
            },
        );
        let history = c.history();
        let lines: Vec<(u64, &str, i8)> = history
            .iter()
            .map(|e| (e.at, e.what.as_str(), e.sign))
            .collect();
        assert_eq!(
            lines,
            [
                (600, "Recalled it from memory: getting there", 0),
                (500, "An explanation made sense", 1),
                (400, "Taught it back: solid", 1),
                (350, "Quick check: right, a guess", 0),
                (300, "Quick check: not yet (was sure)", -1),
                (200, "Quick check: right, after a hint", 0),
                (101, "Explained with an analogy: didn't land", -1),
            ]
        );
    }

    #[test]
    fn ago_reads_like_speech() {
        let day = crate::palace::DAY;
        assert_eq!(ago(1000, 1030), "just now");
        assert_eq!(ago(0, 300), "5 min ago");
        assert_eq!(ago(0, 3 * 3600 + 5), "3 h ago");
        assert_eq!(ago(0, day + 5), "yesterday");
        assert_eq!(ago(0, 4 * day), "4 days ago");
        assert_eq!(ago(0, 15 * day), "2 weeks ago");
        assert_eq!(ago(0, 90 * day), "3 months ago");
        assert_eq!(ago(50, 10), "just now", "a clock set back reads as now");
    }

    #[test]
    fn remembers_which_way_landed_on_each_idea() {
        let mut cs = Concepts::default();
        assert_eq!(cs.ways_context("Cams"), "");
        assert!(!cs.record_way("  ", Approach::Song, WayResult::Landed, 1));
        cs.record_way("Cams", Approach::Analogy, WayResult::Missed, 1);
        let ctx = cs.ways_context("cams");
        assert!(
            ctx.contains("did not land explained with an analogy"),
            "{ctx}"
        );
        cs.record_way("Cams", Approach::Steps, WayResult::Missed, 2);
        cs.record_way("Cams", Approach::Song, WayResult::Landed, 3);
        let c = cs.get("Cams").unwrap();
        assert_eq!(c.landed_way(), Some(Approach::Song));
        assert_eq!(c.missed_ways(), [Approach::Analogy, Approach::Steps]);
        let ctx = cs.ways_context("Cams");
        assert!(ctx.contains("landed explained as a song"), "{ctx}");
        assert!(ctx.contains("with an analogy or step by step"), "{ctx}");
        // A way that missed once and landed later is no longer a miss.
        cs.record_way("Cams", Approach::Analogy, WayResult::Partly, 4);
        assert_eq!(cs.get("Cams").unwrap().missed_ways(), [Approach::Steps]);
        // Kept short, and saved with the concept.
        for i in 0..20 {
            cs.record_way("Cams", Approach::Story, WayResult::Partly, 5 + i);
        }
        assert_eq!(cs.get("Cams").unwrap().ways.len(), KEEP_WAYS);
        let json = serde_json::to_string(&cs).unwrap();
        assert!(json.contains("\"result\":\"partly\""));
        assert_eq!(serde_json::from_str::<Concepts>(&json).unwrap(), cs);
    }

    const DAY: u64 = crate::palace::DAY;

    fn concept(evidence: &[Evidence]) -> Concept {
        let mut cs = Concepts::default();
        cs.record("C", None, None, 0);
        for (i, e) in evidence.iter().enumerate() {
            cs.record("C", None, Some(*e), i as u64);
        }
        cs.get("C").unwrap().clone()
    }

    const RIGHT: Evidence = Evidence::Check {
        right: true,
        guessed: false,
        helped: false,
        sure: false,
    };
    const WRONG: Evidence = Evidence::Check {
        right: false,
        guessed: false,
        helped: false,
        sure: false,
    };
    const LUCKY: Evidence = Evidence::Check {
        right: true,
        guessed: true,
        helped: false,
        sure: false,
    };
    const HINTED: Evidence = Evidence::Check {
        right: true,
        guessed: false,
        helped: true,
        sure: false,
    };
    const CONFUSED: Evidence = Evidence::Taught {
        signal: TakenAs::Confused,
    };
    const GOT_IT: Evidence = Evidence::Taught {
        signal: TakenAs::Understood,
    };
    const BACK_SOLID: Evidence = Evidence::TeachBack {
        level: BackLevel::Solid,
    };
    const BACK_PARTIAL: Evidence = Evidence::TeachBack {
        level: BackLevel::Partial,
    };
    const RECALLED: Evidence = Evidence::Recall {
        level: BackLevel::Solid,
    };

    /// When [`timed`] concepts are explained (a real clock never reads 0, which stands
    /// for "not recorded").
    const T0: u64 = 1_000_000;

    /// A concept explained at [`T0`], with evidence at the given times after it (seconds).
    fn timed(evidence: &[(u64, Evidence)]) -> Concept {
        let mut cs = Concepts::default();
        cs.record("C", None, None, T0);
        cs.explained("C", T0);
        for (at, e) in evidence {
            cs.record("C", None, Some(*e), T0 + *at);
        }
        cs.get("C").unwrap().clone()
    }

    /// Records `name` as taught at `at` and answered right a day later: solid.
    fn proven(cs: &mut Concepts, name: &str, at: u64) {
        cs.record(name, None, None, at);
        cs.explained(name, at);
        cs.record(name, None, Some(RIGHT), at + DAY);
    }

    #[test]
    fn status_follows_the_evidence() {
        assert_eq!(concept(&[]).status(), Status::Learning);
        assert_eq!(concept(&[CONFUSED]).status(), Status::Learning);
        assert_eq!(concept(&[CONFUSED, WRONG]).status(), Status::Learning);
        assert_eq!(concept(&[RIGHT, WRONG]).status(), Status::Shaky, "slipped");
        assert_eq!(concept(&[RIGHT, BACK_PARTIAL]).status(), Status::Shaky);
        assert_eq!(concept(&[LUCKY]).status(), Status::Shaky, "a lucky guess");
        assert_eq!(concept(&[BACK_SOLID, LUCKY]).status(), Status::Shaky);
        assert_eq!(
            concept(&[LUCKY]).summary(),
            "1 of 1 check right (1 a guess)"
        );
        assert!(Status::Landed > Status::Shaky && Status::Landed < Status::Solid);
        for s in Status::ALL {
            assert!(s.meaning().ends_with('.'), "{}", s.label());
        }
    }

    #[test]
    fn a_lesson_only_lands_an_idea() {
        // Whatever goes right in the lesson itself, the idea has landed, no more.
        assert_eq!(concept(&[CONFUSED, GOT_IT]).status(), Status::Landed);
        assert_eq!(
            concept(&[GOT_IT, RIGHT, BACK_SOLID, RIGHT]).status(),
            Status::Landed
        );
        let c = timed(&[(60, RIGHT), (120, BACK_SOLID)]);
        assert_eq!((c.status(), c.proofs()), (Status::Landed, 0));
        assert_eq!(c.seen[0].rested, 60, "since it was explained");
        assert_eq!(c.status_words(T0 + 200), "Landed today");
        assert_eq!(c.status_words(T0 + 3 * DAY), "Landed");
        assert!(!c.ready(T0 + LATER), "in sight less than a rest ago");
        assert!(c.ready(T0 + 120 + LATER));
        assert_eq!(
            c.next_step(T0 + 200).unwrap(),
            "Next: a right answer a day or more from now, without help, makes it solid."
        );
        assert!(c.next_step(T0 + 2 * DAY).unwrap().starts_with("Ready: "));
        assert_eq!(concept(&[CONFUSED]).next_step(0), None);
    }

    #[test]
    fn a_later_answer_without_help_makes_it_solid() {
        let c = timed(&[(60, RIGHT), (DAY, RIGHT)]);
        assert_eq!((c.status(), c.proofs()), (Status::Solid, 1));
        assert_eq!(c.status_words(T0 + DAY + 5), "Solid");
        assert_eq!(
            c.next_step(T0 + DAY + 5).unwrap(),
            "To master it: get it right on 2 more days, without help, and explain it back."
        );
        // Exactly a rest later counts; a little less does not.
        assert_eq!(
            timed(&[(60, RIGHT), (60 + LATER, RIGHT)]).status(),
            Status::Solid
        );
        assert_eq!(
            timed(&[(60, RIGHT), (59 + LATER, RIGHT)]).status(),
            Status::Landed
        );
        // Saying "I get it" a day later is not being tested; nor is a hinted or guessed
        // answer a pass.
        assert_eq!(
            timed(&[(60, RIGHT), (DAY, GOT_IT)]).status(),
            Status::Landed
        );
        assert_eq!(timed(&[(60, RIGHT), (DAY, HINTED)]).status(), Status::Shaky);
        assert_eq!(timed(&[(60, RIGHT), (DAY, LUCKY)]).status(), Status::Shaky);
        // Recalling it or teaching it back after a rest proves it too.
        assert_eq!(
            timed(&[(60, GOT_IT), (DAY, RECALLED)]).status(),
            Status::Solid
        );
        assert_eq!(Evidence::recalled(Signal::Understood), Some(RECALLED));
        assert_eq!(
            Evidence::recalled(Signal::Confused),
            Some(Evidence::recall(Level::NotYet))
        );
        assert_eq!(Evidence::recalled(Signal::New), None);
        assert_eq!(
            timed(&[(60, GOT_IT), (DAY, BACK_SOLID)]).status(),
            Status::Solid
        );
        // Explained again first: the answer under it is not from memory.
        let mut cs = Concepts::default();
        cs.record("C", None, None, T0);
        cs.explained("C", T0);
        cs.record("C", None, Some(RIGHT), T0 + 60);
        cs.explained("C", T0 + DAY);
        cs.record("C", None, Some(RIGHT), T0 + DAY + 60);
        assert_eq!(cs.get("C").unwrap().status(), Status::Landed);
        cs.explained("Unknown", T0 + DAY);
        assert_eq!(cs.concepts.len(), 1, "explaining records nothing new");
        // How a question was taken leaves the idea out of sight (the reply only asked), so
        // the answer from memory that follows still counts.
        let asked = Evidence::Taught {
            signal: TakenAs::Partly,
        };
        let c = timed(&[(60, RIGHT), (DAY, asked), (DAY + 90, RECALLED)]);
        assert_eq!((c.status(), c.proofs()), (Status::Solid, 1));
        // Two right answers in one sitting are one proof.
        let c = timed(&[(60, RIGHT), (DAY, RIGHT), (DAY + 120, RIGHT)]);
        assert_eq!((c.status(), c.proofs()), (Status::Solid, 1));
        // A miss takes the proof away: relearnt the same day it has only landed again,
        // and the next later answer makes it solid once more.
        let slipped = [(60, RIGHT), (DAY, RIGHT), (4 * DAY, WRONG)];
        assert_eq!(timed(&slipped).status(), Status::Shaky);
        let mut relearnt = slipped.to_vec();
        relearnt.push((4 * DAY + 60, RIGHT));
        assert_eq!(timed(&relearnt).status(), Status::Landed);
        relearnt.push((5 * DAY + 60, RIGHT));
        let c = timed(&relearnt);
        assert_eq!((c.status(), c.proofs()), (Status::Solid, 1));
    }

    #[test]
    fn mastery_takes_three_later_answers_and_a_teach_back() {
        let days = [(DAY, RIGHT), (4 * DAY, RIGHT), (11 * DAY, RIGHT)];
        let with = |first: &[(u64, Evidence)], last: &[(u64, Evidence)]| {
            let mut all = first.to_vec();
            all.extend_from_slice(&days);
            all.extend_from_slice(last);
            timed(&all)
        };
        // Three proofs but never explained back: solid, and told what is missing.
        let c = with(&[(60, RIGHT)], &[]);
        assert_eq!((c.status(), c.proofs()), (Status::Solid, 3));
        assert_eq!(
            c.next_step(T0 + 12 * DAY).unwrap(),
            "To master it: explain it back in your own words."
        );
        // Explained back in the lesson, then right on three later days: mastered.
        let c = with(&[(60, RIGHT), (120, BACK_SOLID)], &[]);
        assert_eq!(c.status(), Status::Mastered);
        assert_eq!(c.next_step(T0 + 12 * DAY), None);
        // Two proofs are not enough, whatever else went right.
        let c = timed(&[
            (60, RIGHT),
            (120, BACK_SOLID),
            (DAY, RIGHT),
            (4 * DAY, RIGHT),
        ]);
        assert_eq!(c.status(), Status::Solid);
        assert_eq!(
            c.next_step(T0 + 5 * DAY).unwrap(),
            "To master it: get it right on 1 more day, without help."
        );
        // A weaker teach-back afterwards, or a miss, takes mastery away.
        let c = with(
            &[(60, RIGHT), (120, BACK_SOLID)],
            &[(11 * DAY + 60, BACK_PARTIAL), (11 * DAY + 120, RIGHT)],
        );
        assert_eq!(c.status(), Status::Solid);
        let c = with(
            &[(60, RIGHT), (120, BACK_SOLID)],
            &[(20 * DAY, WRONG), (20 * DAY + 60, RIGHT)],
        );
        assert_eq!((c.status(), c.proofs()), (Status::Landed, 0));
    }

    #[test]
    fn evidence_kept_before_rests_were_recorded_still_counts() {
        // An older file: no `rested`, no `shown`. The gap before each answer stands in.
        let json = r#"{"concepts": {"x": {"name": "X", "first": 0, "last": 90000, "seen": [
            {"at": 60, "kind": "check", "right": true},
            {"at": 90000, "kind": "check", "right": true}]},
          "y": {"name": "Y", "first": 0, "last": 60, "seen": [
            {"at": 60, "kind": "taught", "signal": "understood"}]}}}"#;
        let mut cs: Concepts = serde_json::from_str(json).unwrap();
        assert_eq!(cs.get("X").unwrap().status(), Status::Solid);
        assert_eq!(cs.get("Y").unwrap().status(), Status::Landed, "was solid");
        // A new answer on an old idea rests from when it was last touched.
        cs.record("Y", None, Some(RIGHT), 60 + 2 * DAY);
        let y = cs.get("Y").unwrap();
        assert_eq!(y.seen[1].rested, 2 * DAY);
        assert_eq!((y.status(), y.shown), (Status::Solid, 60 + 2 * DAY));
        // Rests are saved, and left out of evidence that has none.
        let saved = serde_json::to_string(&cs).unwrap();
        assert!(saved.contains(r#"{"at":172860,"rested":172800,"kind":"check","right":true}"#));
        assert!(saved.contains(r#"{"at":60,"kind":"taught","signal":"understood"}"#));
        assert_eq!(serde_json::from_str::<Concepts>(&saved).unwrap(), cs);
        // With the oldest evidence dropped, the first one left has no gap to go by.
        let mut full: Concept = cs.get("X").unwrap().clone();
        full.seen = vec![full.seen[1]; KEEP];
        assert_eq!(full.rested(0), 0);
    }

    #[test]
    fn records_by_name_and_keeps_the_latest() {
        let mut cs = Concepts::default();
        assert!(!cs.record("  ", None, Some(RIGHT), 1));
        cs.record("Half  speed", Some("a"), Evidence::taught(Signal::New), 1);
        cs.record("half speed", None, Some(RIGHT), 5);
        assert_eq!(cs.concepts.len(), 1);
        let c = cs.get("HALF SPEED").unwrap();
        assert_eq!(
            (c.name.as_str(), c.chat.as_deref()),
            ("half speed", Some("a"))
        );
        assert_eq!((c.first, c.last, c.seen.len()), (1, 5, 1));
        for i in 0..40 {
            cs.record("half speed", None, Some(WRONG), 10 + i);
        }
        assert_eq!(cs.get("half speed").unwrap().seen.len(), KEEP);
        assert_eq!(
            cs.get("half speed").unwrap().summary(),
            "0 of 24 checks right"
        );
    }

    #[test]
    fn summary_and_fading() {
        assert_eq!(concept(&[]).summary(), "Just taught");
        assert_eq!(concept(&[CONFUSED]).summary(), "Explained 2 times");
        assert_eq!(
            concept(&[RIGHT, WRONG, BACK_PARTIAL]).summary(),
            "1 of 2 checks right · explained back: getting there"
        );
        assert_eq!(
            concept(&[LUCKY, WRONG]).summary(),
            "1 of 2 checks right (1 a guess)"
        );
        assert_eq!(
            concept(&[LUCKY, HINTED, RIGHT]).summary(),
            "3 of 3 checks right (1 a guess, 1 with a hint)"
        );
        assert_eq!(
            concept(&[HINTED]).status(),
            Status::Shaky,
            "a hinted answer"
        );
        let c = concept(&[GOT_IT]);
        assert_eq!(c.summary(), "Got it first time");
        assert_eq!(
            concept(&[CONFUSED, GOT_IT]).summary(),
            "Got it after 2 explanations"
        );
        assert!(!c.fading(30 * DAY), "landed, never proven: nothing to fade");
        let c = timed(&[(60, RIGHT), (DAY, RIGHT)]);
        assert!(!c.fading(T0 + 10 * DAY));
        assert!(c.fading(T0 + 30 * DAY));
        assert!(
            !concept(&[CONFUSED]).fading(30 * DAY),
            "only known ones fade"
        );
    }

    #[test]
    fn context_groups_recent_concepts() {
        let mut cs = Concepts::default();
        assert_eq!(cs.context(0), "");
        proven(&mut cs, "Valve timing", 1);
        cs.record("Firing order", None, Some(CONFUSED), 2);
        cs.record("Cam lobes", None, Some(RIGHT), 3);
        cs.record("Cam lobes", None, Some(WRONG), 4);
        cs.record("Spark timing", None, Some(GOT_IT), 5);
        // On the day it landed an idea is only listed; later it is ready to be checked.
        assert!(cs.context(600).contains("- Landed: Spark timing\n"));
        let text = cs.context(40 * DAY);
        assert!(text.starts_with("What the learner already knows"));
        assert!(text.contains("Landed means it made sense in its lesson"));
        assert!(text.contains("- Solid: Valve timing (fading)"));
        assert!(text.contains("- Landed: Spark timing (ready to check)"));
        assert!(text.contains("- Shaky: Cam lobes"));
        assert!(text.contains("- Learning: Firing order"));
        assert_eq!(cs.counts()[&Status::Shaky], 1);
        assert_eq!(cs.counts()[&Status::Landed], 1);
        assert_eq!(cs.by_recent()[0].name, "Valve timing");
    }

    #[test]
    fn offers_shaky_then_fading_then_unfinished() {
        let mut cs = Concepts::default();
        let now = 60 * DAY;
        proven(&mut cs, "Solid recent", now - 2 * DAY);
        proven(&mut cs, "Faded", now - 31 * DAY);
        cs.record("Shaky old", None, Some(RIGHT), now - 5 * DAY);
        cs.record("Shaky old", None, Some(WRONG), now - 5 * DAY);
        cs.record("Shaky new", None, Some(BACK_PARTIAL), now - 2 * DAY);
        cs.record("Shaky just now", None, Some(BACK_PARTIAL), now - 600);
        cs.record("Unfinished", None, Some(CONFUSED), now - 3 * DAY);
        cs.record("Landed", None, Some(GOT_IT), now - 4 * DAY);
        cs.record("Landed with a check", None, Some(RIGHT), now - 4 * DAY);
        cs.record("Landed today", None, Some(GOT_IT), now - 13 * 3600);
        let names = |list: Vec<(&Concept, Revisit)>| -> Vec<(String, Revisit)> {
            list.into_iter().map(|(c, w)| (c.name.clone(), w)).collect()
        };
        // A landed idea is offered once it has been out of sight for a rest, unless
        // something else (its check in the review deck) will bring it back.
        let offered = names(cs.to_revisit_but(now, 10, |c| c.name == "Landed with a check"));
        let offered: Vec<(&str, Revisit)> = offered.iter().map(|(n, w)| (n.as_str(), *w)).collect();
        assert_eq!(
            offered,
            [
                ("Shaky new", Revisit::Shaky),
                ("Shaky old", Revisit::Shaky),
                ("Landed", Revisit::Unproven),
                ("Faded", Revisit::Fading),
                ("Unfinished", Revisit::Unfinished),
            ]
        );
        assert_eq!(
            names(cs.to_revisit(now, 10)).len(),
            6,
            "with the covered one"
        );
        assert_eq!(cs.to_revisit(now, 2).len(), 2);
        let landed = cs.get("Landed").unwrap();
        assert_eq!(
            refresher_message(landed, Revisit::Unproven),
            "Refresher · Landed\n\nIt made sense last time, but I haven't been tested on \
it since (got it first time). Ask me first, before explaining."
        );
        assert_eq!(Revisit::Unproven.action(), "Lock in");
        let (c, why) = cs.to_revisit(now, 1)[0];
        let m = refresher_message(c, why);
        assert_eq!(
            m,
            "Refresher · Shaky new\n\nI was shaky on it last time (explained back: getting \
there). Ask me first, before explaining."
        );
        assert_eq!(read_refresher(&m).map(|r| r.0), Some("Shaky new"));
        assert_eq!(read_refresher("Hello"), None);
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("mnemo-mastery-{}", std::process::id()));
        let mut cs = Concepts::default();
        cs.record("Half speed", Some("chat"), Some(BACK_SOLID), 7);
        cs.save(&dir).unwrap();
        assert_eq!(Concepts::load(&dir), cs);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn calibration_compares_confidence_with_answers() {
        let check = |right, guessed, sure| Evidence::Check {
            right,
            guessed,
            helped: false,
            sure,
        };
        let mut cs = Concepts::default();
        assert!(cs.calibration().is_empty());
        cs.record("A", None, Some(check(true, false, false)), 1);
        assert!(cs.calibration().is_empty(), "no confidence given");
        for (i, right) in [false, false, true].into_iter().enumerate() {
            cs.record("B", None, Some(check(right, false, true)), 2 + i as u64);
        }
        cs.record("C", None, Some(check(true, true, false)), 9);
        let c = cs.calibration();
        assert_eq!((c.sure, c.guessing), ((1, 3), (1, 1)));
        assert!(c.note().unwrap().starts_with("You're often sure"));
        let line = c.context().unwrap();
        assert!(line.contains("right 1 of 3 times when sure, 1 of 1 when guessing"));
        assert!(cs.context(10).contains("confidently wrong"));
        let good = Calibration {
            sure: (5, 5),
            guessing: (1, 4),
        };
        assert_eq!(
            good.note(),
            Some("When you're sure, you're almost always right.")
        );
        let modest = Calibration {
            sure: (1, 1),
            guessing: (3, 4),
        };
        assert!(modest.note().unwrap().contains("know more than you think"));
        assert_eq!(Calibration::default().note(), None);
        assert_eq!(Calibration::default().context(), None);
    }

    #[test]
    fn foundations_come_first() {
        let mut cs = Concepts::default();
        let now = 30 * DAY;
        cs.record("Four-stroke cycle", None, Some(CONFUSED), now - 2 * DAY);
        cs.record("Cam timing", None, Some(BACK_PARTIAL), now - DAY);
        cs.record("Firing order", None, Some(CONFUSED), now - DAY);
        cs.set_builds_on("Unknown", &["X".into()]);
        cs.set_builds_on("cam timing", &["four-stroke cycle".into(), "Valves".into()]);
        cs.set_builds_on("Cam timing", &["Crank".into()]);
        assert_eq!(
            cs.get("Cam timing").unwrap().builds_on,
            ["Crank", "four-stroke cycle", "Valves"],
            "newest first, merged"
        );
        assert_eq!(cs.needed_by("Four-stroke cycle"), ["Cam timing"]);
        let f = cs.foundations("Cam timing");
        assert_eq!(
            f[1],
            ("Four-stroke cycle".to_string(), Some(Status::Learning))
        );
        assert_eq!(f[0], ("Crank".to_string(), None));
        let line = cs.foundations_context("Cam timing");
        assert!(line.starts_with("“Cam timing” builds on: Crank (not taught yet); Four-stroke cycle (learning); Valves (not taught yet)."));
        assert_eq!(
            cs.foundations_context("Firing order"),
            "",
            "builds on nothing"
        );
        // Both unfinished; the foundation of a weak idea comes first even though older.
        let order: Vec<&str> = cs
            .to_revisit(now, 5)
            .iter()
            .map(|(c, _)| c.name.as_str())
            .collect();
        assert_eq!(order, ["Cam timing", "Four-stroke cycle", "Firing order"]);
        let (c, why) = cs.to_revisit(now, 5)[1];
        assert!(refresher_message_for(&cs, c, why).ends_with("“Cam timing” builds on it."));
    }

    #[test]
    fn groups_ideas_by_subject() {
        let mut cs = Concepts::default();
        cs.record("Four-stroke cycle", Some("engine"), None, 100);
        cs.record("Cam timing", Some("engine"), None, 0);
        cs.explained("Cam timing", 0);
        cs.record("Cam timing", Some("engine"), Some(RIGHT), 200);
        assert_eq!(cs.by_subject()[0].known(), 0, "landed is not yet known");
        cs.record("Cam timing", Some("engine"), Some(RIGHT), 200 + DAY);
        cs.record("Photosynthesis", Some("plants"), None, 2 * DAY);
        cs.record("Old idea", None, None, 50);
        assert!(!cs.set_subject("Unknown", "Physics"), "unknown idea");
        assert!(!cs.set_subject("Cam timing", "  "), "empty subject");
        assert!(cs.set_subject("cam timing", "engineering"));
        assert!(!cs.set_subject("Cam timing", "Engineering"), "no change");
        assert!(cs.set_subject("Photosynthesis", "biology"));
        // The four-stroke cycle has none of its own, but shares a chat with cam timing.
        let four = cs.get("Four-stroke cycle").unwrap();
        assert_eq!(four.subject, None);
        assert_eq!(cs.subject_of(four), Some("Engineering"));

        let groups = cs.by_subject();
        let names: Vec<Option<&str>> = groups.iter().map(|g| g.subject).collect();
        assert_eq!(names, [Some("Biology"), Some("Engineering"), None]);
        let engine: Vec<&str> = groups[1].concepts.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            engine,
            ["Cam timing", "Four-stroke cycle"],
            "solid before learning"
        );
        assert_eq!(groups[1].known(), 1);
        assert_eq!(cs.subjects(), ["Biology", "Engineering"]);
        assert!(cs
            .context(3 * DAY)
            .contains("Subjects so far (give a related idea's `subject` the same name): Biology; Engineering."));

        // Older concepts.json files have no subjects and still load.
        let old: Concept = serde_json::from_str(r#"{"name": "X", "first": 1, "last": 2}"#).unwrap();
        assert_eq!(old.subject, None);
    }
}
