//! Quick checks come back later. Every quick check the learner answers in a lesson is kept
//! in a deck (`~/Mnemo/Learner/checks.json`) and asked again on the same review ladder as
//! the memory palace (1, 3, 7, 14… days while it keeps being right). A miss brings it back
//! an hour later, long enough that answering is remembering, not repeating. Reviews need
//! no AI: each card keeps its options, the right one and why, or, for a fill-in-the-blank
//! check, its sentence, accepted answers and why (graded by [`Blank::grade`]).
//!
//! Memory cards ([`crate::flash`]) live in the same deck: the learner's own and the ones
//! Claude makes while teaching. They wait there unanswered until their first review, and
//! the learner marks their own answer.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::blank::Blank;
use crate::flash::Flash;
use crate::order::Order;
use crate::palace::{Grade, Recall};
use crate::quiz::Quiz;

const FILE: &str = "checks.json";

/// How long after a miss a check comes back (seconds).
pub const RETRY_AFTER: u64 = 60 * 60;

/// Most checks in one review.
pub const REVIEW_LIMIT: usize = 10;

/// How a check was answered, for its place on the review ladder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Right, unaided: up one step.
    Right,
    /// Right after a hint (a ruled-out option, a first letter, a given first step): back
    /// after the same wait, without moving up, since help makes it a weaker sign.
    Helped,
    /// Not right: back in an hour.
    Missed,
}

impl Outcome {
    pub fn of(right: bool, helped: bool) -> Self {
        match (right, helped) {
            (false, _) => Outcome::Missed,
            (true, true) => Outcome::Helped,
            (true, false) => Outcome::Right,
        }
    }
}

/// What a card asks. Stored as a `"quiz"`, `"blank"`, `"order"` or `"card"` key on the card,
/// so decks saved before the newer kinds existed load unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Check {
    #[serde(rename = "quiz")]
    Choice(Quiz),
    #[serde(rename = "blank")]
    Blank(Blank),
    #[serde(rename = "order")]
    Order(Order),
    /// A memory card: front and back, marked by the learner.
    #[serde(rename = "card")]
    Flash(Flash),
}

impl Card {
    /// Whether reviews ask it: not taken out as possibly wrong.
    pub fn asked_in_reviews(&self) -> bool {
        self.flagged.is_none()
    }

    /// What a review asks: once a multiple-choice question has been answered right, one
    /// of its other versions if it has any ([`Quiz::fresh`]), so the answer can't come
    /// from remembering the question. The flag says whether it is such a version.
    pub fn asked(&self) -> (Check, bool) {
        match &self.check {
            Check::Choice(q) => match q.fresh(self.recall.remembered) {
                Some(v) => (Check::Choice(v.clone()), true),
                None => (self.check.clone(), false),
            },
            _ => (self.check.clone(), false),
        }
    }
}

impl Check {
    /// The question, or the blank's sentence: what makes two checks the same one.
    pub fn question(&self) -> &str {
        match self {
            Check::Choice(q) => &q.question,
            Check::Blank(b) => &b.prompt,
            Check::Order(o) => &o.prompt,
            Check::Flash(f) => &f.front,
        }
    }

    pub fn is_flash(&self) -> bool {
        matches!(self, Check::Flash(_))
    }
}

/// What is due, in words: "2 quick checks", "1 memory card", or "2 quick checks and 1
/// memory card". Empty when nothing is.
pub fn due_words(checks: usize, cards: usize) -> String {
    let count = |n: usize, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    match (checks, cards) {
        (0, 0) => String::new(),
        (n, 0) => count(n, "quick check"),
        (0, n) => count(n, "memory card"),
        (a, b) => format!(
            "{} and {}",
            count(a, "quick check"),
            count(b, "memory card")
        ),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    #[serde(flatten)]
    pub check: Check,
    /// The chat the check came from, to open its lesson.
    #[serde(default)]
    pub chat: Option<String>,
    /// The idea it checks, from the lesson's teaching note.
    #[serde(default)]
    pub concept: String,
    /// When it was first answered (seconds since the epoch).
    pub added: u64,
    #[serde(default)]
    pub recall: Recall,
    /// Why it was taken out of reviews ("Reported by you", or Claude answered it
    /// differently without the key); `None` while it is asked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flagged: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    #[serde(default)]
    pub cards: Vec<Card>,
}

impl Deck {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the deck in `dir`; a missing or unreadable file gives an empty one.
    pub fn load(dir: &Path) -> Deck {
        crate::store::load_json(&Self::path(dir))
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    /// Keeps a check answered in a lesson, counting that answer as its first review. The
    /// same question asked again updates its card (keeping its history). Returns its index.
    pub fn add(
        &mut self,
        check: Check,
        chat: Option<String>,
        concept: &str,
        outcome: Outcome,
        now: u64,
    ) -> usize {
        let i = match self
            .cards
            .iter()
            .position(|c| c.check.question().eq_ignore_ascii_case(check.question()))
        {
            Some(i) => {
                let c = &mut self.cards[i];
                // The same question asked again without other versions keeps the ones it had.
                let kept = match (&mut c.check, &check) {
                    (Check::Choice(old), Check::Choice(new)) if new.variants.is_empty() => {
                        std::mem::take(&mut old.variants)
                    }
                    _ => Vec::new(),
                };
                c.check = check;
                if let (Check::Choice(q), false) = (&mut c.check, kept.is_empty()) {
                    q.variants = kept;
                }
                c.chat = chat.or(c.chat.take());
                if !concept.is_empty() {
                    c.concept = concept.to_string();
                }
                i
            }
            None => {
                self.cards.push(Card {
                    check,
                    chat,
                    concept: concept.to_string(),
                    added: now,
                    recall: Recall::default(),
                    flagged: None,
                });
                self.cards.len() - 1
            }
        };
        self.record(i, outcome, now);
        i
    }

    /// Keeps a memory card that has not been answered yet, first due at `due`. Returns its
    /// index, or `None` when a card with the same front is already kept (it is left as it
    /// is, history and all).
    pub fn add_card(
        &mut self,
        card: Flash,
        chat: Option<String>,
        concept: &str,
        due: u64,
        now: u64,
    ) -> Option<usize> {
        if self.find(&card.front).is_some() {
            return None;
        }
        self.cards.push(Card {
            check: Check::Flash(card),
            chat,
            concept: concept.to_string(),
            added: now,
            recall: Recall {
                due,
                ..Recall::default()
            },
            flagged: None,
        });
        Some(self.cards.len() - 1)
    }

    /// Rewrites memory card `i`, keeping its review history. Refused (`false`) when `i`
    /// is not a memory card or another card already has that front.
    pub fn edit_card(&mut self, i: usize, card: Flash) -> bool {
        if self.find(&card.front).is_some_and(|k| k != i) {
            return false;
        }
        match self.cards.get_mut(i) {
            Some(Card {
                check: Check::Flash(old),
                ..
            }) => {
                // Who made a card doesn't change when it is reworded.
                let mine = old.mine;
                *old = Flash { mine, ..card };
                true
            }
            _ => false,
        }
    }

    /// Removes memory card `i` for good.
    pub fn remove_card(&mut self, i: usize) -> bool {
        let found = self.cards.get(i).is_some_and(|c| c.check.is_flash());
        if found {
            self.cards.remove(i);
        }
        found
    }

    /// The memory cards, as deck indices, newest first.
    pub fn flash_cards(&self) -> Vec<usize> {
        let mut all: Vec<usize> = (0..self.cards.len())
            .filter(|&i| self.cards[i].check.is_flash())
            .collect();
        all.reverse();
        all
    }

    /// Whether memory card `i` is the learner's own: written by them or kept as theirs.
    /// A card from before this was recorded is theirs when it came from no chat.
    pub fn is_mine(&self, i: usize) -> bool {
        match self.cards.get(i) {
            Some(Card {
                check: Check::Flash(f),
                chat,
                ..
            }) => f.mine || chat.is_none(),
            _ => false,
        }
    }

    /// Keeps generated card `i` as the learner's own. `false` when it already was.
    pub fn keep_as_mine(&mut self, i: usize) -> bool {
        if self.is_mine(i) {
            return false;
        }
        match self.cards.get_mut(i).map(|c| &mut c.check) {
            Some(Check::Flash(f)) => {
                f.mine = true;
                true
            }
            _ => false,
        }
    }

    /// The pack memory card `i` is kept in ("" for none, and for anything else).
    pub fn pack_of(&self, i: usize) -> &str {
        match self.cards.get(i).map(|c| &c.check) {
            Some(Check::Flash(f)) => &f.pack,
            _ => "",
        }
    }

    /// The packs memory cards are kept in, by name (each as first spelt).
    pub fn packs(&self) -> Vec<String> {
        let mut packs: Vec<String> = Vec::new();
        for i in 0..self.cards.len() {
            let pack = self.pack_of(i);
            if !pack.is_empty() && !packs.iter().any(|p| crate::flash::same_pack(p, pack)) {
                packs.push(pack.to_string());
            }
        }
        packs.sort_by_key(|p| p.to_lowercase());
        packs
    }

    /// The memory cards in `pack` ("" for the ones in none), newest first.
    pub fn in_pack(&self, pack: &str) -> Vec<usize> {
        self.flash_cards()
            .into_iter()
            .filter(|&i| crate::flash::same_pack(self.pack_of(i), pack))
            .collect()
    }

    /// The cards for a review of one pack: its `limit` most overdue cards, mixed like
    /// [`Self::due`].
    pub fn due_in_pack(&self, pack: &str, now: u64, limit: usize) -> Vec<usize> {
        let mut due: Vec<usize> = self
            .in_pack(pack)
            .into_iter()
            .filter(|&i| self.cards[i].asked_in_reviews() && self.cards[i].recall.is_due(now))
            .collect();
        due.sort_by_key(|&i| self.cards[i].recall.due);
        due.truncate(limit);
        self.interleave(due)
    }

    /// How many quick checks and how many memory cards are due.
    pub fn due_kinds(&self, now: u64) -> (usize, usize) {
        let due = self
            .cards
            .iter()
            .filter(|c| c.asked_in_reviews() && c.recall.is_due(now));
        let cards = due.clone().filter(|c| c.check.is_flash()).count();
        (due.count() - cards, cards)
    }

    /// Records an answer: right moves it up the ladder, right with help brings it back after
    /// the same wait without moving up, a miss brings it back in [`RETRY_AFTER`].
    pub fn record(&mut self, i: usize, outcome: Outcome, now: u64) {
        let Some(c) = self.cards.get_mut(i) else {
            return;
        };
        match outcome {
            Outcome::Right => c.recall.record(Grade::Remembered, now),
            Outcome::Helped => c.recall.record(Grade::Half, now),
            Outcome::Missed => {
                c.recall.record(Grade::Missed, now);
                c.recall.due = now + RETRY_AFTER;
            }
        }
    }

    /// The cards for a review: the `limit` most overdue, mixed so that checks on the same
    /// idea are spread apart (see `interleave`).
    pub fn due(&self, now: u64, limit: usize) -> Vec<usize> {
        let mut due: Vec<usize> = (0..self.cards.len())
            .filter(|&i| self.cards[i].asked_in_reviews() && self.cards[i].recall.is_due(now))
            .collect();
        due.sort_by_key(|&i| self.cards[i].recall.due);
        due.truncate(limit);
        self.interleave(due)
    }

    /// How many different ideas the next review's cards come from.
    pub fn due_ideas(&self, now: u64, limit: usize) -> usize {
        let mut keys: Vec<String> = self
            .due(now, limit)
            .into_iter()
            .map(|i| self.idea(i))
            .collect();
        keys.sort();
        keys.dedup();
        keys.len()
    }

    /// The idea a card checks, as a key: its concept without case or extra spaces (as
    /// concepts are matched), or the card itself when it has none.
    fn idea(&self, i: usize) -> String {
        let concept = idea_key(&self.cards[i].concept);
        if concept.is_empty() {
            format!("\u{0}{i}")
        } else {
            concept
        }
    }

    /// Whether a card checks `concept`: the idea will come back in a review by itself.
    pub fn covers(&self, concept: &str) -> bool {
        let key = idea_key(concept);
        !key.is_empty()
            && self
                .cards
                .iter()
                .any(|c| c.asked_in_reviews() && idea_key(&c.concept) == key)
    }

    /// Orders review cards (given most overdue first) so that two checks on the same idea
    /// never come one after the other while another idea is left. A check straight after
    /// one on the same idea is answered from what was just seen, not from memory; switching
    /// between ideas (interleaving) keeps each recall effortful and helps tell similar
    /// ideas apart. The idea with the most cards left goes next (so none is left bunched
    /// at the end), the most overdue first on a tie; within an idea the order is kept.
    fn interleave(&self, cards: Vec<usize>) -> Vec<usize> {
        let mut groups: Vec<(String, std::collections::VecDeque<usize>)> = Vec::new();
        for i in cards {
            let key = self.idea(i);
            match groups.iter_mut().find(|(k, _)| *k == key) {
                Some((_, q)) => q.push_back(i),
                None => groups.push((key, [i].into())),
            }
        }
        let mut order = Vec::new();
        let mut last = None;
        loop {
            let left: Vec<usize> = (0..groups.len())
                .filter(|&g| !groups[g].1.is_empty())
                .collect();
            let others: Vec<usize> = left.iter().copied().filter(|&g| Some(g) != last).collect();
            let pool = if others.is_empty() { left } else { others };
            let Some(g) = pool.into_iter().min_by_key(|&g| {
                let q = &groups[g].1;
                (std::cmp::Reverse(q.len()), self.cards[q[0]].recall.due, g)
            }) else {
                break;
            };
            order.extend(groups[g].1.pop_front());
            last = Some(g);
        }
        order
    }

    pub fn due_count(&self, now: u64) -> usize {
        self.cards
            .iter()
            .filter(|c| c.asked_in_reviews() && c.recall.is_due(now))
            .count()
    }

    /// The card asking `question` (as cards are matched: without case).
    pub fn find(&self, question: &str) -> Option<usize> {
        self.cards
            .iter()
            .position(|c| c.check.question().eq_ignore_ascii_case(question))
    }

    /// Takes a card out of reviews, saying why. Its history is kept.
    pub fn flag(&mut self, i: usize, why: &str) {
        if let Some(c) = self.cards.get_mut(i) {
            c.flagged = Some(why.to_string());
        }
    }

    /// Whether a card will come due after `now` (so a due count needs refreshing as time
    /// passes).
    pub fn due_later(&self, now: u64) -> bool {
        self.cards
            .iter()
            .any(|c| c.asked_in_reviews() && !c.recall.is_due(now))
    }
}

/// A concept name as ideas are matched: without case or extra spaces.
fn idea_key(concept: &str) -> String {
    concept
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palace::DAY;
    use crate::quiz::Choice;

    fn quiz(q: &str) -> Check {
        Check::Choice(Quiz {
            question: q.into(),
            options: vec![
                Choice {
                    text: "Yes".into(),
                    why: "Right.".into(),
                },
                Choice {
                    text: "No".into(),
                    why: "A mix-up.".into(),
                },
            ],
            answer: 0,
            variants: Vec::new(),
        })
    }

    #[test]
    fn a_review_asks_another_version_once_the_question_went_right() {
        let version = |q: &str| match quiz(q) {
            Check::Choice(q) => q,
            _ => unreachable!(),
        };
        let mut with = version("Q?");
        with.variants = vec![version("Same idea, new case?")];
        let mut d = Deck::default();
        // Missed in the lesson: the review asks the question itself.
        let i = d.add(
            Check::Choice(with.clone()),
            None,
            "Idea",
            Outcome::Missed,
            10,
        );
        assert_eq!(d.cards[i].asked(), (Check::Choice(with.clone()), false));
        // Got right: next time the other version, then the question itself again.
        d.record(i, Outcome::Right, 20);
        let (asked, fresh) = d.cards[i].asked();
        assert!(fresh);
        assert_eq!(asked.question(), "Same idea, new case?");
        // A right answer after a hint doesn't move it on: the same version comes back.
        d.record(i, Outcome::Helped, 30);
        assert!(d.cards[i].asked().1);
        d.record(i, Outcome::Right, 40);
        assert_eq!(d.cards[i].asked(), (Check::Choice(with.clone()), false));
        // The same question asked again in a lesson without versions keeps the ones it had.
        let j = d.add(quiz("q?"), None, "Idea", Outcome::Right, 50);
        assert_eq!((i, d.cards.len()), (j, 1));
        assert!(matches!(&d.cards[i].check, Check::Choice(q) if q.variants.len() == 1));
    }

    #[test]
    fn a_flagged_check_leaves_reviews() {
        let mut d = Deck::default();
        let i = d.add(quiz("Q?"), None, "Idea", Outcome::Missed, 10);
        let now = 10 + RETRY_AFTER;
        assert_eq!((d.due_count(now), d.due(now, 10).len()), (1, 1));
        assert!(d.covers("idea"));
        assert_eq!(d.find("q?"), Some(i));
        d.flag(i, "Reported by you");
        assert_eq!((d.due_count(now), d.due(now, 10).len()), (0, 0));
        assert!(!d.covers("Idea") && !d.due_later(0));
        // Kept, with its reason, through a save.
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("Reported by you"));
        assert_eq!(serde_json::from_str::<Deck>(&json).unwrap(), d);
    }

    #[test]
    fn checks_come_back_on_the_ladder() {
        let now = 1_000_000;
        let mut d = Deck::default();
        let a = d.add(
            quiz("A?"),
            Some("chat1".into()),
            "Idea A",
            Outcome::Right,
            now,
        );
        let b = d.add(quiz("B?"), None, "Idea B", Outcome::Missed, now);
        // Right: back in a day. Missed: back in an hour.
        assert_eq!(d.cards[a].recall.due, now + DAY);
        assert_eq!(d.cards[b].recall.due, now + RETRY_AFTER);
        assert!(d.due(now, 10).is_empty());
        assert!(d.due_later(now));
        assert_eq!(d.due(now + RETRY_AFTER, 10), [b]);
        assert_eq!(d.due_count(now + DAY), 2);
        assert!(!d.due_later(now + DAY), "nothing left to come due");
        assert_eq!(d.due(now + DAY, 10), [b, a], "most overdue first");
        assert_eq!(d.due(now + DAY, 1), [b]);
        // Right again: the next step (3 days).
        d.record(a, Outcome::Right, now + DAY);
        assert_eq!(d.cards[a].recall.due, now + DAY + 3 * DAY);
        // The same question again updates its card and keeps its history.
        let again = d.add(quiz("a?"), None, "", Outcome::Right, now + 2 * DAY);
        assert_eq!(again, a);
        assert_eq!(d.cards.len(), 2);
        assert_eq!(d.cards[a].recall.tries, 3);
        assert_eq!(d.cards[a].chat.as_deref(), Some("chat1"));
        assert_eq!(d.cards[a].concept, "Idea A");
    }

    #[test]
    fn reviews_mix_ideas() {
        let now = 1_000_000;
        let mut d = Deck::default();
        // Three checks on idea A, one on B and one on C, all missed in turn.
        let a1 = d.add(quiz("A1?"), None, "Idea A", Outcome::Missed, now);
        let a2 = d.add(quiz("A2?"), None, "idea  a", Outcome::Missed, now + 1);
        let a3 = d.add(quiz("A3?"), None, "Idea A", Outcome::Missed, now + 2);
        let b = d.add(quiz("B?"), None, "Idea B", Outcome::Missed, now + 3);
        let c = d.add(quiz("C?"), None, "Idea C", Outcome::Missed, now + 4);
        let later = now + 2 * RETRY_AFTER;
        // Never A twice in a row while B or C is left; A first, as it has most left.
        assert_eq!(d.due(later, 10), [a1, b, a2, c, a3]);
        assert_eq!(d.due_ideas(later, 10), 3);
        // The limit still takes the most overdue cards, then mixes them.
        assert_eq!(d.due(later, 3), [a1, a2, a3]);
        assert_eq!(d.due_ideas(later, 3), 1);
        // Two ideas with two cards each alternate; checks with no concept are their own.
        let mut e = Deck::default();
        let x1 = e.add(quiz("X1?"), None, "X", Outcome::Missed, now);
        let x2 = e.add(quiz("X2?"), None, "X", Outcome::Missed, now + 1);
        let y1 = e.add(quiz("Y1?"), None, "Y", Outcome::Missed, now + 2);
        let y2 = e.add(quiz("Y2?"), None, "Y", Outcome::Missed, now + 3);
        let n1 = e.add(quiz("N1?"), None, "", Outcome::Missed, now + 4);
        let n2 = e.add(quiz("N2?"), None, " ", Outcome::Missed, now + 5);
        assert_eq!(e.due(later, 10), [x1, y1, x2, y2, n1, n2]);
        assert_eq!(e.due_ideas(later, 10), 4);
        // A card covers its idea, however the name is spaced or capitalised.
        assert!(d.covers("idea  A") && d.covers("Idea B"));
        assert!(!d.covers("Idea D") && !d.covers("") && !e.covers(" "));
    }

    #[test]
    fn a_hint_keeps_a_check_on_its_step() {
        let now = 1_000_000;
        let mut d = Deck::default();
        let a = d.add(quiz("A?"), None, "Idea", Outcome::Right, now);
        assert_eq!(d.cards[a].recall.streak, 1);
        // Right with help: back after the same wait (a day), not up to three days.
        d.record(a, Outcome::Helped, now + DAY);
        assert_eq!(d.cards[a].recall.streak, 1);
        assert_eq!(d.cards[a].recall.due, now + 2 * DAY);
        assert_eq!(Outcome::of(true, true), Outcome::Helped);
        assert_eq!(Outcome::of(false, true), Outcome::Missed);
        assert_eq!(Outcome::of(true, false), Outcome::Right);
    }

    #[test]
    fn blanks_share_the_deck() {
        let b = crate::blank::parse_block(
            r#"{"prompt": "The cam turns at ___ crank speed.", "answers": ["half"], "why": "W."}"#,
        )
        .unwrap();
        let mut d = Deck::default();
        let i = d.add(Check::Blank(b.clone()), None, "Cams", Outcome::Missed, 10);
        d.add(quiz("A?"), None, "Idea", Outcome::Right, 10);
        assert_eq!(d.due(10 + RETRY_AFTER, 10), [i]);
        // The same sentence again updates its card.
        assert_eq!(d.add(Check::Blank(b), None, "", Outcome::Right, 20), i);
        assert_eq!(d.cards.len(), 2);
        let o = crate::order::parse_block(r#"{"prompt": "Order it.", "steps": ["a", "b", "c"]}"#)
            .unwrap();
        d.add(Check::Order(o), None, "Steps", Outcome::Right, 10);
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"order\":{"));
        assert!(json.contains("\"blank\":{") && json.contains("\"quiz\":{"));
        assert_eq!(serde_json::from_str::<Deck>(&json).unwrap(), d);
    }

    #[test]
    fn memory_cards_share_the_deck() {
        let now = 1_000_000;
        let card = |front: &str| Flash::new(front, "Back", "", None).unwrap();
        let mut d = Deck::default();
        d.add(quiz("A?"), None, "Idea", Outcome::Missed, now);
        // The learner's own card is due at once; one made in a lesson waits an hour.
        let mine = d.add_card(card("Mine?"), None, "", now, now).unwrap();
        let made = d
            .add_card(
                card("Made?"),
                Some("chat1".into()),
                "Idea",
                now + RETRY_AFTER,
                now,
            )
            .unwrap();
        assert_eq!(d.add_card(card("mine?"), None, "", now, now), None);
        assert_eq!(d.due(now, 10), [mine]);
        assert_eq!(d.due_kinds(now), (0, 1));
        assert_eq!(d.due_kinds(now + RETRY_AFTER), (1, 2));
        assert_eq!(d.flash_cards(), [made, mine]);
        // Marked like a palace object: remembered moves up, half stays, missed comes back.
        d.record(mine, Outcome::Right, now);
        assert_eq!(d.cards[mine].recall.due, now + DAY);
        d.record(mine, Outcome::Helped, now + DAY);
        assert_eq!(d.cards[mine].recall.due, now + 2 * DAY);
        d.record(mine, Outcome::Missed, now + 2 * DAY);
        assert_eq!(d.cards[mine].recall.due, now + 2 * DAY + RETRY_AFTER);
        // Editing keeps the history; a front another card has is refused, as is a check.
        assert!(d.edit_card(mine, card("Mine, reworded?")));
        assert_eq!(d.cards[mine].recall.tries, 3);
        assert!(!d.edit_card(mine, card("made?")) && !d.edit_card(0, card("X?")));
        let json = serde_json::to_string(&d).unwrap();
        assert!(json.contains("\"card\":{"));
        assert_eq!(serde_json::from_str::<Deck>(&json).unwrap(), d);
        assert!(!d.remove_card(0), "a quick check is not removed this way");
        assert!(d.remove_card(mine));
        assert_eq!(d.flash_cards(), [1]);
        // Packs: by name whatever the case, a review of one takes only its due cards.
        let mut p = Deck::default();
        let bio = p
            .add_card(card("Cell?").in_pack("Biology"), None, "", now, now)
            .unwrap();
        let later = p
            .add_card(card("Leaf?").in_pack(" biology"), None, "", now + DAY, now)
            .unwrap();
        let cars = p
            .add_card(card("Cam?").in_pack("Cars"), None, "", now, now)
            .unwrap();
        let loose = p.add_card(card("Loose?"), None, "", now, now).unwrap();
        assert_eq!(p.packs(), ["Biology", "Cars"]);
        assert_eq!(p.in_pack("BIOLOGY"), [later, bio]);
        assert_eq!(p.in_pack(""), [loose]);
        assert_eq!(p.due_in_pack("Biology", now, 10), [bio]);
        assert_eq!(p.due_in_pack("Cars", now, 10), [cars]);
        assert_eq!(p.due(now, 10).len(), 3);
        // Who made a card: a generated one can be kept as the learner's, and stays theirs
        // or generated when reworded.
        let made = p
            .add_card(
                card("Made?").in_pack("Cars"),
                Some("c".into()),
                "",
                now + DAY,
                now,
            )
            .unwrap();
        let own = p
            .add_card(card("Own?").by_me(), Some("c".into()), "", now + DAY, now)
            .unwrap();
        assert!(!p.is_mine(made) && p.is_mine(own) && p.is_mine(loose));
        assert!(p.edit_card(made, card("Made, reworded?").by_me()));
        assert!(!p.is_mine(made), "rewording keeps who made it");
        assert!(p.keep_as_mine(made) && p.is_mine(made) && !p.keep_as_mine(made));
        assert_eq!(due_words(2, 0), "2 quick checks");
        assert_eq!(due_words(0, 1), "1 memory card");
        assert_eq!(due_words(1, 3), "1 quick check and 3 memory cards");
    }

    #[test]
    fn decks_from_before_blanks_still_load() {
        let old = r#"{"cards": [{"quiz": {"question": "A?", "options": [
            {"text": "Yes", "why": "Right."}, {"text": "No", "why": "A mix-up."}],
            "answer": 0}, "concept": "Idea", "added": 5}]}"#;
        let d: Deck = serde_json::from_str(old).unwrap();
        assert_eq!(d.cards[0].check, quiz("A?"));
        assert_eq!(d.cards[0].concept, "Idea");
    }

    #[test]
    fn saves_and_loads() {
        let mut d = Deck::default();
        d.add(quiz("A?"), None, "Idea", Outcome::Right, 5);
        let dir = std::env::temp_dir().join(format!("mnemo-checks-{}", std::process::id()));
        d.save(&dir).unwrap();
        assert_eq!(Deck::load(&dir), d);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Deck::load(&dir), Deck::default());
    }
}
