//! Mnemo Quest: the game layer on top of the learning.
//!
//! Points (XP), levels, a daily streak with freeze days, three daily quests, badges and a
//! skill tree. Everything here rewards *learning*, never time spent or clicks:
//!
//! - XP comes only from answers the app or Claude marks (quick checks, recall, teach-back),
//!   from the learner's own memory-card reviews and palace walks, and from an idea moving
//!   up a status (landed, solid, mastered). Reading a lesson or pressing "I get it" earns
//!   nothing: that is how the learner took it, not a test of it.
//! - An answer from memory is worth more than one given under its explanation, and the
//!   most is a right answer a day later ([`crate::mastery::LATER`]): the same bar as proof
//!   of learning. Trying from memory and missing still earns a little, since retrieval
//!   helps even when it fails, but a lesson miss earns nothing.
//! - There is no leaderboard and nothing to buy: the research review warns that points as
//!   the main driver and comparisons with others can lower interest
//!   (`docs/research/notes/motivation_metacognition_and_differences.md`).
//!
//! The ledger is kept in `~/Mnemo/Learner/game.json`. On first load it is seeded from the
//! evidence already stored, so a learner's past work counts.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::mastery::{BackLevel, Concept, Concepts, Evidence, Status, LATER};
use crate::palace::DAY;

const FILE: &str = "game.json";
/// Awards kept for the Quest tab's "Recent" list and today's quests.
const KEEP_RECENT: usize = 200;
/// Days of finished quests kept.
const KEEP_QUEST_DAYS: usize = 14;

/// An answer on an idea out of sight this long is "from memory" (a review), as in
/// [`crate::rhythm::REVIEW_REST`].
pub const FROM_MEMORY: u64 = crate::rhythm::REVIEW_REST;

/// Freeze days banked at most.
pub const MAX_FREEZES: u32 = 2;
/// Practice days in a row that earn one freeze day.
pub const FREEZE_EVERY: u32 = 7;

/// XP for one finished daily quest.
pub const QUEST_XP: u64 = 20;

/// What an award was for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A quick check answered right under its lesson.
    Lesson,
    /// A quick check answered from memory (an hour or more after the idea was in sight).
    Review,
    /// Right from memory a day or more later, without help: proof of learning.
    Proof,
    /// Tried from memory but missed, or right with a hint or a guess.
    Effort,
    /// Explained back in their own words.
    TeachBack,
    /// Recalled at a wrap-up or a refresher.
    Recall,
    /// A memory card reviewed.
    Card,
    /// A memory palace walk.
    Walk,
    /// An idea moved up a status.
    Milestone,
    /// A daily quest finished.
    Quest,
}

/// One award of XP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Award {
    pub at: u64,
    pub xp: u64,
    pub kind: Kind,
    /// In the learner's words: "Answered “Camshaft” from memory a day later".
    pub why: String,
    /// The idea it was for, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept: Option<String>,
}

/// What the learner has earned.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub xp: u64,
    /// Days (see [`day_of`]) with any practice: an answer, a card, a walk.
    #[serde(default)]
    pub days: BTreeSet<i64>,
    /// The highest status each idea has reached (by lower-case name), so a milestone is
    /// paid once even if the idea slips and comes back.
    #[serde(default)]
    pub best: BTreeMap<String, u8>,
    /// Quests finished, by day.
    #[serde(default)]
    pub quests: BTreeMap<i64, Vec<Quest>>,
    /// The latest awards, oldest first.
    #[serde(default)]
    pub recent: Vec<Award>,
}

/// The day number of a time, with the learner's UTC offset in seconds, so a day ends at
/// their midnight.
pub fn day_of(at: u64, offset: i64) -> i64 {
    (at as i64 + offset).div_euclid(DAY as i64)
}

fn key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn rank(s: Status) -> u8 {
    match s {
        Status::Learning => 0,
        Status::Shaky => 1,
        Status::Landed => 2,
        Status::Solid => 3,
        Status::Mastered => 4,
    }
}

/// XP for one piece of evidence, given how long the idea had been out of sight.
pub fn award_for(evidence: Evidence, rested: u64, concept: &str) -> Option<(u64, Kind, String)> {
    let from_memory = rested >= FROM_MEMORY;
    match evidence {
        Evidence::Taught { .. } => None,
        Evidence::Check {
            right,
            guessed,
            helped,
            ..
        } => match (right, guessed || helped) {
            (true, false) if rested >= LATER => Some((
                30,
                Kind::Proof,
                format!("Right about “{concept}” a day later, from memory"),
            )),
            (true, false) if from_memory => Some((
                20,
                Kind::Review,
                format!("Right about “{concept}” from memory"),
            )),
            (true, false) => Some((10, Kind::Lesson, format!("Right about “{concept}”"))),
            (true, true) => Some((
                5,
                Kind::Effort,
                format!("Right about “{concept}” with a hint or a guess"),
            )),
            (false, _) if from_memory => {
                Some((3, Kind::Effort, format!("Tried “{concept}” from memory")))
            }
            (false, _) => None,
        },
        Evidence::TeachBack { level } => {
            let (xp, how) = match level {
                BackLevel::Solid => (25, "solidly"),
                BackLevel::Partial => (10, "partly"),
                BackLevel::NotYet => (3, "a first try"),
            };
            Some((
                xp,
                Kind::TeachBack,
                format!("Explained “{concept}” back: {how}"),
            ))
        }
        Evidence::Recall { level } => {
            let (xp, how) = match level {
                BackLevel::Solid => (20, "solidly"),
                BackLevel::Partial => (8, "partly"),
                BackLevel::NotYet => (2, "a first try"),
            };
            Some((xp, Kind::Recall, format!("Recalled “{concept}”: {how}")))
        }
    }
}

/// XP for an idea first reaching a status.
pub fn milestone_xp(s: Status) -> u64 {
    match s {
        Status::Landed => 15,
        Status::Solid => 50,
        Status::Mastered => 150,
        _ => 0,
    }
}

/// XP needed to reach `level` (level 1 needs none): 100, 300, 600, 1000…
pub fn level_floor(level: u32) -> u64 {
    let l = level.max(1) as u64;
    50 * l * (l - 1)
}

/// The level for an XP total.
pub fn level_of(xp: u64) -> u32 {
    let mut level = 1;
    while level_floor(level + 1) <= xp {
        level += 1;
    }
    level
}

const TITLES: [&str; 8] = [
    "Curious",
    "Explorer",
    "Apprentice",
    "Scholar",
    "Thinker",
    "Sage",
    "Master",
    "Polymath",
];

/// The name of a level.
pub fn title(level: u32) -> String {
    let i = level.max(1) as usize - 1;
    match TITLES.get(i) {
        Some(t) => t.to_string(),
        None => format!("Polymath {}", i + 2 - TITLES.len()),
    }
}

/// Where an XP total sits in its level: (level, XP into it, XP the level spans).
pub fn progress(xp: u64) -> (u32, u64, u64) {
    let level = level_of(xp);
    let floor = level_floor(level);
    (level, xp - floor, level_floor(level + 1) - floor)
}

/// The streak at a day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Streak {
    /// Practice days in the run (frozen days not counted).
    pub days: u32,
    /// Whether today already has practice.
    pub today: bool,
    /// Freeze days banked: each covers one missed day.
    pub freezes: u32,
    /// Freeze days used in this run.
    pub frozen: u32,
}

/// Works out the streak at `today` from the practice days. A run goes on across a missed
/// day while a freeze day is banked; one is earned every [`FREEZE_EVERY`] practice days,
/// up to [`MAX_FREEZES`]. Today without practice yet does not break it.
pub fn streak(days: &BTreeSet<i64>, today: i64) -> Streak {
    let mut s = Streak::default();
    let mut last: Option<i64> = None;
    for &d in days.range(..=today) {
        match last {
            None => s.days = 1,
            Some(l) => {
                let missed = (d - l - 1) as u32;
                if missed <= s.freezes {
                    s.freezes -= missed;
                    s.frozen += missed;
                    s.days += 1;
                } else {
                    s = Streak {
                        days: 1,
                        ..Streak::default()
                    };
                }
            }
        }
        if s.days % FREEZE_EVERY == 0 {
            s.freezes = (s.freezes + 1).min(MAX_FREEZES);
        }
        last = Some(d);
    }
    let Some(l) = last else {
        return Streak::default();
    };
    s.today = l == today;
    // Days missed before today (today itself is still open).
    let missed = (today - l - 1).max(0) as u32;
    if missed > s.freezes {
        return Streak::default();
    }
    s.freezes -= missed;
    s.frozen += missed;
    s
}

/// A daily quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quest {
    /// Answer three questions from memory (right or not).
    Review3,
    /// Explain an idea back, or recall one at a wrap-up.
    ExplainOne,
    /// Make an idea solid (or mastered).
    ProveOne,
    /// Land a new idea (when none is ready to prove).
    LandOne,
}

impl Quest {
    pub const ALL: [Quest; 4] = [
        Quest::Review3,
        Quest::ExplainOne,
        Quest::ProveOne,
        Quest::LandOne,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Quest::Review3 => "Answer 3 questions from memory",
            Quest::ExplainOne => "Explain an idea in your own words",
            Quest::ProveOne => "Make an idea solid",
            Quest::LandOne => "Land a new idea",
        }
    }

    /// How to do it, in the learner's words.
    pub fn how(self) -> &'static str {
        match self {
            Quest::Review3 => "Start a review, or ask for mixed practice (/practice).",
            Quest::ExplainOne => "Press Teach it back under a lesson, or Wrap up a chat.",
            Quest::ProveOne => "Answer a review on a landed idea you saw yesterday or before.",
            Quest::LandOne => "Learn something new and answer its quick check.",
        }
    }

    /// How many steps it takes.
    pub fn goal(self) -> usize {
        match self {
            Quest::Review3 => 3,
            _ => 1,
        }
    }

    /// Steps done from today's awards.
    fn done_in(self, today: &[&Award]) -> usize {
        let n = today
            .iter()
            .filter(|a| match self {
                Quest::Review3 => {
                    // A palace object recalled is an answer from memory too.
                    matches!(a.kind, Kind::Review | Kind::Proof | Kind::Walk)
                        || (a.kind == Kind::Effort && a.why.contains("from memory"))
                }
                Quest::ExplainOne => matches!(a.kind, Kind::TeachBack | Kind::Recall),
                Quest::ProveOne => {
                    a.kind == Kind::Milestone
                        && (a.why.ends_with("is now solid") || a.why.ends_with("is mastered"))
                }
                Quest::LandOne => a.kind == Kind::Milestone && a.why.ends_with("landed"),
            })
            .count();
        n.min(self.goal())
    }
}

/// Today's three quests: the third is proving an idea when one is ready (landed and
/// rested), else landing a new one.
pub fn todays_quests(concepts: &Concepts, now: u64) -> [Quest; 3] {
    let ready = concepts.concepts.values().any(|c| c.ready(now));
    [
        Quest::Review3,
        Quest::ExplainOne,
        if ready {
            Quest::ProveOne
        } else {
            Quest::LandOne
        },
    ]
}

/// One quest and how far along it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestState {
    pub quest: Quest,
    pub done: usize,
    pub finished: bool,
}

/// What happened when something was recorded: the awards and any level reached.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gain {
    pub awards: Vec<Award>,
    /// The new level, when the gain crossed into one.
    pub level_up: Option<u32>,
}

impl Gain {
    pub fn xp(&self) -> u64 {
        self.awards.iter().map(|a| a.xp).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.awards.is_empty()
    }
}

/// A badge: a one-off achievement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Badge {
    pub name: &'static str,
    pub how: &'static str,
    pub earned: bool,
}

impl Game {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the ledger, or seeds a new one from the evidence already stored.
    pub fn load(dir: &Path, concepts: &Concepts, offset: i64) -> Game {
        if Game::path(dir).exists() {
            crate::store::load_json(&Game::path(dir))
        } else {
            Game::seed(concepts, offset)
        }
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        std::fs::write(Game::path(dir), json)
    }

    /// A ledger worked out from the evidence already stored, as if each answer had been
    /// recorded when it happened (quests are not paid back).
    pub fn seed(concepts: &Concepts, offset: i64) -> Game {
        let mut g = Game::default();
        let mut events: Vec<(u64, &Concept, usize)> = Vec::new();
        for c in concepts.concepts.values() {
            for (i, s) in c.seen.iter().enumerate() {
                events.push((s.at, c, i));
            }
        }
        events.sort_by_key(|(at, c, i)| (*at, c.name.clone(), *i));
        for (at, c, i) in events {
            let mut upto = c.clone();
            upto.seen.truncate(i + 1);
            let s = c.seen[i];
            g.evidence(&c.name, s.evidence, s.rested, upto.status(), at, offset);
        }
        g
    }

    /// Records a marked answer on an idea: XP for it, a milestone if the idea reached a
    /// new status, and the day as a practice day. `status` is the idea's status after it.
    pub fn evidence(
        &mut self,
        concept: &str,
        evidence: Evidence,
        rested: u64,
        status: Status,
        now: u64,
        offset: i64,
    ) -> Gain {
        let before = level_of(self.xp);
        let mut awards = Vec::new();
        if let Some((xp, kind, why)) = award_for(evidence, rested, concept) {
            awards.push(Award {
                at: now,
                xp,
                kind,
                why,
                concept: Some(concept.to_string()),
            });
        }
        if !matches!(evidence, Evidence::Taught { .. }) {
            self.days.insert(day_of(now, offset));
        }
        let best = self.best.entry(key(concept)).or_insert(0);
        if rank(status) > *best && milestone_xp(status) > 0 {
            let why = match status {
                Status::Landed => format!("“{concept}” landed"),
                Status::Mastered => format!("“{concept}” is mastered"),
                _ => format!("“{concept}” is now solid"),
            };
            // Paying each status passed on the way (landed, then solid) would reward
            // the same answer twice: pay the one reached.
            *best = rank(status);
            awards.push(Award {
                at: now,
                xp: milestone_xp(status),
                kind: Kind::Milestone,
                why,
                concept: Some(concept.to_string()),
            });
        }
        self.finish(awards, before, offset)
    }

    /// Records memory cards reviewed (self-marked: practice, never evidence).
    pub fn cards(&mut self, n: usize, now: u64, offset: i64) -> Gain {
        if n == 0 {
            return Gain::default();
        }
        let before = level_of(self.xp);
        self.days.insert(day_of(now, offset));
        let award = Award {
            at: now,
            xp: 5 * n as u64,
            kind: Kind::Card,
            why: if n == 1 {
                "Reviewed a memory card".into()
            } else {
                format!("Reviewed {n} memory cards")
            },
            concept: None,
        };
        self.finish(vec![award], before, offset)
    }

    /// Records a memory palace walk: 5 XP an object remembered, 2 a half.
    pub fn walk(&mut self, remembered: usize, half: usize, now: u64, offset: i64) -> Gain {
        if remembered + half == 0 {
            return Gain::default();
        }
        let before = level_of(self.xp);
        self.days.insert(day_of(now, offset));
        let award = Award {
            at: now,
            xp: 5 * remembered as u64 + 2 * half as u64,
            kind: Kind::Walk,
            why: format!("Walked the memory palace: {remembered} remembered"),
            concept: None,
        };
        self.finish(vec![award], before, offset)
    }

    /// Adds awards, then pays any quest they finished.
    fn finish(&mut self, awards: Vec<Award>, before: u32, offset: i64) -> Gain {
        let mut all = Vec::new();
        for a in awards {
            self.push(a.clone());
            all.push(a);
        }
        if let Some(at) = all.last().map(|a| a.at) {
            all.extend(self.pay_quests(at, offset));
        }
        let after = level_of(self.xp);
        Gain {
            awards: all,
            level_up: (after > before).then_some(after),
        }
    }

    fn push(&mut self, a: Award) {
        self.xp += a.xp;
        self.recent.push(a);
        if self.recent.len() > KEEP_RECENT {
            self.recent.remove(0);
        }
    }

    /// Today's awards (the learner's day of `now`).
    pub fn today(&self, now: u64, offset: i64) -> Vec<&Award> {
        let day = day_of(now, offset);
        self.recent
            .iter()
            .filter(|a| day_of(a.at, offset) == day)
            .collect()
    }

    /// Pays the quests of `at`'s day that are finished and not yet paid. Any quest that
    /// can be finished that day counts, so the third quest switching from landing to
    /// proving during the day loses nothing.
    fn pay_quests(&mut self, at: u64, offset: i64) -> Vec<Award> {
        let day = day_of(at, offset);
        let done = self.quests.get(&day).cloned().unwrap_or_default();
        let paid: Vec<Quest> = {
            let today = self.today(at, offset);
            Quest::ALL
                .into_iter()
                .filter(|q| !done.contains(q) && q.done_in(&today) >= q.goal())
                .collect()
        };
        let mut out = Vec::new();
        for q in paid {
            self.quests.entry(day).or_default().push(q);
            let a = Award {
                at,
                xp: QUEST_XP,
                kind: Kind::Quest,
                why: format!("Quest done: {}", q.title()),
                concept: None,
            };
            self.push(a.clone());
            out.push(a);
        }
        while self.quests.len() > KEEP_QUEST_DAYS {
            let first = *self.quests.keys().next().expect("not empty");
            self.quests.remove(&first);
        }
        out
    }
}

impl Game {
    /// Today's quests and how far along each is.
    pub fn quest_states(&self, concepts: &Concepts, now: u64, offset: i64) -> Vec<QuestState> {
        let today = self.today(now, offset);
        let paid = self
            .quests
            .get(&day_of(now, offset))
            .cloned()
            .unwrap_or_default();
        let mut quests = todays_quests(concepts, now);
        // The third quest stays the one already finished today, even once nothing is
        // left to prove (or something has become ready).
        if let Some(q) = [Quest::ProveOne, Quest::LandOne]
            .into_iter()
            .find(|q| paid.contains(q))
        {
            quests[2] = q;
        }
        quests
            .into_iter()
            .map(|quest| {
                let done = quest.done_in(&today);
                QuestState {
                    quest,
                    done,
                    finished: paid.contains(&quest) || done >= quest.goal(),
                }
            })
            .collect()
    }

    /// XP earned today.
    pub fn xp_today(&self, now: u64, offset: i64) -> u64 {
        self.today(now, offset).iter().map(|a| a.xp).sum()
    }

    /// Every badge, earned or not. Each marks learning (proof, explaining, coming back),
    /// never time spent.
    pub fn badges(&self, concepts: &Concepts, now: u64, offset: i64) -> Vec<Badge> {
        let counts = concepts.counts();
        let at_least = |s: Status| -> usize {
            counts
                .iter()
                .filter(|(k, _)| **k >= s)
                .map(|(_, n)| *n)
                .sum()
        };
        let ever = |s: Status| self.best.values().filter(|b| **b >= rank(s)).count();
        let longest = longest_run(&self.days);
        let solid_backs = self
            .recent
            .iter()
            .filter(|a| a.kind == Kind::TeachBack && a.why.ends_with("solidly"))
            .count();
        let quest_days = self.quests.values().filter(|q| q.len() >= 3).count();
        let _ = (now, offset);
        vec![
            Badge {
                name: "First spark",
                how: "Get a quick check right.",
                earned: self
                    .recent
                    .iter()
                    .any(|a| matches!(a.kind, Kind::Lesson | Kind::Review | Kind::Proof))
                    || ever(Status::Landed) > 0,
            },
            Badge {
                name: "It stuck",
                how: "Make an idea solid: right a day later, from memory.",
                earned: ever(Status::Solid) > 0,
            },
            Badge {
                name: "Teacher",
                how: "Explain three ideas back solidly.",
                earned: solid_backs >= 3,
            },
            Badge {
                name: "Hat trick",
                how: "Finish all three quests in one day.",
                earned: quest_days > 0,
            },
            Badge {
                name: "Week of practice",
                how: "Keep a 7-day streak.",
                earned: longest >= 7,
            },
            Badge {
                name: "Five solid",
                how: "Have five ideas solid or better.",
                earned: at_least(Status::Solid) >= 5,
            },
            Badge {
                name: "Master",
                how: "Master an idea: three days right and explained back.",
                earned: ever(Status::Mastered) > 0,
            },
            Badge {
                name: "Month of practice",
                how: "Keep a 30-day streak.",
                earned: longest >= 30,
            },
        ]
    }
}

/// The longest streak ever, with freeze days as in [`streak`].
pub fn longest_run(days: &BTreeSet<i64>) -> u32 {
    days.iter()
        .map(|&d| streak(days, d).days)
        .max()
        .unwrap_or(0)
}

/// One idea in the skill tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub name: String,
    /// `None` for a foundation not taught yet.
    pub status: Option<Status>,
    /// Not landed yet, and some foundation is not landed either: worth learning that
    /// first.
    pub locked: bool,
    /// Its foundations, as named.
    pub needs: Vec<String>,
}

/// One subject's skill tree: tiers of ideas, each resting on ideas in tiers before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    pub subject: Option<String>,
    pub tiers: Vec<Vec<Node>>,
}

impl Branch {
    /// Ideas solid or better, and ideas in all.
    pub fn known(&self) -> (usize, usize) {
        let all = self.tiers.iter().flatten();
        let n = all.clone().count();
        let solid = all
            .filter(|n| n.status.is_some_and(|s| s >= Status::Solid))
            .count();
        (solid, n)
    }
}

/// The skill tree: per subject, the ideas taught and the foundations they name, in tiers
/// by how many foundations lie under them.
pub fn tree(concepts: &Concepts) -> Vec<Branch> {
    let mut out = Vec::new();
    for g in concepts.by_subject() {
        let mut nodes: BTreeMap<String, Node> = BTreeMap::new();
        for c in &g.concepts {
            nodes.insert(
                key(&c.name),
                Node {
                    name: c.name.clone(),
                    status: Some(c.status()),
                    locked: false,
                    needs: c.builds_on.clone(),
                },
            );
        }
        // Foundations named but taught nowhere show as not taught yet; ones taught in
        // another subject show with their status.
        for c in &g.concepts {
            for f in &c.builds_on {
                nodes.entry(key(f)).or_insert_with(|| Node {
                    name: f.clone(),
                    status: concepts.get(f).map(Concept::status),
                    locked: false,
                    needs: Vec::new(),
                });
            }
        }
        let status_of = |k: &str| nodes.get(k).and_then(|n| n.status);
        let locked: BTreeMap<String, bool> = nodes
            .iter()
            .map(|(k, n)| {
                // An idea that has landed is open, whatever lies under it.
                let l = n.status.is_some_and(|s| s < Status::Landed)
                    && n.needs
                        .iter()
                        .any(|f| status_of(&key(f)).is_none_or(|s| s < Status::Landed));
                (k.clone(), l)
            })
            .collect();
        // Tier: the longest chain of foundations under an idea (cycles cut).
        fn depth(
            k: &str,
            nodes: &BTreeMap<String, Node>,
            memo: &mut BTreeMap<String, usize>,
            path: &mut Vec<String>,
        ) -> usize {
            if let Some(&d) = memo.get(k) {
                return d;
            }
            if path.iter().any(|p| p == k) {
                return 0;
            }
            path.push(k.to_string());
            let d = nodes.get(k).map_or(0, |n| {
                n.needs
                    .iter()
                    .map(|f| depth(&key(f), nodes, memo, path) + 1)
                    .max()
                    .unwrap_or(0)
            });
            path.pop();
            memo.insert(k.to_string(), d);
            d
        }
        let mut memo = BTreeMap::new();
        let mut tiers: Vec<Vec<Node>> = Vec::new();
        for (k, n) in &nodes {
            let d = depth(k, &nodes, &mut memo, &mut Vec::new());
            if tiers.len() <= d {
                tiers.resize(d + 1, Vec::new());
            }
            let mut n = n.clone();
            n.locked = locked[k];
            tiers[d].push(n);
        }
        out.push(Branch {
            subject: g.subject.map(str::to_string),
            tiers,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3600;

    fn check(right: bool) -> Evidence {
        Evidence::Check {
            right,
            guessed: false,
            helped: false,
            sure: false,
        }
    }

    #[test]
    fn answers_from_memory_earn_more_and_reading_earns_nothing() {
        let taught = Evidence::Taught {
            signal: crate::mastery::TakenAs::Understood,
        };
        assert_eq!(award_for(taught, 0, "x"), None);
        assert_eq!(award_for(check(true), 60, "x").unwrap().0, 10);
        assert_eq!(award_for(check(true), 2 * H, "x").unwrap().0, 20);
        let proof = award_for(check(true), LATER, "x").unwrap();
        assert_eq!((proof.0, proof.1), (30, Kind::Proof));
        let hinted = Evidence::Check {
            right: true,
            guessed: false,
            helped: true,
            sure: false,
        };
        assert_eq!(award_for(hinted, LATER, "x").unwrap().0, 5);
        // A miss from memory is still retrieval practice; a miss in the lesson is not.
        assert_eq!(award_for(check(false), 2 * H, "x").unwrap().0, 3);
        assert_eq!(award_for(check(false), 60, "x"), None);
    }

    #[test]
    fn levels_climb_by_growing_steps() {
        assert_eq!(level_of(0), 1);
        assert_eq!(level_of(99), 1);
        assert_eq!(level_of(100), 2);
        assert_eq!(level_of(300), 3);
        assert_eq!(level_of(599), 3);
        assert_eq!(progress(350), (3, 50, 300));
        assert_eq!(title(1), "Curious");
        assert_eq!(title(8), "Polymath");
        assert_eq!(title(10), "Polymath 3");
    }

    #[test]
    fn a_streak_survives_a_missed_day_only_with_a_freeze() {
        let days = |v: &[i64]| v.iter().copied().collect::<BTreeSet<i64>>();
        assert_eq!(streak(&days(&[]), 10), Streak::default());
        // Yesterday and the day before: alive, today still open.
        let s = streak(&days(&[8, 9]), 10);
        assert_eq!((s.days, s.today), (2, false));
        // Missed yesterday with no freeze banked: gone.
        assert_eq!(streak(&days(&[7, 8]), 10).days, 0);
        // Seven days earn a freeze, which covers one missed day.
        let s = streak(&days(&[1, 2, 3, 4, 5, 6, 7, 9, 10]), 10);
        assert_eq!((s.days, s.today, s.frozen, s.freezes), (9, true, 1, 0));
        // Two missed days with one freeze: a new run.
        assert_eq!(streak(&days(&[1, 2, 3, 4, 5, 6, 7, 10]), 10).days, 1);
        assert_eq!(longest_run(&days(&[1, 2, 3, 4, 5, 6, 7, 10])), 7);
    }

    #[test]
    fn milestones_are_paid_once_and_quests_finish() {
        let mut g = Game::default();
        let now = 100 * DAY;
        let gain = g.evidence("Camshaft", check(true), 60, Status::Landed, now, 0);
        assert_eq!(gain.xp(), 10 + 15 + QUEST_XP, "{gain:?}"); // right, landed, quest
        assert!(gain
            .awards
            .iter()
            .any(|a| a.why == "Quest done: Land a new idea"));
        // Slipping and landing again pays no second milestone.
        g.evidence("Camshaft", check(false), 60, Status::Shaky, now + 1, 0);
        let again = g.evidence("Camshaft", check(true), 60, Status::Landed, now + 2, 0);
        assert_eq!(again.xp(), 10);
        // Three answers from memory finish the review quest; the third is a proof.
        g.evidence("Valve", check(false), 2 * H, Status::Shaky, now + 3, 0);
        g.evidence("Valve", check(true), 2 * H, Status::Landed, now + 4, 0);
        let third = g.evidence("Camshaft", check(true), LATER, Status::Solid, now + 5, 0);
        let whys: Vec<&str> = third.awards.iter().map(|a| a.why.as_str()).collect();
        assert!(whys.contains(&"“Camshaft” is now solid"), "{whys:?}");
        assert!(whys.contains(&"Quest done: Answer 3 questions from memory"));
        assert!(whys.contains(&"Quest done: Make an idea solid"));
        assert_eq!(g.days, [100].into_iter().collect());
        // Nothing is ready to prove any more, but the finished quest still shows.
        let shown = g.quest_states(&Concepts::default(), now + 6, 0);
        assert!(shown[0].finished && !shown[1].finished, "{shown:?}");
        assert!(shown[2].quest == Quest::ProveOne && shown[2].finished);
        assert_eq!(g.quests[&100].len(), 3);
    }

    #[test]
    fn level_up_is_reported() {
        let mut g = Game {
            xp: 95,
            ..Game::default()
        };
        let gain = g.cards(2, 50 * DAY, 0);
        assert_eq!(gain.level_up, Some(2));
        assert_eq!(g.xp, 105);
    }

    #[test]
    fn seeding_replays_stored_evidence() {
        let mut cs = Concepts::default();
        let t = 10 * DAY;
        cs.record("Gears", Some("c"), Some(check(true)), t);
        cs.record("Gears", Some("c"), Some(check(true)), t + DAY);
        let g = Game::seed(&cs, 0);
        // 10 + landed 15 + quest (land), then proof 30 + solid 50 + quest (prove).
        assert_eq!(
            g.xp,
            10 + 15 + QUEST_XP + 30 + 50 + QUEST_XP,
            "{:?}",
            g.recent
        );
        assert_eq!(g.days.len(), 2);
        assert_eq!(g.best["gears"], 3);
    }

    #[test]
    fn days_end_at_the_learners_midnight() {
        // 23:30 UTC is 20:30 in UTC-3, the same day; 02:00 UTC the next day is still
        // 23:00 the day before there.
        let d = 100 * DAY;
        assert_eq!(
            day_of(d - 1800, -3 * H as i64),
            day_of(d + 2 * H, -3 * H as i64)
        );
        assert_ne!(day_of(d - 1800, 0), day_of(d + 2 * H, 0));
    }

    #[test]
    fn the_tree_puts_foundations_first_and_locks_what_rests_on_gaps() {
        let mut cs = Concepts::default();
        cs.record("Torque", Some("c"), Some(check(true)), 100);
        cs.record("Gear ratio", Some("c"), Some(check(true)), 200);
        cs.set_builds_on("Gear ratio", &["Torque".into()]);
        cs.record("Gearbox", Some("c"), None, 300);
        cs.set_builds_on("Gearbox", &["Gear ratio".into(), "Clutch".into()]);
        let t = tree(&cs);
        assert_eq!(t.len(), 1);
        let names: Vec<Vec<&str>> = t[0]
            .tiers
            .iter()
            .map(|tier| tier.iter().map(|n| n.name.as_str()).collect())
            .collect();
        assert_eq!(
            names,
            vec![
                vec!["Clutch", "Torque"],
                vec!["Gear ratio"],
                vec!["Gearbox"]
            ]
        );
        let gearbox = &t[0].tiers[2][0];
        assert!(gearbox.locked, "Clutch is not taught yet");
        assert!(!t[0].tiers[1][0].locked);
        assert_eq!(t[0].tiers[0][0].status, None);
    }

    #[test]
    fn badges_follow_learning() {
        let mut cs = Concepts::default();
        cs.record("Gears", Some("c"), Some(check(true)), 10 * DAY);
        cs.record("Gears", Some("c"), Some(check(true)), 11 * DAY);
        let g = Game::seed(&cs, 0);
        let b = g.badges(&cs, 11 * DAY, 0);
        let earned: Vec<&str> = b.iter().filter(|b| b.earned).map(|b| b.name).collect();
        assert_eq!(earned, vec!["First spark", "It stuck"]);
    }
}
