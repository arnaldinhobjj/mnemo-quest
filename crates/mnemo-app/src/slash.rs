//! Slash commands in the composer: typing "/" lists what the learner can ask for without
//! hunting for its button (a hint, another way, teach it back, a check, wrap up, a review,
//! mixed practice, a new chat, or a particular way of explaining). Each command does
//! exactly what its button does; one that can't run now stays listed, greyed, with why.

use mnemo_core::chat::Speaker;
use mnemo_core::teaching::Approach;

use crate::chat::{self, AnotherWay, HINTS};
use crate::{App, Message};

/// Longest text after "/" still read as a command.
const MAX_QUERY: usize = 24;

/// One command as the menu shows it.
#[derive(Debug, Clone)]
pub struct Entry {
    /// What follows the "/" ("hint", "song").
    pub name: String,
    /// What it does, in the learner's words.
    pub label: String,
    /// What it does when run, or why it can't run now.
    pub run: Result<Message, &'static str>,
}

/// What the commands depend on, read from the app ([`Ctx::of`]).
#[derive(Debug, Clone, Default)]
pub struct Ctx {
    /// The idea the chat is on (the latest reply's teaching block).
    pub concept: Option<String>,
    /// Ways of explaining already used on it in this chat.
    pub tried: Vec<Approach>,
    /// How far up the hint ladder the learner is on the current question.
    pub hint_step: usize,
    /// A quick check, fill-in or ordering question waits for an answer.
    pub open_check: bool,
    /// The chat's ideas, in order, once each.
    pub ideas: Vec<String>,
    /// A wrap-up is under way or was just graded.
    pub wrapping: bool,
    /// Quick checks and memory cards due for review, and how many of them are cards.
    pub due: usize,
    pub due_cards: usize,
    /// Ideas ready for mixed practice.
    pub practice: Vec<String>,
    /// Whether those ideas are easily confused ([`mnemo_core::practice::close`]).
    pub practice_close: bool,
    /// A reply is still coming in.
    pub busy: bool,
    /// Research first is on.
    pub research_on: bool,
    /// Why Research first can't be switched now (`None`: it can).
    pub no_research: Option<&'static str>,
}

impl Ctx {
    pub fn of(app: &App) -> Ctx {
        let messages = &app.conversation.messages;
        let notes = chat::teaching_notes(messages);
        let concept = notes.last().map(|n| n.concept.clone());
        let same = |c: &str| {
            concept
                .as_deref()
                .is_some_and(|k| k.eq_ignore_ascii_case(c))
        };
        let mut ideas: Vec<String> = Vec::new();
        for n in &notes {
            if !ideas.iter().any(|i| i.eq_ignore_ascii_case(&n.concept)) {
                ideas.push(n.concept.clone());
            }
        }
        let last = messages.last();
        let now = mnemo_core::chat_store::now_secs();
        let practice = mnemo_core::practice::pick(&app.concepts, now);
        Ctx {
            tried: notes
                .iter()
                .filter(|n| same(&n.concept))
                .map(|n| n.approach)
                .collect(),
            concept,
            hint_step: chat::hint_step(messages),
            open_check: last.is_some_and(|m| {
                chat::quiz_of(&m.text).is_some()
                    || chat::blank_of(&m.text).is_some()
                    || chat::order_of(&m.text).is_some()
            }),
            ideas,
            wrapping: messages
                .iter()
                .rev()
                .find(|m| m.speaker == Speaker::User)
                .is_some_and(|m| mnemo_core::recall::read(&m.text).is_some())
                || last.is_some_and(|m| chat::recall_of(&m.text).is_some()),
            due: app.checks.due_count(now),
            due_cards: app.checks.due_kinds(now).1,
            practice: practice.iter().map(|c| c.name.clone()).collect(),
            practice_close: mnemo_core::practice::close(&app.concepts, &practice),
            busy: app.conversation.is_streaming(),
            research_on: app.research_first,
            no_research: app.can_research().err(),
        }
    }
}

/// The command typed so far, without its "/" and in lower case: `Some` while the composer
/// holds only "/" and a word (no spaces or new lines), `None` for anything else.
pub fn query(text: &str) -> Option<String> {
    let rest = text.trim_end().strip_prefix('/')?;
    (rest.chars().count() <= MAX_QUERY && !rest.chars().any(char::is_whitespace))
        .then(|| rest.to_lowercase())
}

/// The name an approach goes by after "/" ("hands-on").
fn approach_name(a: Approach) -> String {
    a.key().replace('_', "-")
}

/// What the learner asks for to get a check of one kind on `concept`.
pub fn check_request(kind: &str, concept: &str) -> String {
    match kind {
        "blank" => format!("Give me a fill-in-the-blank on “{concept}”."),
        "order" => format!("Ask me to put the steps of “{concept}” in order."),
        _ => format!("Give me a quick check on “{concept}”."),
    }
}

/// Whether a learner message is one of [`check_request`]'s: it asks to be checked, not
/// taught, so the reply puts nothing in front of the learner but the question.
pub fn is_check_request(text: &str) -> bool {
    ["quiz", "blank", "order"].iter().any(|kind| {
        let whole = check_request(kind, "\u{0}");
        let (before, after) = whole.split_once('\u{0}').unwrap_or((&whole, ""));
        text.len() > before.len() + after.len() && text.starts_with(before) && text.ends_with(after)
    })
}

/// Every command, in menu order: the everyday ones, then one per way of explaining.
fn all(ctx: &Ctx) -> Vec<(Entry, &'static [&'static str])> {
    const WAIT: &str = "Wait for the reply to finish";
    const LESSON: &str = "After a lesson";
    const ANSWER: &str = "Answer the open check first";
    // Sends `message` when nothing stops it.
    let send = |message: String, needs_idea: bool, no_check: bool| {
        if ctx.busy {
            Err(WAIT)
        } else if needs_idea && ctx.concept.is_none() {
            Err(LESSON)
        } else if no_check && ctx.open_check {
            Err(ANSWER)
        } else {
            Ok(Message::ChatSuggest(message))
        }
    };
    let concept = ctx.concept.clone().unwrap_or_default();
    let step = ctx.hint_step.min(HINTS.len() - 1);
    let mut out: Vec<(Entry, &'static [&'static str])> = vec![
        (
            Entry {
                name: "hint".into(),
                label: [
                    "A hint for the last question",
                    "Another hint, still not the answer",
                    "Your try, then the answer step by step",
                ][step]
                    .into(),
                run: if ctx.hint_step >= HINTS.len() {
                    Err("You've seen the answer")
                } else if step + 1 == HINTS.len() {
                    // "Show me" asks for a try first (the composer's attempt mode).
                    send(HINTS[step].into(), true, true).map(|_| Message::AttemptFirst)
                } else {
                    send(HINTS[step].into(), true, true)
                },
            },
            &["help", "nudge", "clue"],
        ),
        (
            Entry {
                name: "another".into(),
                label: "Explain it another way (Mnemo picks)".into(),
                run: send(AnotherWay::Any.request(), true, false),
            },
            &["again", "explain", "lost", "confused"],
        ),
        (
            Entry {
                name: "teach".into(),
                label: "Teach it back in your own words".into(),
                run: if ctx.busy {
                    Err(WAIT)
                } else {
                    ctx.concept.clone().map(Message::TeachBack).ok_or(LESSON)
                },
            },
            &["feynman", "explain-back", "back"],
        ),
        (
            Entry {
                name: "quiz".into(),
                label: "A quick check on this idea".into(),
                run: send(check_request("quiz", &concept), true, true),
            },
            &["check", "test"],
        ),
        (
            Entry {
                name: "blank".into(),
                label: "Fill in the missing word".into(),
                run: send(check_request("blank", &concept), true, true),
            },
            &["fill", "gap", "recall-word"],
        ),
        (
            Entry {
                name: "order".into(),
                label: "Put its steps in order".into(),
                run: send(check_request("order", &concept), true, true),
            },
            &["sequence", "sort"],
        ),
        (
            Entry {
                name: "wrap".into(),
                label: format!(
                    "Wrap up: recall this chat's {} from memory",
                    match ctx.ideas.len() {
                        0 | 1 => "ideas".to_string(),
                        n => format!("{n} ideas"),
                    }
                ),
                run: if ctx.ideas.len() < 2 {
                    Err("Needs two ideas in this chat")
                } else if ctx.wrapping {
                    Err("Already wrapping up")
                } else {
                    send(mnemo_core::recall::message(&ctx.ideas), false, true)
                },
            },
            &["recall", "summary", "sum-up"],
        ),
        (
            Entry {
                name: "review".into(),
                label: match ctx.due {
                    0 => "Review your due quick checks and memory cards".to_string(),
                    n => format!(
                        "Review the {} due",
                        mnemo_core::checks::due_words(
                            n.saturating_sub(ctx.due_cards),
                            ctx.due_cards
                        )
                    ),
                },
                run: if ctx.due == 0 {
                    Err("Nothing due now")
                } else if ctx.busy {
                    Err(WAIT)
                } else {
                    Ok(Message::ReviewStart)
                },
            },
            &["due", "spaced", "revise"],
        ),
        (
            Entry {
                name: "cards".into(),
                label: "Open your memory cards, or write a new one".into(),
                run: Ok(Message::ToggleCards),
            },
            &["flashcards", "anki", "deck"],
        ),
        (
            Entry {
                name: "practice".into(),
                label: if ctx.practice.is_empty() {
                    "Mixed practice on earlier ideas".to_string()
                } else {
                    format!("Mixed practice on {} earlier ideas", ctx.practice.len())
                },
                run: if ctx.practice.is_empty() {
                    Err("No earlier ideas have rested long enough")
                } else {
                    let names: Vec<&str> = ctx.practice.iter().map(String::as_str).collect();
                    send(
                        mnemo_core::practice::message(&names, ctx.practice_close),
                        false,
                        false,
                    )
                },
            },
            &["mixed", "interleave", "mix"],
        ),
        (
            Entry {
                name: "research".into(),
                label: if ctx.research_on {
                    "Research first: on. Turn it off".into()
                } else {
                    "Research first: a reviewed paper, then the lesson".into()
                },
                run: match ctx.no_research {
                    Some(why) => Err(why),
                    None => Ok(Message::ResearchToggle),
                },
            },
            &["paper", "sources", "cite"],
        ),
        (
            Entry {
                name: "new".into(),
                label: "Start a new chat".into(),
                run: Ok(Message::ChatNew),
            },
            &["clear", "reset", "chat"],
        ),
    ];
    for a in Approach::ALL {
        let tried = ctx.tried.contains(&a);
        out.push((
            Entry {
                name: approach_name(a),
                label: format!(
                    "Explain it {}{}",
                    a.label(),
                    if tried { " · tried in this chat" } else { "" }
                ),
                run: send(AnotherWay::Way(a).request(), true, false),
            },
            &[],
        ));
    }
    out
}

/// The commands matching what was typed after "/" (by the start of its name, or from three
/// letters on of another word for it), the ones that can run first. A bare "/" lists the everyday commands without the ways
/// of explaining, which [`ways_hint`] then names.
pub fn matches(ctx: &Ctx, query: &str) -> Vec<Entry> {
    let ways = Approach::ALL.map(approach_name);
    let mut out: Vec<Entry> = all(ctx)
        .into_iter()
        .filter(|(e, aliases)| {
            if query.is_empty() {
                !ways.contains(&e.name)
            } else {
                // Other words only from three letters on, so "/s" lists the names with s.
                e.name.starts_with(query)
                    || (query.chars().count() >= 3 && aliases.iter().any(|a| a.starts_with(query)))
            }
        })
        .map(|(e, _)| e)
        .collect();
    out.sort_by_key(|e| e.run.is_err());
    out
}

/// The line under a bare "/" naming the ways of explaining that have commands too.
pub fn ways_hint() -> String {
    let names: Vec<String> = [
        Approach::Song,
        Approach::Story,
        Approach::Picture,
        Approach::Analogy,
        Approach::Examples,
    ]
    .iter()
    .map(|a| format!("/{}", approach_name(*a)))
    .collect();
    format!("Or a way of explaining: {}…", names.join(", "))
}

/// How many of `entries` can run now (they come first).
pub fn runnable(entries: &[Entry]) -> usize {
    entries.iter().filter(|e| e.run.is_ok()).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson() -> Ctx {
        Ctx {
            concept: Some("Cam timing".into()),
            tried: vec![Approach::Analogy],
            ideas: vec!["Cam timing".into()],
            ..Ctx::default()
        }
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn reads_only_a_slash_and_one_word() {
        assert_eq!(query("/"), Some(String::new()));
        assert_eq!(query("/Hint"), Some("hint".into()));
        assert_eq!(query("/hint\n"), Some("hint".into()), "a trailing new line");
        assert_eq!(query("/hint me"), None);
        assert_eq!(query("hint"), None);
        assert_eq!(query(" /hint"), None);
        assert_eq!(query("/usr/local/bin/something-very-long-indeed"), None);
    }

    #[test]
    fn a_bare_slash_lists_everyday_commands_runnable_first() {
        let all = matches(&lesson(), "");
        assert!(!names(&all).contains(&"song"), "ways come by name only");
        let n = runnable(&all);
        assert_eq!(
            names(&all[..n]),
            ["hint", "another", "teach", "quiz", "blank", "order", "cards", "research", "new"]
        );
        assert_eq!(names(&all[n..]), ["wrap", "review", "practice"]);
        assert_eq!(
            all.iter()
                .find(|e| e.name == "wrap")
                .unwrap()
                .run
                .as_ref()
                .err(),
            Some(&"Needs two ideas in this chat")
        );
    }

    #[test]
    fn commands_match_by_name_or_another_word() {
        let ctx = lesson();
        assert_eq!(names(&matches(&ctx, "s")), ["steps", "story", "song"]);
        assert_eq!(names(&matches(&ctx, "test")), ["quiz"]);
        assert_eq!(names(&matches(&ctx, "hands")), ["hands-on"]);
        assert!(matches(&ctx, "zzz").is_empty());
        let analogy = &matches(&ctx, "analogy")[0];
        assert_eq!(
            analogy.label,
            "Explain it with an analogy · tried in this chat"
        );
        match &analogy.run {
            Ok(Message::ChatSuggest(m)) => {
                assert_eq!(m, "I don't get it yet. Can you explain it with an analogy?")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn says_why_a_command_cannot_run() {
        let empty = Ctx::default();
        let hint = &matches(&empty, "hint")[0];
        assert_eq!(hint.run.as_ref().err(), Some(&"After a lesson"));
        let research = &matches(&empty, "research")[0];
        assert!(matches!(research.run, Ok(Message::ResearchToggle)));
        assert_eq!(
            research.label,
            "Research first: a reviewed paper, then the lesson"
        );
        let mid_chat = Ctx {
            research_on: true,
            no_research: Some("Only at the start of a chat"),
            ..lesson()
        };
        let research = &matches(&mid_chat, "paper")[0];
        assert_eq!(research.label, "Research first: on. Turn it off");
        assert_eq!(
            research.run.as_ref().err(),
            Some(&"Only at the start of a chat")
        );
        let new = &matches(&empty, "new")[0];
        assert!(matches!(new.run, Ok(Message::ChatNew)));

        let checking = Ctx {
            open_check: true,
            ..lesson()
        };
        assert_eq!(
            matches(&checking, "quiz")[0].run.as_ref().err(),
            Some(&"Answer the open check first")
        );
        let busy = Ctx {
            busy: true,
            ..lesson()
        };
        assert_eq!(
            matches(&busy, "teach")[0].run.as_ref().err(),
            Some(&"Wait for the reply to finish")
        );
        let shown = Ctx {
            hint_step: 3,
            ..lesson()
        };
        assert_eq!(
            matches(&shown, "hint")[0].run.as_ref().err(),
            Some(&"You've seen the answer")
        );
        let due = Ctx {
            due: 2,
            ..Ctx::default()
        };
        let review = &matches(&due, "review")[0];
        assert_eq!(review.label, "Review the 2 quick checks due");
        let mixed = Ctx {
            due: 3,
            due_cards: 2,
            ..Ctx::default()
        };
        assert_eq!(
            matches(&mixed, "review")[0].label,
            "Review the 1 quick check and 2 memory cards due"
        );
        // The cards panel opens from anywhere, by its name or by what people call it.
        assert!(matches!(
            matches(&Ctx::default(), "cards")[0].run,
            Ok(Message::ToggleCards)
        ));
        assert_eq!(matches(&Ctx::default(), "anki")[0].name, "cards");
        assert!(matches!(review.run, Ok(Message::ReviewStart)));
    }
}
