//! Memory cards (`mnemo_core::flash`): the panel where the learner writes, edits and
//! deletes their own, the card's two faces in a review with its palace **Hint**, and the
//! card a reply shows for the ones Claude made. The cards themselves live in the review
//! deck (`App::checks`), so due counts, reviews and reminders are the quick checks' own.

use iced::font::Weight;
use iced::widget::{
    button, column, container, pick_list, row, scrollable, text, text_input, Column, Space,
};
use iced::{Alignment, Color, Element, Font, Length, Padding};
use mnemo_core::checks::{Card, Check};
use mnemo_core::flash::{Flash, Hint, Place, Set};
use mnemo_core::palace::Grade;

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::{App, Message, Review};

const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

/// The marks on a turned card, in the order of their buttons and of the keys 1 to 3.
pub const GRADES: [Grade; 3] = [Grade::Remembered, Grade::Half, Grade::Missed];

/// The form in the cards panel: a new card, or the card at `editing` in the deck.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub front: String,
    pub back: String,
    pub hint: String,
    pub place: Option<Place>,
    /// The pack typed for the card; `None` until touched (a new card then goes in the
    /// pack the panel is showing).
    pub pack: Option<String>,
    pub editing: Option<usize>,
    /// The card waiting for a second press to be deleted.
    pub deleting: Option<usize>,
    pub error: Option<String>,
}

impl Form {
    pub fn editing(i: usize, card: &Flash) -> Form {
        Form {
            front: card.front.clone(),
            back: card.back.clone(),
            hint: card.hint.clone(),
            place: card.place.clone(),
            pack: Some(card.pack.clone()),
            editing: Some(i),
            ..Form::default()
        }
    }
}

/// The cards panel's two tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    /// Cards the learner wrote, or kept from the generated ones.
    #[default]
    Mine,
    /// Cards Mnemo made while teaching, or when asked for more like one of the learner's.
    Generated,
}

impl Tab {
    pub const ALL: [Tab; 2] = [Tab::Mine, Tab::Generated];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Mine => "Created by me",
            Tab::Generated => "Generated",
        }
    }

    /// The deck's memory cards on this tab, newest first.
    pub fn cards(self, app: &App) -> Vec<usize> {
        app.checks
            .flash_cards()
            .into_iter()
            .filter(|&i| app.checks.is_mine(i) == (self == Tab::Mine))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub enum FormMsg {
    Front(String),
    Back(String),
    Hint(String),
    Pack(String),
    Place(PlaceChoice),
    Save,
    Edit(usize),
    Cancel,
    /// Keeps a generated card as the learner's own (it moves to their tab).
    Keep(usize),
    Delete(usize),
    DeleteConfirm,
}

/// A row of the form's palace picker: one object, or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceChoice(pub Option<Place>);

impl std::fmt::Display for PlaceChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            None => f.write_str("No palace object"),
            Some(p) => write!(f, "{} house · {}", p.topic, p.title),
        }
    }
}

fn msg(m: FormMsg) -> Message {
    Message::Card(m)
}

/// The memory cards panel, in place of the chat's messages.
pub fn panel(app: &App) -> Element<'_, Message> {
    let now = mnemo_core::chat_store::now_secs();
    let mut col = Column::new().spacing(12).padding(Padding {
        top: 16.0,
        right: 22.0,
        bottom: 16.0,
        left: 16.0,
    });
    col = col.push(
        column![
            row![
                icon(&ui::CARDS, 18.0, ui::ACCENT_INK),
                text("Memory cards").size(18).font(SEMIBOLD),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            text(
                "A question on the front, the answer on the back. Your own, and the ones Mnemo \
                 writes as it teaches. Each one comes back just before you would \
                 forget it."
            )
            .size(13)
            .color(MUTED),
        ]
        .spacing(6),
    );
    col = col.push(crate::chat::review_invite(app, app.checks.due_count(now)));
    let tab = app.card_tab;
    let mut tabs = row![].spacing(6).align_y(Alignment::Center);
    for t in Tab::ALL {
        tabs = tabs.push(
            button(
                row![
                    text(t.label()).size(14).font(SEMIBOLD),
                    text(t.cards(app).len().to_string()).size(13).color(MUTED),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 14])
            .style(ui::toggle_chip(t == tab))
            .on_press(Message::CardTab(t)),
        );
    }
    col = col.push(tabs);
    // The form writes the learner's own cards; on the generated tab it shows only while
    // one of those is being edited.
    if tab == Tab::Mine || app.card_form.editing.is_some() {
        col = col.push(form(app));
    } else {
        col = col.push(
            text(
                "Mnemo writes these as it teaches. Keep one as your own to move it to \
                 Created by me, or press More like this on one of your own cards and the \
                 new ones arrive here, in the same pack.",
            )
            .size(13)
            .color(MUTED),
        );
    }
    let on_tab = tab.cards(app);
    let in_pack = |pack: &str| -> Vec<usize> {
        on_tab
            .iter()
            .copied()
            .filter(|&i| mnemo_core::flash::same_pack(app.checks.pack_of(i), pack))
            .collect()
    };
    // Packs are shared by the two tabs: the one picked stays picked across them.
    let packs = app.checks.packs();
    let shown = app.card_pack.as_deref();
    if !packs.is_empty() {
        let mut counts: Vec<(Option<String>, usize)> = vec![(None, on_tab.len())];
        counts.extend(packs.iter().map(|p| (Some(p.clone()), in_pack(p).len())));
        if !app.checks.in_pack("").is_empty() {
            counts.push((Some(String::new()), in_pack("").len()));
        }
        col = col.push(pack_pills(counts, shown));
    }
    let all = match shown {
        Some(pack) => in_pack(pack),
        None => on_tab.clone(),
    };
    let count = format!(
        "{} card{}",
        all.len(),
        if all.len() == 1 { "" } else { "s" }
    );
    let mut head = row![text(match shown {
        Some("") => format!("No pack · {count}"),
        Some(pack) => format!("{pack} · {count}"),
        None => count,
    })
    .size(13)
    .font(SEMIBOLD)
    .width(Length::Fill)]
    .align_y(Alignment::Center);
    // One pack at a time can be reviewed on its own, with its cards from both tabs.
    if let Some(pack) = shown {
        let due = app
            .checks
            .due_in_pack(pack, now, mnemo_core::checks::REVIEW_LIMIT)
            .len();
        if due > 0 {
            head = head.push(
                button(text(format!("Review {due} in this pack")).size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::ReviewPack(pack.to_string())),
            );
        }
    }
    if !all.is_empty() || shown.is_some() {
        col = col.push(head);
    }
    if all.is_empty() {
        col = col.push(
            text(match (tab, shown) {
                (Tab::Mine, None) => "No cards of your own yet. Add your first one above.",
                (Tab::Mine, Some(_)) => {
                    "None of your own cards are in this pack. Add one above, or look under \
                     Generated."
                }
                (Tab::Generated, None) => {
                    "Nothing generated yet. Ask Mnemo to teach you something and it will \
                     write cards for the lesson."
                }
                (Tab::Generated, Some(_)) => {
                    "No generated cards in this pack. Press More like this on one of your \
                     own cards to have Mnemo write some."
                }
            })
            .size(13)
            .color(MUTED),
        );
    } else {
        for i in all {
            col = col.push(card_row(app, i, &app.checks.cards[i], now));
        }
    }
    scrollable(crate::chat::reading(app, col))
        .height(Length::Fill)
        .into()
}

/// The packs as pills: every card, each pack and the cards in none, each with how many
/// of the tab's cards it holds.
fn pack_pills<'a>(
    counts: Vec<(Option<String>, usize)>,
    shown: Option<&str>,
) -> Element<'a, Message> {
    let mut pills = row![text("Packs").size(13).color(MUTED)]
        .spacing(6)
        .align_y(Alignment::Center);
    for (pack, n) in counts {
        let active = match (&pack, shown) {
            (None, None) => true,
            (Some(p), Some(s)) => mnemo_core::flash::same_pack(p, s),
            _ => false,
        };
        let name = match pack.as_deref() {
            None => "All",
            Some("") => "No pack",
            Some(p) => p,
        };
        pills = pills.push(
            button(
                text(format!("{name} {n}"))
                    .size(13)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 12])
            .style(ui::pill(active))
            .on_press(Message::CardPack(pack)),
        );
    }
    pills.wrap().into()
}

fn form(app: &App) -> Element<'_, Message> {
    let f = &app.card_form;
    let line = |placeholder: &'static str, value: &str, on: fn(String) -> FormMsg| {
        text_input(placeholder, value)
            .on_input(move |v| msg(on(v)))
            .on_submit(msg(FormMsg::Save))
            .size(14)
            .padding([8, 10])
            .style(ui::filter_input)
    };
    let mut places = vec![PlaceChoice(None)];
    for house in &app.palace.palace.houses {
        for item in &house.items {
            places.push(PlaceChoice(Some(Place {
                topic: house.topic.clone(),
                title: item.title.clone(),
            })));
        }
    }
    let has_objects = places.len() > 1;
    let mut col = column![
        text(if f.editing.is_some() {
            "Edit card"
        } else {
            "New card"
        })
        .size(13)
        .font(SEMIBOLD),
        line("Front: the question", &f.front, FormMsg::Front),
        line("Back: the answer", &f.back, FormMsg::Back),
    ]
    .spacing(8);
    if has_objects {
        col = col.push(
            row![
                icon(&ui::HOUSE, 15.0, MUTED),
                text("Hint from your palace")
                    .size(13)
                    .color(MUTED)
                    .wrapping(text::Wrapping::None),
                pick_list(places, Some(PlaceChoice(f.place.clone())), |p| msg(
                    FormMsg::Place(p)
                ))
                .text_size(13)
                .padding([5, 8])
                .width(Length::Fill)
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    col = col.push(line(
        if has_objects {
            "Or a hint in your own words (optional)"
        } else {
            "A hint in your own words (optional)"
        },
        &f.hint,
        FormMsg::Hint,
    ));
    // The pack: typed, or picked from the ones there are.
    let pack = f
        .pack
        .clone()
        .or_else(|| app.card_pack.clone())
        .unwrap_or_default();
    let mut pack_row = row![
        icon(&ui::FOLDER, 15.0, MUTED),
        text_input("Pack (optional), for example Biology", &pack)
            .on_input(|v| msg(FormMsg::Pack(v)))
            .on_submit(msg(FormMsg::Save))
            .size(14)
            .padding([8, 10])
            .style(ui::filter_input),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    for p in app.checks.packs().into_iter().take(4) {
        if mnemo_core::flash::same_pack(&p, &pack) {
            continue;
        }
        pack_row = pack_row.push(
            button(text(p.clone()).size(12).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(msg(FormMsg::Pack(p))),
        );
    }
    col = col.push(pack_row);
    if let Some(e) = &f.error {
        col = col.push(text(e.clone()).size(12).color(ui::BAD));
    }
    let mut actions = row![button(
        text(if f.editing.is_some() {
            "Save"
        } else {
            "Add card"
        })
        .size(14)
        .color(ui::ON_ACCENT)
    )
    .padding([7, 16])
    .style(ui::round(ui::ACCENT, true))
    .on_press(msg(FormMsg::Save))]
    .spacing(8)
    .align_y(Alignment::Center);
    if f.editing.is_some() {
        actions = actions.push(
            button(text("Cancel").size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(msg(FormMsg::Cancel)),
        );
    }
    container(col.push(actions))
        .padding(14)
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// One card in the panel's list: both sides, when it is due, where it came from and
/// where its hint comes from, with edit and delete.
fn card_row<'a>(app: &'a App, i: usize, card: &'a Card, now: u64) -> Element<'a, Message> {
    let Check::Flash(f) = &card.check else {
        return Space::new().height(0).into();
    };
    let mut notes = vec![crate::palace_view::due_label(
        card.recall.due,
        card.recall.is_new() && card.recall.is_due(now),
        now,
    )];
    if app.card_pack.is_none() && !f.pack.is_empty() {
        notes.push(format!("in {}", f.pack));
    }
    if !card.concept.is_empty() {
        notes.push(format!("from “{}”", card.concept));
    }
    match f.hint(&app.palace.palace, card.chat.as_deref()) {
        Some(Hint::Palace { house, .. }) => notes.push(format!("hint in the {house} house")),
        Some(Hint::Words(_)) => notes.push("hint in words".to_string()),
        None => {}
    }
    let words = column![
        text(f.front.clone()).size(14).color(TEXT),
        text(f.back.clone()).size(13).color(MUTED),
        text(notes.join(" · ")).size(12).color(FAINT),
    ]
    .spacing(2)
    .width(Length::Fill);
    let mut line = row![words].spacing(6).align_y(Alignment::Center);
    if app.card_form.deleting == Some(i) {
        line = line
            .push(
                button(text("Delete").size(12).color(Color::WHITE))
                    .padding([5, 10])
                    .style(ui::round(ui::BAD, true))
                    .on_press(msg(FormMsg::DeleteConfirm)),
            )
            .push(
                button(text("Keep").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(FormMsg::Cancel)),
            );
    } else {
        // What links the tabs: a generated card can be kept as the learner's own, and
        // one of their own can ask Mnemo for more like it (they arrive under Generated).
        line = line.push(if app.checks.is_mine(i) {
            button(
                text("More like this")
                    .size(12)
                    .wrapping(text::Wrapping::None),
            )
            .padding([4, 10])
            .style(ui::chip)
            .on_press_maybe((!app.conversation.is_streaming()).then_some(Message::CardMore(i)))
        } else {
            button(text("Keep as mine").size(12).wrapping(text::Wrapping::None))
                .padding([4, 10])
                .style(ui::chip)
                .on_press(msg(FormMsg::Keep(i)))
        });
        line = line
            .push(
                button(icon(&ui::PENCIL, 15.0, FAINT))
                    .padding(6)
                    .style(ui::icon_button)
                    .on_press(msg(FormMsg::Edit(i))),
            )
            .push(
                button(icon(&ui::TRASH, 15.0, FAINT))
                    .padding(6)
                    .style(ui::icon_button)
                    .on_press(msg(FormMsg::Delete(i))),
            );
    }
    column![
        ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER),
        container(line).padding([6, 2]),
    ]
    .into()
}

/// What the Hint button shows: the palace object to walk to, or the card's own words.
fn hint_box<'a>(hint: Hint) -> Element<'a, Message> {
    let body: Element<'a, Message> = match hint {
        Hint::Palace { house, image } => row![
            icon(&ui::HOUSE, 16.0, ui::ACCENT_INK),
            column![
                text(format!("In your {house} house"))
                    .size(12)
                    .font(SEMIBOLD),
                text(image).size(14).color(TEXT),
                text("Walk to it in your head. What does it stand for?")
                    .size(12)
                    .color(MUTED),
            ]
            .spacing(2),
        ]
        .spacing(8)
        .into(),
        Hint::Words(words) => row![
            icon(&ui::BULB, 16.0, ui::ACCENT_INK),
            text(words).size(14).color(TEXT),
        ]
        .spacing(8)
        .into(),
    };
    container(body)
        .padding([8, 10])
        .width(Length::Fill)
        .style(ui::hint_panel)
        .into()
}

/// A memory card in a review: its front with **Hint** and **Show answer**; once turned,
/// its back and the three marks. A missed card stays up with its answer.
pub fn face<'a>(app: &'a App, r: &'a Review, card: &'a Card, f: &'a Flash) -> Column<'a, Message> {
    let mut col = column![text(f.front.clone()).size(16).color(TEXT)].spacing(10);
    let hint = f.hint(&app.palace.palace, card.chat.as_deref());
    let hint_icon = match &hint {
        Some(Hint::Words(_)) => &ui::BULB,
        _ => &ui::HOUSE,
    };
    let has_hint = hint.is_some();
    if let (true, Some(h)) = (r.hinted, hint) {
        col = col.push(hint_box(h));
    }
    if !r.turned {
        let mut actions = row![button(text("Show answer").size(14).color(ui::ON_ACCENT))
            .padding([7, 16])
            .style(ui::round(ui::ACCENT, true))
            .on_press(Message::FlashShow)]
        .spacing(8)
        .align_y(Alignment::Center);
        if has_hint && !r.hinted {
            actions = actions.push(
                button(
                    row![icon(hint_icon, 14.0, MUTED), text("Hint").size(13)]
                        .spacing(6)
                        .align_y(Alignment::Center),
                )
                .padding([6, 12])
                .style(ui::chip)
                .on_press(Message::FlashHint),
            );
        }
        return col.push(
            actions
                .push(Space::new().width(Length::Fill))
                .push(text("Enter").size(11).color(FAINT)),
        );
    }
    col = col
        .push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER))
        .push(text(f.back.clone()).size(16).color(TEXT));
    if r.grade.is_some() {
        return col;
    }
    col = col.push(
        text(if r.hinted {
            "How well did you remember it? After the hint it comes back after the same wait."
        } else {
            "How well did you remember it?"
        })
        .size(12)
        .color(MUTED),
    );
    let mut marks = row![].spacing(8).align_y(Alignment::Center);
    for (k, g) in GRADES.into_iter().enumerate() {
        let label = match g {
            Grade::Remembered => "I remembered it",
            Grade::Half => "Half",
            Grade::Missed => "I missed it",
        };
        let b = if k == 0 {
            button(text(label).size(14).color(ui::ON_ACCENT))
                .padding([7, 16])
                .style(ui::round(ui::ACCENT, true))
        } else {
            button(text(label).size(13))
                .padding([6, 12])
                .style(ui::chip)
        };
        marks = marks.push(b.on_press(Message::FlashGrade(g)));
    }
    col.push(
        marks
            .push(Space::new().width(Length::Fill))
            .push(text("Keys 1–3").size(11).color(FAINT)),
    )
}

/// Under a reply that made cards: what was kept, and the way to the cards panel.
pub fn reply_card<'a>(app: &'a App, set: &'a Set) -> Element<'a, Message> {
    let n = set.cards.len();
    let mut col = column![row![
        icon(&ui::CARDS, 16.0, ui::ACCENT_INK),
        text(format!(
            "{n} memory card{} for later",
            if n == 1 { "" } else { "s" }
        ))
        .size(13)
        .font(SEMIBOLD)
        .width(Length::Fill),
        button(text("Open cards").size(12))
            .padding([4, 10])
            .style(ui::chip)
            .on_press(Message::CardTab(Tab::Generated)),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(4);
    for c in &set.cards {
        // Only the fronts: the backs are what the learner will be asked for.
        let kept = app.checks.find(&c.front).is_some();
        col = col.push(
            container(
                text(c.front.clone())
                    .size(13)
                    .color(if kept { TEXT } else { FAINT }),
            )
            .padding([2, 8]),
        );
    }
    let placed = set.cards.iter().any(|c| c.place.is_some());
    col = col.push(
        container(
            text(if placed {
                "They join your reviews in an hour, with a hint from your memory palace."
            } else {
                "They join your reviews in an hour."
            })
            .size(12)
            .color(MUTED),
        )
        .padding([2, 8]),
    );
    container(col)
        .padding([10, 12])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}
