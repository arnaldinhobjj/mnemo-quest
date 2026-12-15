//! The sidebar's **Quest** tab: the learner's level and XP, the streak and its freeze
//! days, today's three quests, the skill tree of what they know, badges, and the latest
//! XP earned. Everything shown comes from `mnemo_core::game`; this module only draws it.

use iced::font::Weight;
use iced::widget::{column, container, row, scrollable, text, Column, Row, Space};
use iced::{Alignment, Background, Border, Element, Font, Length, Theme};
use mnemo_core::game::{self, Branch, Node};
use mnemo_core::mastery::Status;

use crate::sidebar::{dot, section, separator, status_colour};
use crate::ui::{self, icon, BORDER, FAINT, MUTED, OK, TEXT};
use crate::{App, Message};

const SEMIBOLD: Font = Font {
    weight: Weight::Semibold,
    ..Font::DEFAULT
};

/// Recent awards listed.
const RECENT: usize = 6;

pub fn view(app: &App) -> Element<'_, Message> {
    let now = mnemo_core::chat_store::now_secs();
    let content = column![
        level_section(app, now),
        separator(),
        section("Streak", streak_section(app, now)),
        separator(),
        section("Today's quests", quests_section(app, now)),
        separator(),
        section("Skill tree", tree_section(app)),
        separator(),
        section("Badges", badges_section(app, now)),
        separator(),
        section("Recent XP", recent_section(app, now)),
    ]
    .spacing(16)
    // Room for the scrollbar, so it never covers the numbers on the right.
    .padding(iced::Padding {
        right: 18.0,
        ..iced::Padding::ZERO
    });
    scrollable(content).height(Length::Fill).into()
}

/// A bar `done` of the way along, in the accent on paper with an ink outline.
fn bar<'a>(done: f32) -> Element<'a, Message> {
    let done = done.clamp(0.0, 1.0);
    let fill = (done * 1000.0).round() as u16;
    let mut r = Row::new();
    if fill > 0 {
        r = r.push(
            container(Space::new().height(10))
                .width(Length::FillPortion(fill))
                .style(|_: &Theme| container::Style {
                    background: Some(Background::Color(ui::ACCENT)),
                    ..container::Style::default()
                }),
        );
    }
    if fill < 1000 {
        r = r.push(
            Space::new()
                .width(Length::FillPortion(1000 - fill))
                .height(10),
        );
    }
    container(r)
        .width(Length::Fill)
        .padding(1)
        .style(|_: &Theme| container::Style {
            border: Border {
                color: ui::LINE,
                width: 1.5,
                radius: 6.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn level_section(app: &App, now: u64) -> Element<'_, Message> {
    let (level, into, span) = game::progress(app.game.xp);
    let today = app.game.xp_today(now, app.utc_offset);
    let mut col = column![
        row![
            text(format!("Level {level}"))
                .size(26)
                .font(ui::DISPLAY)
                .color(TEXT),
            text(game::title(level))
                .size(14)
                .font(SEMIBOLD)
                .color(MUTED),
        ]
        .spacing(10)
        .align_y(Alignment::End),
        bar(into as f32 / span as f32),
        row![
            text(format!("{} XP", app.game.xp))
                .size(12)
                .color(MUTED)
                .width(Length::Fill),
            text(format!("{} XP to level {}", span - into, level + 1))
                .size(12)
                .color(FAINT),
        ],
    ]
    .spacing(6);
    col = col.push(
        text(if today > 0 {
            format!("+{today} XP today.")
        } else {
            "XP comes from answering from memory, explaining ideas back and making them \
stick, not from time spent."
                .to_string()
        })
        .size(12)
        .color(if today > 0 { ui::ACCENT_INK } else { FAINT }),
    );
    col.into()
}

fn streak_section(app: &App, now: u64) -> Element<'_, Message> {
    let today = game::day_of(now, app.utc_offset);
    let s = game::streak(&app.game.days, today);
    let flame = if s.days > 0 { ui::ACCENT_INK } else { FAINT };
    let headline = match (s.days, s.today) {
        (0, _) => "No streak yet".to_string(),
        (1, _) => "1-day streak".to_string(),
        (n, _) => format!("{n}-day streak"),
    };
    let mut col = column![row![
        icon(&ui::FLAME, 22.0, flame),
        text(headline).size(16).font(SEMIBOLD).color(TEXT),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(6);
    col = col.push(
        text(match (s.days, s.today) {
            (0, _) => {
                "Answer a question, review a card or walk your palace to start one.".to_string()
            }
            (_, true) => "Today counts already. Come back tomorrow to keep it going.".into(),
            (_, false) => "Practise today to keep it going: one review is enough.".into(),
        })
        .size(13)
        .color(MUTED),
    );
    let freezes = row![
        icon(
            &ui::SNOW,
            14.0,
            if s.freezes > 0 { ui::LINK } else { FAINT }
        ),
        text(match s.freezes {
            0 => format!(
                "No freeze days. Every {} days in a row earns one: it covers a missed day.",
                game::FREEZE_EVERY
            ),
            1 => "1 freeze day banked: it covers a missed day.".to_string(),
            n => format!("{n} freeze days banked: each covers a missed day."),
        })
        .size(12)
        .color(FAINT),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    col = col.push(freezes);
    if s.frozen > 0 {
        col = col.push(
            text(format!("Freeze days used in this streak: {}.", s.frozen))
                .size(12)
                .color(FAINT),
        );
    }
    col.into()
}

/// A square that is filled when done.
fn tick<'a>(done: bool) -> Element<'a, Message> {
    let inner: Element<'a, Message> = if done {
        icon(&ui::CHECK, 12.0, ui::ON_ACCENT)
    } else {
        Space::new().width(12).height(12).into()
    };
    container(inner)
        .padding(2)
        .style(move |_: &Theme| container::Style {
            background: done.then_some(Background::Color(ui::ACCENT)),
            border: Border {
                color: if done { ui::LINE } else { BORDER },
                width: 1.5,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn quests_section(app: &App, now: u64) -> Element<'_, Message> {
    let states = app.game.quest_states(&app.concepts, now, app.utc_offset);
    let finished = states.iter().filter(|q| q.finished).count();
    let mut col = Column::new().spacing(10);
    for q in states {
        let title = text(q.quest.title())
            .size(14)
            .color(if q.finished { MUTED } else { TEXT });
        let mut body = column![title].spacing(1).width(Length::Fill);
        if !q.finished {
            body = body.push(text(q.quest.how()).size(12).color(FAINT));
        }
        let mut side = column![].spacing(1).align_x(Alignment::End);
        if q.quest.goal() > 1 {
            side = side.push(
                text(format!("{}/{}", q.done, q.quest.goal()))
                    .size(12)
                    .color(MUTED),
            );
        }
        side = side.push(text(format!("+{}", game::QUEST_XP)).size(12).color(FAINT));
        col = col.push(
            row![
                container(tick(q.finished)).padding(iced::Padding {
                    top: 2.0,
                    ..iced::Padding::ZERO
                }),
                body,
                side,
            ]
            .spacing(8),
        );
    }
    col = col.push(
        text(match finished {
            3 => "All three done today. Well played.".to_string(),
            n => format!("{n} of 3 done. New quests at midnight."),
        })
        .size(12)
        .color(FAINT),
    );
    col.into()
}

fn node<'a>(n: Node) -> Element<'a, Message> {
    let colour = n.status.map_or(FAINT, status_colour);
    let mut label = row![].spacing(5).align_y(Alignment::Center);
    label = if n.locked {
        label.push(icon(&ui::LOCK, 11.0, FAINT))
    } else {
        label.push(dot(colour))
    };
    let words = match n.status {
        None => format!("{} · not taught yet", n.name),
        Some(_) => n.name,
    };
    label = label.push(
        text(words)
            .size(12)
            .color(if n.status.is_some() { TEXT } else { FAINT }),
    );
    let status = n.status;
    container(label)
        .padding([3, 8])
        .style(move |_: &Theme| container::Style {
            background: status
                .filter(|s| *s >= Status::Solid)
                .map(|_| Background::Color(ui::EDITOR_BG)),
            border: Border {
                color: if status.is_some() { ui::LINE } else { BORDER },
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

fn branch<'a>(b: Branch) -> Element<'a, Message> {
    let (solid, all) = b.known();
    let any_locked = b.tiers.iter().flatten().any(|n| n.locked);
    let tiers = b.tiers.len();
    let mut col = column![row![
        text(b.subject.unwrap_or_else(|| "Your ideas".to_string()))
            .size(13)
            .font(SEMIBOLD)
            .color(TEXT)
            .width(Length::Fill),
        text(format!("{solid} of {all} solid"))
            .size(12)
            .color(MUTED),
    ]]
    .spacing(6);
    for (i, tier) in b.tiers.into_iter().enumerate() {
        let chips = Row::with_children(tier.into_iter().map(node))
            .spacing(4)
            .wrap();
        let mut line = column![].spacing(3);
        if tiers > 1 {
            line = line.push(
                text(if i == 0 {
                    "Foundations".to_string()
                } else {
                    format!("Tier {}", i + 1)
                })
                .size(11)
                .color(FAINT),
            );
        }
        col = col.push(line.push(container(chips).width(Length::Fill)));
    }
    if any_locked {
        col = col.push(
            text("Locked ideas rest on one not landed yet: learn that one first.")
                .size(12)
                .color(FAINT),
        );
    }
    col.into()
}

fn tree_section(app: &App) -> Element<'_, Message> {
    let tree = game::tree(&app.concepts);
    if tree.is_empty() {
        return text(
            "Each idea you learn grows here, on top of the ideas it builds on. Solid ideas \
are filled in.",
        )
        .size(13)
        .color(MUTED)
        .into();
    }
    Column::with_children(tree.into_iter().map(branch))
        .spacing(14)
        .into()
}

fn badges_section(app: &App, now: u64) -> Element<'_, Message> {
    let badges = app.game.badges(&app.concepts, now, app.utc_offset);
    let earned = badges.iter().filter(|b| b.earned).count();
    let mut col = column![text(format!("{earned} of {} earned", badges.len()))
        .size(12)
        .color(MUTED)]
    .spacing(6);
    for b in badges {
        let star = icon(
            &ui::STAR,
            16.0,
            if b.earned { ui::ACCENT_INK } else { FAINT },
        );
        col = col.push(
            row![
                star,
                column![
                    text(b.name)
                        .size(13)
                        .font(SEMIBOLD)
                        .color(if b.earned { TEXT } else { MUTED }),
                    text(b.how).size(12).color(FAINT),
                ]
                .spacing(1)
            ]
            .spacing(8),
        );
    }
    col.into()
}

fn recent_section(app: &App, now: u64) -> Element<'_, Message> {
    if app.game.recent.is_empty() {
        return text("Nothing yet. Answer a quick check to earn your first XP.")
            .size(13)
            .color(MUTED)
            .into();
    }
    let mut col = Column::new().spacing(4);
    for a in app.game.recent.iter().rev().take(RECENT) {
        col = col.push(
            row![
                text(format!("+{}", a.xp))
                    .size(12)
                    .font(SEMIBOLD)
                    .color(OK)
                    .width(34),
                text(a.why.clone()).size(12).color(TEXT).width(Length::Fill),
                text(mnemo_core::mastery::ago(a.at, now))
                    .size(11)
                    .color(FAINT),
            ]
            .spacing(6),
        );
    }
    col.into()
}
