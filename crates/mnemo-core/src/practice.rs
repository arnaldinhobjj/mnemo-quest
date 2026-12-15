//! Mixed practice (interleaving): a few quick checks on ideas from different lessons, in a
//! mixed order, without saying which idea each question is about. Telling the ideas
//! apart is part of the practice, and mixing them makes learning last longer than doing
//! one topic at a time. Mixing helps most when the ideas are easily confused (same
//! subject, or linked by `builds_on`), so those are chosen together when there are any.
//!
//! The request is an ordinary message with a heading line ("Mixed practice · 3 ideas");
//! each check Claude asks is a normal ```` ```quiz ```` block, recorded as usual against
//! the concept its teaching block names.

use crate::mastery::{Concept, Concepts, Status};

/// How a mixed-practice message starts.
pub const HEADING: &str = "Mixed practice · ";

/// Ideas in one practice.
pub const SIZE: usize = 3;

/// Ideas seen this recently are left out: practice should need a little remembering.
pub const RESTED: u64 = 3600;

/// Up to [`SIZE`] ideas to practise. The first is the one that most needs it: shaky first,
/// then landed ones (an answer from memory is what proves them), then fading, then solid
/// ones seen longest ago, then mastered. The rest are, in turn: ideas easily confused with
/// it ([`Concepts::related`]) from other lessons, related ones from its lesson, then any
/// from other lessons, then any; each pass in the same order of need. Empty when fewer
/// than two ideas qualify (nothing to mix).
pub fn pick(concepts: &Concepts, now: u64) -> Vec<&Concept> {
    let rank = |c: &Concept| match c.status() {
        Status::Shaky => 0,
        Status::Landed => 1,
        _ if c.fading(now) => 2,
        Status::Solid => 3,
        Status::Mastered => 4,
        Status::Learning => 5,
    };
    let mut pool: Vec<&Concept> = concepts
        .by_recent()
        .into_iter()
        .filter(|c| !c.seen.is_empty() && now.saturating_sub(c.last) >= RESTED)
        .filter(|c| c.status() != Status::Learning)
        .collect();
    pool.sort_by(|a, b| rank(a).cmp(&rank(b)).then(a.last.cmp(&b.last)));
    let Some(&first) = pool.first() else {
        return Vec::new();
    };
    let mut out: Vec<&Concept> = vec![first];
    // Passes: (related to the first, from another lesson) in order of preference.
    for (related, other_lesson) in [(true, true), (true, false), (false, true), (false, false)] {
        for c in &pool {
            let taken = out.iter().any(|o| std::ptr::eq(*o, *c));
            let same_lesson = out.iter().any(|o| o.chat.is_some() && o.chat == c.chat);
            if out.len() < SIZE
                && !taken
                && (!related || concepts.related(first, c))
                && (!other_lesson || !same_lesson)
            {
                out.push(c);
            }
        }
    }
    if out.len() < 2 {
        out.clear();
    }
    out
}

/// Whether the picked ideas are easily confused with one another (all related to the
/// first), so the practice is about telling them apart.
pub fn close(concepts: &Concepts, ideas: &[&Concept]) -> bool {
    ideas.len() >= 2 && ideas[1..].iter().all(|c| concepts.related(ideas[0], c))
}

/// The learner's message asking to practise `ideas`; `close` when they are easily confused
/// ([`close`]).
pub fn message(ideas: &[&str], close: bool) -> String {
    let which = if close {
        "ideas that are easy to mix up"
    } else {
        "ideas from different lessons"
    };
    let apart = if close {
        " Pick questions where telling these ideas apart is the hard part."
    } else {
        ""
    };
    format!(
        "{HEADING}{} ideas\n\nGive me a short mixed practice on {which}: {}. One quick \
check at a time, in a mixed order, without telling me which idea each question is about.\
{apart} After each answer, a line or two on why, then the next.",
        ideas.len(),
        ideas.join("; ")
    )
}

/// The count line ("3 ideas") and the rest, if `message` asks for mixed practice.
pub fn read(message: &str) -> Option<(&str, &str)> {
    let rest = message.strip_prefix(HEADING)?;
    let (count, body) = rest.split_once('\n').unwrap_or((rest, ""));
    Some((count.trim(), body.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mastery::Evidence;
    use crate::teaching::Signal;

    const DAY: u64 = crate::palace::DAY;

    fn right() -> Option<Evidence> {
        Some(Evidence::Check {
            right: true,
            guessed: false,
            helped: false,
            sure: false,
        })
    }

    #[test]
    fn mixes_lessons_and_puts_weak_ideas_first() {
        let now = 60 * DAY;
        let mut cs = Concepts::default();
        assert!(pick(&cs, now).is_empty());
        // Lesson a: two landed ideas; lesson b: one shaky; lesson c: one still learning;
        // lesson e: one solid (right again a day after its lesson).
        cs.record("A1", Some("a"), right(), now - 5 * DAY);
        cs.record("A2", Some("a"), right(), now - 9 * DAY);
        cs.record("E1", Some("e"), right(), now - 20 * DAY);
        cs.record("E1", Some("e"), right(), now - 19 * DAY);
        assert_eq!(cs.get("E1").unwrap().status(), Status::Solid);
        cs.record("B1", Some("b"), right(), now - 2 * DAY);
        cs.record(
            "B1",
            Some("b"),
            Evidence::taught(Signal::Confused),
            now - 2 * DAY,
        );
        cs.record(
            "C1",
            Some("c"),
            Evidence::taught(Signal::Confused),
            now - DAY,
        );
        cs.record("Fresh", Some("d"), right(), now - 60);
        let names: Vec<&str> = pick(&cs, now).iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["B1", "A2", "E1"],
            "shaky, then landed, then solid; one per lesson first"
        );
        assert!(!close(&cs, &pick(&cs, now)));
        let m = message(&names, false);
        assert!(m.starts_with("Mixed practice · 3 ideas\n\nGive me a short mixed practice"));
        assert!(m.contains("from different lessons: B1; A2; E1. One quick check"));
        assert!(!m.contains("telling these ideas apart"));
        assert_eq!(read(&m).unwrap().0, "3 ideas");
        // One idea is nothing to mix.
        let mut one = Concepts::default();
        one.record("Only", Some("a"), right(), now - DAY);
        assert!(pick(&one, now).is_empty());
    }
    #[test]
    fn prefers_ideas_easily_confused_with_the_weakest() {
        let now = 60 * DAY;
        let ideas = |shared_foundation: bool| {
            let mut cs = Concepts::default();
            // The shaky idea is about engines; one landed idea shares its subject, another
            // builds on the same foundation, a third is about cells.
            cs.record("Compression", Some("a"), right(), now - 2 * DAY);
            cs.record(
                "Compression",
                Some("a"),
                Evidence::taught(Signal::Confused),
                now - 2 * DAY,
            );
            cs.record("Mitosis", Some("b"), right(), now - 9 * DAY);
            cs.record("Power stroke", Some("c"), right(), now - 5 * DAY);
            cs.record("Exhaust", Some("d"), right(), now - 4 * DAY);
            cs.record("Meiosis", Some("e"), right(), now - 8 * DAY);
            cs.set_subject("Compression", "Engines");
            cs.set_subject("Power stroke", "engines");
            cs.set_subject("Mitosis", "Biology");
            cs.set_subject("Meiosis", "Biology");
            cs.set_builds_on("Compression", &["Four-stroke cycle".into()]);
            if shared_foundation {
                cs.set_builds_on("Exhaust", &["four-stroke cycle".into()]);
            }
            cs
        };
        let cs = ideas(true);
        let picked = pick(&cs, now);
        let names: Vec<&str> = picked.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            ["Compression", "Power stroke", "Exhaust"],
            "ideas related to the shaky one before older unrelated ones"
        );
        assert!(close(&cs, &picked));
        let m = message(&names, true);
        assert!(m.contains("ideas that are easy to mix up: Compression; Power stroke; Exhaust."));
        assert!(m.contains("telling these ideas apart is the hard part."));
        // With only one related idea, an unrelated one from another lesson fills up.
        let cs = ideas(false);
        let picked = pick(&cs, now);
        let names: Vec<&str> = picked.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Compression", "Power stroke", "Mitosis"]);
        assert!(!close(&cs, &picked));
    }
}
