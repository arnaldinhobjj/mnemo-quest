//! What voice input looks like: the microphone in the composer, the line above the text
//! while listening or writing down, and the settings card that sets Whisper up. Also the
//! spoken conversation: its wave button beside the microphone, its line above the text
//! and its part of the card (the speaking voice).

use iced::font::Weight;
use iced::widget::{button, container, pick_list, row, text, tooltip, Column, Row, Space};
use iced::{Alignment, Background, Border, Element, Font, Length};
use mnemo_app::talk::Phase;
use mnemo_app::voice::{self, Setup, SpeechSetup, State, Target};
use mnemo_voice::speech::SpeechVoice;
use mnemo_voice::{Language, Model};

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::{App, Message, VoiceMsg};

fn msg(m: VoiceMsg) -> Message {
    Message::Voice(m)
}

/// A small round dot.
fn dot<'a>(colour: iced::Color, size: f32) -> Element<'a, Message> {
    ui::swatch(colour, Length::Fixed(size), size, (size / 2.0).into())
}

/// A folder as the learner knows it: `~/Mnemo/Models/whisper`.
fn short_path(path: &std::path::Path) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Ok(rest) if !home.is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// A microphone for `target`'s box: starts listening, and while listening is a stop
/// button. Before Whisper is set up it opens the settings card. While another box is
/// listening it is greyed out. The composer's sits beside Send; the others are smaller.
pub fn mic_button(app: &App, target: Target) -> Element<'_, Message> {
    let v = &app.voice;
    let (size, pad) = if target == Target::Composer {
        (16.0, 8)
    } else {
        (14.0, 5)
    };
    // The composer's also stops a blank's recording: the chat scrolls as the listening
    // line grows, which moves the blank's own button, but never the composer's.
    let mine = v.target == target || (target == Target::Composer && v.target == Target::Blank);
    if app.talk.is_some() {
        return tooltip(
            button(icon(&ui::MIC, size, FAINT))
                .padding(pad)
                .style(ui::icon_button),
            container(text("Mnemo is listening: you're talking with it").size(12)).padding([4, 8]),
            tooltip::Position::Top,
        )
        .style(ui::tooltip_box)
        .into();
    }
    let (face, hint): (Element<'_, Message>, &str) = match &v.state {
        State::Recording(_) if mine => (
            button(icon(&ui::STOP, size, ui::on(ui::BAD)))
                .padding(pad)
                .style(ui::round(ui::BAD, true))
                .on_press(msg(VoiceMsg::Mic(target)))
                .into(),
            "Stop and write it down",
        ),
        State::Recording(_) | State::Transcribing(_) => (
            button(icon(&ui::MIC, size, FAINT))
                .padding(pad)
                .style(ui::icon_button)
                .into(),
            if mine {
                "Writing down what you said"
            } else {
                "Listening for another box"
            },
        ),
        State::Idle => (
            button(icon(&ui::MIC, size, if v.ready() { TEXT } else { MUTED }))
                .padding(pad)
                .style(ui::icon_button)
                .on_press(msg(VoiceMsg::Mic(target)))
                .into(),
            match (v.ready(), target) {
                (false, _) => "Set up voice input",
                (true, Target::Composer) => "Speak instead of typing",
                (true, _) => "Say your answer",
            },
        ),
    };
    tooltip(
        face,
        container(text(hint).size(12)).padding([4, 8]),
        tooltip::Position::Top,
    )
    .style(ui::tooltip_box)
    .into()
}

/// The words heard so far, newest last: only the end of a long stretch fits.
fn so_far(words: &str) -> String {
    const MAX: usize = 160;
    let count = words.chars().count();
    if count <= MAX {
        return words.to_string();
    }
    let tail: String = words.chars().skip(count - MAX).collect();
    // Start at a word, not in the middle of one.
    let tail = tail.split_once(' ').map_or(tail.as_str(), |(_, rest)| rest);
    format!("…{tail}")
}

/// What `target`'s box shows while listening (with the words so far) or writing down, or
/// why the last try gave nothing. `None` when there is nothing to say.
///
/// A blank's line shows above the composer: under the blank, inside the scrolling chat,
/// its growing words would push the blank (and its stop button) up under the pointer.
pub fn banner(app: &App, target: Target) -> Option<Element<'_, Message>> {
    let v = &app.voice;
    let shows = v.target == target || (target == Target::Composer && v.target == Target::Blank);
    if !shows {
        return None;
    }
    let wide = target == Target::Composer;
    let line = match &v.state {
        State::Recording(r) => {
            // Five dots that fill with how loud the microphone is.
            let lit = (r.level() * 12.0).ceil().clamp(0.0, 5.0) as usize;
            let mut dots = Row::new().spacing(3).align_y(Alignment::Center);
            for i in 0..5 {
                dots = dots.push(dot(if i < lit { ui::BAD } else { ui::BORDER }, 6.0));
            }
            let mut line = row![
                icon(&ui::MIC, 13.0, ui::BAD),
                text(format!("Listening · {}", voice::clock(r.elapsed())))
                    .size(12)
                    .color(TEXT)
                    .wrapping(text::Wrapping::None),
                dots,
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            line = line.push(if wide {
                Element::from(
                    text("Press stop when you're done")
                        .size(12)
                        .color(MUTED)
                        .width(Length::Fill),
                )
            } else {
                Space::new().width(Length::Fill).into()
            });
            line = line.push(
                button(text("Discard").size(12))
                    .padding([3, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::Discard)),
            );
            let heard = r.partial();
            let mut col = Column::new().spacing(6).push(line);
            if !heard.trim().is_empty() {
                col = col.push(text(so_far(heard.trim())).size(13).color(MUTED).font(Font {
                    style: iced::font::Style::Italic,
                    ..Font::DEFAULT
                }));
            }
            return Some(col.into());
        }
        State::Transcribing(_) => row![
            icon(&ui::MIC, 13.0, ui::BUSY),
            text(if wide {
                "Writing down what you said, on this computer…"
            } else {
                "Writing down what you said…"
            })
            .size(12)
            .color(MUTED)
            .width(Length::Fill),
        ],
        State::Idle => {
            let note = v.note.as_ref()?;
            row![
                icon(&ui::MIC, 13.0, ui::BAD),
                text(note.clone())
                    .size(12)
                    .color(ui::BAD)
                    .width(Length::Fill),
            ]
        }
    };
    Some(line.spacing(6).align_y(Alignment::Center).into())
}

/// The wave button beside the microphone: starts a spoken conversation (or opens the
/// card to set it up), and while talking is a dark round stop button.
pub fn talk_button(app: &App) -> Element<'_, Message> {
    let v = &app.voice;
    let (face, hint): (Element<'_, Message>, &str) = if app.talk.is_some() {
        (
            button(icon(&ui::WAVE, 16.0, ui::on(TEXT)))
                .padding(8)
                .style(ui::round(TEXT, true))
                .on_press(msg(VoiceMsg::Talk))
                .into(),
            "Stop talking",
        )
    } else {
        let ready = v.ready() && v.speech_ready();
        let busy = v.recording().is_some() || v.transcribing();
        (
            button(icon(
                &ui::WAVE,
                16.0,
                if ready && !busy { TEXT } else { MUTED },
            ))
            .padding(8)
            .style(ui::icon_button)
            .on_press_maybe((!busy).then_some(msg(VoiceMsg::Talk)))
            .into(),
            if ready {
                "Talk with Mnemo out loud"
            } else {
                "Set up talking with Mnemo"
            },
        )
    };
    tooltip(
        face,
        container(text(hint).size(12)).padding([4, 8]),
        tooltip::Position::Top,
    )
    .style(ui::tooltip_box)
    .into()
}

/// The line above the composer's text during a spoken conversation: what it is doing,
/// the microphone's level while listening, Skip while Mnemo speaks and Stop talking. Or
/// why the last one ended, until the next.
pub fn talk_banner(app: &App) -> Option<Element<'_, Message>> {
    if app.talk.is_none() {
        let note = app.talk_note.as_ref()?;
        return Some(
            row![
                icon(&ui::WAVE, 13.0, ui::BAD),
                text(note.clone())
                    .size(12)
                    .color(ui::BAD)
                    .width(Length::Fill),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
        );
    }
    // In a narrow chat the hint goes under the line rather than squeezing beside it.
    Some(
        iced::widget::responsive(move |size| talk_line(app, size.width < NARROW_BANNER))
            .height(Length::Shrink)
            .into(),
    )
}

/// Below this width the banner's hint takes a line of its own.
const NARROW_BANNER: f32 = 600.0;

fn talk_line(app: &App, narrow: bool) -> Element<'_, Message> {
    let Some(t) = &app.talk else {
        return Space::new().height(0).into();
    };
    let phase = t.phase();
    let (label, hint, colour) = match phase {
        Phase::Starting => ("Getting ready", "Loading the voice…", ui::BUSY),
        Phase::Listening => (
            "Listening",
            "Speak when you're ready. A short pause ends your turn.",
            ui::BAD,
        ),
        Phase::Hearing => ("Hearing you", "Pause when you're done.", ui::BAD),
        Phase::WritingDown => (
            "Writing it down",
            "Whisper is writing down what you said, on this computer…",
            ui::BUSY,
        ),
        Phase::Thinking => ("Thinking", "Mnemo is working out its answer…", ui::BUSY),
        Phase::Speaking => ("Speaking", "Talk over Mnemo to interrupt it.", ui::OK),
    };
    let mut line = row![
        icon(&ui::WAVE, 13.0, colour),
        text(format!("Talking with Mnemo · {label}"))
            .size(12)
            .color(TEXT)
            .wrapping(text::Wrapping::None),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if matches!(phase, Phase::Listening | Phase::Hearing) {
        let lit = (t.level() * 25.0).ceil().clamp(0.0, 5.0) as usize;
        let mut dots = Row::new().spacing(3).align_y(Alignment::Center);
        for i in 0..5 {
            dots = dots.push(dot(if i < lit { ui::BAD } else { ui::BORDER }, 6.0));
        }
        line = line.push(dots);
    }
    let hint = move || text(hint).size(12).color(MUTED);
    line = if narrow {
        line.push(Space::new().width(Length::Fill))
    } else {
        line.push(hint().width(Length::Fill))
    };
    if phase == Phase::Speaking {
        line = line.push(
            button(text("Skip").size(12).wrapping(text::Wrapping::None))
                .padding([3, 10])
                .style(ui::chip)
                .on_press(msg(VoiceMsg::TalkSkip)),
        );
    }
    line = line.push(
        button(text("Stop talking").size(12).wrapping(text::Wrapping::None))
            .padding([3, 10])
            .style(ui::chip)
            .on_press(msg(VoiceMsg::Talk)),
    );
    if narrow {
        Column::new().spacing(4).push(line).push(hint()).into()
    } else {
        line.into()
    }
}

/// The card's part for talking with Mnemo: the speaking voice, its one download, and
/// whether it is ready.
fn talk_section(app: &App, narrow: bool) -> Element<'_, Message> {
    let v = &app.voice;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let voice = v.settings.speech;
    let mut body = Column::new().spacing(8);
    body = body.push(text("Talk with Mnemo").size(13).font(semibold));
    body = body.push(
        text(
            "Have a spoken conversation: pause when you're done and Mnemo answers aloud, \
             starting before its whole reply is written. Talk over it to interrupt. The \
             voice is free, runs on this computer and speaks 31 languages.",
        )
        .size(13)
        .color(MUTED),
    );
    let picker = |enabled: bool| -> Element<'_, Message> {
        if enabled {
            pick_list(&SpeechVoice::ALL[..], Some(voice), |v| {
                msg(VoiceMsg::PickSpeech(v))
            })
            .text_size(13)
            .padding([5, 8])
            .style(ui::quiet_pick)
            .menu_style(ui::quiet_menu)
            .into()
        } else {
            text(voice.to_string()).size(13).color(MUTED).into()
        }
    };
    if let Some((done, total, unpacking)) = v.speech_downloading() {
        let what = if unpacking {
            "Unpacking the voice…".to_string()
        } else {
            format!(
                "Downloading the voice · {}",
                voice::progress_text(done, total)
            )
        };
        body = body.push(
            row![
                text(what).size(13).width(Length::Fill),
                button(text("Cancel").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press_maybe((!unpacking).then_some(msg(VoiceMsg::CancelSpeechSetup))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        body = body.push(bar(
            if unpacking { 1 } else { done },
            if unpacking { 1 } else { total },
        ));
    } else if v.speech_ready() {
        body = body.push(
            row![
                dot(ui::OK, 8.0),
                text(format!("Voice ready · {}", voice.name()))
                    .size(13)
                    .font(semibold),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(if voice.archive().is_some() {
            list_and_button(
                narrow,
                picker(true),
                button(text("Remove voice").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::RemoveSpeech))
                    .into(),
            )
        } else {
            picker(true)
        });
        body = body.push(
            text(if v.ready() {
                "Press the wave button beside the microphone to start. Headphones keep Mnemo \
                 from hearing itself."
            } else {
                "Set up Whisper above too: it writes down what you say."
            })
            .size(12)
            .color(FAINT),
        );
    } else {
        let failed = match &v.speech_setup {
            SpeechSetup::Failed(e) => Some(e.clone()),
            _ => None,
        };
        // One primary button per card: the voice's waits until Whisper is set up.
        let primary = v.ready();
        body = body.push(list_and_button(
            narrow,
            picker(true),
            button(
                text(if failed.is_some() {
                    "Try again"
                } else {
                    "Set up voice"
                })
                .size(if primary { 14 } else { 12 })
                .color(if primary { ui::ON_ACCENT } else { TEXT })
                .wrapping(text::Wrapping::None),
            )
            .padding(if primary { [6, 14] } else { [5, 10] })
            .style(move |theme, status| {
                if primary {
                    ui::round(ui::ACCENT, true)(theme, status)
                } else {
                    ui::chip(theme, status)
                }
            })
            .on_press(msg(VoiceMsg::SetUpSpeech))
            .into(),
        ));
        if let Some(e) = failed {
            body = body.push(text(e).size(12).color(ui::BAD));
        }
        let folder = short_path(v.voices_dir());
        body = body.push(
            text(if voice.archive().is_some() {
                format!(
                    "One free download of {} MB, kept in {folder}. Nothing else to install.",
                    voice.mib() + 1
                )
            } else {
                format!("Nothing to download but the 1 MB listener, kept in {folder}.")
            })
            .size(12)
            .color(FAINT),
        );
    }
    // Supertonic doesn't speak every language voice input knows.
    let spoken = v.settings.language();
    if spoken != Language::AUTO && !voice.speaks(spoken.code) {
        body = body.push(
            text(format!(
                "This voice doesn't speak {}: pick The Mac's own voice for it.",
                spoken.name
            ))
            .size(12)
            .color(ui::ACCENT_INK),
        );
    }
    body.into()
}

/// A thin download bar: ink on a quiet rail.
fn bar<'a>(done: u64, total: u64) -> Element<'a, Message> {
    let filled = (done.min(total) * 1000).checked_div(total).unwrap_or(0) as u16;
    let part = |portion: u16, fill| {
        container(Space::new().height(6))
            .width(Length::FillPortion(portion.max(1)))
            .style(move |_| container::Style {
                background: Some(Background::Color(fill)),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
    };
    let mut r = Row::new().width(Length::Fill);
    if filled > 0 {
        r = r.push(part(filled, TEXT));
    }
    if filled < 1000 {
        r = r.push(part(1000 - filled, ui::BORDER));
    }
    r.into()
}

/// Above the composer when open: what voice input is, and the one button that sets
/// Whisper up (or, once set up, how to use it and how to remove it).
pub fn card(app: &App) -> Element<'_, Message> {
    if !app.voice.open {
        return Space::new().height(0).into();
    }
    // Beside the 3D workspace the card is too narrow for a list and its button on one
    // line: the button then goes under the list.
    iced::widget::responsive(move |size| card_body(app, size.width < NARROW))
        .height(Length::Shrink)
        .into()
}

/// Below this width a voice list and its button take two lines.
const NARROW: f32 = 520.0;

/// A list and the button beside it, right-aligned; under it when `narrow`.
fn list_and_button<'a>(
    narrow: bool,
    list: Element<'a, Message>,
    action: Element<'a, Message>,
) -> Element<'a, Message> {
    if narrow {
        Column::new().spacing(8).push(list).push(action).into()
    } else {
        row![list, Space::new().width(Length::Fill), action]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
    }
}

fn card_body(app: &App, narrow: bool) -> Element<'_, Message> {
    let v = &app.voice;
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    let model = v.settings.model;
    let close = button(icon(&ui::CLOSE, 15.0, MUTED))
        .padding(4)
        .style(ui::icon_button)
        .on_press(msg(VoiceMsg::ToggleSettings));
    let mut body = Column::new().spacing(8);
    body = body.push(
        row![
            text("Voice input").size(14).font(semibold),
            Space::new().width(Length::Fill),
            close
        ]
        .align_y(Alignment::Center),
    );
    body = body.push(
        text(
            "Speak your questions and answers instead of typing them. Whisper, a free \
             speech-to-text AI, writes down what you say on this computer: your voice is \
             never sent anywhere.",
        )
        .size(13)
        .color(MUTED),
    );
    let picker = |enabled: bool| {
        let p = pick_list(&Model::ALL[..], Some(model), |m| {
            msg(VoiceMsg::PickModel(m))
        })
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
        let e: Element<'_, Message> = if enabled {
            p.into()
        } else {
            text(model.to_string()).size(13).color(MUTED).into()
        };
        e
    };
    let folder = short_path(v.models_dir());
    if let Some((done, total)) = v.downloading() {
        body = body.push(
            row![
                text(format!(
                    "Downloading the {} model · {}",
                    model.name(),
                    voice::progress_text(done, total)
                ))
                .size(13)
                .width(Length::Fill),
                button(text("Cancel").size(12))
                    .padding([5, 10])
                    .style(ui::chip)
                    .on_press(msg(VoiceMsg::CancelSetup)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        body = body.push(bar(done, total));
        body = body.push(
            text("You can keep using Mnemo while it downloads.")
                .size(12)
                .color(FAINT),
        );
    } else if v.ready() {
        body = body.push(
            row![
                dot(ui::OK, 8.0),
                text(format!("Whisper is ready · {} model", model.name()))
                    .size(13)
                    .font(semibold),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        body = body.push(
            text(
                "Press the microphone in the message box, speak, then press stop. What you \
                 said appears in the box, for you to check before sending.",
            )
            .size(13)
            .color(MUTED),
        );
        body = body.push(list_and_button(
            narrow,
            picker(true),
            button(text("Remove model").size(12))
                .padding([5, 10])
                .style(ui::chip)
                .on_press(msg(VoiceMsg::Remove))
                .into(),
        ));
        body = body.push(
            row![
                text("You speak").size(13).color(MUTED),
                pick_list(
                    &mnemo_voice::Language::ALL[..],
                    Some(v.settings.language()),
                    |l| msg(VoiceMsg::PickLanguage(l)),
                )
                .text_size(13)
                .padding([5, 8])
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
                text("Naming it helps with short answers.")
                    .size(12)
                    .color(FAINT),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    } else {
        let failed = match &v.setup {
            Setup::Failed(e) => Some(e.clone()),
            _ => None,
        };
        body = body.push(list_and_button(
            narrow,
            picker(true),
            button(
                text(if failed.is_some() {
                    "Try again"
                } else {
                    "Set up Whisper"
                })
                .size(14)
                .color(ui::ON_ACCENT)
                .wrapping(text::Wrapping::None),
            )
            .padding([6, 14])
            .style(ui::round(ui::ACCENT, true))
            .on_press(msg(VoiceMsg::SetUp))
            .into(),
        ));
        if let Some(e) = failed {
            body = body.push(text(e).size(12).color(ui::BAD));
        }
        body = body.push(
            text(format!(
                "One free download of {} MB, kept in {folder}. Nothing else to install.",
                model.mib()
            ))
            .size(12)
            .color(FAINT),
        );
    }
    body = body.push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER));
    body = body.push(talk_section(app, narrow));
    container(body)
        .padding([12, 14])
        .width(Length::Fill)
        .style(ui::editor_panel)
        .into()
}

#[cfg(test)]
mod tests {
    use super::so_far;

    #[test]
    fn long_words_so_far_keep_their_end() {
        assert_eq!(so_far("the valve opens"), "the valve opens");
        let long = "word ".repeat(60);
        let shown = so_far(long.trim());
        assert!(shown.starts_with("…word"));
        assert!(shown.chars().count() <= 161);
        assert!(shown.ends_with("word"));
    }
}
