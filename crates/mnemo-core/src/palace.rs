//! The learner's memory palace: one house per topic, holding one strange object per idea
//! they learned. Each object keeps the lesson it stands for, so clicking it in the 3D palace
//! brings the lesson back.
//!
//! **Spaced repetition**: every walk answer moves an item along a Leitner-style ladder.
//! Remembering it pushes its next review further out ([`INTERVAL_DAYS`]); missing it puts it
//! back to the start, due again at once. [`Palace::due`] lists what is due, in walking order.
//!
//! Stored as one JSON file (`palace.json`), written atomically. Items arrive from chat
//! replies as a fenced ```` ```palace ```` block (see [`parse_block`]).

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::chat_store::now_secs;

const FILE: &str = "palace.json";

/// The object that stands for an idea: a piece of furniture, what covers it and what sits
/// on top, chosen by name from the 3D catalogue (unknown names are drawn as a default).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Object {
    pub base: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covering: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_top: Option<String>,
}

impl Object {
    /// The object in words: "A bed covered in snow with a magnet on top".
    pub fn describe(&self) -> String {
        let a = |noun: &str| {
            let n = noun.trim();
            match n.chars().next() {
                Some(c) if "aeiouAEIOU".contains(c) => format!("an {n}"),
                _ => format!("a {n}"),
            }
        };
        let mut s = a(if self.base.trim().is_empty() {
            "table"
        } else {
            &self.base
        });
        if let Some(c) = &self.covering {
            s.push_str(&format!(" covered in {}", c.trim()));
        }
        if let Some(t) = &self.on_top {
            s.push_str(&format!(" with {} on top", a(t)));
        }
        let mut chars = s.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
            .unwrap_or_default()
    }
}

/// One remembered idea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Shown when the pointer is over the object, e.g. "Radio waves".
    pub title: String,
    /// The image in words, e.g. "A bed covered in chocolate with a radio on top of it".
    #[serde(default)]
    pub image: String,
    pub object: Object,
    /// The lesson, in Markdown, shown when the object is clicked.
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub created: u64,
    /// The chat the lesson came from, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat: Option<String>,
    /// The title it was first stored under, so the chat it came from still finds it after
    /// the learner renames or moves it. Empty for items saved before this existed (their
    /// title is used).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub first_title: String,
    /// How walks through the palace went for this item.
    #[serde(default, skip_serializing_if = "Recall::is_new")]
    pub recall: Recall,
}

/// Days until the next review after 1, 2, 3… remembered answers in a row; the last one
/// repeats.
pub const INTERVAL_DAYS: [u64; 7] = [1, 3, 7, 14, 30, 60, 120];

/// One day in seconds.
pub const DAY: u64 = 24 * 60 * 60;

/// Most objects one review walk visits, so a long break doesn't turn into an hour's walk.
pub const REVIEW_LIMIT: usize = 20;

/// How well the learner recalled an object on a walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    /// Didn't remember it: due again at once, back to the first step.
    Missed,
    /// Remembered part of it: due again after the same wait as last time (one day at
    /// first), without moving up the ladder.
    Half,
    /// Remembered it: up one step on the ladder.
    Remembered,
}

/// Recall results for one item, from walks through the palace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Recall {
    /// Times the learner was asked what the object stands for.
    pub tries: u32,
    /// Times they remembered it.
    pub remembered: u32,
    /// When they were last asked (seconds since the epoch).
    pub last: u64,
    /// Whether they remembered it that last time.
    pub last_ok: bool,
    /// Times they half remembered it (not counted in `remembered`).
    #[serde(default)]
    pub half: u32,
    /// Whether they half remembered it that last time.
    #[serde(default)]
    pub last_half: bool,
    /// Answers remembered in a row (the step on the review ladder).
    #[serde(default)]
    pub streak: u32,
    /// When the next review is due (seconds since the epoch); 0 means now.
    #[serde(default)]
    pub due: u64,
}

impl Recall {
    pub fn is_new(&self) -> bool {
        self.tries == 0
    }

    pub fn record(&mut self, grade: Grade, now: u64) {
        self.tries += 1;
        self.last = now;
        self.last_ok = grade == Grade::Remembered;
        self.last_half = grade == Grade::Half;
        // The wait for ladder step `streak` (1 = the first step).
        let wait = |streak: u32| {
            INTERVAL_DAYS[(streak.max(1) as usize - 1).min(INTERVAL_DAYS.len() - 1)] * DAY
        };
        match grade {
            Grade::Remembered => {
                self.remembered += 1;
                self.streak += 1;
                self.due = now + wait(self.streak);
            }
            Grade::Half => {
                self.half += 1;
                self.due = now + wait(self.streak);
            }
            Grade::Missed => {
                self.streak = 0;
                self.due = now;
            }
        }
    }

    /// Due for review at `now`. Items never asked are due, as are ones saved before review
    /// dates existed.
    pub fn is_due(&self, now: u64) -> bool {
        self.due <= now
    }

    /// How overdue it is, for choosing what to review first when there is too much.
    /// Never-asked and missed items rank first.
    fn urgency(&self, now: u64) -> (bool, u64) {
        (
            self.is_new() || !(self.last_ok || self.last_half),
            now.saturating_sub(self.due),
        )
    }
}

/// One topic's house.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct House {
    pub topic: String,
    /// Which house style it is built in (index into the 3D catalogue's styles).
    #[serde(default)]
    pub style: usize,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Palace {
    #[serde(default)]
    pub houses: Vec<House>,
}

/// Where a newly added item ended up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed {
    pub house: usize,
    pub item: usize,
    /// A new house was built for its topic.
    pub new_house: bool,
    /// An item with the same title was already there and was replaced.
    pub replaced: bool,
}

fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    norm(a) == norm(b)
}

impl Palace {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// Loads the palace in `dir`; a missing file is an empty palace.
    pub fn load(dir: &Path) -> io::Result<Palace> {
        match std::fs::read_to_string(Self::path(dir)) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Palace::default()),
            Err(e) => Err(e),
        }
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let tmp = dir.join(format!(".{FILE}.tmp"));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, Self::path(dir))
    }

    pub fn item_count(&self) -> usize {
        self.houses.iter().map(|h| h.items.len()).sum()
    }

    /// Puts `item` in the house for `topic` (matched ignoring case and spacing), building a
    /// new house in the next style when there is none. An item with the same title in that
    /// house is replaced, so asking about something again updates it rather than doubling it.
    pub fn add(&mut self, topic: &str, mut item: Item) -> Placed {
        let topic = topic.split_whitespace().collect::<Vec<_>>().join(" ");
        let topic = if topic.is_empty() {
            "Everything else".to_string()
        } else {
            topic
        };
        if item.created == 0 {
            item.created = now_secs();
        }
        if item.first_title.is_empty() {
            item.first_title = item.title.clone();
        }
        let (house, new_house) = match self.houses.iter().position(|h| same(&h.topic, &topic)) {
            Some(h) => (h, false),
            None => {
                self.houses.push(House {
                    topic,
                    style: self.houses.len(),
                    created: item.created,
                    items: vec![],
                });
                (self.houses.len() - 1, true)
            }
        };
        let items = &mut self.houses[house].items;
        match items.iter().position(|i| same(&i.title, &item.title)) {
            Some(i) => {
                items[i] = item;
                Placed {
                    house,
                    item: i,
                    new_house,
                    replaced: true,
                }
            }
            None => {
                items.push(item);
                Placed {
                    house,
                    item: items.len() - 1,
                    new_house,
                    replaced: false,
                }
            }
        }
    }

    /// The items due at `now`, in walking order (house by house, room by room). When more
    /// than `limit` are due, the most urgent are kept: never asked or last missed first,
    /// then the longest overdue.
    pub fn due(&self, now: u64, house: Option<usize>, limit: usize) -> Vec<(usize, usize)> {
        let mut due: Vec<(usize, usize)> = self
            .houses
            .iter()
            .enumerate()
            .filter(|(h, _)| house.is_none_or(|x| x == *h))
            .flat_map(|(h, house)| {
                house
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.recall.is_due(now))
                    .map(move |(i, _)| (h, i))
            })
            .collect();
        if due.len() > limit {
            let urgency = |&(h, i): &(usize, usize)| self.houses[h].items[i].recall.urgency(now);
            due.sort_by_key(|x| std::cmp::Reverse(urgency(x)));
            due.truncate(limit);
            due.sort();
        }
        due
    }

    /// When the next item comes due after `now`, if any is waiting.
    pub fn next_due(&self, now: u64) -> Option<u64> {
        self.houses
            .iter()
            .flat_map(|h| &h.items)
            .map(|i| i.recall.due)
            .filter(|&d| d > now)
            .min()
    }

    /// Records one recall answer for an item. Returns false if there is no such item.
    pub fn record_recall(&mut self, house: usize, item: usize, grade: Grade) -> bool {
        match self
            .houses
            .get_mut(house)
            .and_then(|h| h.items.get_mut(item))
        {
            Some(i) => {
                i.recall.record(grade, now_secs());
                true
            }
            None => false,
        }
    }

    /// Finds the item a lesson stored as `title` under `topic`: first among the items from
    /// `chat` by the title they were first stored under (so renamed and moved ones are
    /// found), then by house topic and current title. An empty topic matches any house.
    pub fn locate(&self, chat: Option<&str>, topic: &str, title: &str) -> Option<(usize, usize)> {
        let all = || {
            self.houses.iter().enumerate().flat_map(|(h, house)| {
                house
                    .items
                    .iter()
                    .enumerate()
                    .map(move |(i, it)| (h, i, house, it))
            })
        };
        let first = |it: &Item| {
            if it.first_title.is_empty() {
                it.title.clone()
            } else {
                it.first_title.clone()
            }
        };
        chat.and_then(|c| {
            all().find(|(_, _, _, it)| it.chat.as_deref() == Some(c) && same(&first(it), title))
        })
        .or_else(|| {
            all().find(|(_, _, house, it)| {
                (topic.trim().is_empty() || same(&house.topic, topic)) && same(&it.title, title)
            })
        })
        .map(|(h, i, _, _)| (h, i))
    }

    /// Removes one item; a house left empty is removed too.
    pub fn remove(&mut self, house: usize, item: usize) -> Option<Item> {
        let h = self.houses.get_mut(house)?;
        if item >= h.items.len() {
            return None;
        }
        let removed = h.items.remove(item);
        if h.items.is_empty() {
            self.houses.remove(house);
        }
        Some(removed)
    }

    /// Changes an item's words and object, and moves it to the house for `topic` when that
    /// is another topic (an existing house, or a new one). Its recall history goes with it.
    /// Returns where it is now. Refuses an empty title, or a title another item already has
    /// in the house it would end up in (that one would be replaced).
    pub fn edit_item(
        &mut self,
        (house, item): (usize, usize),
        edit: ItemEdit,
    ) -> Result<(usize, usize), String> {
        let title = tidy(&edit.title);
        let topic = tidy(&edit.topic);
        if title.is_empty() {
            return Err("Give it a title.".into());
        }
        if topic.is_empty() {
            return Err("Give it a house (a topic).".into());
        }
        let here = self.houses.get(house).ok_or("That house is gone.")?;
        here.items.get(item).ok_or("That object is gone.")?;
        let stays = same(&here.topic, &topic);
        let target = self.houses.iter().position(|h| same(&h.topic, &topic));
        if let Some(t) = target {
            let clash = self.houses[t]
                .items
                .iter()
                .enumerate()
                .any(|(i, it)| same(&it.title, &title) && !(t == house && i == item));
            if clash {
                return Err(format!(
                    "The {} house already has “{title}”.",
                    self.houses[t].topic
                ));
            }
        }
        let it = &mut self.houses[house].items[item];
        it.title = title;
        it.image = edit.image.trim().to_string();
        it.content = edit.content.trim().to_string();
        it.object = Object {
            base: edit.object.base.trim().to_string(),
            covering: edit.object.covering.filter(|c| !c.trim().is_empty()),
            on_top: edit.object.on_top.filter(|c| !c.trim().is_empty()),
        };
        if stays {
            return Ok((house, item));
        }
        let moved = self.remove(house, item).ok_or("That object is gone.")?;
        let placed = self.add(&topic, moved);
        Ok((placed.house, placed.item))
    }

    /// Renames house `h`. Refuses an empty name or one another house has.
    pub fn rename_house(&mut self, h: usize, topic: &str) -> Result<(), String> {
        let topic = tidy(topic);
        if topic.is_empty() {
            return Err("Give the house a topic.".into());
        }
        if let Some(other) = self
            .houses
            .iter()
            .enumerate()
            .find(|(i, o)| *i != h && same(&o.topic, &topic))
        {
            return Err(format!("There is already a {} house.", other.1.topic));
        }
        self.houses.get_mut(h).ok_or("That house is gone.")?.topic = topic;
        Ok(())
    }

    /// Builds house `h` in another style (an index into the 3D catalogue's styles).
    pub fn set_style(&mut self, h: usize, style: usize) -> bool {
        match self.houses.get_mut(h) {
            Some(house) => {
                house.style = style;
                true
            }
            None => false,
        }
    }
}

/// What the learner can change about an item: its words, its object and its house.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemEdit {
    pub title: String,
    pub image: String,
    pub object: Object,
    pub content: String,
    /// The topic of the house it goes in.
    pub topic: String,
}

impl ItemEdit {
    /// The item in house `topic` as it is now, to start editing from.
    pub fn of(item: &Item, topic: &str) -> Self {
        ItemEdit {
            title: item.title.clone(),
            image: item.image.clone(),
            object: item.object.clone(),
            content: item.content.clone(),
            topic: topic.to_string(),
        }
    }
}

/// Text on one line with single spaces.
fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a chat reply asks to store: a topic and its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lesson {
    pub topic: String,
    pub items: Vec<Item>,
}

#[derive(Deserialize)]
struct RawBlock {
    #[serde(default)]
    topic: String,
    #[serde(default)]
    items: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    #[serde(default)]
    title: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    base: String,
    #[serde(default)]
    covering: Option<String>,
    #[serde(default)]
    on_top: Option<String>,
    #[serde(default)]
    content: String,
}

/// Most items one reply may add, so a runaway reply cannot flood the palace.
pub const MAX_ITEMS_PER_LESSON: usize = 12;

/// Reads the JSON inside a ```` ```palace ```` block:
/// `{"topic": "...", "items": [{"title", "image", "base", "covering", "on_top", "content"}]}`.
/// Items without a title are dropped; `None` when nothing usable is left.
pub fn parse_block(json: &str) -> Option<Lesson> {
    let raw: RawBlock = serde_json::from_str(json.trim()).ok()?;
    let clean = |s: Option<String>| {
        s.map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
    };
    let items: Vec<Item> = raw
        .items
        .into_iter()
        .filter(|i| !i.title.trim().is_empty())
        .take(MAX_ITEMS_PER_LESSON)
        .map(|i| Item {
            title: i.title.trim().to_string(),
            image: i.image.trim().to_string(),
            object: Object {
                base: i.base.trim().to_string(),
                covering: clean(i.covering),
                on_top: clean(i.on_top),
            },
            content: i.content.trim().to_string(),
            created: 0,
            chat: None,
            first_title: String::new(),
            recall: Recall::default(),
        })
        .collect();
    (!items.is_empty()).then(|| Lesson {
        topic: raw.topic.trim().to_string(),
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str) -> Item {
        Item {
            title: title.into(),
            image: String::new(),
            object: Object {
                base: "bed".into(),
                ..Default::default()
            },
            content: "c".into(),
            created: 0,
            chat: None,
            first_title: String::new(),
            recall: Recall::default(),
        }
    }

    #[test]
    fn topics_get_houses_and_titles_are_unique() {
        let mut p = Palace::default();
        let a = p.add("Physics", item("Radio waves"));
        assert!(a.new_house && !a.replaced);
        let b = p.add("  physics ", item("Microwaves"));
        assert_eq!((b.house, b.item, b.new_house), (0, 1, false));
        let c = p.add("PHYSICS", item("radio  WAVES"));
        assert!(c.replaced);
        assert_eq!(c.item, 0);
        let d = p.add("Biology", item("Cells"));
        assert_eq!((d.house, p.houses[1].style), (1, 1));
        assert_eq!(p.item_count(), 3);
        assert!(p.houses[0].items[0].created > 0);
        assert_eq!(
            p.add("", item("x")).house,
            2,
            "no topic goes to its own house"
        );
        p.remove(1, 0);
        assert_eq!(p.houses.len(), 2, "an empty house is removed");
    }

    #[test]
    fn recall_results_are_kept() {
        let mut p = Palace::default();
        p.add("Physics", item("Radio waves"));
        assert!(p.record_recall(0, 0, Grade::Remembered));
        assert!(p.record_recall(0, 0, Grade::Missed));
        assert!(!p.record_recall(0, 5, Grade::Remembered));
        let r = p.houses[0].items[0].recall;
        assert_eq!((r.tries, r.remembered, r.last_ok), (2, 1, false));
        assert!(r.last > 0);
        // Items saved before recall existed still load.
        let old: Item = serde_json::from_str(r#"{"title":"x","object":{"base":"bed"}}"#).unwrap();
        assert!(old.recall.is_new());
    }

    #[test]
    fn a_lesson_still_finds_its_objects_after_edits() {
        let mut p = Palace::default();
        let mut waves = item("Waves");
        waves.chat = Some("c1".into());
        p.add("Physics", waves);
        p.add("Physics", item("Light"));
        assert_eq!(p.houses[0].items[0].first_title, "Waves");
        assert_eq!(p.locate(Some("c1"), "Physics", "waves"), Some((0, 0)));
        let mut e = ItemEdit::of(&p.houses[0].items[0], "Physics");
        e.title = "Radio waves".into();
        e.topic = "Radio".into();
        assert_eq!(p.edit_item((0, 0), e), Ok((1, 0)));
        assert_eq!(p.locate(Some("c1"), "Physics", "Waves"), Some((1, 0)));
        // Without the chat it is matched by house and current title only.
        assert_eq!(p.locate(None, "Physics", "Waves"), None);
        assert_eq!(p.locate(None, "", "light"), Some((0, 0)));
        // Removed: gone.
        p.remove(1, 0);
        assert_eq!(p.locate(Some("c1"), "Physics", "Waves"), None);
        // Items saved before first titles existed are found by their title.
        let old: Item =
            serde_json::from_str(r#"{"title":"Cells","object":{"base":"bed"},"chat":"c2"}"#)
                .unwrap();
        p.houses[0].items.push(old);
        assert_eq!(p.locate(Some("c2"), "Biology", "cells"), Some((0, 1)));
    }

    #[test]
    fn objects_describe_themselves() {
        let o = |b: &str, c: Option<&str>, t: Option<&str>| Object {
            base: b.into(),
            covering: c.map(Into::into),
            on_top: t.map(Into::into),
        };
        assert_eq!(
            o("bed", Some("snow"), Some("magnet")).describe(),
            "A bed covered in snow with a magnet on top"
        );
        assert_eq!(
            o("armchair", None, Some("umbrella")).describe(),
            "An armchair with an umbrella on top"
        );
        assert_eq!(
            o("piano", Some("gold"), None).describe(),
            "A piano covered in gold"
        );
    }

    #[test]
    fn edits_moves_and_renames() {
        let mut p = Palace::default();
        p.add("Physics", item("Waves"));
        p.add("Physics", item("Light"));
        p.add("Biology", item("Cells"));
        p.record_recall(0, 0, Grade::Remembered);
        let mut e = ItemEdit::of(&p.houses[0].items[0], "Physics");
        e.title = "  Radio   waves ".into();
        e.object.on_top = Some("radio".into());
        e.object.covering = Some(" ".into());
        assert_eq!(p.edit_item((0, 0), e.clone()), Ok((0, 0)));
        let it = &p.houses[0].items[0];
        assert_eq!(
            (it.title.as_str(), it.object.on_top.as_deref()),
            ("Radio waves", Some("radio"))
        );
        assert_eq!(it.object.covering, None);
        // A title the house already has, or none, is refused and changes nothing.
        let mut dup = e.clone();
        dup.title = "light".into();
        assert!(p
            .edit_item((0, 0), dup)
            .unwrap_err()
            .contains("already has"));
        let mut blank = e.clone();
        blank.title = " ".into();
        assert!(p.edit_item((0, 0), blank).is_err());
        assert_eq!(p.houses[0].items[0].title, "Radio waves");
        // Moving to another house keeps its recall; moving the last one out removes the house.
        e.topic = "biology".into();
        assert_eq!(p.edit_item((0, 0), e.clone()), Ok((1, 1)));
        assert_eq!(p.houses[1].items[1].recall.tries, 1);
        let mut last = ItemEdit::of(&p.houses[0].items[0], "Physics");
        last.topic = "Chemistry".into();
        assert_eq!(p.edit_item((0, 0), last), Ok((1, 0)));
        let topics: Vec<&str> = p.houses.iter().map(|h| h.topic.as_str()).collect();
        assert_eq!(topics, ["Biology", "Chemistry"]);
        // Renaming.
        assert!(p.rename_house(0, "chemistry").is_err());
        assert!(p.rename_house(0, "").is_err());
        assert_eq!(p.rename_house(0, " Life  science "), Ok(()));
        assert_eq!(p.houses[0].topic, "Life science");
        assert!(p.set_style(0, 3) && p.houses[0].style == 3 && !p.set_style(9, 0));
    }

    #[test]
    fn reviews_space_out_and_misses_come_back() {
        let mut r = Recall::default();
        let t = 1_000_000;
        assert!(r.is_due(t), "a new item is due");
        r.record(Grade::Remembered, t);
        assert_eq!(r.due, t + DAY);
        assert!(!r.is_due(t + DAY - 1) && r.is_due(t + DAY));
        r.record(Grade::Remembered, t + DAY);
        assert_eq!(r.due, t + DAY + 3 * DAY);
        for _ in 0..20 {
            r.record(Grade::Remembered, t);
        }
        assert_eq!(r.due, t + 120 * DAY, "the last interval repeats");
        r.record(Grade::Missed, t);
        assert_eq!((r.streak, r.due), (0, t), "a miss is due again at once");
        // Half remembered: the same wait again, no step up, and the miss isn't counted.
        r.record(Grade::Remembered, t);
        r.record(Grade::Remembered, t);
        r.record(Grade::Half, t);
        assert_eq!((r.streak, r.due, r.half), (2, t + 3 * DAY, 1));
        assert!(!r.last_ok && r.last_half);
        let mut fresh = Recall::default();
        fresh.record(Grade::Half, t);
        assert_eq!((fresh.streak, fresh.due, fresh.remembered), (0, t + DAY, 0));
        // Records saved before review dates existed are due.
        let old: Recall =
            serde_json::from_str(r#"{"tries":3,"remembered":3,"last":5,"last_ok":true}"#).unwrap();
        assert!(old.is_due(t));
    }

    #[test]
    fn due_items_come_in_walking_order() {
        let mut p = Palace::default();
        for t in ["a", "b", "c"] {
            p.add("Physics", item(t));
        }
        p.add("Biology", item("d"));
        let now = now_secs();
        assert_eq!(p.due(now, None, 99), vec![(0, 0), (0, 1), (0, 2), (1, 0)]);
        p.record_recall(0, 1, Grade::Remembered);
        assert_eq!(p.due(now, None, 99), vec![(0, 0), (0, 2), (1, 0)]);
        assert_eq!(p.due(now, Some(1), 99), vec![(1, 0)]);
        assert_eq!(p.next_due(now), Some(p.houses[0].items[1].recall.due));
        // Over the limit: the most urgent stay, still in walking order.
        p.houses[0].items[0].recall = Recall {
            tries: 1,
            remembered: 1,
            last_ok: true,
            streak: 1,
            due: now - 10,
            ..Default::default()
        };
        p.houses[0].items[2].recall = Recall {
            tries: 1,
            last_ok: true,
            streak: 1,
            due: now - 100,
            ..Default::default()
        };
        assert_eq!(p.due(now, None, 2), vec![(0, 2), (1, 0)]);
    }

    #[test]
    fn saves_and_loads() {
        let dir = std::env::temp_dir().join(format!("mnemo-palace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Palace::load(&dir).unwrap(), Palace::default());
        let mut p = Palace::default();
        p.add("Physics", item("Radio waves"));
        p.save(&dir).unwrap();
        assert_eq!(Palace::load(&dir).unwrap(), p);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parses_the_reply_block() {
        let lesson = parse_block(
            r#"{"topic": "Physics", "items": [
                {"title": "Radio waves", "image": "A bed covered in chocolate with a radio on top of it",
                 "base": "bed", "covering": "chocolate", "on_top": "radio",
                 "content": "Radio waves are one of the ..."},
                {"title": "  ", "base": "sofa"},
                {"title": "Microwaves", "base": "stove", "covering": "none"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(lesson.topic, "Physics");
        assert_eq!(lesson.items.len(), 2);
        assert_eq!(lesson.items[0].object.on_top.as_deref(), Some("radio"));
        assert_eq!(lesson.items[1].object.covering, None);
        assert!(parse_block("not json").is_none());
        assert!(parse_block(r#"{"topic":"x","items":[]}"#).is_none());
    }
}
