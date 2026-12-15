//! What the AI team looks like: the **AI team** card above the composer (the team's switch
//! and seats, and the local AI's connection), the line above a reply while the team works
//! on it, and the line under a reply saying who wrote it and what the check found.

use iced::font::Weight;
use iced::widget::{button, container, pick_list, row, text, text_input, tooltip, Column, Space};
use iced::{Alignment, Element, Font, Length};
use mnemo_core::team::{Ai, Note, Role, MAX_REDOS};
use mnemo_llm::{keys, local};

use crate::ui::{self, icon, FAINT, MUTED};
use crate::{AiMsg, App, Message, TeamStage};

/// The address box's widget id.
pub const URL: &str = "ai-local-url";
/// The key box's widget id.
pub const KEY: &str = "ai-local-key";

fn msg(m: AiMsg) -> Message {
    Message::Ai(m)
}

const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

/// Below this width a seat's job is left out and the address row takes two lines.
const NARROW: f32 = 520.0;

/// Above the composer when open, from **AI team** in the footer.
pub fn card(app: &App) -> Element<'_, Message> {
    if !app.ai_open {
        return Space::new().height(0).into();
    }
    iced::widget::responsive(move |size| card_body(app, size.width < NARROW))
        .height(Length::Shrink)
        .into()
}

fn card_body(app: &App, narrow: bool) -> Element<'_, Message> {
    let close = button(icon(&ui::CLOSE, 15.0, MUTED))
        .padding(4)
        .style(ui::icon_button)
        .on_press(msg(AiMsg::Toggle));
    let on = app.ai.team;
    let mut body = Column::new().spacing(8);
    body = body.push(
        row![
            text("AI team").size(14).font(SEMIBOLD),
            Space::new().width(Length::Fill),
            close
        ]
        .align_y(Alignment::Center),
    );
    body = body.push(
        text(
            "An orchestrator reads each message, hands it to the specialist that fits it \
             best, and checks the answer before you rely on it. An answer with a mistake \
             goes back to be written again.",
        )
        .size(13)
        .color(MUTED),
    );
    body = body.push(
        row![
            button(
                text(if on { "Team: on" } else { "Team: off" })
                    .size(12)
                    .wrapping(text::Wrapping::None)
            )
            .padding([4, 12])
            .style(ui::toggle_chip(on))
            .on_press(msg(AiMsg::Team(!on))),
            text(format!(
                "Two short extra requests per message, and at most {MAX_REDOS} rewrites. On \
                 Claude this uses more of your key."
            ))
            .size(12)
            .color(FAINT)
            .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );
    if on {
        for role in Role::ALL {
            body = body.push(seat_row(app, role, narrow));
        }
        body = body.push(
            text(
                "The researcher and the reviewer of Research first are on the team too: they \
                 work when that switch is on, always on Claude, since they search the web.",
            )
            .size(12)
            .color(FAINT),
        );
    }
    body = body.push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER));
    body = body.push(local_part(app, narrow));
    container(body)
        .padding([12, 14])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

/// One seat: its name, what it does, and the AI in it.
fn seat_row(app: &App, role: Role, narrow: bool) -> Element<'_, Message> {
    let ai = app.ai.ai(role);
    let pick = pick_list(&Ai::ALL[..], Some(ai), move |a| msg(AiMsg::Seat(role, a)))
        .text_size(13)
        .padding([4, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
    // A seat whose AI is not connected is taken by the chat's AI: say so.
    let (note, colour) = if app.seat(ai).is_none() && app.seat(Ai::Chat).is_some() {
        ("Not connected: the chat's AI steps in", ui::BUSY)
    } else {
        (role.job(), FAINT)
    };
    let mut line = row![text(role.name())
        .size(13)
        .font(SEMIBOLD)
        .width(Length::Fixed(96.0))
        .wrapping(text::Wrapping::None)]
    .spacing(8)
    .align_y(Alignment::Center);
    line = if narrow && colour == FAINT {
        line.push(Space::new().width(Length::Fill))
    } else {
        line.push(
            text(note)
                .size(12)
                .color(colour)
                .width(Length::Fill)
                .wrapping(text::Wrapping::None),
        )
    };
    line.push(pick).into()
}

/// The local AI: connected (which model, where) or how to connect one.
fn local_part(app: &App, narrow: bool) -> Element<'_, Message> {
    let mut part = Column::new().spacing(8);
    if app.ai.local_ready() {
        part = part.push(
            row![
                ui::swatch(ui::OK, Length::Fixed(8.0), 8.0, 4.0.into()),
                text(format!(
                    "Local AI connected · {}{}",
                    app.ai.local_model,
                    match &app.local_key_saved {
                        Some((_, keys::Source::Saved)) => " · with its key",
                        Some((_, keys::Source::Environment)) => " · key from MNEMO_LOCAL_API_KEY",
                        None => "",
                    }
                ))
                .size(13)
                .font(SEMIBOLD)
                .width(Length::Fill),
                button(text("Disconnect").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(AiMsg::ForgetLocal)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        part = part.push(
            text(format!(
                "Your messages go only to {}, and it costs nothing. Pick “Local AI” in the \
                 model list by Send, or give it a seat on the team. It cannot search the \
                 web, so Research first stays with Claude.",
                app.ai.local_url
            ))
            .size(13)
            .color(MUTED),
        );
        return part.into();
    }
    part = part.push(text("Connect a local AI").size(13).font(SEMIBOLD));
    part = part.push(
        text(
            "Use a model that runs on your own computer, with Ollama, LM Studio or any \
             server that speaks the OpenAI chat API. Start it, then look for its models here.",
        )
        .size(13)
        .color(MUTED),
    );
    let finding = app.finding_local_models();
    let find = button(
        text(if finding { "Looking…" } else { "Find models" })
            .size(12)
            .color(ui::ON_ACCENT)
            .wrapping(text::Wrapping::None),
    )
    .padding([6, 14])
    .style(ui::round(ui::ACCENT, !finding))
    .on_press_maybe((!finding).then_some(msg(AiMsg::FindModels)));
    let address = text_input(local::DEFAULT_BASE_URL, &app.local_url)
        .id(URL)
        .on_input(|u| msg(AiMsg::Url(u)))
        .on_submit(msg(AiMsg::FindModels))
        .padding([8, 10])
        .size(14)
        .style(ui::filter_input);
    let preset = |label: &'static str, url: &'static str| {
        button(text(label).size(12).wrapping(text::Wrapping::None))
            .padding([5, 10])
            .style(ui::chip)
            .on_press(msg(AiMsg::Url(url.to_string())))
    };
    let presets = row![
        preset("Ollama", local::DEFAULT_BASE_URL),
        preset("LM Studio", local::LM_STUDIO_BASE_URL),
    ]
    .spacing(6);
    part = if narrow {
        part.push(address).push(
            row![presets, Space::new().width(Length::Fill), find]
                .spacing(8)
                .align_y(Alignment::Center),
        )
    } else {
        part.push(
            row![address, presets, find]
                .spacing(8)
                .align_y(Alignment::Center),
        )
    };
    part = part.push(key_row(app));
    match &app.local_models {
        Some(Ok(models)) => {
            part = part.push(
                row![
                    text(format!(
                        "{} found. Which one should Mnemo use?",
                        if models.len() == 1 {
                            "1 model".to_string()
                        } else {
                            format!("{} models", models.len())
                        }
                    ))
                    .size(13)
                    .width(Length::Fill),
                    pick_list(models.clone(), None::<String>, |m| msg(AiMsg::PickModel(m)))
                        .placeholder("Choose a model")
                        .text_size(13)
                        .padding([5, 8])
                        .style(ui::quiet_pick)
                        .menu_style(ui::quiet_menu),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        Some(Err(why)) => part = part.push(text(why.clone()).size(12).color(ui::BAD)),
        None => {}
    }
    part.into()
}

/// What the team is doing right now, shown above the reply in progress.
pub fn stage_line<'a>(stage: TeamStage) -> Element<'a, Message> {
    let words = match stage {
        TeamStage::Routing => "Orchestrator: choosing who answers…".to_string(),
        TeamStage::Writing(s) => format!("Orchestrator → {}: writing…", s.name()),
        TeamStage::Checking(s) => {
            format!(
                "Orchestrator: checking the {}'s answer…",
                s.name().to_lowercase()
            )
        }
        TeamStage::Rewriting(s, n) => format!(
            "Orchestrator sent it back → {}: writing it again ({n} of {MAX_REDOS})…",
            s.name()
        ),
    };
    row![
        icon(&ui::LIST, 13.0, ui::BUSY),
        text(words).size(12).color(MUTED),
    ]
    .spacing(5)
    .align_y(Alignment::Center)
    .into()
}

/// The box for a server that asks for a key. Ollama and LM Studio don't, so it says it is
/// optional; the key is saved (Keychain on macOS) once a model is picked with it.
fn key_row(app: &App) -> Element<'_, Message> {
    let placeholder = match &app.local_key_saved {
        Some((k, keys::Source::Saved)) => format!("Saved key {}", keys::masked(k)),
        Some((_, keys::Source::Environment)) => "Using the key in MNEMO_LOCAL_API_KEY".into(),
        None => "Only if your server asks for one".into(),
    };
    row![
        text("Key")
            .size(13)
            .color(MUTED)
            .wrapping(text::Wrapping::None),
        text_input(&placeholder, &app.local_key)
            .id(KEY)
            .secure(true)
            .on_input(|k| msg(AiMsg::Key(k)))
            .on_submit(msg(AiMsg::FindModels))
            .padding([6, 10])
            .size(13)
            .style(ui::filter_input),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// Under a finished reply the team made: who wrote it and what the check found. Hovering
/// shows why they were chosen and what was sent back.
pub fn note_line(note: &Note) -> Element<'_, Message> {
    let mark = if note.redos > 0 {
        &ui::RETRY
    } else {
        &ui::CHECK
    };
    let line = row![
        icon(mark, 13.0, FAINT),
        text(note.line()).size(12).color(FAINT),
    ]
    .spacing(5)
    .align_y(Alignment::Center);
    let mut details = Column::new().spacing(4);
    if !note.why.is_empty() {
        details = details.push(text(format!("Why: {}", note.why)).size(12));
    }
    for issue in &note.issues {
        details = details.push(text(format!("Sent back for: {issue}")).size(12));
    }
    if let Some(why) = &note.unchecked {
        details = details.push(text(format!("The check could not be made. {why}")).size(12));
    }
    if note.why.is_empty() && note.issues.is_empty() && note.unchecked.is_none() {
        return line.into();
    }
    tooltip(
        line,
        container(details)
            .padding([4, 8])
            .max_width(360)
            .style(ui::tooltip_box),
        tooltip::Position::Top,
    )
    .gap(4)
    .into()
}
