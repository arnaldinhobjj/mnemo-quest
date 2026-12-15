//! Memory cards: a question on the front, the answer on the back, like a paper flashcard.
//! The learner writes their own, and Claude makes them while teaching (a ```` ```cards ````
//! block at the end of a lesson). They live in the review deck with the quick checks
//! ([`crate::checks::Check::Flash`]), so they come back on the same ladder, in the same
//! review, counted by the same badge and reminder.
//!
//! A card can point at an object in the memory palace. Its **Hint** then shows where that
//! object stands and what it looks like (the picture, never the idea's name), so the
//! learner walks to it in their head and reads the answer off it. A card without one can
//! carry a hint in words instead.
//!
//! The learner marks their own answer (remembered, half, missed), as on a palace walk.
//! That moves the card along the ladder but is never proof of learning for an idea: a
//! self-mark is the learner's own judgement, which is weak evidence beside an answer the
//! app or Claude marks.

use serde::{Deserialize, Serialize};

use crate::palace::Palace;

/// Most cards one reply may add, so a runaway reply cannot flood the deck.
pub const MAX_PER_REPLY: usize = 8;

/// The palace object a card's hint comes from: its house's topic and its title, as the
/// lesson stored them ([`Palace::locate`] still finds it after a rename or a move).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    #[serde(default)]
    pub topic: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Flash {
    pub front: String,
    pub back: String,
    /// A hint in words, used when the card has no palace object (or it is gone).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// The pack the learner keeps it in ("Biology", "Exam week"); empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pack: String,
    /// The learner wrote it, or kept a generated one as their own. Cards Claude made
    /// have it unset.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
}

/// How a request for more cards like one of the learner's own begins (the mock and the
/// prompt match it).
pub const MORE_LIKE: &str = "Make me 3 more memory cards like this one";

/// The learner's message asking Claude for more cards like `card`, for the same pack.
pub fn more_like(card: &Flash) -> String {
    let pack = if card.pack.is_empty() {
        String::new()
    } else {
        format!(" for my “{}” pack", card.pack)
    };
    format!(
        "{MORE_LIKE}{pack}: “{}” (answer: “{}”).",
        card.front, card.back
    )
}

/// A pack's name as kept: on one line with single spaces.
pub fn pack_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether two pack names are the same pack (case and spacing don't matter).
pub fn same_pack(a: &str, b: &str) -> bool {
    pack_name(a).to_lowercase() == pack_name(b).to_lowercase()
}

/// What the Hint button shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hint {
    /// Where the card's object stands in the palace and what it looks like.
    Palace { house: String, image: String },
    /// The card's own hint.
    Words(String),
}

impl Flash {
    /// A card from what was typed, tidied; `None` unless it has both sides.
    pub fn new(front: &str, back: &str, hint: &str, place: Option<Place>) -> Option<Flash> {
        let (front, back) = (front.trim(), back.trim());
        (!front.is_empty() && !back.is_empty()).then(|| Flash {
            front: front.to_string(),
            back: back.to_string(),
            hint: hint.trim().to_string(),
            place,
            pack: String::new(),
            mine: false,
        })
    }

    /// The same card, marked as the learner's own.
    pub fn by_me(mut self) -> Flash {
        self.mine = true;
        self
    }

    /// The same card, kept in `pack`.
    pub fn in_pack(mut self, pack: &str) -> Flash {
        self.pack = pack_name(pack);
        self
    }

    /// The card's hint: its palace object when it has one that is still in the palace
    /// (found as the lesson in `chat` stored it), else its own words, else none.
    pub fn hint(&self, palace: &Palace, chat: Option<&str>) -> Option<Hint> {
        let placed = self.place.as_ref().and_then(|p| {
            let (h, i) = palace.locate(chat, &p.topic, &p.title)?;
            let house = palace.houses.get(h)?;
            let item = house.items.get(i)?;
            let image = if item.image.trim().is_empty() {
                item.object.describe()
            } else {
                item.image.trim().to_string()
            };
            Some(Hint::Palace {
                house: house.topic.clone(),
                image,
            })
        });
        placed.or_else(|| (!self.hint.is_empty()).then(|| Hint::Words(self.hint.clone())))
    }
}

/// The cards a reply asks to keep, and the idea they are on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub concept: String,
    pub cards: Vec<Flash>,
}

#[derive(Deserialize)]
struct RawSet {
    #[serde(default)]
    concept: String,
    #[serde(default)]
    topic: String,
    #[serde(default)]
    pack: String,
    #[serde(default)]
    cards: Vec<RawCard>,
}

#[derive(Deserialize)]
struct RawCard {
    #[serde(default)]
    front: String,
    #[serde(default)]
    back: String,
    #[serde(default)]
    hint: String,
    #[serde(default)]
    palace: Option<String>,
}

/// Reads the JSON inside a ```` ```cards ```` block:
/// `{"concept": "...", "topic": "...", "pack": "...", "cards": [{"front", "back", "palace",
/// "hint"}]}`. `palace` is the title of the palace object for that card (in the `topic`
/// house). The cards go in `pack`, or in a pack named after `topic` when there is none.
/// Cards missing a side, and repeats of a front, are dropped; `None` when none is left.
pub fn parse_block(json: &str) -> Option<Set> {
    let raw: RawSet = serde_json::from_str(json.trim()).ok()?;
    let topic = raw.topic.trim().to_string();
    let pack = if raw.pack.trim().is_empty() {
        pack_name(&topic)
    } else {
        pack_name(&raw.pack)
    };
    let mut cards: Vec<Flash> = Vec::new();
    for c in raw.cards {
        let place = c
            .palace
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("none"))
            .map(|title| Place {
                topic: topic.clone(),
                title,
            });
        let Some(card) = Flash::new(&c.front, &c.back, &c.hint, place) else {
            continue;
        };
        if cards
            .iter()
            .any(|k| k.front.eq_ignore_ascii_case(&card.front))
        {
            continue;
        }
        cards.push(card.in_pack(&pack));
        if cards.len() == MAX_PER_REPLY {
            break;
        }
    }
    (!cards.is_empty()).then(|| Set {
        concept: raw.concept.split_whitespace().collect::<Vec<_>>().join(" "),
        cards,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palace::{Item, Object, Recall};

    fn palace() -> Palace {
        let mut p = Palace::default();
        p.add(
            "Cars",
            Item {
                title: "Half speed".into(),
                image: "A bed covered in moss with a clock on top".into(),
                object: Object {
                    base: "bed".into(),
                    ..Default::default()
                },
                content: "c".into(),
                created: 0,
                chat: Some("chat1".into()),
                first_title: String::new(),
                recall: Recall::default(),
            },
        );
        p
    }

    #[test]
    fn reads_a_cards_block() {
        let set = parse_block(
            r#"{"concept": "Why the  camshaft turns at half speed", "topic": "Cars", "cards": [
            {"front": " How fast does the cam turn? ", "back": "Half crank speed", "palace": "Half speed"},
            {"front": "how fast does the cam turn?", "back": "Again"},
            {"front": "No back", "back": " "},
            {"front": "Strokes in a cycle?", "back": "Four", "palace": "none", "hint": "Count them"}]}"#,
        )
        .unwrap();
        assert_eq!(set.concept, "Why the camshaft turns at half speed");
        assert_eq!(
            set.cards.len(),
            2,
            "a repeat and a one-sided card are dropped"
        );
        assert_eq!(set.cards[0].front, "How fast does the cam turn?");
        assert_eq!(
            set.cards[0].place,
            Some(Place {
                topic: "Cars".into(),
                title: "Half speed".into()
            })
        );
        assert_eq!(set.cards[1].place, None);
        assert_eq!(set.cards[1].hint, "Count them");
        // With no pack named, the cards go in one named after the topic.
        assert_eq!(set.cards[0].pack, "Cars");
        let named = parse_block(
            r#"{"topic": "Cars", "pack": " Engine  basics ", "cards": [{"front": "Q", "back": "A"}]}"#,
        )
        .unwrap();
        assert_eq!(named.cards[0].pack, "Engine basics");
        assert!(same_pack("engine basics", " Engine  Basics") && !same_pack("Cars", "Car"));
        // Generated cards are not the learner's; asking for more names the card and pack.
        assert!(!named.cards[0].mine);
        let mine = Flash::new("Where?", "Leaves", "", None)
            .unwrap()
            .in_pack("Biology")
            .by_me();
        assert_eq!(
            more_like(&mine),
            "Make me 3 more memory cards like this one for my “Biology” pack: “Where?” \
(answer: “Leaves”)."
        );
        assert!(serde_json::to_string(&mine)
            .unwrap()
            .contains("\"mine\":true"));
        assert!(parse_block("not json").is_none());
        assert!(parse_block(r#"{"cards": []}"#).is_none());
        let many: Vec<String> = (0..20)
            .map(|i| format!(r#"{{"front": "Q{i}", "back": "A"}}"#))
            .collect();
        let set = parse_block(&format!(r#"{{"cards": [{}]}}"#, many.join(","))).unwrap();
        assert_eq!(set.cards.len(), MAX_PER_REPLY);
    }

    #[test]
    fn the_hint_is_the_palace_object_then_the_words() {
        let p = palace();
        let place = Some(Place {
            topic: "Cars".into(),
            title: "Half speed".into(),
        });
        let card = Flash::new("Q", "A", "in words", place).unwrap();
        // The picture and the house, never the object's title (it names the idea).
        assert_eq!(
            card.hint(&p, None),
            Some(Hint::Palace {
                house: "Cars".into(),
                image: "A bed covered in moss with a clock on top".into()
            })
        );
        // The object gone from the palace: the card's own words.
        assert_eq!(
            card.hint(&Palace::default(), None),
            Some(Hint::Words("in words".into()))
        );
        // Renamed since: still found through the chat that stored it.
        let mut renamed = p.clone();
        renamed.houses[0].items[0].first_title = "Half speed".into();
        renamed.houses[0].items[0].title = "The 2:1 rule".into();
        assert!(matches!(
            card.hint(&renamed, Some("chat1")),
            Some(Hint::Palace { .. })
        ));
        assert_eq!(Flash::new("Q", "A", "", None).unwrap().hint(&p, None), None);
        assert!(Flash::new(" ", "A", "", None).is_none());
        // Saved without empty fields, and old cards without them load.
        let plain = Flash::new("Q", "A", "", None).unwrap();
        assert_eq!(
            serde_json::to_string(&plain).unwrap(),
            r#"{"front":"Q","back":"A"}"#
        );
        assert_eq!(
            serde_json::from_str::<Flash>(r#"{"front":"Q","back":"A"}"#).unwrap(),
            plain
        );
    }
}
