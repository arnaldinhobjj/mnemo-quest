//! The main chat panel (PLAN.md §11), on the left of the window like claude.ai's chat next
//! to an open artifact. Replies render as Markdown and stream in word by word.
//!
//! No AI provider is connected yet, so replies are honest placeholders built by
//! [`placeholder_reply`]; the streaming, Markdown, composer and Activity steps are the real
//! thing and stay when a provider is plugged in.

use iced::font::Weight;
use iced::keyboard::{self, key};
use iced::widget::{
    button, canvas, column, container, markdown, mouse_area, pick_list, responsive, row,
    scrollable, text, text_editor, text_input, tooltip, Column, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Padding, Theme};
use mnemo_core::blank::{self, Blank};
use mnemo_core::chat::{ChatMessage, Speaker};
use mnemo_core::checks::Check;
use mnemo_core::diagnosis::{self, Diagnosis, Pick};
use mnemo_core::feedback::{self, Feedback};
use mnemo_core::mastery;
use mnemo_core::order::{self, Order};
use mnemo_core::palace::{self, Lesson};
use mnemo_core::quiz::{self, Quiz};
use mnemo_core::recall::{self, Recall};
use mnemo_core::teaching::{self, Approach, Note};
use mnemo_core::video::{self, Storyboard};
use mnemo_core::Depth;

use crate::ui::{self, icon, BORDER, FAINT, MUTED, TEXT};
use crate::{ai_ui, slash, voice_ui, AiMsg, App, Message, PlayerPlace, Playing, VoiceMsg};
use mnemo_app::animations::{self, Animation, Segment};
use mnemo_app::research;

/// A rendered piece of a message: Markdown, a teaching animation, or the objects a lesson
/// put in the memory palace.
pub enum ReplyBlock {
    Markdown(Box<markdown::Content>),
    Animation(Animation),
    Palace(Lesson),
    /// A lesson's explainer video (its storyboard; the clips are made in the background).
    Video(Storyboard),
    /// How this reply teaches: shown as one small line ("Explained as a song").
    Teaching(Note),
    /// A check question answered with one click.
    Quiz(Quiz),
    /// A fill-in-the-blank check: the learner types the missing word.
    Blank(Blank),
    /// A "put these in order" check: the learner taps the steps into place.
    Order(Order),
    /// Feedback on the learner's own explanation (teaching it back).
    Feedback(Feedback),
    /// How well each idea was recalled when wrapping up.
    Recall(Recall),
    /// Memory cards the reply made for later reviews.
    Cards(mnemo_core::flash::Set),
    /// The questions asked before a lesson, to find out what the learner already knows.
    Diagnose(Diagnosis),
}

/// Parses a message's text into the blocks shown in the chat.
pub fn blocks(reply: &str) -> Vec<ReplyBlock> {
    let mut out = Vec::new();
    for piece in split_palace(reply) {
        match piece {
            Err(lesson) => out.push(ReplyBlock::Palace(lesson)),
            Ok(text) => {
                for piece in split_fence(text, VIDEO_FENCE, video::parse_block) {
                    match piece {
                        Err(board) => out.push(ReplyBlock::Video(board)),
                        Ok(text) => text_blocks(text, &mut out),
                    }
                }
            }
        }
    }
    out
}

/// The teaching notes, quizzes, feedback, animations and Markdown in a piece of reply text.
fn text_blocks(text: &str, out: &mut Vec<ReplyBlock>) {
    fenced(
        text,
        TEACHING_FENCE,
        teaching::parse_block,
        ReplyBlock::Teaching,
        out,
        &|t, out| {
            fenced(
                t,
                QUIZ_FENCE,
                quiz::parse_block,
                ReplyBlock::Quiz,
                out,
                &|t, out| {
                    fenced(
                        t,
                        BLANK_FENCE,
                        blank::parse_block,
                        ReplyBlock::Blank,
                        out,
                        &|t, out| {
                            fenced(
                                t,
                                COMPLETE_FENCE,
                                blank::parse_complete,
                                ReplyBlock::Blank,
                                out,
                                &rest_blocks,
                            )
                        },
                    )
                },
            )
        },
    );
}

/// Ordering checks, teach-back feedback, wrap-up grades, then animations and Markdown.
fn rest_blocks(text: &str, out: &mut Vec<ReplyBlock>) {
    fenced(
        text,
        ORDER_FENCE,
        order::parse_block,
        ReplyBlock::Order,
        out,
        &|t, out| {
            fenced(
                t,
                FEEDBACK_FENCE,
                feedback::parse_block,
                ReplyBlock::Feedback,
                out,
                &|t, out| {
                    fenced(
                        t,
                        RECALL_FENCE,
                        recall::parse_block,
                        ReplyBlock::Recall,
                        out,
                        &|t, out| {
                            fenced(
                                t,
                                CARDS_FENCE,
                                mnemo_core::flash::parse_block,
                                ReplyBlock::Cards,
                                out,
                                &|t, out| {
                                    fenced(
                                        t,
                                        DIAGNOSE_FENCE,
                                        diagnosis::parse_block,
                                        ReplyBlock::Diagnose,
                                        out,
                                        &plain_blocks,
                                    )
                                },
                            )
                        },
                    )
                },
            )
        },
    );
}

/// Splits out one kind of fenced block, handing the text around them to `rest`.
fn fenced<T>(
    text: &str,
    fence: &str,
    parse: impl Fn(&str) -> Option<T>,
    wrap: fn(T) -> ReplyBlock,
    out: &mut Vec<ReplyBlock>,
    rest: &dyn Fn(&str, &mut Vec<ReplyBlock>),
) {
    for piece in split_fence(text, fence, parse) {
        match piece {
            Err(found) => out.push(wrap(found)),
            Ok(text) => rest(text, out),
        }
    }
}

/// Animations and Markdown.
fn plain_blocks(text: &str, out: &mut Vec<ReplyBlock>) {
    out.extend(animations::split(text).into_iter().map(|seg| match seg {
        Segment::Text(t) => {
            ReplyBlock::Markdown(Box::new(markdown::Content::parse(&keep_quote_lines(t))))
        }
        Segment::Animation(a) => ReplyBlock::Animation(a),
    }))
}

const PALACE_FENCE: &str = "```palace";
const VIDEO_FENCE: &str = "```video";
const TEACHING_FENCE: &str = "```teaching";
const QUIZ_FENCE: &str = "```quiz";
const FEEDBACK_FENCE: &str = "```feedback";
const RECALL_FENCE: &str = "```recall";
const BLANK_FENCE: &str = "```blank";
const COMPLETE_FENCE: &str = "```complete";
const ORDER_FENCE: &str = "```order";
const CARDS_FENCE: &str = "```cards";

/// The memory cards a finished reply made, to keep.
pub fn card_sets(reply: &str) -> Vec<mnemo_core::flash::Set> {
    blocks(reply)
        .into_iter()
        .filter_map(|b| match b {
            ReplyBlock::Cards(set) => Some(set),
            _ => None,
        })
        .collect()
}

const DIAGNOSE_FENCE: &str = "```diagnose";

/// The questions a reply asks before a lesson, if any (the ones a "Before we start:"
/// message answers).
pub fn diagnosis_of(reply: &str) -> Option<Diagnosis> {
    split_fence(reply, DIAGNOSE_FENCE, diagnosis::parse_block)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// The last ordering check in a reply, if any (the one a "My order" message answers).
pub fn order_of(reply: &str) -> Option<Order> {
    blocks(reply)
        .into_iter()
        .filter_map(|b| match b {
            ReplyBlock::Order(o) => Some(o),
            _ => None,
        })
        .last()
}

/// The last fill-in-the-blank check in a reply, if any (the one a "Filled in" message
/// answers).
pub fn blank_of(reply: &str) -> Option<Blank> {
    blocks(reply)
        .into_iter()
        .filter_map(|b| match b {
            ReplyBlock::Blank(b) => Some(b),
            _ => None,
        })
        .last()
}

/// The grading of a wrap-up in a reply, if any.
pub fn recall_of(reply: &str) -> Option<Recall> {
    blocks(reply).into_iter().find_map(|b| match b {
        ReplyBlock::Recall(r) => Some(r),
        _ => None,
    })
}

/// The last quiz in a reply, if any (the one a "My answer" message answers).
pub fn quiz_of(reply: &str) -> Option<Quiz> {
    let mut found = None;
    for b in blocks(reply) {
        if let ReplyBlock::Quiz(q) = b {
            found = Some(q);
        }
    }
    found
}

/// The feedback on a teach-back in a reply, if any.
pub fn feedback_of(reply: &str) -> Option<Feedback> {
    blocks(reply).into_iter().find_map(|b| match b {
        ReplyBlock::Feedback(f) => Some(f),
        _ => None,
    })
}

/// Keeps each line of a blockquote on its own line (a song's lyrics, a poem), which
/// Markdown would otherwise join into one paragraph: a hard break ends every quoted line
/// that is followed by another non-empty quoted line.
pub fn keep_quote_lines(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let quoted = |l: &str| {
        let t = l.trim_start();
        t.starts_with('>') && !t.trim_start_matches('>').trim().is_empty()
    };
    let mut out = String::with_capacity(text.len() + 16);
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        let next_quoted = lines.get(i + 1).is_some_and(|n| quoted(n));
        if quoted(line) && next_quoted && !line.ends_with("  ") && !line.ends_with('\\') {
            out.push_str("  ");
        }
        if i + 1 < lines.len() {
            out.push('\n');
        }
    }
    out
}

/// The teaching note of each finished reply in a conversation, oldest first (the last
/// block of a reply, if it has several).
pub fn teaching_notes(messages: &[ChatMessage]) -> Vec<Note> {
    messages
        .iter()
        .filter(|m| m.speaker == Speaker::Mnemo && !m.streaming)
        .filter_map(|m| teaching_note(&m.text))
        .collect()
}

/// The teaching note of one reply. A reply that only asks what the learner already knows
/// teaches nothing yet, so it has none, whatever it holds.
pub fn teaching_note(reply: &str) -> Option<Note> {
    if diagnosis_of(reply).is_some() {
        return None;
    }
    split_fence(reply, TEACHING_FENCE, teaching::parse_block)
        .into_iter()
        .filter_map(Result::err)
        .next_back()
}

/// A choice in the "Explain it another way" picker under the latest reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnotherWay {
    /// Let Mnemo choose.
    Any,
    Way(Approach),
    /// The way that made this idea land in an earlier chat.
    Worked(Approach),
}

/// How every "explain it another way" request starts.
const NOT_YET: &str = "I don't get it yet.";

impl AnotherWay {
    /// What the learner's message says when they pick it.
    pub fn request(self) -> String {
        match self {
            AnotherWay::Any => format!("{NOT_YET} Can you explain it another way?"),
            AnotherWay::Way(a) | AnotherWay::Worked(a) => {
                format!("{NOT_YET} Can you explain it {}?", a.label())
            }
        }
    }
}

impl std::fmt::Display for AnotherWay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AnotherWay::Any => f.write_str("Your choice"),
            AnotherWay::Way(a) => write!(f, "{a}"),
            AnotherWay::Worked(a) => write!(f, "{a} · worked before"),
        }
    }
}

/// What the learner says with "I get it".
pub const GOT_IT: &str = "I get it now.";

/// The hint ladder for the question a reply ends with: a nudge, a narrower nudge, then the
/// worked answer. Each is an ordinary learner message.
pub const HINTS: [&str; 3] = [
    "Give me a hint, not the answer.",
    "Another hint, please. Still not the answer.",
    "Show me the answer, step by step.",
];

/// How a learner's try before the worked answer starts ([`attempt_message`]).
pub const ATTEMPT_PREFIX: &str = "My try: ";

/// What **Show me** sends with the learner's try: the try, then the request for the worked
/// answer against it. Trying first, however roughly, helps when the answer follows.
pub fn attempt_message(attempt: &str) -> String {
    format!(
        "{ATTEMPT_PREFIX}{}\n\nShow me the answer, step by step, against my try.",
        attempt.trim()
    )
}

/// What **I can't start** sends instead of a try.
pub const CANT_START: &str = "I can't start. Show me the answer, step by step.";

/// Whether a learner message is a step of the hint ladder: a hint request, a try with the
/// worked answer, or "I can't start".
fn is_hint_step(text: &str) -> bool {
    HINTS.contains(&text) || text == CANT_START || text.starts_with(ATTEMPT_PREFIX)
}

/// Whether a learner message answers a quick check (a pick, a filled blank or an order).
fn check_answer(text: &str) -> bool {
    [
        mnemo_core::quiz::ANSWER_PREFIX,
        mnemo_core::blank::ANSWER_PREFIX,
        mnemo_core::order::ANSWER_PREFIX,
    ]
    .iter()
    .any(|p| text.starts_with(p))
}

/// Whether the reply at `i` only asks about its idea, without putting the idea itself in
/// front of the learner: the reply to a refresher, a wrap-up or a mixed-practice request,
/// the next check of a mixed practice, and a check the learner asked for when the reply
/// before it only asked too. An answer to such a reply comes from memory, so after a rest
/// it can prove the idea was learnt (`mastery::LATER`); an answer under an explanation
/// only shows what is still in mind.
pub fn asks_only(messages: &[ChatMessage], i: usize) -> bool {
    let practice = messages
        .first()
        .is_some_and(|m| mnemo_core::practice::read(&m.text).is_some());
    let mut i = i;
    loop {
        let Some(asked) = i
            .checked_sub(1)
            .and_then(|k| messages.get(k))
            .filter(|m| m.speaker == Speaker::User)
        else {
            return false;
        };
        let t = asked.text.as_str();
        if mastery::read_refresher(t).is_some()
            || mnemo_core::recall::read(t).is_some()
            || mnemo_core::practice::read(t).is_some()
            || (practice && check_answer(t))
        {
            return true;
        }
        // A check asked for adds nothing to the screen: it is as the reply before it was.
        if !crate::slash::is_check_request(t) || i < 2 {
            return false;
        }
        i -= 2;
    }
}

/// Whether a learner message is in their own words, not one a button sends (a check's
/// answer, a hint request, "I get it", "explain it another way", a request for a check, or
/// a headed request such as a teach-back).
pub fn own_words(text: &str) -> bool {
    let t = text.trim();
    !(t.is_empty()
        || mnemo_core::chat::headed(t)
        || check_answer(t)
        || HINTS.contains(&t)
        || t == GOT_IT
        || diagnosis::skipped(t)
        || t.starts_with(NOT_YET)
        || crate::slash::is_check_request(t))
}

/// Whether the reply at `i` answers the learner recalling `concept` from memory: their
/// own words, in answer to the question a refresher on that concept opened with. How well
/// they recalled it is the reply's teaching signal.
pub fn recalled_for(messages: &[ChatMessage], i: usize, concept: &str) -> bool {
    let user = |k: Option<usize>| {
        k.and_then(|k| messages.get(k))
            .filter(|m| m.speaker == Speaker::User)
    };
    let answered = user(i.checked_sub(1)).is_some_and(|m| own_words(&m.text));
    let refreshed = user(i.checked_sub(3)).is_some_and(|m| {
        mastery::read_refresher(&m.text)
            .is_some_and(|(c, _)| c.trim().eq_ignore_ascii_case(concept.trim()))
    });
    answered && refreshed
}

/// How many steps of the hint ladder the learner has already used on the current question:
/// the hint requests since their last other message.
pub fn hint_step(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .rev()
        .filter(|m| m.speaker == Speaker::User)
        .take_while(|m| is_hint_step(&m.text))
        .count()
}

/// Splits reply text at its ```` ```palace ```` blocks: text pieces, and the lessons the
/// blocks hold. A block still streaming in is hidden; one that isn't valid is dropped.
fn split_palace(reply: &str) -> Vec<Result<&str, Lesson>> {
    split_fence(reply, PALACE_FENCE, palace::parse_block)
}

/// Splits reply text at its `fence` blocks: text pieces, and what `parse` makes of each
/// block's body.
fn split_fence<'a, T>(
    reply: &'a str,
    fence: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Vec<Result<&'a str, T>> {
    let mut out = Vec::new();
    let mut rest = reply;
    loop {
        let Some(start) = animations::find_fence(rest, fence) else {
            if !rest.trim().is_empty() {
                out.push(Ok(rest));
            }
            return out;
        };
        if !rest[..start].trim().is_empty() {
            out.push(Ok(&rest[..start]));
        }
        let body = start + fence.len();
        let Some(close) = rest.get(body..).and_then(|b| b.find("\n```")) else {
            return out;
        };
        if let Some(found) = parse(&rest[body..body + close]) {
            out.push(Err(found));
        }
        rest = &rest[body + close + 4..];
    }
}

/// The memory-palace lessons in a finished reply, to store.
pub fn palace_lessons(reply: &str) -> Vec<Lesson> {
    split_palace(reply)
        .into_iter()
        .filter_map(Result::err)
        .collect()
}

/// The explainer video a finished reply asks for, if any.
pub fn video_board(reply: &str) -> Option<Storyboard> {
    split_palace(reply)
        .into_iter()
        .filter_map(Result::ok)
        .flat_map(|t| split_fence(t, VIDEO_FENCE, video::parse_block))
        .find_map(Result::err)
}

/// Playback of one animation in the chat.
#[derive(Debug, Clone, Copy, Default)]
pub struct AnimClock {
    pub t: f32,
    pub paused: bool,
}

/// Width of the chat column next to the 3D workspace.
pub const WIDTH: f32 = 430.0;
/// Widest the conversation gets when the chat fills the window, like claude.ai.
pub const READING_WIDTH: f32 = 760.0;

/// Widget id of the composer, so new chats and suggestions can focus it.
pub const COMPOSER: &str = "chat-composer";
/// Ids of the past-chats search box, the rename box and the message edit box.
pub const SEARCH: &str = "chat-search";
pub const RENAME: &str = "chat-rename";
pub const EDIT: &str = "chat-edit";
pub const KEY: &str = "chat-api-key";
pub const VIDEO_KEY: &str = "chat-video-key";
/// The text box of the open fill-in-the-blank check.
pub const BLANK: &str = "chat-blank";

/// The model the next reply is meant to use (shown in the composer's model picker).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModelChoice {
    #[default]
    ClaudeOpus,
    ClaudeSonnet,
    ClaudeHaiku,
    Local,
}

impl ModelChoice {
    /// The Claude model behind this choice (`None` for a local model).
    pub fn claude(self) -> Option<mnemo_llm::anthropic::Model> {
        use mnemo_llm::anthropic::Model;
        match self {
            ModelChoice::ClaudeOpus => Some(Model::Opus),
            ModelChoice::ClaudeSonnet => Some(Model::Sonnet),
            ModelChoice::ClaudeHaiku => Some(Model::Haiku),
            ModelChoice::Local => None,
        }
    }

    /// How the choice is kept in `ai.json` (`chat_model`).
    pub fn id(self) -> &'static str {
        match self {
            ModelChoice::ClaudeOpus => "opus",
            ModelChoice::ClaudeSonnet => "sonnet",
            ModelChoice::ClaudeHaiku => "haiku",
            ModelChoice::Local => "local",
        }
    }

    pub fn from_id(id: &str) -> Option<ModelChoice> {
        Self::ALL.into_iter().find(|m| m.id() == id.trim())
    }

    /// The model to start with: the one kept from last time while it can still answer (the
    /// local AI needs a chosen model), else the local AI when it is connected and Claude is
    /// not, else the default.
    pub fn at_launch(kept: &str, claude: bool, local: bool) -> ModelChoice {
        match Self::from_id(kept) {
            Some(ModelChoice::Local) if !local => {}
            Some(m) => return m,
            None => {}
        }
        if !claude && local {
            ModelChoice::Local
        } else {
            ModelChoice::default()
        }
    }

    pub const ALL: [ModelChoice; 4] = [
        ModelChoice::ClaudeOpus,
        ModelChoice::ClaudeSonnet,
        ModelChoice::ClaudeHaiku,
        ModelChoice::Local,
    ];
}

impl std::fmt::Display for ModelChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ModelChoice::ClaudeOpus => "Claude Opus 5.5",
            ModelChoice::ClaudeSonnet => "Claude Sonnet 5.5",
            ModelChoice::ClaudeHaiku => "Claude Haiku 5.5",
            ModelChoice::Local => "Local AI",
        })
    }
}

/// Starts the note added to a reply that failed.
pub const FAILED: &str = "**Couldn't get a reply.** ";
const PLACEHOLDER: &str = "**No AI is connected yet**";

/// The part of a saved reply that the model wrote, to send back as history: placeholder
/// replies and failure notes are the app's own words, so they are left out.
pub fn model_text(reply: &str) -> &str {
    if reply.starts_with(PLACEHOLDER) || reply.starts_with(FAILED) {
        return "";
    }
    match reply.find(&format!("\n\n{FAILED}")) {
        Some(i) => &reply[..i],
        None => reply,
    }
}

/// What a placeholder reply can mention about the current context.
pub struct ReplyContext<'a> {
    pub question: &'a str,
    pub depth: Depth,
    pub model: ModelChoice,
    pub scene: &'a str,
    pub parts: usize,
    pub selected: Option<&'a str>,
    pub project: Option<&'a str>,
}

/// The reply shown while no AI is connected. It says so plainly, and shows what a real
/// answer would draw on, so the streaming and Markdown rendering can be judged.
pub fn placeholder_reply(c: &ReplyContext<'_>) -> String {
    // Keep the echoed question from breaking the Markdown around it.
    let mut q: String = c
        .question
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|ch| !matches!(ch, '*' | '_' | '`' | '[' | ']' | '#'))
        .collect();
    if q.chars().count() > 90 {
        q = q.chars().take(90).collect::<String>() + "…";
    }
    let selection = match c.selected {
        Some(part) => format!(", with the **{}** selected", part.to_lowercase()),
        None => String::new(),
    };
    let project = match c.project {
        Some(name) => format!("the notes and files in the **{name}** project"),
        None => "your project's notes and files, once you create a project".into(),
    };
    let shown = animations::for_question(c.question);
    let animations = if shown.is_empty() {
        String::new()
    } else {
        let blocks: Vec<String> = shown
            .iter()
            .map(|a| format!("```animation\n{}\n```", a.name()))
            .collect();
        format!(
            "\n\nMeanwhile, {} how it works:\n\n{}",
            if shown.len() == 1 {
                "this animation shows"
            } else {
                "these animations show"
            },
            blocks.join("\n\n")
        )
    };
    format!(
        "{PLACEHOLDER}, so this is a placeholder reply. It streams in and \
         renders Markdown the same way real answers will.\n\n\
         With a provider connected, Mnemo would answer *“{q}”* at the **{depth}** depth \
         ({goal}) using **{model}**, drawing on:\n\n\
         - the 3D model: *{scene}* ({parts} parts){selection}\n\
         - {project}\n\
         - what you already know, from the Brain\n\n\
         To get real answers, press **Connect Claude** under the message box and paste an \
         Anthropic API key, or press **AI team** there to connect an AI that runs on this \
         computer.\
         {animations}",
        depth = c.depth,
        goal = c.depth.goal(),
        model = c.model,
        scene = c.scene,
        parts = c.parts,
    )
}

/// Questions offered on an empty chat, about what is on screen.
pub fn suggestions(app: &App) -> Vec<String> {
    let part = app
        .selected
        .map(|i| app.scene.parts[i].name.to_lowercase())
        .unwrap_or_else(|| "cylinder head".into());
    vec![
        {
            // "the inline four-cylinder engine", but "my engine", not "the my engine".
            let name = app.scene.name.to_lowercase();
            let starts = |w: &str| name.starts_with(w);
            if starts("my ") || starts("the ") || starts("a ") || starts("an ") {
                format!("How does {name} work?")
            } else {
                format!("How does the {name} work?")
            }
        },
        format!("What does the {part} do?"),
        "Quiz me on the parts of this model".into(),
    ]
}

/// What a key does on the open quick check or review (see `App::answer_target`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerKey {
    /// Pick option k: keys 1–5, or A–E when nothing has focus.
    Pick(usize),
    /// Next, Finish or Done on a review: Enter.
    Next,
    /// Close the review: Esc, when nothing has focus.
    Close,
}

/// The answer key `key` stands for. Letters and Esc count only when nothing has focus
/// (`letters`): in the composer a message may well start with "a" or "c", but hardly ever
/// with a lone digit.
pub fn answer_key(key: &keyboard::Key, letters: bool) -> Option<AnswerKey> {
    match key {
        keyboard::Key::Named(key::Named::Enter) => Some(AnswerKey::Next),
        keyboard::Key::Named(key::Named::Escape) if letters => Some(AnswerKey::Close),
        keyboard::Key::Character(c) => {
            let mut chars = c.chars();
            let (Some(ch), None) = (chars.next(), chars.next()) else {
                return None;
            };
            match ch.to_ascii_lowercase() {
                d @ '1'..='5' => Some(AnswerKey::Pick(d as usize - '1' as usize)),
                l @ 'a'..='e' if letters => Some(AnswerKey::Pick(l as usize - 'a' as usize)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// A faint reminder that the options can be picked from the keyboard.
/// When a finished review's checks come back: ones still missed in an hour, ones missed
/// and then got right on another try (`relearnt`) the next day, ones answered after a hint
/// at the same gap (they have to be got without it to move on), the rest later.
fn review_finish_note(total: usize, right: usize, helped: usize, relearnt: usize) -> String {
    let missed = total - right;
    let still = missed.saturating_sub(relearnt);
    let clean = right - helped;
    if missed == 0 && helped == 0 {
        return "Each comes back a little later next time, so it sticks.".to_string();
    }
    let the = |n: usize| if n == 1 { ("one", "s") } else { ("ones", "") };
    let mut parts = Vec::new();
    if still > 0 {
        let (w, s) = the(still);
        parts.push(if relearnt > 0 {
            format!("the {w} still missed come{s} back in an hour")
        } else {
            format!("the {w} you missed come{s} back in an hour")
        });
    }
    if relearnt > 0 {
        let (w, s) = the(relearnt);
        parts.push(format!(
            "the {w} you got on another try come{s} back tomorrow"
        ));
    }
    if helped > 0 {
        let (w, s) = the(helped);
        parts.push(format!(
            "the {w} you needed a hint for come{s} back at the same gap, to try without it"
        ));
    }
    if clean > 0 {
        let who = if clean == 1 { "other" } else { "others" };
        parts.push(format!("the {who} a little later each time"));
    }
    let mut note = parts.join("; ");
    if let Some(first) = note.get(..1) {
        note.replace_range(..1, &first.to_uppercase());
    }
    note + "."
}

fn keys_hint<'a>(options: usize) -> Element<'a, Message> {
    text(format!("Keys 1–{}", options.min(5)))
        .size(11)
        .color(FAINT)
        .into()
}

/// Enter sends; Shift+Enter starts a new line. While the composer is empty, a digit picks
/// one of the open check's `picks` options and Enter moves a review on (`next`); any other
/// key types as usual. While the slash-command menu is open (`slash`), Up and Down move its
/// highlight, Enter or Tab runs it and Esc closes it.
fn composer_keys(
    press: text_editor::KeyPress,
    (picks, next): (usize, bool),
    slash: bool,
) -> Option<text_editor::Binding<Message>> {
    let focused = matches!(press.status, text_editor::Status::Focused { .. });
    let plain = !(press.modifiers.shift()
        || press.modifiers.command()
        || press.modifiers.control()
        || press.modifiers.alt());
    if focused && plain && slash {
        let m = match press.key {
            keyboard::Key::Named(key::Named::ArrowUp) => Some(Message::SlashMove(-1)),
            keyboard::Key::Named(key::Named::ArrowDown) => Some(Message::SlashMove(1)),
            keyboard::Key::Named(key::Named::Enter | key::Named::Tab) => Some(Message::SlashRun),
            keyboard::Key::Named(key::Named::Escape) => Some(Message::SlashClose),
            _ => None,
        };
        if let Some(m) = m {
            return Some(text_editor::Binding::Custom(m));
        }
    }
    if focused && plain {
        let live = answer_key(&press.key, false).filter(|k| match k {
            AnswerKey::Pick(i) => *i < picks,
            AnswerKey::Next => next,
            AnswerKey::Close => false,
        });
        if let Some(k) = live {
            return Some(text_editor::Binding::Custom(Message::AnswerKey(k)));
        }
    }
    if focused
        && matches!(press.key, keyboard::Key::Named(key::Named::Enter))
        && !press.modifiers.shift()
    {
        return Some(text_editor::Binding::Custom(Message::ChatSubmit));
    }
    text_editor::Binding::from_key_press(press)
}

/// True when the chat fills the window (the 3D workspace is closed).
fn wide(app: &App) -> bool {
    !app.workspace_open
}

/// Centres `content` at reading width when the chat fills the window.
pub fn reading<'a>(app: &App, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    if wide(app) {
        container(container(content).max_width(READING_WIDTH))
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        content.into()
    }
}

/// The chat's title in the header, shortened with "…" to the room the buttons leave (the
/// column is narrow while the 3D workspace is open). When shortened, hovering shows it whole.
fn header_title<'a>(title: String) -> Element<'a, Message> {
    const SIZE: f32 = 14.0;
    const FONT: Font = Font {
        weight: Weight::Medium,
        ..Font::DEFAULT
    };
    responsive(move |room| {
        let shown = ui::ellipsize(&title, room.width, |s| ui::text_width(s, SIZE, FONT));
        let label = text(shown.clone())
            .size(SIZE)
            .font(FONT)
            .wrapping(text::Wrapping::None);
        if shown == title.trim() {
            return label.into();
        }
        tooltip(
            label,
            container(text(title.clone()).size(12))
                .padding([4, 8])
                .max_width(360)
                .style(ui::tooltip_box),
            tooltip::Position::Bottom,
        )
        .gap(4)
        .into()
    })
    .height(Length::Shrink)
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    // Quick checks due for review: counted on the Chats button, whose panel offers them.
    // Memory cards due are counted on the Cards button instead; one review takes both.
    let (checks_due, cards_due) = app.checks.due_kinds(mnemo_core::chat_store::now_secs());
    let mut history_label = row![
        icon(
            &ui::HISTORY,
            15.0,
            if app.history_open { TEXT } else { MUTED }
        ),
        text("Chats").size(13),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if checks_due > 0 {
        history_label = history_label.push(ui::count_badge(checks_due));
    }
    let history_button: Element<'_, Message> = button(history_label)
        .padding([5, 10])
        .style(ui::toggle_chip(app.history_open))
        .on_press(Message::ToggleHistory)
        .into();
    let history_button: Element<'_, Message> = if checks_due > 0 {
        tooltip(
            history_button,
            container(
                text(format!(
                    "{} due for review",
                    mnemo_core::checks::due_words(checks_due, 0)
                ))
                .size(12),
            )
            .padding([4, 8])
            .style(ui::tooltip_box),
            tooltip::Position::Bottom,
        )
        .gap(4)
        .into()
    } else {
        history_button
    };
    let mut cards_label = row![
        icon(&ui::CARDS, 15.0, if app.cards_open { TEXT } else { MUTED }),
        text("Cards").size(13),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if cards_due > 0 {
        cards_label = cards_label.push(ui::count_badge(cards_due));
    }
    let cards_button: Element<'_, Message> = button(cards_label)
        .padding([5, 10])
        .style(ui::toggle_chip(app.cards_open))
        .on_press(Message::ToggleCards)
        .into();
    let cards_button: Element<'_, Message> = if cards_due > 0 {
        tooltip(
            cards_button,
            container(
                text(format!(
                    "{} due for review",
                    mnemo_core::checks::due_words(0, cards_due)
                ))
                .size(12),
            )
            .padding([4, 8])
            .style(ui::tooltip_box),
            tooltip::Position::Bottom,
        )
        .gap(4)
        .into()
    } else {
        cards_button
    };
    let palace_on = app.workspace_open && app.palace_shown && app.active.is_none();
    let due = app.palace.due_now();
    let mut palace_label = row![
        icon(&ui::HOUSE, 15.0, if palace_on { TEXT } else { MUTED }),
        text("Palace").size(13),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if due > 0 {
        palace_label = palace_label.push(ui::count_badge(due));
    }
    let palace_button: Element<'_, Message> = button(palace_label)
        .padding([5, 10])
        .style(ui::toggle_chip(palace_on))
        .on_press(Message::ShowPalace)
        .into();
    let palace_button: Element<'_, Message> = if due > 0 {
        tooltip(
            palace_button,
            container(
                text(format!(
                    "{due} object{} due for review",
                    if due == 1 { "" } else { "s" }
                ))
                .size(12),
            )
            .padding([4, 8])
            .style(ui::tooltip_box),
            tooltip::Position::Bottom,
        )
        .gap(4)
        .into()
    } else {
        palace_button
    };
    let workspace_button = button(text("3D").size(13).font(Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    }))
    .padding([5, 14])
    .style(ui::toggle_chip(app.workspace_open))
    .on_press(Message::ToggleWorkspace);
    let title = if app.history_open {
        "Past chats".to_string()
    } else if app.cards_open {
        "Memory cards".to_string()
    } else {
        app.chat_title
            .clone()
            .unwrap_or_else(|| app.conversation.title())
    };
    let mut header = row![
        header_title(title),
        history_button,
        cards_button,
        palace_button,
        workspace_button,
        button(icon(&ui::PLUS, 17.0, MUTED))
            .padding(6)
            .style(ui::icon_button)
            .on_press(Message::ChatNew),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .padding([8, 16]);
    if wide(app) {
        // The workspace's top bar (with the sidebar toggle) is hidden, so offer it here.
        header = header.push(
            button(icon(&ui::PANEL, 18.0, MUTED))
                .padding(6)
                .style(ui::icon_button)
                .on_press(Message::ToggleSidebar),
        );
    }

    let body: Element<'_, Message> = if app.history_open {
        history(app)
    } else if app.cards_open {
        crate::cards::panel(app)
    } else if app.conversation.is_empty() && app.research.is_some() {
        research_screen(app)
    } else if app.conversation.is_empty() {
        reading(app, empty_state(app))
    } else {
        messages(app)
    };

    column![
        header,
        ui::line(Length::Fill, Length::Fixed(1.0), BORDER),
        container(body).height(Length::Fill),
        reading(
            app,
            container(
                column![
                    connect_card(app),
                    ai_ui::card(app),
                    voice_ui::card(app),
                    composer(app)
                ]
                .spacing(8)
            )
            .padding(Padding {
                top: 6.0,
                right: 16.0,
                bottom: 4.0,
                left: 16.0
            })
        ),
        container(footer(app))
            .width(Length::Fill)
            .align_x(Alignment::Center),
        Space::new().height(8),
    ]
    .width(if wide(app) {
        Length::Fill
    } else {
        Length::Fixed(WIDTH)
    })
    .height(Length::Fill)
    .into()
}

/// The line under the composer: which AI answers, with a link to connect or manage it.
fn footer(app: &App) -> Element<'_, Message> {
    let link_to = |label: &'static str, to: Message| {
        button(text(label).size(11).color(ui::ACCENT_INK))
            .padding([0, 2])
            .style(ui::icon_button)
            .on_press(to)
    };
    let link = |label: &'static str| link_to(label, Message::ToggleConnect);
    let note = |s: String| text(s).size(11).color(FAINT);
    let line = match (&app.api_key, app.model.claude()) {
        (_, None) if app.ai.local_ready() => row![note(format!(
            "Local AI · {} · runs on this computer and can make mistakes, so check \
             important facts",
            app.ai.local_model
        ))],
        (_, None) => row![
            note("No local AI connected · replies are placeholders ·".into()),
            link_to("Connect a local AI", Message::Ai(AiMsg::Toggle)),
        ],
        (Some(_), Some(_)) => row![
            note(format!(
                "{} · Claude can make mistakes, so check important facts ·",
                app.model
            )),
            link("API key"),
        ],
        (None, Some(_)) => row![
            note("No AI connected · replies are placeholders ·".into()),
            link("Connect Claude"),
        ],
    };
    // Wraps in a narrow chat rather than cutting off its last link.
    line.push(note("·".into()))
        .push(link_to(
            if app.ai.team {
                "AI team: on"
            } else {
                "AI team"
            },
            Message::Ai(AiMsg::Toggle),
        ))
        .push(note("·".into()))
        .push(link_to(
            "Voice input",
            Message::Voice(VoiceMsg::ToggleSettings),
        ))
        .spacing(4)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(2)
        .into()
}

/// Above the composer when open: paste an Anthropic API key, or see and remove the one in
/// use.
fn connect_card(app: &App) -> Element<'_, Message> {
    use mnemo_llm::keys::{masked, Source};
    if !app.connect_open {
        return Space::new().height(0).into();
    }
    let title = |s: &'static str| {
        text(s).size(14).font(Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        })
    };
    let close = button(icon(&ui::CLOSE, 15.0, MUTED))
        .padding(4)
        .style(ui::icon_button)
        .on_press(Message::ToggleConnect);
    let mut body = Column::new().spacing(8);
    match &app.api_key {
        Some((key, source)) => {
            body = body.push(
                row![
                    title("Claude is connected"),
                    Space::new().width(Length::Fill),
                    close
                ]
                .align_y(Alignment::Center),
            );
            let saved_where = if cfg!(target_os = "macos") {
                "saved in your Keychain"
            } else {
                "saved in Mnemo's settings folder"
            };
            body = body.push(
                text(match source {
                    Source::Environment => format!(
                        "Using the key in ANTHROPIC_API_KEY ({}). Unset it to use a saved key.",
                        masked(key)
                    ),
                    Source::Saved => format!("Using the key {} ({saved_where}).", masked(key)),
                })
                .size(13)
                .color(MUTED),
            );
            if *source == Source::Saved {
                body = body.push(
                    button(text("Remove key").size(12))
                        .padding([5, 10])
                        .style(ui::chip)
                        .on_press(Message::KeyForget),
                );
            }
        }
        None => {
            body = body.push(
                row![
                    title("Connect Claude"),
                    Space::new().width(Length::Fill),
                    close
                ]
                .align_y(Alignment::Center),
            );
            body = body.push(
                text(
                    "Paste an Anthropic API key to get real answers. Create one at \
                     console.anthropic.com, under API keys. It stays on this computer \
                     (in the Keychain on macOS) and is only sent to Anthropic.",
                )
                .size(13)
                .color(MUTED),
            );
            let mut save = button(text("Save").size(12).color(ui::ON_ACCENT))
                .padding([6, 14])
                .style(ui::round(ui::ACCENT, !app.key_draft.trim().is_empty()));
            if !app.key_draft.trim().is_empty() {
                save = save.on_press(Message::KeySave);
            }
            body = body.push(
                row![
                    text_input("sk-ant-…", &app.key_draft)
                        .id(KEY)
                        .secure(true)
                        .on_input(Message::KeyInput)
                        .on_submit(Message::KeySave)
                        .padding([8, 10])
                        .size(14)
                        .style(ui::filter_input),
                    save,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
    }
    if let Some(e) = &app.key_error {
        body = body.push(text(e.clone()).size(12).color(ui::BAD));
    }
    container(body)
        .padding([12, 14])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// The list of past chats: search, open, rename (pencil) or delete (asks once more).
fn history(app: &App) -> Element<'_, Message> {
    use mnemo_core::chat_store::Match;
    let now = mnemo_core::chat_store::now_secs();
    let search = text_input("Search chats", &app.chat_search)
        .id(SEARCH)
        .on_input(Message::ChatSearch)
        .padding([8, 12])
        .size(14)
        .style(ui::filter_input);
    let mut list = Column::new().spacing(2).padding(Padding {
        top: 12.0,
        right: 18.0,
        bottom: 12.0,
        left: 12.0,
    });
    list = list.push(
        container(
            row![icon(&ui::SEARCH, 15.0, FAINT), search]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding(Padding {
            top: 0.0,
            right: 0.0,
            bottom: 8.0,
            left: 6.0,
        }),
    );
    // Quick checks due: the same invite as on a new chat (the count on the Chats button
    // leads here). Hidden while searching, to keep the results together.
    if app.chat_search.trim().is_empty() {
        let due = app.checks.due_count(now);
        if due > 0 {
            list = list.push(container(review_invite(app, due)).padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: 10.0,
                left: 6.0,
            }));
        }
    }
    if app.chat_history.is_empty() {
        list = list.push(
            container(
                text(
                    "No saved chats yet. Every conversation is saved as you go, and shows up here.",
                )
                .size(14)
                .color(MUTED),
            )
            .padding([8, 6]),
        );
    }
    let mut shown = 0;
    for c in &app.chat_history {
        let Some(found) = c.search(&app.chat_search) else {
            continue;
        };
        shown += 1;
        let current = app.chat_id.as_deref() == Some(c.id.as_str());

        if let Some((id, draft)) = &app.renaming {
            if *id == c.id {
                list = list.push(
                    row![
                        text_input("Chat title", draft)
                            .id(RENAME)
                            .on_input(Message::RenameInput)
                            .on_submit(Message::RenameSubmit)
                            .padding([8, 10])
                            .size(14)
                            .style(ui::filter_input),
                        button(text("Save").size(12).color(ui::ON_ACCENT))
                            .padding([5, 10])
                            .style(ui::round(ui::ACCENT, true))
                            .on_press(Message::RenameSubmit),
                        button(text("Cancel").size(12))
                            .padding([5, 10])
                            .style(ui::chip)
                            .on_press(Message::RenameCancel),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
                continue;
            }
        }

        let ago = mnemo_core::activity::format_ago(std::time::Duration::from_secs(
            now.saturating_sub(c.updated),
        ));
        let mut meta = format!(
            "{ago} · {} message{}",
            c.messages,
            if c.messages == 1 { "" } else { "s" }
        );
        if let Some(p) = &c.project {
            meta.push_str(&format!(" · {p}"));
        }
        let mut lines = column![text(c.title.clone())
            .size(14)
            .color(TEXT)
            .wrapping(text::Wrapping::None)]
        .spacing(2);
        if let Match::Message(snippet) = found {
            lines = lines.push(
                text(snippet)
                    .size(12)
                    .color(MUTED)
                    .wrapping(text::Wrapping::None),
            );
        }
        lines = lines.push(text(meta).size(12).color(FAINT));
        let open = button(lines)
            .width(Length::Fill)
            .padding([7, 10])
            .style(ui::row_button(current))
            .on_press(Message::OpenChat(c.id.clone()));
        let confirming = app.confirm_delete.as_deref() == Some(c.id.as_str());
        let mut row = row![open].spacing(4).align_y(Alignment::Center);
        if confirming {
            row = row
                .push(
                    button(text("Delete").size(12).color(Color::WHITE))
                        .padding([5, 10])
                        .style(ui::round(ui::BAD, true))
                        .on_press(Message::DeleteChat(c.id.clone())),
                )
                .push(
                    button(text("Cancel").size(12))
                        .padding([5, 10])
                        .style(ui::chip)
                        .on_press(Message::CancelDelete),
                );
        } else {
            row = row
                .push(
                    button(icon(&ui::PENCIL, 15.0, FAINT))
                        .padding(6)
                        .style(ui::icon_button)
                        .on_press(Message::RenameStart(c.id.clone())),
                )
                .push(
                    button(icon(&ui::TRASH, 15.0, FAINT))
                        .padding(6)
                        .style(ui::icon_button)
                        .on_press(Message::DeleteChat(c.id.clone())),
                );
        }
        list = list.push(row);
    }
    if shown == 0 && !app.chat_history.is_empty() {
        list = list.push(
            container(
                text(format!("No chats match “{}”.", app.chat_search.trim()))
                    .size(14)
                    .color(MUTED),
            )
            .padding([8, 6]),
        );
    }
    scrollable(reading(app, list)).height(Length::Fill).into()
}

fn empty_state(app: &App) -> Element<'_, Message> {
    if let Some(r) = &app.review {
        return container(container(review_card(app, r)).max_width(520))
            .center(Length::Fill)
            .padding(16)
            .into();
    }
    let due = app.checks.due_count(mnemo_core::chat_store::now_secs());
    let mut chips = Column::new().spacing(8).width(Length::Fill);
    for s in suggestions(app) {
        chips = chips.push(
            button(text(s.clone()).size(14))
                .width(Length::Fill)
                .padding([9, 14])
                .style(ui::chip)
                .on_press(Message::ChatSuggest(s)),
        );
    }
    container(
        column![
            text("What do you want to learn?")
                .size(36)
                .font(ui::DISPLAY)
                .align_x(Alignment::Center),
            text(
                "Ask about anything, or about a file in your project. Press 3D to explore \
                 the model, and Chats to go back to a past conversation."
            )
            .size(14)
            .color(MUTED)
            .align_x(Alignment::Center),
            Space::new().height(8),
            review_invite(app, due),
            pick_up(app),
            practice_invite(app),
            chips,
        ]
        .spacing(10)
        .align_x(Alignment::Center)
        .max_width(370),
    )
    .center(Length::Fill)
    .padding(16)
    .into()
}

/// A check question: its options as buttons while it can be answered (the latest reply,
/// finished), with **I don't know yet** under them; once answered (the next message is
/// "My answer: …"), the picked option in green or red with why, and the right one in green.
fn quiz_card<'a>(app: &'a App, msg: usize, q: &'a Quiz) -> Element<'a, Message> {
    let messages = &app.conversation.messages;
    let next = messages.get(msg + 1).filter(|m| m.speaker == Speaker::User);
    let chosen = next.and_then(|m| q.chosen(&m.text));
    let passed = next.is_some_and(|m| quiz::dont_know(&m.text));
    let open = chosen.is_none()
        && !passed
        && msg + 1 == messages.len()
        && !messages[msg].streaming
        && !messages[msg].stopped;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let mut col = column![
        row![
            icon(&ui::CHECK, 16.0, ui::ACCENT_INK),
            text("Quick check").size(13).font(semibold),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(q.question.clone()).size(15).color(TEXT),
    ]
    .spacing(8);
    // While it is open: how sure are you? (optional), then the options.
    if open {
        let mut sure = sure_row(app)
            .push(Space::new().width(Length::Fill))
            .push(keys_hint(q.options.len()));
        // A hint that rules a wrong option out, until two are left.
        if q.rule_out(&app.quiz_ruled, 0).is_some() {
            sure = sure.push(
                button(
                    row![
                        icon(&ui::CLOSE, 12.0, MUTED),
                        text("Rule one out").size(12).color(MUTED)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([3, 10])
                .style(ui::pill(false))
                .on_press(Message::QuizRuleOut),
            );
        }
        col = col.push(sure);
    }
    let pick = |k: usize| {
        Message::ChatSuggest(q.answer_message_full(k, app.quiz_sure, app.quiz_ruled.len()))
    };
    // Ruled-out options stay struck off until the check is answered.
    let ruled: &[usize] = if open { &app.quiz_ruled } else { &[] };
    col = col.push(quiz_options(
        q,
        chosen,
        passed,
        ruled,
        open.then_some(&pick as &dyn Fn(usize) -> Message),
    ));
    if open {
        col = col.push(dont_know_button(Message::ChatSuggest(
            quiz::DONT_KNOW.to_string(),
        )));
    } else if passed {
        col = col.push(dont_know_line());
    } else if chosen.is_none() && !messages[msg].streaming {
        col = col.push(text("Not answered").size(12).color(FAINT));
    }
    if !open {
        col = col.extend(report_line(app, &q.question));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// The questions asked before a lesson. While open (the latest reply, finished): each
/// question's options and **I don't know yet** as choices the learner can change, then
/// **Start the lesson** once each has one, and **Skip** beside it. Once answered (the next
/// message is "Before we start: …"), every question is marked like a quick check, so the
/// answer follows the attempt at once.
fn diagnose_card<'a>(app: &'a App, msg: usize, d: &'a Diagnosis) -> Element<'a, Message> {
    let messages = &app.conversation.messages;
    let next = messages.get(msg + 1).filter(|m| m.speaker == Speaker::User);
    let answered = next.and_then(|m| d.read(&m.text));
    let skipped = next.is_some_and(|m| diagnosis::skipped(&m.text));
    let open = next.is_none()
        && msg + 1 == messages.len()
        && !messages[msg].streaming
        && !messages[msg].stopped;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let many = d.questions.len() > 1;
    let mut col = column![row![
        icon(&ui::BULB, 16.0, ui::ACCENT_INK),
        text("Before we start").size(13).font(semibold),
    ]
    .spacing(8)
    .align_y(Alignment::Center),]
    .spacing(14);
    if open {
        col = col.push(
            text(format!(
                "{} so the lesson starts at your level. This isn't a test: “I don't know \
                 yet” is a useful answer.",
                if many {
                    "Two quick questions"
                } else {
                    "One quick question"
                }
            ))
            .size(12)
            .color(MUTED),
        );
    }
    for (k, q) in d.questions.iter().enumerate() {
        let question = if many {
            format!("{}. {}", k + 1, q.question)
        } else {
            q.question.clone()
        };
        let mut block = column![text(question).size(15).color(TEXT)].spacing(8);
        match &answered {
            Some(picks) => {
                let (chosen, passed) = match picks.get(k) {
                    Some(Pick::Option(i)) => (Some(*i), false),
                    _ => (None, true),
                };
                block = block.push(quiz_options(q, chosen, passed, &[], None));
                if passed {
                    block = block.push(text("You didn't know this one yet.").size(12).color(MUTED));
                }
            }
            None if open => {
                let picked = app.diagnose_picks.get(k).copied().flatten();
                for (i, option) in q.options.iter().enumerate() {
                    let letter = (b'A' + i as u8) as char;
                    block = block.push(
                        button(
                            row![
                                text(format!("{letter}")).size(14).color(MUTED),
                                text(option.text.clone()).size(14).width(Length::Fill),
                            ]
                            .spacing(10),
                        )
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(ui::choice(picked == Some(Pick::Option(i))))
                        .on_press(Message::DiagnosePick(k, Pick::Option(i))),
                    );
                }
                block = block.push(
                    button(text("I don't know yet").size(13))
                        .padding([5, 12])
                        .style(ui::choice(picked == Some(Pick::DontKnow)))
                        .on_press(Message::DiagnosePick(k, Pick::DontKnow)),
                );
            }
            // Skipped, or the chat moved on: the questions stay readable, unmarked.
            None => {
                for (i, option) in q.options.iter().enumerate() {
                    let letter = (b'A' + i as u8) as char;
                    block = block.push(
                        container(
                            row![
                                text(format!("{letter}")).size(14).color(FAINT),
                                text(option.text.clone())
                                    .size(14)
                                    .color(FAINT)
                                    .width(Length::Fill),
                            ]
                            .spacing(10),
                        )
                        .width(Length::Fill)
                        .padding([7, 10])
                        .style(|_: &Theme| quiz_option(None)),
                    );
                }
            }
        }
        col = col.push(block);
    }
    if open {
        let picks: Option<Vec<Pick>> = (0..d.questions.len())
            .map(|k| app.diagnose_picks.get(k).copied().flatten())
            .collect();
        let ready = picks.is_some();
        col = col.push(
            row![
                button(
                    text("Start the lesson")
                        .size(14)
                        .color(ui::ON_ACCENT)
                        .wrapping(text::Wrapping::None)
                )
                .padding([6, 14])
                .style(ui::round(ui::ACCENT, ready))
                .on_press_maybe(picks.map(|p| Message::ChatSuggest(d.answer_message(&p)))),
                button(text("Skip").size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::ChatSuggest(diagnosis::SKIP.to_string())),
                text(if ready {
                    ""
                } else if many {
                    "Answer both to start, or skip."
                } else {
                    "Pick an answer to start, or skip."
                })
                .size(12)
                .color(FAINT),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    } else if let Some(picks) = &answered {
        col = col.push(
            text(format!(
                "{} of {} known already. The lesson is pitched to that.",
                d.right(picks),
                d.questions.len()
            ))
            .size(12)
            .color(MUTED),
        );
    } else if skipped {
        col = col.push(
            text("Skipped: the lesson starts from the basics.")
                .size(12)
                .color(FAINT),
        );
    } else if !messages[msg].streaming {
        col = col.push(text("Not answered").size(12).color(FAINT));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// A fill-in-the-blank check: the sentence with a text box in the gap while it is open
/// (Enter or **Check** sends it, **I don't know yet** is an honest answer), then what was
/// typed, in green or red, with the answer and why.
fn blank_card<'a>(app: &'a App, msg: usize, b: &'a Blank) -> Element<'a, Message> {
    let messages = &app.conversation.messages;
    let typed = messages
        .get(msg + 1)
        .filter(|m| m.speaker == Speaker::User)
        .and_then(|m| Blank::typed(&m.text));
    let open = typed.is_none()
        && msg + 1 == messages.len()
        && !messages[msg].streaming
        && !messages[msg].stopped;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let mut col = column![row![
        icon(&ui::PENCIL, 16.0, ui::ACCENT_INK),
        text(blank_title(b)).size(13).font(semibold),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(10);
    if open {
        col = col.push(blank_input(
            app,
            b,
            Message::BlankSubmit,
            Message::ChatSuggest(blank::DONT_KNOW.to_string()),
        ));
    } else {
        let shown = &b.answers[0];
        col = col.push(worked_steps(
            b,
            text(b.filled(&format!("“{shown}”")))
                .size(15)
                .color(TEXT)
                .into(),
        ));
        match typed {
            Some(t) => {
                let hinted = messages
                    .get(msg + 1)
                    .is_some_and(|m| Blank::hinted(&m.text));
                col = col.push(blank_outcome(b, t, hinted));
            }
            None if !messages[msg].streaming => {
                col = col.push(text("Not answered").size(12).color(FAINT));
            }
            None => {}
        }
    }
    if !open {
        col = col.extend(report_line(app, &b.prompt));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// How a typed blank went (`None`: "I don't know yet"), then why.
fn blank_outcome<'a>(b: &Blank, t: Option<&str>, hinted: bool) -> Element<'a, Message> {
    let shown = &b.answers[0];
    let grade = t.map_or(blank::Grade::DontKnow, |t| b.grade(t));
    let (mark, colour, line) = match (grade, t) {
        (blank::Grade::Right, Some(t)) => (&ui::CHECK, ui::OK, format!("You wrote “{t}”: right.")),
        (blank::Grade::Close, Some(t)) => (
            &ui::CHECK,
            ui::OK,
            format!("You wrote “{t}”: right, spelt “{shown}”."),
        ),
        (blank::Grade::Wrong, Some(t)) => {
            (&ui::CLOSE, ui::BAD, format!("You wrote “{t}”: not quite."))
        }
        _ => (
            &ui::BULB,
            MUTED,
            "You didn't know it yet: now you've seen it.".to_string(),
        ),
    };
    let mut mark_line = row![icon(mark, 14.0, colour), text(line).size(13).color(colour)]
        .spacing(6)
        .align_y(Alignment::Center);
    if hinted && t.is_some() {
        mark_line = mark_line.push(text("· after a hint").size(12).color(MUTED));
    }
    let mut col = column![mark_line].spacing(10);
    if !b.why.is_empty() {
        col = col.push(text(b.why.clone()).size(13).color(MUTED));
    }
    col.into()
}

/// The sentence with a text box in its gap, then Check and "I don't know yet".
fn blank_input<'a>(
    app: &'a App,
    b: &'a Blank,
    submit: Message,
    dont_know: Message,
) -> Element<'a, Message> {
    let (before, after) = b.parts();
    let ready = !app.blank_draft.trim().is_empty();
    let input = iced::widget::text_input("type the missing word", &app.blank_draft)
        .id(BLANK)
        .on_input(Message::BlankInput)
        .on_submit_maybe(ready.then_some(submit.clone()))
        .padding([5, 10])
        .size(15)
        .width(Length::Fixed(190.0))
        .style(ui::filter_input);
    let mut actions = row![
        button(text("Check").size(13).color(ui::ON_ACCENT))
            .padding([5, 14])
            .style(ui::round(ui::ACCENT, ready))
            .on_press_maybe(ready.then_some(submit)),
        button(text("I don't know yet").size(13))
            .padding([5, 12])
            .style(ui::chip)
            .on_press(dont_know),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !app.check_hint {
        actions = actions
            .push(Space::new().width(Length::Fill))
            .push(hint_button(Message::BlankHint));
    }
    let gap = iced::widget::Row::new()
        .push(text(before.trim_end().to_string()).size(15).color(TEXT))
        .push(input)
        .push(voice_ui::mic_button(app, mnemo_app::voice::Target::Blank))
        .push(text(after.trim_start().to_string()).size(15).color(TEXT))
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap();
    let mut col = column![worked_steps(b, gap.into())].spacing(10);
    if app.check_hint {
        col = col.push(hint_line(b.hint()));
    }
    col.push(actions).into()
}

/// Under a check kept for reviews: **Report a mistake**, which takes it out of reviews
/// (`Message::ReportCheck`), or, once it is out, why. Nothing for a check not in the deck.
fn report_line<'a>(app: &'a App, question: &str) -> Option<Element<'a, Message>> {
    let i = app.checks.find(question)?;
    let line: Element<'a, Message> = match &app.checks.cards[i].flagged {
        Some(why) => text(format!("Taken out of reviews: {why}."))
            .size(12)
            .color(MUTED)
            .into(),
        None => button(text("Report a mistake").size(12).color(MUTED))
            .padding([3, 10])
            .style(ui::pill(false))
            .on_press(Message::ReportCheck(i))
            .into(),
    };
    Some(
        row![Space::new().width(Length::Fill), line]
            .align_y(Alignment::Center)
            .into(),
    )
}

/// A blank's card title: a single sentence, or a worked solution to complete.
fn blank_title(b: &Blank) -> &'static str {
    if b.is_complete() {
        "Complete the solution"
    } else {
        "Fill in the blank"
    }
}

/// The line with the gap (`gap`: typed into, or filled in); for a worked solution, the
/// problem above it and the steps shown around it, numbered.
fn worked_steps<'a>(b: &Blank, gap: Element<'a, Message>) -> Element<'a, Message> {
    if !b.is_complete() {
        return gap;
    }
    let step = |n: usize, body: Element<'a, Message>| -> Element<'a, Message> {
        row![
            text(format!("{n}.")).size(14).color(MUTED).width(22),
            container(body).width(Length::Fill)
        ]
        .align_y(Alignment::Center)
        .into()
    };
    let mut col = column![text(b.task.clone()).size(15).color(TEXT)].spacing(8);
    for (i, s) in b.before.iter().enumerate() {
        col = col.push(step(i + 1, text(s.clone()).size(14).color(TEXT).into()));
    }
    col = col.push(step(b.before.len() + 1, gap));
    for (i, s) in b.after.iter().enumerate() {
        let n = b.before.len() + 2 + i;
        col = col.push(step(n, text(s.clone()).size(14).color(TEXT).into()));
    }
    col.into()
}

/// The **Hint** pill on a fill-in-the-blank or ordering check (one per check; the answer
/// then says it was given with help).
fn hint_button<'a>(on_press: Message) -> Element<'a, Message> {
    button(
        row![
            icon(&ui::BULB, 12.0, MUTED),
            text("Hint").size(12).color(MUTED)
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([3, 10])
    .style(ui::pill(false))
    .on_press(on_press)
    .into()
}

/// What a hint revealed, under the check.
fn hint_line<'a>(hint: String) -> Element<'a, Message> {
    row![
        icon(&ui::BULB, 13.0, ui::ACCENT_INK),
        text(hint).size(13).color(MUTED)
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// A "put these in order" check in a reply: tap the steps into place, then Check; once
/// answered, the learner's order marked step by step, the right order and why.
fn order_card<'a>(app: &'a App, msg: usize, o: &'a Order) -> Element<'a, Message> {
    let messages = &app.conversation.messages;
    let given = messages
        .get(msg + 1)
        .filter(|m| m.speaker == Speaker::User)
        .and_then(|m| o.read(&m.text));
    let open = given.is_none()
        && msg + 1 == messages.len()
        && !messages[msg].streaming
        && !messages[msg].stopped;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let mut col = column![
        row![
            icon(&ui::LIST, 16.0, ui::ACCENT_INK),
            text("Put in order").size(13).font(semibold),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(o.prompt.clone()).size(15).color(TEXT),
    ]
    .spacing(10);
    if open {
        col = col.push(order_input(app, o, o.seed(), Message::OrderSubmit));
    } else if let Some(given) = &given {
        let hinted = messages
            .get(msg + 1)
            .is_some_and(|m| Order::hinted(&m.text));
        col = col.push(order_outcome(o, given, hinted));
    } else if !messages[msg].streaming {
        col = col.push(text("Not answered").size(12).color(FAINT));
    }
    if !open {
        col = col.extend(report_line(app, &o.prompt));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// The steps placed so far (tap one to take it back), the ones left as chips in a shuffled
/// order (tap to place next), and Check once all are placed.
fn order_input<'a>(app: &'a App, o: &'a Order, seed: u64, submit: Message) -> Element<'a, Message> {
    let placed = &app.order_draft;
    let mut col = column![].spacing(8);
    for (at, &k) in placed.iter().enumerate() {
        // The first step placed by the hint stays put.
        if at == 0 && k == 0 && app.check_hint {
            col = col.push(
                container(
                    row![
                        text("1").size(13).color(MUTED).width(18),
                        text(o.steps[k].clone())
                            .size(14)
                            .color(TEXT)
                            .width(Length::Fill),
                        icon(&ui::BULB, 12.0, ui::ACCENT_INK),
                        text("Given as a hint").size(11).color(MUTED),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .width(Length::Fill)
                .style(ui::editor_panel),
            );
            continue;
        }
        col = col.push(
            button(
                row![
                    text(format!("{}", at + 1)).size(13).color(MUTED).width(18),
                    text(o.steps[k].clone())
                        .size(14)
                        .color(TEXT)
                        .width(Length::Fill),
                    icon(&ui::CLOSE, 12.0, MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 12])
            .width(Length::Fill)
            .style(ui::chip)
            .on_press(Message::OrderTakeBack(at)),
        );
    }
    let left: Vec<usize> = o
        .shuffled(seed)
        .into_iter()
        .filter(|k| !placed.contains(k))
        .collect();
    if !left.is_empty() {
        col = col.push(
            text(if placed.is_empty() {
                "Tap the steps in the order they happen.".to_string()
            } else {
                format!("Step {}: tap the next one.", placed.len() + 1)
            })
            .size(12)
            .color(MUTED),
        );
        let mut chips = iced::widget::Row::new().spacing(8);
        for k in left {
            chips = chips.push(
                button(text(o.steps[k].clone()).size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::OrderPlace(k)),
            );
        }
        col = col.push(chips.wrap());
    }
    let ready = placed.len() == o.steps.len();
    let mut actions = row![button(text("Check").size(13).color(ui::ON_ACCENT))
        .padding([5, 14])
        .style(ui::round(ui::ACCENT, ready))
        .on_press_maybe(ready.then_some(submit))]
    .spacing(8)
    .align_y(Alignment::Center);
    if !app.check_hint && !ready {
        actions = actions
            .push(Space::new().width(Length::Fill))
            .push(hint_button(Message::OrderHint));
    }
    col.push(actions).into()
}

/// The learner's order with each step marked, then the right order (when it differs) and
/// why.
fn order_outcome<'a>(o: &Order, given: &[usize], hinted: bool) -> Element<'a, Message> {
    let right = o.is_right(given);
    let mut col = column![].spacing(6);
    for (at, &k) in given.iter().enumerate() {
        let ok = at == k;
        let colour = if ok { ui::OK } else { ui::BAD };
        let mut line = row![
            text(format!("{}", at + 1)).size(13).color(MUTED).width(18),
            icon(if ok { &ui::CHECK } else { &ui::CLOSE }, 13.0, colour),
            text(o.steps[k].clone()).size(14).color(colour),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if !ok {
            line = line.push(text(format!("goes {}", k + 1)).size(12).color(MUTED));
        }
        if hinted && at == 0 && k == 0 {
            line = line.push(text("given as a hint").size(12).color(MUTED));
        }
        col = col.push(line);
    }
    let summary = if right {
        "All in the right order.".to_string()
    } else {
        format!(
            "{} of {} in the right place. In order: {}.",
            Order::in_place(given),
            o.steps.len(),
            o.steps.join(" → ")
        )
    };
    col = col.push(
        text(summary)
            .size(13)
            .color(if right { ui::OK } else { TEXT }),
    );
    if !o.why.is_empty() {
        col = col.push(text(o.why.clone()).size(13).color(MUTED));
    }
    col.into()
}

/// **I don't know yet** under an open multiple-choice check: an honest answer, better
/// than a guess (the right option is then shown, and the check comes back soon).
fn dont_know_button<'a>(on_press: Message) -> Element<'a, Message> {
    button(text("I don't know yet").size(13))
        .padding([5, 12])
        .style(ui::chip)
        .on_press(on_press)
        .into()
}

/// Under a check answered with "I don't know yet".
fn dont_know_line<'a>() -> Element<'a, Message> {
    text("You didn't know this one yet: the answer is marked, and it comes back soon.")
        .size(12)
        .color(MUTED)
        .into()
}

/// "How sure are you?" with the optional Sure / Guessing pills, before an answer.
fn sure_row(app: &App) -> iced::widget::Row<'_, Message> {
    let mut sure = row![text("How sure are you?").size(12).color(MUTED)]
        .spacing(6)
        .align_y(Alignment::Center);
    for s in quiz::Sure::ALL {
        sure = sure.push(
            button(text(s.label()).size(12))
                .padding([3, 10])
                .style(ui::pill(app.quiz_sure == Some(s)))
                .on_press(Message::QuizSure(s)),
        );
    }
    sure
}

/// A quiz's options: buttons that send `pick(k)` while it is open, then, once `chosen`, the
/// picked option in green or red with why and the right one in green. `passed` ("I don't
/// know yet") shows the right one with why, nothing picked.
fn quiz_options<'a>(
    q: &Quiz,
    chosen: Option<usize>,
    passed: bool,
    ruled: &[usize],
    pick: Option<&dyn Fn(usize) -> Message>,
) -> Column<'a, Message> {
    let answered = chosen.is_some() || passed;
    let mut col = Column::new().spacing(8);
    for (k, option) in q.options.iter().enumerate() {
        // Ruled out by a hint: faint, with why it is wrong, and no longer a button.
        if ruled.contains(&k) {
            let letter = (b'A' + k as u8) as char;
            let mut body = column![row![
                text(format!("{letter}")).size(14).color(FAINT),
                text(option.text.clone())
                    .size(14)
                    .color(FAINT)
                    .width(Length::Fill),
                text("Ruled out").size(11).color(FAINT),
            ]
            .spacing(10)
            .align_y(Alignment::Center)]
            .spacing(3);
            if !option.why.is_empty() {
                body = body.push(
                    container(text(option.why.clone()).size(12).color(MUTED))
                        .padding(Padding::default().left(24.0)),
                );
            }
            col = col.push(
                container(body)
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(|_: &Theme| quiz_option(None)),
            );
            continue;
        }
        let letter = (b'A' + k as u8) as char;
        let picked = chosen == Some(k);
        let right = q.is_right(k);
        // After an answer: the picked one and the right one stand out, with why.
        let mark: Option<(Color, &std::sync::LazyLock<iced::widget::svg::Handle>)> = match answered
        {
            true if right => Some((ui::OK, &ui::CHECK)),
            true if picked => Some((ui::BAD, &ui::CLOSE)),
            _ => None,
        };
        let colour = match (answered, mark) {
            (_, Some((c, _))) => c,
            (true, None) => FAINT,
            (false, _) => TEXT,
        };
        let mut line = row![text(format!("{letter}")).size(14).color(match mark {
            Some((c, _)) => c,
            None => MUTED,
        })]
        .spacing(10)
        .align_y(Alignment::Start);
        line = line.push(
            text(option.text.clone())
                .size(14)
                .color(colour)
                .width(Length::Fill),
        );
        if let Some((c, i)) = mark {
            line = line.push(icon(i, 15.0, c));
        }
        let mut body = column![line].spacing(3);
        let show_why = picked || (right && answered);
        if show_why && !option.why.is_empty() {
            body = body.push(
                container(text(option.why.clone()).size(12).color(MUTED))
                    .padding(Padding::default().left(24.0)),
            );
        }
        let tint = mark.filter(|_| picked || right).map(|(c, _)| c);
        col = col.push(match pick {
            Some(pick) if !answered => Element::from(
                button(body)
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(ui::chip)
                    .on_press(pick(k)),
            ),
            _ => container(body)
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_: &Theme| quiz_option(tint))
                .into(),
        });
    }
    col
}

/// On the empty chat when quick checks are due: how many, and a button to review them.
pub fn review_invite(app: &App, due: usize) -> Element<'_, Message> {
    if due == 0 {
        return Space::new().height(0).into();
    }
    let n = due.min(mnemo_core::checks::REVIEW_LIMIT);
    // The review mixes its ideas (`Deck::due`); say so when there is more than one.
    let ideas = app.checks.due_ideas(
        mnemo_core::chat_store::now_secs(),
        mnemo_core::checks::REVIEW_LIMIT,
    );
    container(
        row![
            icon(&ui::RETRY, 16.0, ui::ACCENT_INK),
            column![
                text({
                    let (checks, cards) = app.checks.due_kinds(mnemo_core::chat_store::now_secs());
                    format!(
                        "{} {} due",
                        mnemo_core::checks::due_words(checks, cards),
                        if due == 1 { "is" } else { "are" }
                    )
                })
                .size(14)
                .color(TEXT),
                text(if ideas > 1 {
                    format!("{ideas} ideas, mixed together. A minute now keeps them for months.")
                } else if app.checks.due_kinds(mnemo_core::chat_store::now_secs()).1 > 0 {
                    format!(
                        "A minute now keeps {} for months.",
                        if due == 1 { "it" } else { "them" }
                    )
                } else {
                    "From earlier lessons. A minute now keeps them for months.".to_string()
                })
                .size(12)
                .color(MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(text(format!("Review {n}")).size(13).color(ui::ON_ACCENT))
                .padding([6, 12])
                .style(ui::round(ui::ACCENT, true))
                .on_press(Message::ReviewStart),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(ui::editor_panel)
    .into()
}

/// On the empty chat: up to three ideas worth going back to (shaky, landed and ready to
/// be locked in, fading, or left while still being learnt), each with a button that asks
/// for a refresher. A landed idea with a quick check in the review deck is left to the
/// review, which brings it back by itself.
fn pick_up(app: &App) -> Element<'_, Message> {
    let now = mnemo_core::chat_store::now_secs();
    let ideas = app
        .concepts
        .to_revisit_but(now, 3, |c| app.checks.covers(&c.name));
    if ideas.is_empty() {
        return Space::new().height(0).into();
    }
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let mut col = column![row![
        icon(&ui::BULB, 15.0, ui::ACCENT_INK),
        text("Pick up where you left off").size(13).font(semibold),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(8);
    for (c, why) in ideas {
        let mut state = match why {
            mastery::Revisit::Fading => "Fading".to_string(),
            _ => c.status().label().to_string(),
        };
        // A foundation: say what rests on it, since that is why it comes first.
        match app.concepts.needed_by(&c.name).first() {
            Some(top) => state.push_str(&format!(" · “{top}” builds on it")),
            None => state.push_str(&format!(" · {}", c.summary())),
        }
        col = col.push(
            row![
                column![
                    text(c.name.clone()).size(14).color(TEXT),
                    text(state).size(12).color(MUTED),
                ]
                .spacing(1)
                .width(Length::Fill),
                button(text(why.action()).size(13).wrapping(text::Wrapping::None))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(Message::ChatSuggest(mastery::refresher_message_for(
                        &app.concepts,
                        c,
                        why,
                    ))),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
    }
    container(col)
        .padding([10, 12])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// On the empty chat once there are ideas from two or more lessons to mix: a short mixed
/// practice of quick checks (interleaving).
fn practice_invite(app: &App) -> Element<'_, Message> {
    let ideas = mnemo_core::practice::pick(&app.concepts, mnemo_core::chat_store::now_secs());
    if ideas.is_empty() {
        return Space::new().height(0).into();
    }
    let names: Vec<&str> = ideas.iter().map(|c| c.name.as_str()).collect();
    let close = mnemo_core::practice::close(&app.concepts, &ideas);
    let what = if close {
        "ideas that are easy to mix up"
    } else {
        "ideas from earlier lessons, mixed up"
    };
    container(
        row![
            icon(&ui::RETRY, 16.0, ui::ACCENT_INK),
            column![
                text("Mixed practice").size(14).color(TEXT),
                text(format!("{} quick checks on {what}.", names.len()))
                    .size(12)
                    .color(MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(text("Start").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::ChatSuggest(mnemo_core::practice::message(
                    &names, close
                ))),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(ui::editor_panel)
    .into()
}

/// Reviewing quick checks from earlier lessons, one at a time, on the empty chat.
fn review_card<'a>(app: &'a App, r: &'a crate::Review) -> Element<'a, Message> {
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let total = r.first;
    let mut head = row![
        icon(&ui::RETRY, 16.0, ui::ACCENT_INK),
        text(if r.finished() {
            "Review finished".to_string()
        } else if r.retry() {
            format!(
                "Try again · {} of {}",
                r.at - r.first + 1,
                r.queue.len() - r.first
            )
        } else {
            format!("Review · {} of {total}", r.at + 1)
        })
        .size(13)
        .font(semibold)
        .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !r.finished() {
        head = head.push(
            button(icon(&ui::CLOSE, 14.0, MUTED))
                .padding(4)
                .style(ui::icon_button)
                .on_press(Message::ReviewEnd),
        );
    }
    let mut col = column![head].spacing(10);
    if r.finished() {
        let helped = if r.helped > 0 {
            format!(" ({} with a hint)", r.helped)
        } else {
            String::new()
        };
        col = col.push(text(format!("You got {} of {total} right{helped}.", r.right)).size(15));
        if r.relearnt > 0 {
            let missed = total - r.right;
            col = col.push(
                text(match (r.relearnt == missed, missed) {
                    (true, 1) => "The one you missed came right on another try.".to_string(),
                    (true, n) => format!("The {n} you missed came right on another try."),
                    (false, n) => format!(
                        "{} of the {n} you missed came right on another try.",
                        r.relearnt
                    ),
                })
                .size(14)
                .color(TEXT),
            );
        }
        col = col.push(
            text(review_finish_note(total, r.right, r.helped, r.relearnt))
                .size(13)
                .color(MUTED),
        );
        col = col.push(
            row![
                button(text("Done").size(14).color(ui::ON_ACCENT))
                    .padding([7, 16])
                    .style(ui::round(ui::ACCENT, true))
                    .on_press(Message::ReviewEnd),
                Space::new().width(Length::Fill),
                text("Enter").size(11).color(FAINT),
            ]
            .align_y(Alignment::Center),
        );
    } else if let Some(card) = r.card().and_then(|i| app.checks.cards.get(i)) {
        if r.retry() && !r.answered() {
            col = col.push(
                text("You missed this one earlier. Get it right once before you stop.")
                    .size(12)
                    .color(MUTED),
            );
        } else if r.fresh && !r.answered() {
            col = col.push(
                text("A new question on an idea you got right last time.")
                    .size(12)
                    .color(MUTED),
            );
        }
        // A memory card's idea often names its answer: shown once the card is turned.
        if !card.concept.is_empty() && (!r.check.is_flash() || r.turned) {
            col = col.push(
                text(format!("From “{}”", card.concept))
                    .size(12)
                    .color(FAINT),
            );
        }
        match &r.check {
            Check::Choice(q) => {
                col = col.push(text(q.question.clone()).size(15).color(TEXT));
                if !r.answered() {
                    // How sure they are is asked on a first try only: after seeing the
                    // answer it says nothing about how well they judge what they know.
                    let lead = if r.retry() {
                        iced::widget::Row::new().align_y(Alignment::Center)
                    } else {
                        sure_row(app)
                    };
                    col = col.push(
                        lead.push(Space::new().width(Length::Fill))
                            .push(keys_hint(q.options.len())),
                    );
                }
                let pick = Message::ReviewPick;
                col = col.push(quiz_options(
                    q,
                    r.picked,
                    r.dont_know,
                    &[],
                    Some(&pick as &dyn Fn(usize) -> Message),
                ));
                if r.dont_know {
                    col = col.push(dont_know_line());
                } else if r.picked.is_none() {
                    col = col.push(dont_know_button(Message::ReviewDontKnow));
                }
            }
            Check::Blank(b) => match &r.typed {
                None => {
                    col = col.push(text(blank_title(b)).size(12).color(MUTED));
                    col = col.push(blank_input(
                        app,
                        b,
                        Message::ReviewFill(true),
                        Message::ReviewFill(false),
                    ));
                }
                Some(t) => {
                    col = col.push(worked_steps(
                        b,
                        text(b.filled(&format!("“{}”", b.answers[0])))
                            .size(15)
                            .color(TEXT)
                            .into(),
                    ));
                    col = col.push(blank_outcome(b, t.as_deref(), r.hinted));
                }
            },
            Check::Flash(f) => col = col.push(crate::cards::face(app, r, card, f)),
            Check::Order(o) => {
                col = col.push(text(o.prompt.clone()).size(15).color(TEXT));
                col = col.push(match &r.ordered {
                    None => order_input(
                        app,
                        o,
                        o.seed() ^ u64::from(card.recall.tries),
                        Message::ReviewOrder,
                    ),
                    Some(given) => order_outcome(o, given, r.hinted),
                });
            }
        }
        if r.answered() {
            if !r.was_right() {
                col = col.push(
                    text(if r.comes_back() {
                        "It comes back at the end of this review."
                    } else {
                        "It comes back in an hour."
                    })
                    .size(12)
                    .color(MUTED),
                );
            }
            let last = r.at + 1 == r.queue.len();
            let mut actions = row![button(
                text(if last { "Finish" } else { "Next" })
                    .size(14)
                    .color(ui::ON_ACCENT)
            )
            .padding([7, 16])
            .style(ui::round(ui::ACCENT, true))
            .on_press(Message::ReviewNext)]
            .spacing(8)
            .align_y(Alignment::Center);
            if !r.was_right() {
                actions = actions.push(
                    button(text("Ask Mnemo about it").size(13))
                        .padding([6, 12])
                        .style(ui::chip)
                        .on_press(Message::ReviewAsk),
                );
            }
            if let Some(chat) = &card.chat {
                actions = actions.push(
                    button(text("Open the lesson").size(13))
                        .padding([6, 12])
                        .style(ui::chip)
                        .on_press(Message::ReviewOpenLesson(chat.clone())),
                );
            }
            actions = actions
                .push(Space::new().width(Length::Fill))
                .push(text("Enter").size(11).color(FAINT));
            col = col.push(actions);
        }
        // A memory card is the learner's to edit or delete in the cards panel.
        if let Some(i) = r.card().filter(|_| !r.check.is_flash()) {
            col = col.extend(report_line(app, app.checks.cards[i].check.question()));
        }
    }
    container(col)
        .padding(14)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// An answered (or closed) quiz option: tinted when it is the right or the picked one.
fn quiz_option(tint: Option<Color>) -> container::Style {
    container::Style {
        background: tint.map(|c| Background::Color(Color { a: 0.08, ..c })),
        border: Border {
            color: tint.map_or(BORDER, |c| Color { a: 0.45, ..c }),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

/// Feedback on a teach-back: a level badge, then what they got right, what is missing
/// and what is mixed up.
fn feedback_card(f: &Feedback) -> Element<'_, Message> {
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let level = match f.level {
        feedback::Level::Solid => ui::OK,
        feedback::Level::Partial => ui::BUSY,
        feedback::Level::NotYet => ui::BAD,
    };
    let title = if f.concept.is_empty() {
        "Your explanation".to_string()
    } else {
        format!("Your explanation · {}", f.concept)
    };
    let mut col = column![row![
        icon(&ui::PENCIL, 16.0, ui::ACCENT_INK),
        text(title).size(13).font(semibold).width(Length::Fill),
        container(text(f.level.label()).size(12).color(level))
            .padding([2, 8])
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(Color { a: 0.12, ..level })),
                border: Border {
                    radius: 9.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(10);
    let sections: [(
        &str,
        &[String],
        Color,
        &std::sync::LazyLock<iced::widget::svg::Handle>,
    ); 3] = [
        ("You got", &f.right, ui::OK, &ui::CHECK),
        ("Missing", &f.missing, ui::BUSY, &ui::PLUS),
        ("Mixed up", &f.mixed_up, ui::BAD, &ui::CLOSE),
    ];
    for (heading, items, colour, mark) in sections {
        if items.is_empty() {
            continue;
        }
        let mut list = column![text(heading).size(12).color(MUTED)].spacing(4);
        for item in items {
            list = list.push(
                row![
                    icon(mark, 14.0, colour),
                    text(item.clone()).size(14).color(TEXT).width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Start),
            );
        }
        col = col.push(list);
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// A wrap-up's grading: one row per idea with its level and a short note.
fn recall_card(r: &Recall) -> Element<'_, Message> {
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let mut col = column![row![
        icon(&ui::CHECK, 16.0, ui::ACCENT_INK),
        text("What you recalled")
            .size(13)
            .font(semibold)
            .width(Length::Fill),
        text(format!("{} of {} solid", r.solid(), r.items.len()))
            .size(12)
            .color(MUTED),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(10);
    for item in &r.items {
        let colour = match item.level {
            feedback::Level::Solid => ui::OK,
            feedback::Level::Partial => ui::BUSY,
            feedback::Level::NotYet => ui::BAD,
        };
        let mut body = column![row![
            text(item.concept.clone())
                .size(14)
                .color(TEXT)
                .width(Length::Fill),
            text(item.level.label()).size(12).color(colour),
        ]
        .spacing(8)
        .align_y(Alignment::Center)]
        .spacing(2);
        if !item.note.is_empty() {
            body = body.push(text(item.note.clone()).size(12).color(MUTED));
        }
        col = col.push(container(body).padding(Padding::default().left(4.0)));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// Whether this chat is a mixed practice (it starts with the practice request).
fn practising(app: &App) -> bool {
    app.conversation
        .messages
        .first()
        .is_some_and(|m| mnemo_core::practice::read(&m.text).is_some())
}

/// The small line saying how a reply teaches.
fn teaching_line(note: &Note) -> Element<'static, Message> {
    row![
        icon(&ui::BULB, 13.0, FAINT),
        text(format!(
            "Explained {} · {}{}",
            note.approach.label(),
            note.concept,
            note.start
                .map(|s| format!(" · {}", s.label()))
                .unwrap_or_default()
        ))
        .size(12)
        .color(FAINT),
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

/// The "Explain it another way" choices: Mnemo's choice, then the approaches not yet tried
/// on this concept in this chat; the one that made it land before first (marked), the ones
/// that didn't last, the rest as they suit this learner.
pub fn another_ways(app: &App, notes: &[Note]) -> Vec<AnotherWay> {
    let past = notes
        .last()
        .map(|n| app.concepts.past(&n.concept))
        .unwrap_or_default();
    let mut ways = vec![AnotherWay::Any];
    ways.extend(
        teaching::untried_with(notes, &app.learner, &past)
            .into_iter()
            .map(|a| {
                if past.landed == Some(a) {
                    AnotherWay::Worked(a)
                } else {
                    AnotherWay::Way(a)
                }
            }),
    );
    ways
}

/// The idea to offer **Teach it back** for: the latest reply's, when the learner has just
/// shown they understood it ("I get it", a right check) and nothing else waits for an
/// answer (no open check, not a teach-back's or wrap-up's own reply). Not once it has been
/// explained back solidly, nor if it was taught back in this chat, nor once closed.
/// Explaining an idea in your own words right after it lands is what makes it stick.
pub fn teach_back_offer(app: &App) -> Option<String> {
    let messages = &app.conversation.messages;
    let reply = messages
        .last()
        .filter(|m| m.speaker == Speaker::Mnemo && !m.streaming && !m.stopped)?;
    let note = teaching_note(&reply.text)?;
    let concept = note.concept;
    let busy = quiz_of(&reply.text).is_some()
        || blank_of(&reply.text).is_some()
        || order_of(&reply.text).is_some()
        || feedback_of(&reply.text).is_some()
        || recall_of(&reply.text).is_some();
    let same = |c: &str| c.trim().eq_ignore_ascii_case(concept.trim());
    let taught_here = messages.iter().any(|m| {
        m.speaker == Speaker::User && feedback::read(&m.text).is_some_and(|(c, _)| same(c))
    });
    let solid = app.concepts.get(&concept).and_then(|c| c.taught_back())
        == Some(mnemo_core::mastery::BackLevel::Solid);
    (note.learner == teaching::Signal::Understood
        && !busy
        && app.teach_back.is_none()
        && !taught_here
        && !solid
        && !app.teach_offer_closed.iter().any(|c| same(c)))
    .then_some(concept)
}

/// The offer above the controls: the idea landed, so explain it back now.
fn teach_back_card<'a>(concept: String) -> Element<'a, Message> {
    container(
        row![
            icon(&ui::PENCIL, 16.0, ui::ACCENT_INK),
            column![
                text("That landed. Now explain it back")
                    .size(14)
                    .color(TEXT),
                text(format!(
                    "Put “{concept}” in your own words, as if to a friend. A minute of \
                     this keeps it far better than reading it again."
                ))
                .size(12)
                .color(MUTED),
            ]
            .spacing(2)
            .width(Length::Fill),
            button(text("Teach it back").size(13).color(ui::ON_ACCENT))
                .padding([6, 12])
                .style(ui::round(ui::ACCENT, true))
                .on_press(Message::TeachBack(concept.clone())),
            button(icon(&ui::CLOSE, 13.0, MUTED))
                .padding(4)
                .style(ui::icon_button)
                .on_press(Message::TeachOfferClose(concept)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(ui::editor_panel)
    .into()
}

/// Under the latest reply: "I get it", or explain it another way (see [`another_ways`]).
fn another_way(app: &App) -> Element<'_, Message> {
    let notes = teaching_notes(&app.conversation.messages);
    let ways = another_ways(app, &notes);
    let offer = teach_back_offer(app);
    let got_it = button(
        row![icon(&ui::CHECK, 13.0, ui::OK), text("I get it").size(13)]
            .spacing(5)
            .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(ui::chip)
    .on_press(Message::ChatSuggest(GOT_IT.into()));
    let teach = button(
        row![
            icon(&ui::PENCIL, 13.0, ui::ACCENT_INK),
            text("Teach it back").size(13)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 10])
    .style(ui::chip)
    .on_press_maybe(notes.last().map(|n| Message::TeachBack(n.concept.clone())));
    // A hint for the question the reply ends with; not while a quick check is open (its
    // options are the way to answer it), nor once the answer has been shown.
    let step = hint_step(&app.conversation.messages);
    let open_quiz = app.conversation.messages.last().is_some_and(|m| {
        quiz_of(&m.text).is_some() || blank_of(&m.text).is_some() || order_of(&m.text).is_some()
    });
    let hint = (!open_quiz && step < HINTS.len()).then(|| {
        button(
            row![
                icon(&ui::BULB, 13.0, ui::BUSY),
                text(["Hint", "Another hint", "Show me"][step]).size(13)
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(ui::chip)
        // "Show me" asks for the learner's try first (the composer's attempt mode).
        .on_press(if step + 1 == HINTS.len() {
            Message::AttemptFirst
        } else {
            Message::ChatSuggest(HINTS[step].into())
        })
    });
    let other = row![
        icon(&ui::RETRY, 13.0, MUTED),
        pick_list(ways, None::<AnotherWay>, |w| Message::ChatSuggest(
            w.request()
        ))
        .placeholder("Explain it another way")
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu),
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    // Wrap up: recall every idea of the chat from memory, once it covered two or more;
    // not while a check is open, nor while a wrap-up is under way or just graded.
    let mut ideas: Vec<String> = Vec::new();
    for n in &notes {
        if !ideas.iter().any(|i| i.eq_ignore_ascii_case(&n.concept)) {
            ideas.push(n.concept.clone());
        }
    }
    let messages = &app.conversation.messages;
    let wrapping = messages
        .iter()
        .rev()
        .find(|m| m.speaker == Speaker::User)
        .is_some_and(|m| recall::read(&m.text).is_some())
        || messages
            .last()
            .is_some_and(|m| recall_of(&m.text).is_some());
    let wrap = (ideas.len() >= 2 && !open_quiz && !wrapping).then(|| {
        button(
            row![
                icon(&ui::CHECK, 13.0, ui::ACCENT_INK),
                text("Wrap up").size(13)
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(ui::chip)
        .on_press(Message::ChatSuggest(recall::message(&ideas)))
    });
    let mut chips = iced::widget::Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(got_it);
    if let Some(hint) = hint {
        chips = chips.push(hint);
    }
    if let Some(wrap) = wrap {
        chips = chips.push(wrap);
    }
    // The Teach it back chip moves into the offer while one is shown.
    if offer.is_none() {
        chips = chips.push(teach);
    }
    // Wraps in the narrow chat beside the 3D workspace.
    let chips = chips.push(other).wrap().vertical_spacing(8);
    match offer {
        Some(concept) => column![teach_back_card(concept), chips].spacing(10).into(),
        None => chips.into(),
    }
}

/// Shows replies' Markdown with code blocks on a white card in ink colours (iced's own
/// code blocks are dark).
struct PaperCode;

impl<'a> markdown::Viewer<'a, Message> for PaperCode {
    fn on_link_click(url: markdown::Uri) -> Message {
        Message::LinkClicked(url)
    }

    fn code_block(
        &self,
        settings: markdown::Settings,
        _language: Option<&'a str>,
        _code: &'a str,
        lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let col = Column::with_children(lines.iter().map(|line| {
            let spans: Vec<_> = line
                .spans(settings.style)
                .iter()
                .cloned()
                .map(|mut s| {
                    s.color = Some(s.color.map_or(TEXT, ui::code_colour));
                    s
                })
                .collect();
            iced::widget::rich_text(spans)
                .on_link_click(Message::LinkClicked)
                .font(settings.style.code_block_font)
                .size(settings.code_size)
                .into()
        }));
        container(
            iced::widget::scrollable(container(col).padding([12, 14])).direction(
                iced::widget::scrollable::Direction::Horizontal(
                    iced::widget::scrollable::Scrollbar::default()
                        .width(5)
                        .scroller_width(5),
                ),
            ),
        )
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
    }
}

pub fn markdown_settings() -> markdown::Settings {
    let mut style = markdown::Style::from_palette(ui::theme().palette());
    style.inline_code_color = TEXT;
    style.inline_code_highlight = markdown::Highlight {
        background: Background::Color(ui::USER_BUBBLE),
        border: iced::border::rounded(4),
    };
    style.link_color = ui::LINK;
    let mut settings = markdown::Settings::with_text_size(15, style);
    settings.spacing = 12.into();
    settings
}

fn messages(app: &App) -> Element<'_, Message> {
    let mut col = Column::new().spacing(20).padding(Padding {
        top: 16.0,
        right: 18.0,
        bottom: 16.0,
        left: 16.0,
    });
    // The reviewed paper this chat is taught from sits above the conversation.
    if let Some(card) = paper_card(app) {
        col = col.push(card);
    }
    for (i, m) in app.conversation.messages.iter().enumerate() {
        match m.speaker {
            Speaker::User => {
                if let Some((e, content)) = &app.editing {
                    if *e == i {
                        col = col.push(edit_box(content));
                        continue;
                    }
                }
                // A teach-back or a refresher shows its concept as a small label over the
                // text.
                let labelled = feedback::read(&m.text)
                    .map(|(c, t)| (&ui::PENCIL, "Teaching it back", c, t))
                    .or_else(|| {
                        mastery::read_refresher(&m.text)
                            .map(|(c, t)| (&ui::RETRY, "Refresher", c, t))
                    })
                    .or_else(|| recall::read(&m.text).map(|(c, t)| (&ui::CHECK, "Wrap up", c, t)))
                    .or_else(|| {
                        mnemo_core::practice::read(&m.text)
                            .map(|(c, t)| (&ui::RETRY, "Mixed practice", c, t))
                    });
                let body: Element<'_, Message> = match labelled {
                    Some((mark, label, concept, explanation)) => column![
                        row![
                            icon(mark, 12.0, ui::ACCENT_INK),
                            text(format!("{label} · {concept}")).size(12).color(MUTED),
                        ]
                        .spacing(5)
                        .align_y(Alignment::Center),
                        text(explanation.to_string()).size(15),
                    ]
                    .spacing(6)
                    .into(),
                    None => text(m.text.clone()).size(15).into(),
                };
                let bubble = row![
                    Space::new().width(Length::Fill),
                    container(body)
                        .padding([10, 14])
                        .max_width(WIDTH * 0.78)
                        .style(|_: &Theme| container::Style {
                            background: Some(Background::Color(ui::USER_BUBBLE)),
                            border: Border {
                                radius: 14.0.into(),
                                ..Border::default()
                            },
                            text_color: Some(TEXT),
                            ..container::Style::default()
                        }),
                ]
                .width(Length::Fill);
                // Under the bubble: an Edit button while the mouse is over the message
                // (the space is kept so the chat doesn't jump).
                let tools: Element<'_, Message> = if app.hovered_message == Some(i) {
                    button(
                        row![icon(&ui::PENCIL, 13.0, MUTED), text("Edit").size(12)]
                            .spacing(4)
                            .align_y(Alignment::Center),
                    )
                    .padding([3, 8])
                    .style(ui::icon_button)
                    .on_press(Message::EditMessage(i))
                    .into()
                } else {
                    Space::new().height(23).into()
                };
                col = col.push(
                    mouse_area(
                        column![bubble, row![Space::new().width(Length::Fill), tools]].spacing(2),
                    )
                    .on_enter(Message::HoverMessage(Some(i)))
                    .on_exit(Message::HoverMessage(None)),
                );
            }
            Speaker::Mnemo => {
                let mut reply = Column::new().spacing(12);
                let last = i + 1 == app.conversation.messages.len();
                // In mixed practice, which idea a question is about stays hidden until it
                // has been answered.
                let hide_idea = (last && practising(app)) || diagnosis_of(&m.text).is_some();
                if !m.text.is_empty() {
                    for (b, block) in app.chat_blocks.get(i).into_iter().flatten().enumerate() {
                        reply = reply.push(match block {
                            ReplyBlock::Markdown(content) => markdown::view_with(
                                content.items(),
                                markdown_settings(),
                                &PaperCode,
                            ),
                            ReplyBlock::Animation(a) => {
                                let clock =
                                    app.anim_clocks.get(&(i, b)).copied().unwrap_or_default();
                                animation_card(*a, clock, i, b, attempt_after_watching(app, i))
                            }
                            ReplyBlock::Palace(lesson) => palace_card(app, lesson),
                            ReplyBlock::Video(board) => video_card(app, i, app.as_set(board)),
                            ReplyBlock::Teaching(_) if hide_idea => Space::new().height(0).into(),
                            ReplyBlock::Teaching(note) => teaching_line(note),
                            ReplyBlock::Quiz(q) => quiz_card(app, i, q),
                            ReplyBlock::Blank(b) => blank_card(app, i, b),
                            ReplyBlock::Order(o) => order_card(app, i, o),
                            ReplyBlock::Feedback(f) => feedback_card(f),
                            ReplyBlock::Recall(r) => recall_card(r),
                            ReplyBlock::Cards(set) => crate::cards::reply_card(app, set),
                            ReplyBlock::Diagnose(d) => diagnose_card(app, i, d),
                        });
                    }
                }
                if !m.streaming {
                    if let Some(note) = &m.team {
                        reply = reply.push(ai_ui::note_line(note));
                    }
                }
                if last && !m.streaming && !m.stopped && teaching_note(&m.text).is_some() {
                    reply = reply.push(another_way(app));
                }
                if m.streaming {
                    if let Some(stage) = app.team_stage.filter(|_| last) {
                        reply = reply.push(ai_ui::stage_line(stage));
                    }
                    if let Some(wait) = app.reply_wait.as_ref().filter(|_| last) {
                        reply = reply.push(text(wait.as_str()).size(12).color(ui::MUTED));
                    }
                    reply = reply.push(text("●").size(12).color(ui::ACCENT_INK));
                } else if m.stopped {
                    reply = reply.push(text("Stopped").size(12).color(FAINT));
                }
                col = col.push(reply);
            }
        }
    }
    scrollable(reading(app, col))
        .anchor_bottom()
        .height(Length::Fill)
        .into()
}

/// Editing an earlier message: the text in a box, with Cancel and Send. Sending replaces
/// the message and everything after it, then asks again.
fn edit_box(content: &text_editor::Content) -> Element<'_, Message> {
    let editor = text_editor(content)
        .id(EDIT)
        .on_action(Message::EditAction)
        .key_binding(|press| {
            if matches!(press.key, keyboard::Key::Named(key::Named::Escape)) {
                return Some(text_editor::Binding::Custom(Message::EditCancel));
            }
            composer_keys(press, (0, false), false).map(|b| match b {
                text_editor::Binding::Custom(Message::ChatSubmit) => {
                    text_editor::Binding::Custom(Message::EditSubmit)
                }
                other => other,
            })
        })
        .size(15)
        .padding(4)
        .height(Length::Shrink)
        .style(|_: &Theme, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: FAINT,
            value: TEXT,
            selection: Color {
                a: 0.9,
                ..ui::ACCENT
            },
        });
    container(
        column![
            editor,
            row![
                text("Sending replaces this message and the replies after it.")
                    .size(12)
                    .color(FAINT)
                    .width(Length::Fill),
                button(text("Cancel").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(Message::EditCancel),
                button(text("Send").size(12).color(ui::ON_ACCENT))
                    .padding([5, 12])
                    .style(ui::round(ui::ACCENT, true))
                    .on_press(Message::EditSubmit),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(ui::composer_box)
    .into()
}

/// A teaching animation inside a reply: title, controls, drawing and a live caption.
/// What a lesson put in the memory palace: one row per object, each opening its lesson in
/// the palace. Rows show the object as it is now (renamed, moved to another house), or that
/// it was removed.
fn palace_card<'a>(app: &'a App, lesson: &'a Lesson) -> Element<'a, Message> {
    let topic = if lesson.topic.is_empty() {
        "Everything else"
    } else {
        lesson.topic.as_str()
    };
    let mut col = column![row![
        icon(&ui::HOUSE, 16.0, ui::ACCENT_INK),
        text(format!("In your memory palace · {topic} house"))
            .size(13)
            .font(Font {
                weight: Weight::Semibold,
                ..Font::DEFAULT
            })
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(4);
    let palace = &app.palace.palace;
    for item in &lesson.items {
        let now = palace
            .locate(app.chat_id.as_deref(), &lesson.topic, &item.title)
            .and_then(|(h, i)| {
                let house = palace.houses.get(h)?;
                Some((house, house.items.get(i)?))
            });
        let Some((house, it)) = now else {
            col = col.push(
                container(
                    column![
                        text(&item.title).size(13).color(FAINT),
                        text("No longer in your palace").size(12).color(FAINT),
                    ]
                    .spacing(1),
                )
                .padding([5, 8]),
            );
            continue;
        };
        let mut lines = column![text(it.title.clone()).size(13).color(TEXT)].spacing(1);
        if !it.image.is_empty() {
            lines = lines.push(text(it.image.clone()).size(12).color(MUTED));
        }
        if !lesson.topic.trim().is_empty() && !house.topic.eq_ignore_ascii_case(lesson.topic.trim())
        {
            lines = lines.push(
                text(format!("Now in the {} house", house.topic))
                    .size(12)
                    .color(FAINT),
            );
        }
        col = col.push(
            button(lines)
                .width(Length::Fill)
                .padding([5, 8])
                .style(ui::row_button(false))
                .on_press(Message::OpenPalaceItem(
                    lesson.topic.clone(),
                    item.title.clone(),
                )),
        );
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// A lesson's explainer video: its scenes with where each clip stands, Play for finished
/// ones, and the button that starts it or connects a video AI first.
fn video_card(app: &App, msg: usize, board: Storyboard) -> Element<'_, Message> {
    let board = &board;
    use mnemo_app::video_jobs::SceneState;
    let ai = app.video_ai();
    let states: Vec<Option<SceneState>> = (0..board.scenes.len())
        .map(|s| app.scene_state(board, s))
        .collect();
    let started = states.iter().any(Option::is_some);
    let running = states.iter().flatten().any(|s| !s.is_done());
    let all_ready = states
        .iter()
        .all(|s| s.as_ref().is_some_and(SceneState::is_ready));
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let settings_open = app.video_connect == Some(msg);
    let mut col = column![row![
        icon(&ui::VIDEO, 16.0, ui::ACCENT_INK),
        text(format!("Explainer video · {}", board.title))
            .size(13)
            .font(semibold)
            .width(Length::Fill),
        button(text("Video AI").size(12))
            .padding([3, 10])
            .style(ui::toggle_chip(settings_open))
            .on_press(Message::VideoConnect(msg)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(6);
    col = col.push(
        text(format!(
            "{} · {} × {} s scenes{} · {}",
            board.subject,
            board.scenes.len(),
            video::SCENE_SECONDS,
            if board.narrated {
                ""
            } else {
                " · no narration"
            },
            ai.label()
        ))
        .size(12)
        .color(MUTED),
    );
    if !board.cast.is_empty() {
        // Repeated in every scene's prompt so the clips share one character and palette.
        col = col.push(
            text(format!("In every scene: {}", board.cast))
                .size(12)
                .color(MUTED)
                .width(Length::Fill),
        );
    }
    if let Some(p) = app
        .player
        .as_ref()
        .filter(|p| p.place == PlayerPlace::Chat(msg))
    {
        col = col.push(player_view(p));
    }
    for (s, (scene, state)) in board.scenes.iter().zip(&states).enumerate() {
        let line = if scene.narration.trim().is_empty() {
            &scene.visual
        } else {
            &scene.narration
        };
        let mut lines = column![text(line.clone()).size(13).color(TEXT)].spacing(1);
        if let Some(state) = state {
            let colour = match state {
                SceneState::Ready(_) => ui::OK,
                SceneState::Blocked(_) | SceneState::Failed(_) => ui::BAD,
                _ => MUTED,
            };
            lines = lines.push(text(state.label()).size(12).color(colour));
        }
        let mut scene_row = row![
            text(format!("{}", s + 1))
                .size(12)
                .color(FAINT)
                .width(Length::Fixed(14.0)),
            lines.width(Length::Fill),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if let Some(SceneState::Ready(path)) = state {
            scene_row = scene_row.push(
                button(
                    row![icon(&ui::VIDEO, 13.0, TEXT), text("Play").size(12)]
                        .spacing(4)
                        .align_y(Alignment::Center),
                )
                .padding([3, 10])
                .style(ui::chip)
                .on_press(Message::PlayerOpen(
                    PlayerPlace::Chat(msg),
                    path.clone(),
                    format!("Scene {}", s + 1),
                )),
            );
        }
        col = col.push(container(scene_row).padding([4, 6]));
    }
    if all_ready && board.scenes.len() > 1 {
        col = col.push(whole_video_row(app.full_video(board), msg, board));
    }
    if settings_open {
        col = col.push(video_settings(app));
    } else if app.video_key.is_none() && !all_ready {
        col = col.push(
            row![
                text(format!(
                    "Connect {} to make this video ({}).",
                    ai.provider(),
                    cost_line(ai, board.scenes.len())
                ))
                .size(12)
                .color(MUTED)
                .width(Length::Fill),
                button(text("Connect").size(12).color(ui::ON_ACCENT))
                    .padding([5, 12])
                    .style(ui::round(ui::ACCENT, true))
                    .on_press(Message::VideoConnect(msg)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    } else if running {
        let cancelling = app.video_cancelling(board);
        let mut stop = button(
            text(if cancelling {
                "Cancelling…"
            } else {
                "Cancel"
            })
            .size(12),
        )
        .padding([5, 12])
        .style(ui::chip);
        if !cancelling {
            stop = stop.on_press(Message::VideoCancel(msg));
        }
        col = col.push(
            row![
                text(format!(
                    "{} is making the clips; each takes a minute or more.",
                    ai.provider()
                ))
                .size(12)
                .color(MUTED)
                .width(Length::Fill),
                stop,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    } else if !running && !all_ready {
        let todo = app.scenes_to_make(board).len();
        let mut note = column![text(format!(
            "Charged to your {} account: {}.",
            ai.provider(),
            cost_line(ai, todo)
        ))
        .size(12)
        .color(MUTED)
        .width(Length::Fill)]
        .spacing(2)
        .width(Length::Fill);
        if !app.video_price_agreed() {
            note = note.push(
                text(format!(
                    "Estimate: ${:.2} a second, checked {}. Nothing is made until you press Make \
                     video{}.",
                    ai.price_per_second(),
                    mnemo_llm::video::PRICE_CHECKED,
                    if app.video_settings.automatic {
                        "; later lesson videos then start on their own"
                    } else {
                        ""
                    }
                ))
                .size(12)
                .color(FAINT)
                .width(Length::Fill),
            );
        }
        let cost = ai.estimate(todo as u32 * video::SCENE_SECONDS);
        let over = app.video_over_cap(cost);
        if let Some(cap) = over {
            note = note.push(
                text(format!(
                    "That would pass your ${cap:.0} monthly video limit (about ${:.2} used this \
                     month). Raise it in Video AI to make this video.",
                    app.video_spent_this_month()
                ))
                .size(12)
                .color(ui::BAD)
                .width(Length::Fill),
            );
        }
        let mut make = button(
            text(if started { "Try again" } else { "Make video" })
                .size(12)
                .color(ui::ON_ACCENT),
        )
        .padding([5, 12])
        .style(ui::round(ui::ACCENT, over.is_none()));
        if over.is_none() {
            make = make.on_press(Message::VideoMake(msg));
        }
        col = col.push(row![note, make].spacing(8).align_y(Alignment::Center));
    }
    if let Some(m) = attempt_after_watching(app, msg) {
        col = col.push(attempt_row(m));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// After an animation or a video: a quick check on the idea straight away, on the latest
/// finished reply when it has no check of its own. Watching a demonstration makes an idea
/// feel clear without making it more usable; an attempt shows which it is.
fn attempt_after_watching(app: &App, msg: usize) -> Option<Message> {
    let messages = &app.conversation.messages;
    let m = messages.get(msg)?;
    if msg + 1 != messages.len() || m.streaming || m.stopped || m.speaker != Speaker::Mnemo {
        return None;
    }
    let has_check = blocks(&m.text).iter().any(|b| {
        matches!(
            b,
            ReplyBlock::Quiz(_) | ReplyBlock::Blank(_) | ReplyBlock::Order(_)
        )
    });
    if has_check {
        return None;
    }
    let concept = teaching_note(&m.text)?.concept;
    Some(Message::ChatSuggest(slash::check_request("quiz", &concept)))
}

/// The line under an animation or video that offers the attempt.
fn attempt_row(on_press: Message) -> Element<'static, Message> {
    row![
        text("Seeing it is not the same as using it.")
            .size(12)
            .color(MUTED)
            .width(Length::Fill),
        button(
            row![
                icon(&ui::CHECK, 12.0, ui::ACCENT_INK),
                text("Try a question on it").size(12)
            ]
            .spacing(4)
            .align_y(Alignment::Center)
        )
        .padding([4, 10])
        .style(ui::chip)
        .on_press(on_press),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// The in-app video player: the picture, then play/pause, the time, a slider to seek,
/// open in the system's player, and close.
pub fn player_view(p: &Playing) -> Element<'_, Message> {
    use mnemo_app::video_player::clock_text;
    let player = &p.player;
    // Full window: the picture takes all the height the controls leave.
    let tall = if p.full { Length::Fill } else { Length::Shrink };
    let picture: Element<'_, Message> = match &p.image {
        Some(handle) => iced::widget::image(handle.clone())
            .width(Length::Fill)
            .height(tall)
            .content_fit(iced::ContentFit::Contain)
            .into(),
        None => container(text("Loading…").size(12).color(FAINT))
            .center_x(Length::Fill)
            .center_y(if p.full {
                Length::Fill
            } else {
                Length::Fixed(160.0)
            })
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color::BLACK)),
                ..container::Style::default()
            })
            .into(),
    };
    let duration = player.duration().unwrap_or(0.0).max(0.1) as f32;
    let at = p.drag.unwrap_or(player.position() as f32).min(duration);
    let label = if player.ended() {
        "Replay"
    } else if player.is_playing() {
        "Pause"
    } else {
        "Play"
    };
    let controls = row![
        button(text(label).size(12))
            .padding([3, 10])
            .style(ui::chip)
            .on_press(Message::PlayerToggle),
        text(format!(
            "{} / {}",
            clock_text(f64::from(at)),
            player.duration().map_or("–:––".into(), clock_text)
        ))
        .size(12)
        .color(MUTED),
        iced::widget::slider(0.0..=duration, at, Message::PlayerDrag)
            .style(ui::slider)
            .on_release(Message::PlayerSeek)
            .step(0.05_f32)
            .width(Length::Fill),
        tooltip(
            button(icon(
                if p.full { &ui::SHRINK } else { &ui::EXPAND },
                14.0,
                MUTED
            ))
            .padding(4)
            .style(ui::icon_button)
            .on_press(Message::PlayerFull(!p.full)),
            container(
                text(if p.full {
                    "Back to the chat (Esc)"
                } else {
                    "Full window (F)"
                })
                .size(12)
            )
            .padding([4, 8]),
            tooltip::Position::Top,
        )
        .style(ui::tooltip_box),
        tooltip(
            button(icon(&ui::EXTERNAL, 14.0, MUTED))
                .padding(4)
                .style(ui::icon_button)
                .on_press(Message::OpenExternally(player.path().to_path_buf())),
            container(text("Open in your video player").size(12)).padding([4, 8]),
            tooltip::Position::Top,
        )
        .style(ui::tooltip_box),
        button(icon(&ui::CLOSE, 14.0, MUTED))
            .padding(4)
            .style(ui::icon_button)
            .on_press(Message::PlayerClose),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    // On the black full-window backdrop, the controls sit on a light strip.
    let controls: Element<'_, Message> = if p.full {
        container(controls)
            .padding([6, 10])
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(ui::BG)),
                border: iced::border::rounded(8),
                ..container::Style::default()
            })
            .into()
    } else {
        controls.into()
    };
    column![
        text(&p.label)
            .size(12)
            .color(if p.full { FAINT } else { MUTED }),
        container(picture)
            .height(tall)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(Color::BLACK)),
                border: iced::border::rounded(6),
                ..container::Style::default()
            }),
        controls,
        text(if p.full {
            "Space plays or pauses · ← → jump 5 s · Esc back to the chat"
        } else {
            "Space plays or pauses · ← → jump 5 s · F full window"
        })
        .size(11)
        .color(FAINT),
    ]
    .spacing(6)
    .height(tall)
    .into()
}

/// The bottom of a finished video's card: play the scenes joined into one video, or see
/// that they are being joined, or why they couldn't be.
fn whole_video_row<'a>(
    join: Option<mnemo_app::video_jobs::JoinState>,
    msg: usize,
    board: &Storyboard,
) -> Element<'a, Message> {
    use mnemo_app::video_jobs::JoinState;
    let seconds = board.scenes.len() as u32 * video::SCENE_SECONDS;
    let note = |s: String, c: Color| text(s).size(12).color(c).width(Length::Fill);
    let r = match join {
        Some(JoinState::Ready(path)) => row![
            note(
                format!(
                    "All {} scenes as one {seconds} s video.",
                    board.scenes.len()
                ),
                MUTED
            ),
            button(
                row![
                    icon(&ui::VIDEO, 14.0, ui::ON_ACCENT),
                    text("Play video").size(12).color(ui::ON_ACCENT)
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([5, 12])
            .style(ui::round(ui::ACCENT, true))
            .on_press(Message::PlayerOpen(
                PlayerPlace::Chat(msg),
                path,
                format!("{} · whole video", board.title),
            )),
        ],
        Some(JoinState::Joining) => row![note(
            format!("Joining the {} scenes into one video…", board.scenes.len()),
            MUTED
        )],
        Some(JoinState::Failed(e)) => row![
            note(e, ui::BAD),
            button(text("Try again").size(12))
                .padding([3, 10])
                .style(ui::chip)
                .on_press(Message::VideoJoin(msg)),
        ],
        None => row![
            note("The scenes are separate clips.".into(), MUTED),
            button(text("Join into one video").size(12))
                .padding([3, 10])
                .style(ui::chip)
                .on_press(Message::VideoJoin(msg)),
        ],
    };
    container(r.spacing(8).align_y(Alignment::Center))
        .padding(Padding {
            top: 8.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        })
        .width(Length::Fill)
        .into()
}

/// Inside a video card: which video AI makes the videos, its API key, and whether videos
/// start on their own.
/// "about $1.68 for 24 s of video" for `scenes` scenes.
fn cost_line(ai: mnemo_llm::video::VideoAi, scenes: usize) -> String {
    let seconds = scenes as u32 * video::SCENE_SECONDS;
    format!(
        "about ${:.2} for {seconds} s of video",
        ai.estimate(seconds)
    )
}

fn video_settings(app: &App) -> Element<'_, Message> {
    use mnemo_llm::keys::{masked, Source};
    let ai = app.video_ai();
    let spent = app.video_spent_this_month();
    let mut body = column![
        text(format!(
            "Made with {} · about ${:.2} a second of video (estimate, checked {}).",
            ai.label(),
            ai.price_per_second(),
            mnemo_llm::video::PRICE_CHECKED
        ))
        .size(12)
        .color(MUTED),
        text(if spent > 0.0 {
            format!(
                "This month: about ${spent:.2} of videos started{} (an estimate; your {} \
                 account shows the real charges).",
                app.video_settings
                    .monthly_cap
                    .map_or(String::new(), |c| format!(" of your ${c:.0} limit")),
                ai.provider()
            )
        } else {
            "No videos made this month.".to_string()
        })
        .size(12)
        .color(MUTED),
    ]
    .spacing(8);
    match &app.video_key {
        Some((key, source)) => {
            let mut r = row![text(match source {
                Source::Environment =>
                    format!("Using the key in the environment ({}).", masked(key)),
                Source::Saved => format!("Using the saved key {}.", masked(key)),
            })
            .size(12)
            .color(MUTED)
            .width(Length::Fill)]
            .spacing(8)
            .align_y(Alignment::Center);
            if *source == Source::Saved {
                r = r.push(
                    button(text("Remove key").size(12))
                        .padding([3, 10])
                        .style(ui::chip)
                        .on_press(Message::VideoKeyForget),
                );
            }
            body = body.push(r);
        }
        None => {
            body = body.push(
                text(format!(
                    "Paste an API key for {}. It stays on this computer (in the Keychain on \
                     macOS) and is only sent to {}. Making videos is charged by the provider.",
                    ai.label(),
                    ai.provider()
                ))
                .size(12)
                .color(MUTED),
            );
            let ready = !app.video_key_draft.trim().is_empty();
            let mut save = button(text("Save").size(12).color(ui::ON_ACCENT))
                .padding([6, 14])
                .style(ui::round(ui::ACCENT, ready));
            if ready {
                save = save.on_press(Message::VideoKeySave);
            }
            body = body.push(
                row![
                    text_input("API key", &app.video_key_draft)
                        .id(VIDEO_KEY)
                        .secure(true)
                        .on_input(Message::VideoKeyInput)
                        .on_submit(Message::VideoKeySave)
                        .padding([7, 10])
                        .size(13)
                        .style(ui::filter_input),
                    save,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
            body = body.push(
                button(
                    row![
                        text("Get a key").size(12).color(ui::ACCENT_INK),
                        icon(&ui::EXTERNAL, 12.0, ui::ACCENT_INK)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([2, 4])
                .style(ui::icon_button)
                .on_press(Message::LinkClicked(ai.key_page().to_string())),
            );
        }
    }
    if let Some(e) = &app.video_key_error {
        body = body.push(text(e.clone()).size(12).color(ui::BAD));
    }
    let auto = app.video_settings.automatic;
    let narration = app.video_settings.narration;
    body = body.push(
        row![
            button(
                text(if auto {
                    "Make videos automatically: on"
                } else {
                    "Make videos automatically: off"
                })
                .size(12),
            )
            .padding([3, 10])
            .style(ui::toggle_chip(auto))
            .on_press(Message::VideoAuto(!auto)),
            button(
                text(if narration {
                    "Narration: on"
                } else {
                    "Narration: off (music only)"
                })
                .size(12),
            )
            .padding([3, 10])
            .style(ui::toggle_chip(narration))
            .on_press(Message::VideoNarration(!narration)),
        ]
        .spacing(6),
    );
    let cap = app.video_settings.monthly_cap;
    let mut caps = row![text("Monthly limit").size(12).color(MUTED)]
        .spacing(6)
        .align_y(Alignment::Center);
    for choice in [None, Some(5), Some(10), Some(25), Some(50)] {
        let on = cap.map(|c| c.round() as u32) == choice;
        caps = caps.push(
            button(text(choice.map_or("None".to_string(), |d| format!("${d}"))).size(12))
                .padding([3, 10])
                .style(ui::toggle_chip(on))
                .on_press(Message::VideoCap(choice)),
        );
    }
    body = body.push(caps);
    if cap.is_some() {
        body = body.push(
            text(
                "Videos that would pass it aren't made, even automatically. The limit uses \
                 Mnemo's estimate; set a budget in your Google account too for a hard stop.",
            )
            .size(12)
            .color(FAINT),
        );
    }
    container(body)
        .padding([10, 12])
        .width(Length::Fill)
        .style(ui::composer_box)
        .into()
}

fn animation_card(
    a: Animation,
    clock: AnimClock,
    msg: usize,
    block: usize,
    attempt: Option<Message>,
) -> Element<'static, Message> {
    let control = |label: &'static str, m: Message| {
        button(text(label).size(12))
            .padding([3, 10])
            .style(ui::chip)
            .on_press(m)
    };
    container(
        column![
            row![
                text(a.title()).size(14).font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                }),
                Space::new().width(Length::Fill),
                control(
                    if clock.paused { "Play" } else { "Pause" },
                    Message::AnimToggle(msg, block)
                ),
                control("Restart", Message::AnimRestart(msg, block)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            canvas(a.diagram(clock.t))
                .width(Length::Fill)
                .height(Length::Fixed(210.0)),
            text(a.caption(clock.t)).size(13).color(MUTED),
        ]
        .extend(attempt.map(attempt_row))
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(ui::editor_panel)
    .into()
}

/// The slash-command menu above the composer's text while it holds "/" and a word: the
/// matching commands (the ones that can run first, the highlighted one marked), each greyed
/// with why when it can't run now.
fn slash_menu(app: &App) -> Option<Element<'_, Message>> {
    const NAME: Font = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let entries = app.slash_entries()?;
    let q = slash::query(&app.composer.text()).unwrap_or_default();
    let n = slash::runnable(&entries);
    let sel = app.slash_sel.min(n.saturating_sub(1));
    let none = entries.is_empty();
    let mut list = Column::new().spacing(1);
    if entries.is_empty() {
        list = list.push(
            text(format!("No command “/{q}”. Enter sends it as a message."))
                .size(12)
                .color(MUTED),
        );
    }
    for (i, e) in entries.into_iter().enumerate() {
        let can = e.run.is_ok();
        let mut line = row![
            text(format!("/{}", e.name))
                .size(13)
                .font(NAME)
                .color(if can { TEXT } else { FAINT })
                .width(Length::Fixed(92.0)),
            text(e.label)
                .size(13)
                .color(if can { MUTED } else { FAINT })
                .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Err(why) = e.run {
            line = line.push(text(why).size(11).color(FAINT));
        }
        list = list.push(
            button(line)
                .width(Length::Fill)
                .padding([4, 8])
                .style(ui::row_button(can && i == sel))
                .on_press_maybe(e.run.ok().map(|m| Message::Slash(Box::new(m)))),
        );
    }
    // A bare "/" leaves the ways of explaining out of the list and names them here.
    let mut foot = row![].spacing(12).align_y(Alignment::Center);
    if q.is_empty() {
        foot = foot.push(
            text(slash::ways_hint())
                .size(11)
                .color(MUTED)
                .width(Length::Fill),
        );
    } else {
        foot = foot.push(Space::new().width(Length::Fill));
    }
    if !none {
        foot = foot.push(
            text("↑ ↓ choose · Enter runs · Esc closes")
                .size(11)
                .color(FAINT)
                .wrapping(text::Wrapping::None),
        );
    }
    Some(
        column![
            container(
                scrollable(list)
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::default().width(4).scroller_width(4),
                    ))
                    .spacing(4),
            )
            .max_height(250.0),
            foot,
            container(Space::new().height(1))
                .width(Length::Fill)
                .style(|_: &Theme| container::Style {
                    background: Some(Background::Color(BORDER)),
                    ..container::Style::default()
                }),
        ]
        .spacing(6)
        .into(),
    )
}

fn composer(app: &App) -> Element<'_, Message> {
    let editor = text_editor(&app.composer)
        .id(COMPOSER)
        .placeholder(match &app.teach_back {
            Some(concept) => format!("Explain “{concept}” in your own words, as if to a friend…"),
            None if app.attempting => "Your best try, however rough…".to_string(),
            None => "Ask Mnemo anything…".to_string(),
        })
        .on_action(Message::ChatAction)
        .key_binding({
            let live = if app.composer.is_empty() && app.teach_back.is_none() && !app.attempting {
                app.live_answer_keys()
            } else {
                (0, false)
            };
            let slash = app.slash_entries().is_some();
            move |press| composer_keys(press, live, slash)
        })
        .size(15)
        .padding(Padding::ZERO)
        .max_height(180.0)
        .style(|_: &Theme, _| text_editor::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: FAINT,
            value: TEXT,
            selection: Color {
                a: 0.9,
                ..ui::ACCENT
            },
        });

    // In a narrow chat (beside the 3D workspace) the controls take two lines, so the
    // microphone, the wave and Send are never pushed out of sight.
    let controls =
        iced::widget::responsive(move |size| composer_controls(app, size.width < NARROW_CONTROLS))
            .height(Length::Shrink);

    // What sits above the text (the teach-back banner, the slash-command menu) shares one
    // wrapper that is always there, so the editor keeps its place in the widget tree and
    // with it its focus when they come and go.
    let mut above = Column::new().spacing(10);
    if let Some(concept) = &app.teach_back {
        above = above.push(
            row![
                icon(&ui::PENCIL, 13.0, ui::ACCENT_INK),
                text(format!("Teaching it back · {concept}"))
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fill),
                button(icon(&ui::CLOSE, 12.0, MUTED))
                    .padding(3)
                    .style(ui::icon_button)
                    .on_press(Message::TeachBackCancel),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    if app.attempting {
        above = above.push(
            row![
                icon(&ui::BULB, 13.0, ui::BUSY),
                text("Your try first, then the steps against it")
                    .size(12)
                    .color(MUTED)
                    .width(Length::Fill),
                button(text("I can't start").size(12))
                    .padding([3, 10])
                    .style(ui::chip)
                    .on_press_maybe(
                        (!app.conversation.is_streaming()).then_some(Message::AttemptCantStart)
                    ),
                button(icon(&ui::CLOSE, 12.0, MUTED))
                    .padding(3)
                    .style(ui::icon_button)
                    .on_press(Message::AttemptCancel),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    let voice = voice_ui::talk_banner(app)
        .or_else(|| voice_ui::banner(app, mnemo_app::voice::Target::Composer));
    let queue = queue_list(app);
    let has_queue = queue.is_some();
    if let Some(queue) = queue {
        above = above.push(queue);
    }
    let menu = slash_menu(app);
    let gap = if app.teach_back.is_some()
        || app.attempting
        || menu.is_some()
        || has_queue
        || voice.is_some()
    {
        10.0
    } else {
        0.0
    };
    if let Some(voice) = voice {
        above = above.push(voice);
    }
    if let Some(menu) = menu {
        above = above.push(menu);
    }
    let inner = column![
        container(above).padding(Padding {
            bottom: gap,
            ..Padding::ZERO
        }),
        editor,
        container(controls).padding(Padding {
            top: 10.0,
            ..Padding::ZERO
        }),
    ];
    container(inner)
        .padding(Padding {
            top: 14.0,
            right: 10.0,
            bottom: 10.0,
            left: 16.0,
        })
        .style(ui::composer_box)
        .into()
}

/// Below 520 px the composer's controls don't fit on one line (the depth, Research first
/// and model lists take about 370 px, the round buttons 120 more).
const NARROW_CONTROLS: f32 = 520.0;

/// The composer's controls: how deep, Research first, the model, the microphone, the wave
/// (talk) and Send / Stop. `narrow` puts them on two lines.
fn composer_controls(app: &App, narrow: bool) -> Element<'_, Message> {
    let streaming = app.conversation.is_streaming();
    let typed = !app.composer.text().trim().is_empty();
    let send = button(icon(&ui::ARROW_UP, 16.0, ui::ON_ACCENT))
        .padding(8)
        .style(ui::round(ui::ACCENT, typed))
        .on_press_maybe(typed.then_some(Message::ChatSubmit));
    // While a reply streams, a message typed meanwhile can still be sent: it waits its
    // turn in the queue above the text.
    let action: Element<'_, Message> = if app.busy() {
        let mut both = iced::widget::Row::new()
            .spacing(6)
            .align_y(Alignment::Center);
        if typed {
            both = both.push(
                tooltip(
                    send,
                    container(text("Send after this reply").size(12))
                        .padding([4, 8])
                        .style(ui::tooltip_box),
                    tooltip::Position::Top,
                )
                .gap(4),
            );
        }
        if streaming {
            both = both.push(
                button(icon(&ui::STOP, 16.0, ui::on(TEXT)))
                    .padding(8)
                    .style(ui::round(TEXT, true))
                    .on_press(Message::ChatStop),
            );
        }
        both.into()
    } else {
        send.into()
    };

    let depth = pick_list(&Depth::ALL[..], Some(app.depth), Message::SetDepth)
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
    let model = pick_list(&ModelChoice::ALL[..], Some(app.model), Message::SetModel)
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
    let voice = (
        voice_ui::mic_button(app, mnemo_app::voice::Target::Composer),
        voice_ui::talk_button(app),
    );
    if narrow {
        return column![
            row![depth, research_toggle(app)]
                .spacing(6)
                .align_y(Alignment::Center),
            row![
                model,
                Space::new().width(Length::Fill),
                voice.0,
                voice.1,
                action
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(6)
        .into();
    }
    row![
        depth,
        research_toggle(app),
        Space::new().width(Length::Fill),
        model,
        voice.0,
        voice.1,
        action,
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// The messages waiting to be sent, above the composer's text: each with Edit (back into
/// the composer) and × (take it out). They go one by one as each reply finishes; after
/// a stop or a failed reply the queue holds, and **Send next** starts it again.
fn queue_list(app: &App) -> Option<Element<'_, Message>> {
    if app.outbox.is_empty() {
        return None;
    }
    let n = app.outbox.items.len();
    let held = !app.busy();
    let mut head = row![
        icon(&ui::HISTORY, 13.0, MUTED),
        text(if held {
            format!("{n} queued · paused")
        } else if n == 1 {
            "Queued · goes when this reply ends".to_string()
        } else {
            format!("{n} queued · sent one by one as each reply ends")
        })
        .size(12)
        .color(MUTED)
        .wrapping(text::Wrapping::None)
        .width(Length::Fill),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if held {
        head = head.push(
            button(text("Send next").size(12).wrapping(text::Wrapping::None))
                .padding([3, 10])
                .style(ui::chip)
                .on_press(Message::QueueSendNext),
        );
    }
    let mut list = Column::new().spacing(4).push(head);
    for (i, q) in app.outbox.items.iter().enumerate() {
        let shown: String = q.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mode = match (&q.teach_back, q.attempting) {
            (Some(c), _) => Some(format!("Teaching it back · {c}")),
            (None, true) => Some("Your try".to_string()),
            _ => None,
        };
        let mut body = Column::new().spacing(1);
        if let Some(mode) = mode {
            body = body.push(text(mode).size(11).color(FAINT));
        }
        body = body.push(queued_text(shown));
        list = list.push(
            container(
                row![
                    text(format!("{}", i + 1)).size(12).color(FAINT),
                    container(body).width(Length::Fill),
                    tooltip(
                        button(icon(&ui::PENCIL, 12.0, MUTED))
                            .padding(3)
                            .style(ui::icon_button)
                            .on_press(Message::QueueEdit(i)),
                        container(text("Edit").size(12))
                            .padding([4, 8])
                            .style(ui::tooltip_box),
                        tooltip::Position::Left,
                    )
                    .gap(4),
                    tooltip(
                        button(icon(&ui::CLOSE, 12.0, MUTED))
                            .padding(3)
                            .style(ui::icon_button)
                            .on_press(Message::QueueRemove(i)),
                        container(text("Don't send").size(12))
                            .padding([4, 8])
                            .style(ui::tooltip_box),
                        tooltip::Position::Left,
                    )
                    .gap(4),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([5, 10])
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(ui::USER_BUBBLE)),
                border: Border {
                    color: BORDER,
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..container::Style::default()
            }),
        );
    }
    Some(list.into())
}

/// A queued message on one line, shortened to fit, whole in a tooltip when cut.
fn queued_text<'a>(shown: String) -> Element<'a, Message> {
    const SIZE: f32 = 13.0;
    responsive(move |room| {
        let cut = ui::ellipsize(&shown, room.width, |s| {
            ui::text_width(s, SIZE, Font::DEFAULT)
        });
        let label = text(cut.clone())
            .size(SIZE)
            .color(TEXT)
            .wrapping(text::Wrapping::None);
        if cut == shown {
            return label.into();
        }
        tooltip(
            label,
            container(text(shown.clone()).size(12))
                .padding([4, 8])
                .max_width(420)
                .style(ui::tooltip_box),
            tooltip::Position::Top,
        )
        .gap(4)
        .into()
    })
    .height(Length::Shrink)
    .into()
}

/// **Research first**, by the depth picker while a chat is still empty: with it on, the
/// first question goes to the research agent and its reviewer before the tutor. Always
/// an element, so the pickers beside it keep their place.
fn research_toggle(app: &App) -> Element<'_, Message> {
    if !app.conversation.is_empty() || app.research.is_some() {
        return Space::new().width(0).into();
    }
    let on = app.research_first;
    let can = app.can_research();
    let pill = button(
        row![
            icon(&ui::SEARCH, 13.0, if on { ui::ON_ACCENT } else { MUTED }),
            text("Research first")
                .size(12)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([4, 10])
    .style(ui::pill(on))
    // It can always be turned off.
    .on_press_maybe((on || can.is_ok()).then_some(Message::ResearchToggle));
    tooltip(
        pill,
        container(
            text(match can {
                Err(why) if !on => why.to_string(),
                _ => "A research agent searches the web and writes a paper with its sources. \
A separate reviewer checks it, and the lesson is taught from it only if it passes. Runs \
on your Claude key: web searches and several long requests."
                    .to_string(),
            })
            .size(12),
        )
        .padding([4, 8])
        .max_width(330)
        .style(ui::tooltip_box),
        tooltip::Position::Top,
    )
    .gap(4)
    .into()
}

/// The chat while the research runs (or after it ended without a paper to teach from):
/// the learner's question and the card.
fn research_screen(app: &App) -> Element<'_, Message> {
    let Some(r) = &app.research else {
        return Space::new().height(0).into();
    };
    let bubble = row![
        Space::new().width(Length::Fill),
        container(text(r.question.clone()).size(15))
            .padding([10, 14])
            .max_width(WIDTH * 0.78)
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(ui::USER_BUBBLE)),
                border: Border {
                    radius: 14.0.into(),
                    ..Border::default()
                },
                text_color: Some(TEXT),
                ..container::Style::default()
            }),
    ]
    .width(Length::Fill);
    let mut col = column![bubble, research_card(r)]
        .spacing(20)
        .padding(Padding {
            top: 16.0,
            right: 18.0,
            bottom: 16.0,
            left: 16.0,
        });
    if let Some(card) = paper_card(app) {
        col = col.push(card);
    }
    scrollable(reading(app, col)).height(Length::Fill).into()
}

/// Where a research run stands: the researcher, the reviewer, then the tutor.
fn research_card(r: &crate::Research) -> Element<'_, Message> {
    use mnemo_core::paper::MAX_REVISIONS;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let running = r.ended.is_none();
    let mut head = row![
        icon(&ui::SEARCH, 16.0, ui::ACCENT_INK),
        text("Research first")
            .size(13)
            .font(semibold)
            .width(Length::Fill),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if running {
        head = head.push(
            button(text("Cancel").size(12))
                .padding([3, 10])
                .style(ui::chip)
                .on_press(Message::ResearchCancel),
        );
    }
    // One line per role: a dot for its state, its name, and what it is doing.
    let step = |state: Color, name: &'static str, what: String| {
        row![
            container(Space::new().width(8).height(8)).style(move |_: &Theme| container::Style {
                background: Some(Background::Color(state)),
                border: Border {
                    radius: 4.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }),
            text(name).size(13).font(semibold).width(96),
            text(what).size(13).color(MUTED).width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    };
    let pages = match r.pages {
        0 => String::new(),
        1 => " · 1 page found".to_string(),
        n => format!(" · {n} pages found"),
    };
    let researcher = if running && !r.reviewing {
        (
            ui::BUSY,
            if r.round == 0 {
                format!("Searching the web and writing the paper…{pages}")
            } else {
                format!(
                    "Revising from the reviewer's notes ({} of {MAX_REVISIONS})…{pages}",
                    r.round
                )
            },
        )
    } else {
        match &r.title {
            Some(title) => (ui::OK, format!("Wrote “{title}”{pages}")),
            None => (ui::BAD, "Did not finish a paper".to_string()),
        }
    };
    let passed = r.reviews.last().is_some_and(|(_, _, passed)| *passed);
    let reviewer = if running && r.reviewing {
        (
            ui::BUSY,
            "Checking accuracy, sources and clarity…".to_string(),
        )
    } else {
        match r.reviews.last() {
            Some((review, _, true)) => (ui::OK, format!("Passed · {}", research::marks(review))),
            Some((review, _, false)) => (
                if running { ui::FAINT } else { ui::BAD },
                format!("Sent it back · {}", research::marks(review)),
            ),
            None => (ui::FAINT, "Waits for the paper".to_string()),
        }
    };
    let tutor = if passed {
        (ui::OK, "Teaching from the paper".to_string())
    } else if running {
        (
            ui::FAINT,
            "Waits for a paper that passes review".to_string(),
        )
    } else {
        (ui::FAINT, "Was not given the paper".to_string())
    };
    let mut col = column![
        head,
        step(researcher.0, "Researcher", researcher.1),
        step(reviewer.0, "Reviewer", reviewer.1),
        step(tutor.0, "Tutor", tutor.1),
    ]
    .spacing(8);
    // What the reviewer last asked for: while the researcher revises, and when it ends.
    if let Some((review, citations, false)) = r.reviews.last() {
        let mut notes: Vec<String> = citations.problems();
        notes.extend(review.issues.iter().map(|i| {
            if i.place.trim().is_empty() {
                i.problem.clone()
            } else {
                format!("{}: {}", i.place.trim(), i.problem)
            }
        }));
        if !notes.is_empty() {
            let mut list = column![text("The reviewer's notes").size(12).font(semibold)].spacing(3);
            for n in notes.iter().take(4) {
                list = list.push(text(format!("• {n}")).size(12).color(MUTED));
            }
            if notes.len() > 4 {
                list = list.push(
                    text(format!("and {} more", notes.len() - 4))
                        .size(12)
                        .color(FAINT),
                );
            }
            col = col.push(list);
        }
    }
    if let Some(why) = &r.ended {
        col = col.push(text(why.clone()).size(13).color(ui::BAD));
        let actions = row![
            button(text("Try again").size(13).color(ui::ON_ACCENT))
                .padding([6, 12])
                .style(ui::round(ui::ACCENT, true))
                .on_press(Message::ResearchRetry),
            button(text("Teach without a paper").size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(Message::ResearchSkip),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        col = col.push(actions);
    } else {
        col = col.push(
            text("Runs on your Claude key: web searches and several long requests.")
                .size(12)
                .color(FAINT),
        );
    }
    container(col)
        .padding([12, 14])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// The chat's research paper: its title, how the review went, and **Read**, which opens
/// the whole paper inside the card. `None` when the chat has no paper.
fn paper_card(app: &App) -> Option<Element<'_, Message>> {
    let p = app.shown_paper()?;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let mut col = column![
        row![
            icon(&ui::DOC, 16.0, ui::ACCENT_INK),
            text(format!("Research paper · {}", p.paper.title))
                .size(13)
                .font(semibold)
                .width(Length::Fill),
            button(text(if app.paper_open { "Hide" } else { "Read" }).size(12))
                .padding([3, 10])
                .style(ui::toggle_chip(app.paper_open))
                .on_press(Message::PaperToggle),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(format!("{} · {}", p.line(), research::marks(&p.review)))
            .size(12)
            .color(if p.passed { MUTED } else { ui::BAD }),
        text(if p.passed {
            "The lesson is taught from this paper. Numbers in square brackets point to its \
references."
        } else {
            "Not used for teaching. You can still read it, with care."
        })
        .size(12)
        .color(FAINT),
    ]
    .spacing(6);
    if app.paper_open {
        col = col.push(ui::line(Length::Fill, Length::Fixed(1.0), BORDER));
        for block in &app.paper_blocks {
            if let ReplyBlock::Markdown(content) = block {
                col = col.push(markdown::view_with(
                    content.items(),
                    markdown_settings(),
                    &PaperCode,
                ));
            }
        }
    }
    Some(
        container(col)
            .padding([12, 14])
            .width(Length::Fill)
            .style(ui::editor_panel)
            .into(),
    )
}

/// The line above a reply that is waiting to ask a busy AI again: who, how long, and which
/// try comes next.
pub fn retry_line(name: &str, wait: std::time::Duration, attempt: u32, tries: u32) -> String {
    let secs = wait.as_secs_f32().ceil().max(1.0) as u32;
    format!(
        "{} is busy right now. Trying again in {secs} s (try {attempt} of {tries})…",
        crate::capitalised(name)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_finish_note_says_when_each_comes_back() {
        assert_eq!(
            review_finish_note(3, 3, 0, 0),
            "Each comes back a little later next time, so it sticks."
        );
        assert_eq!(
            review_finish_note(1, 0, 0, 0),
            "The one you missed comes back in an hour."
        );
        assert_eq!(
            review_finish_note(3, 1, 0, 0),
            "The ones you missed come back in an hour; the other a little later each time."
        );
        assert_eq!(
            review_finish_note(1, 1, 1, 0),
            "The one you needed a hint for comes back at the same gap, to try without it."
        );
        assert_eq!(
            review_finish_note(4, 3, 2, 0),
            "The one you missed comes back in an hour; the ones you needed a hint for come \
back at the same gap, to try without it; the other a little later each time."
        );
        // Missed, then right on another try in the same review: back the next day.
        assert_eq!(
            review_finish_note(1, 0, 0, 1),
            "The one you got on another try comes back tomorrow."
        );
        assert_eq!(
            review_finish_note(4, 1, 0, 2),
            "The one still missed comes back in an hour; the ones you got on another try \
come back tomorrow; the other a little later each time."
        );
    }

    #[test]
    fn answer_keys_pick_move_on_and_close() {
        use iced::keyboard::{key::Named, Key};
        let ch = |c: &str| Key::Character(c.into());
        assert_eq!(answer_key(&ch("1"), false), Some(AnswerKey::Pick(0)));
        assert_eq!(answer_key(&ch("5"), true), Some(AnswerKey::Pick(4)));
        assert_eq!(answer_key(&ch("6"), true), None);
        assert_eq!(answer_key(&ch("0"), true), None);
        // Letters only when nothing has focus: in the composer they start a message.
        assert_eq!(answer_key(&ch("c"), true), Some(AnswerKey::Pick(2)));
        assert_eq!(answer_key(&ch("C"), true), Some(AnswerKey::Pick(2)));
        assert_eq!(answer_key(&ch("c"), false), None);
        assert_eq!(answer_key(&ch("f"), true), None);
        assert_eq!(answer_key(&ch("ab"), true), None);
        assert_eq!(
            answer_key(&Key::Named(Named::Enter), false),
            Some(AnswerKey::Next)
        );
        assert_eq!(
            answer_key(&Key::Named(Named::Escape), true),
            Some(AnswerKey::Close)
        );
        assert_eq!(answer_key(&Key::Named(Named::Escape), false), None);
    }

    #[test]
    fn questions_before_a_lesson_become_a_card_and_teach_nothing_yet() {
        let reply = "Two quick questions first.\n\n```diagnose\n{\"questions\": [{\"question\": \
\"Q1?\", \"options\": [{\"text\": \"A\"}, {\"text\": \"B\"}], \"answer\": 1}, {\"question\": \
\"Q2?\", \"options\": [{\"text\": \"C\"}, {\"text\": \"D\"}], \"answer\": 0}]}\n```\n\n\
```teaching\n{\"concept\": \"X\", \"approach\": \"questions\"}\n```";
        let kinds: Vec<&str> = blocks(reply)
            .iter()
            .map(|b| match b {
                ReplyBlock::Markdown(_) => "md",
                ReplyBlock::Diagnose(_) => "diagnose",
                ReplyBlock::Teaching(_) => "teaching",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["md", "diagnose", "teaching"]);
        let d = diagnosis_of(reply).unwrap();
        assert_eq!(d.questions.len(), 2);
        // Nothing was taught, so the reply has no teaching note even if Claude wrote one:
        // no concept is recorded and no "I get it" row shows under it.
        assert!(teaching_note(reply).is_none());
        assert!(diagnosis_of("A lesson.").is_none());

        // The lesson that follows is pitched, and says so on its teaching line.
        let lesson = "Lesson.\n\n```teaching\n{\"concept\": \"X\", \"approach\": \"steps\", \
\"start\": \"gaps\"}\n```";
        assert_eq!(
            teaching_note(lesson).unwrap().start,
            Some(diagnosis::Start::Gaps)
        );

        // The card's messages are not the learner's own words.
        assert!(!own_words(diagnosis::SKIP));
        assert!(!own_words(
            &d.answer_message(&[Pick::Option(1), Pick::DontKnow])
        ));
    }

    #[test]
    fn quizzes_become_cards_and_are_found_for_answers() {
        let reply = "Lesson.\n\n```quiz\n{\"question\": \"Q?\", \"options\": [{\"text\": \"A\"}, \
{\"text\": \"B\"}], \"answer\": 1}\n```\n\n```teaching\n{\"concept\": \"C\", \"approach\": \
\"steps\"}\n```";
        let kinds: Vec<&str> = blocks(reply)
            .iter()
            .map(|b| match b {
                ReplyBlock::Markdown(_) => "md",
                ReplyBlock::Quiz(_) => "quiz",
                ReplyBlock::Teaching(_) => "teaching",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["md", "quiz", "teaching"]);
        let q = quiz_of(reply).unwrap();
        assert_eq!(q.chosen(&q.answer_message(1)), Some(1));
        assert!(quiz_of("No quiz here.").is_none());
    }

    #[test]
    fn quoted_lines_keep_their_breaks() {
        assert_eq!(
            keep_quote_lines("Intro\n> one\n> two\n>\n> three\nafter"),
            "Intro\n> one  \n> two\n>\n> three\nafter"
        );
        assert_eq!(keep_quote_lines("a\nb"), "a\nb");
    }

    #[test]
    fn the_hint_ladder_counts_requests_since_the_last_other_message() {
        let mut c = mnemo_core::chat::Conversation::default();
        assert_eq!(hint_step(&c.messages), 0);
        c.push_user("Why half speed?");
        assert_eq!(hint_step(&c.messages), 0);
        c.push_user(HINTS[0]);
        c.push_user(HINTS[1]);
        assert_eq!(hint_step(&c.messages), 2);
        c.push_user("Is it 300?");
        assert_eq!(hint_step(&c.messages), 0);
        // "Show me" sends the learner's try with the request, or "I can't start": either
        // ends the ladder.
        c.push_user(HINTS[0]);
        c.push_user(HINTS[1]);
        let tried = attempt_message("  half of 100?  ");
        assert_eq!(
            tried,
            "My try: half of 100?\n\nShow me the answer, step by step, against my try."
        );
        c.push_user(&tried);
        assert_eq!(hint_step(&c.messages), HINTS.len());
        c.push_user("Thanks");
        c.push_user(HINTS[0]);
        c.push_user(HINTS[1]);
        c.push_user(CANT_START);
        assert_eq!(hint_step(&c.messages), HINTS.len());
    }

    #[test]
    fn tells_asking_from_explaining_and_own_words_from_buttons() {
        let chat = |texts: &[&str]| {
            let mut c = mnemo_core::chat::Conversation::default();
            for (k, t) in texts.iter().enumerate() {
                if k % 2 == 0 {
                    c.push_user(*t);
                } else {
                    c.start_reply();
                    c.append(t);
                    c.end_reply(false);
                }
            }
            c.messages
        };
        // A lesson explains; a refresher and a wrap-up only ask.
        let m = chat(&[
            "How does a cam work?",
            "It…",
            "Refresher · Cams\n\nWhy.",
            "Try it:",
        ]);
        assert!(!asks_only(&m, 1));
        assert!(asks_only(&m, 3));
        assert!(
            !asks_only(&m, 0),
            "nothing was asked before the first message"
        );
        // A check the learner asked for is as the reply before it: under a lesson the
        // explanation is still on screen, under a refresher's question nothing is.
        let request = crate::slash::check_request("blank", "Cams");
        let m = chat(&[
            "Q",
            "A",
            &request,
            "```blank…",
            "Wrap up · 2 ideas\n\nX",
            "Go:",
        ]);
        assert!(!asks_only(&m, 3), "the lesson is above it");
        assert!(asks_only(&m, 5));
        let m = chat(&["Refresher · Cams\n\nWhy.", "Try:", &request, "```blank…"]);
        assert!(asks_only(&m, 3));
        assert!(!asks_only(&chat(&[&request, "```blank…"]), 1));
        assert!(crate::slash::is_check_request(
            &crate::slash::check_request("quiz", "Cams")
        ));
        assert!(crate::slash::is_check_request(
            &crate::slash::check_request("order", "Cams")
        ));
        assert!(!crate::slash::is_check_request(
            "Give me a quick check on “”."
        ));
        assert!(!crate::slash::is_check_request(
            "Give me a hint, not the answer."
        ));
        // In a mixed practice each check only asks; a question of the learner's own
        // afterwards gets an explanation.
        let practice = mnemo_core::practice::message(&["A", "B"], false);
        let m = chat(&[
            &practice,
            "First:",
            "My answer: “50”",
            "Next:",
            "Why is that?",
            "Because…",
        ]);
        assert!(asks_only(&m, 1) && asks_only(&m, 3));
        assert!(!asks_only(&m, 5));
        let m = chat(&["Q", "A ```quiz…", "My answer: “50”", "Right."]);
        assert!(!asks_only(&m, 3), "a check answered in a lesson");

        assert!(own_words("It opens once per cycle, so half speed."));
        for sent in [
            GOT_IT,
            HINTS[0],
            HINTS[2],
            "My answer: “50” · I'm sure",
            "Filled in: half",
            "My order: a → b",
            "Teaching it back · Cams\n\nWell…",
            "  ",
        ] {
            assert!(!own_words(sent), "{sent}");
        }
        assert!(!own_words(&AnotherWay::Any.request()));
        assert!(!own_words(&AnotherWay::Way(Approach::Song).request()));
        assert!(!own_words(&request));

        // An answer in their own words to a refresher's question is a recall of that idea.
        let m = chat(&[
            "Refresher · Cam  timing\n\nWhy.",
            "Try:",
            "Half speed.",
            "Yes!",
        ]);
        assert!(recalled_for(&m, 3, "cam  timing"));
        assert!(!recalled_for(&m, 3, "Valves"), "another idea");
        assert!(!recalled_for(&m, 1, "Cam  timing"), "the question itself");
        let m = chat(&["Refresher · Cams\n\nWhy.", "Try:", HINTS[0], "A nudge…"]);
        assert!(
            !recalled_for(&m, 3, "Cams"),
            "a hint request is not an answer"
        );
        let m = chat(&["How does a cam work?", "It…", "Half speed.", "Yes!"]);
        assert!(!recalled_for(&m, 3, "Cams"), "under an explanation");
    }

    #[test]
    fn teaching_notes_follow_the_replies() {
        let mut c = mnemo_core::chat::Conversation::default();
        c.push_user("Why?");
        c.start_reply();
        c.append("Like a bike.\n\n```teaching\n{\"concept\": \"Half speed\", \"approach\": \"analogy\"}\n```");
        c.end_reply(false);
        c.push_user("I don't get it");
        c.start_reply();
        c.append("A song\n```teaching\n{\"concept\": \"Half speed\", \"approach\": \"song\", \"learner\": \"confused\"}");
        // Still streaming: not counted yet.
        assert_eq!(teaching_notes(&c.messages).len(), 1);
        c.append("\n```");
        c.end_reply(false);
        let notes = teaching_notes(&c.messages);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[1].approach, Approach::Song);
        let kinds: Vec<_> = blocks(&c.messages[3].text)
            .iter()
            .map(|b| matches!(b, ReplyBlock::Teaching(_)))
            .collect();
        assert_eq!(kinds, [false, true]);
        assert_eq!(
            AnotherWay::Way(Approach::Story).request(),
            "I don't get it yet. Can you explain it as a story?"
        );
    }

    #[test]
    fn teach_back_feedback_becomes_a_card() {
        let reply =
            "```feedback\n{\"concept\": \"C\", \"level\": \"solid\", \"right\": [\"A\"]}\n```\
\n\nWell explained.\n\n```teaching\n{\"concept\": \"C\", \"approach\": \"questions\", \
\"learner\": \"understood\"}\n```";
        let kinds: Vec<&str> = blocks(reply)
            .iter()
            .map(|b| match b {
                ReplyBlock::Feedback(_) => "feedback",
                ReplyBlock::Markdown(_) => "md",
                ReplyBlock::Teaching(_) => "teaching",
                _ => "other",
            })
            .collect();
        assert_eq!(kinds, ["feedback", "md", "teaching"]);
        let f = feedback_of(reply).unwrap();
        assert_eq!((f.concept.as_str(), f.level), ("C", feedback::Level::Solid));
        assert!(feedback_of("No feedback.").is_none());
    }

    #[test]
    fn blank_blocks_become_cards() {
        let reply = "Recall it.\n\n```blank\n{\"prompt\": \"There are ___ strokes.\", \
                     \"answers\": [\"four\", \"4\"]}\n```\n\nGo.";
        let b = blank_of(reply).unwrap();
        assert_eq!(b.grade("4"), blank::Grade::Right);
        assert_eq!(blocks(reply).len(), 3, "text, card, text");
        // Half-streamed: hidden, not raw JSON.
        assert!(blank_of(&reply[..30]).is_none());
    }

    #[test]
    fn a_way_that_worked_before_is_asked_for_like_any_other() {
        let w = AnotherWay::Worked(Approach::Song);
        assert_eq!(w.request(), AnotherWay::Way(Approach::Song).request());
        assert!(w.to_string().ends_with(" · worked before"), "{w}");
    }

    #[test]
    fn order_blocks_become_cards() {
        let reply = "Order them.\n\n```order\n{\"prompt\": \"Put the strokes in order.\", \
                     \"steps\": [\"Intake\", \"Compression\", \"Power\"]}\n```\n\nGo.";
        let o = order_of(reply).unwrap();
        assert_eq!(o.steps[2], "Power");
        assert_eq!(blocks(reply).len(), 3, "text, card, text");
        assert!(order_of(&reply[..30]).is_none());
    }

    #[test]
    fn palace_blocks_become_cards_and_lessons() {
        let block = "```palace\n{\"topic\": \"Physics\", \"items\": [{\"title\": \"Radio waves\", \
                     \"base\": \"bed\", \"covering\": \"chocolate\", \"on_top\": \"radio\"}]}\n```";
        let reply = format!("Radio waves carry sound.\n\n{block}\n\nWhich wave is longest?");
        let kinds: Vec<&str> = blocks(&reply)
            .iter()
            .map(|b| match b {
                ReplyBlock::Markdown(_) => "md",
                ReplyBlock::Animation(_) => "anim",
                ReplyBlock::Palace(_) => "palace",
                ReplyBlock::Video(_) => "video",
                ReplyBlock::Teaching(_) => "teaching",
                ReplyBlock::Quiz(_) => "quiz",
                ReplyBlock::Blank(_) => "blank",
                ReplyBlock::Order(_) => "order",
                ReplyBlock::Feedback(_) => "feedback",
                ReplyBlock::Recall(_) => "recall",
                ReplyBlock::Cards(_) => "cards",
                ReplyBlock::Diagnose(_) => "diagnose",
            })
            .collect();
        assert_eq!(kinds, ["md", "palace", "md"]);
        let lessons = palace_lessons(&reply);
        assert_eq!(lessons.len(), 1);
        assert_eq!(lessons[0].items[0].title, "Radio waves");
        // Half-streamed: the block is hidden, not shown as raw JSON, and nothing is stored.
        let partial = &reply[..reply.find("chocolate").unwrap()];
        assert_eq!(blocks(partial).len(), 1);
        assert!(palace_lessons(partial).is_empty());
        // A broken block is dropped.
        assert!(palace_lessons("```palace\nnot json\n```").is_empty());
    }

    #[test]
    fn video_blocks_become_cards_but_not_for_english() {
        let video = "```video\n{\"subject\": \"Physics\", \"title\": \"Why the sky is blue\", \
                     \"scenes\": [{\"visual\": \"Sunlight hits air\", \"narration\": \"Blue \
                     scatters most.\"}]}\n```";
        let palace = "```palace\n{\"topic\": \"Physics\", \"items\": [{\"title\": \"Blue sky\", \
                      \"base\": \"bed\"}]}\n```";
        let reply = format!("Light scatters.\n\n{palace}\n\nWhy?\n\n{video}");
        let kinds: Vec<&str> = blocks(&reply)
            .iter()
            .map(|b| match b {
                ReplyBlock::Markdown(_) => "md",
                ReplyBlock::Animation(_) => "anim",
                ReplyBlock::Palace(_) => "palace",
                ReplyBlock::Video(_) => "video",
                ReplyBlock::Teaching(_) => "teaching",
                ReplyBlock::Quiz(_) => "quiz",
                ReplyBlock::Blank(_) => "blank",
                ReplyBlock::Order(_) => "order",
                ReplyBlock::Feedback(_) => "feedback",
                ReplyBlock::Recall(_) => "recall",
                ReplyBlock::Cards(_) => "cards",
                ReplyBlock::Diagnose(_) => "diagnose",
            })
            .collect();
        assert_eq!(kinds, ["md", "palace", "md", "video"]);
        let board = video_board(&reply).unwrap();
        assert_eq!(board.title, "Why the sky is blue");
        // Half-streamed: hidden, and no video yet.
        let partial = &reply[..reply.len() - 20];
        assert!(video_board(partial).is_none());
        assert!(!blocks(partial)
            .iter()
            .any(|b| matches!(b, ReplyBlock::Video(_))));
        // English gets no video, even if a block slips through.
        let english = reply.replace("\"Physics\", \"title", "\"English Literature\", \"title");
        assert!(video_board(&english).is_none());
    }

    #[test]
    fn app_notes_are_not_sent_back_as_history() {
        assert_eq!(model_text("A cam pushes."), "A cam pushes.");
        assert_eq!(model_text(&format!("{FAILED}The key was rejected.")), "");
        assert_eq!(
            model_text(&format!("A cam pu\n\n{FAILED}The connection dropped.")),
            "A cam pu"
        );
        assert_eq!(model_text(&format!("{PLACEHOLDER}, so this is…")), "");
    }

    #[test]
    fn placeholder_says_no_ai_and_echoes_context() {
        let reply = placeholder_reply(&ReplyContext {
            question: "What does the *cam* do?",
            depth: Depth::Deep,
            model: ModelChoice::ClaudeOpus,
            scene: "Inline four-cylinder engine",
            parts: 81,
            selected: Some("Valve cover"),
            project: None,
        });
        assert!(reply.starts_with("**No AI is connected yet**"));
        assert!(reply.contains("What does the cam do?"));
        assert!(reply.contains("**Deep** depth"));
        assert!(reply.contains("Claude Opus 5.5"));
        assert!(reply.contains("**valve cover** selected"));
        assert!(reply.contains("once you create a project"));
    }

    #[test]
    fn retry_line_names_who_how_long_and_which_try() {
        let line = retry_line("Claude", std::time::Duration::from_millis(3200), 2, 4);
        assert_eq!(
            line,
            "Claude is busy right now. Trying again in 4 s (try 2 of 4)…"
        );
        assert!(retry_line("the local AI", std::time::Duration::ZERO, 3, 4).contains("in 1 s"));
    }

    #[test]
    fn the_chosen_model_comes_back_at_launch_when_it_can_answer() {
        use ModelChoice::*;
        for m in ModelChoice::ALL {
            assert_eq!(ModelChoice::from_id(m.id()), Some(m));
        }
        assert_eq!(ModelChoice::at_launch("sonnet", true, false), ClaudeSonnet);
        assert_eq!(ModelChoice::at_launch("local", true, true), Local);
        // The local AI was disconnected since: back to Claude.
        assert_eq!(ModelChoice::at_launch("local", true, false), ClaudeOpus);
        // Nothing kept: the local AI when it is the only one connected.
        assert_eq!(ModelChoice::at_launch("", false, true), Local);
        assert_eq!(ModelChoice::at_launch("nonsense", true, true), ClaudeOpus);
    }
}
