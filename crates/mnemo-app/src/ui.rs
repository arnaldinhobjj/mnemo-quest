//! Shared look of the app chrome: the colour palette, small SVG icons and widget styles.
//!
//! The style follows Garcy Studio's site (an Awwwards Site of the Day): a warm paper
//! off-white, black ink, and one acid-yellow highlight. Cards, chips and the composer
//! have crisp black outlines and hard, unblurred offset shadows that sink in when
//! pressed, like printed paper cut-outs. Headings use a heavy display face
//! ([`DISPLAY`]). Yellow is only ever a fill, with black on it; where an accent
//! colours text or an icon, it is [`ACCENT_INK`].

use std::path::Path;
use std::sync::LazyLock;

use iced::widget::{button, container, svg, text, text_input};
use iced::{border, Background, Border, Color, Element, Length, Theme};
use mnemo_core::activity::ActivityKind;
use mnemo_core::project::FileKind;

// ---------------------------------------------------------------------------------------
// Palette (Garcy Studio: paper off-white, black ink, one acid-yellow highlight)

pub const BG: Color = rgb(0xfb, 0xf8, 0xf4);
pub const SIDEBAR_BG: Color = rgb(0xf5, 0xf1, 0xe9);
pub const EDITOR_BG: Color = rgb(0xff, 0xff, 0xff);
pub const TEXT: Color = rgb(0x0b, 0x0b, 0x0a);
pub const MUTED: Color = rgb(0x5e, 0x5b, 0x55);
pub const FAINT: Color = rgb(0x9b, 0x97, 0x8e);
/// Quiet dividers and inactive outlines.
pub const BORDER: Color = rgb(0xe2, 0xdd, 0xd2);
/// The black outline of cards, chips, inputs and the composer.
pub const LINE: Color = rgb(0x0b, 0x0b, 0x0a);
pub const GUIDE: Color = rgb(0xe2, 0xdd, 0xd2);
pub const HOVER: Color = Color::from_rgba(0.04, 0.04, 0.04, 0.06);
/// A selected row: a highlighter stroke of the accent.
pub const SELECTED: Color = rgb(0xf9, 0xfc, 0x50);
/// Acid yellow: primary buttons, active toggles, badges, selection. A fill only.
pub const ACCENT: Color = rgb(0xf9, 0xfc, 0x50);
/// Text and icons on an [`ACCENT`] fill.
pub const ON_ACCENT: Color = rgb(0x0b, 0x0b, 0x0a);
/// Where the accent colours text or an icon on the paper background (yellow would not
/// read there): black ink.
pub const ACCENT_INK: Color = rgb(0x0b, 0x0b, 0x0a);
/// Links in replies: a deep olive taken from the yellow, readable on paper.
pub const LINK: Color = rgb(0x5a, 0x5c, 0x00);
pub const OK: Color = rgb(0x1f, 0x8a, 0x4c);
/// An idea that has landed but is not proven yet: [`OK`] not yet filled in.
pub const LANDED: Color = rgb(0x86, 0xc9, 0x9e);
pub const BUSY: Color = rgb(0xc2, 0x7c, 0x00);
pub const BAD: Color = rgb(0xd6, 0x36, 0x2b);

/// The heavy display face for headings (Inter Display ExtraBold, bundled; SIL OFL).
pub const DISPLAY: iced::Font = iced::Font {
    family: iced::font::Family::Name("Inter Display"),
    weight: iced::font::Weight::ExtraBold,
    ..iced::Font::DEFAULT
};

/// The bundled display face's file, loaded at start-up.
pub const DISPLAY_BYTES: &[u8] = include_bytes!("../assets/fonts/InterDisplay-ExtraBold.otf");

/// A hard, unblurred shadow offset by `d` pixels down and right: the cut-out paper look.
pub fn hard_shadow(d: f32) -> iced::Shadow {
    iced::Shadow {
        color: LINE,
        offset: iced::Vector::new(d, d),
        blur_radius: 0.0,
    }
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

pub fn theme() -> Theme {
    Theme::custom(
        "Mnemo",
        iced::theme::Palette {
            background: BG,
            text: TEXT,
            primary: ACCENT,
            success: OK,
            warning: BUSY,
            danger: BAD,
        },
    )
}

/// Colour of each activity kind in the Activity panel's bar and legend.
pub fn kind_colour(kind: ActivityKind) -> Color {
    match kind {
        ActivityKind::File => rgb(0x2f, 0x7a, 0xe5),
        ActivityKind::Model => rgb(0x0b, 0x0b, 0x0a),
        ActivityKind::Thinking => rgb(0x19, 0xb3, 0x9b),
        ActivityKind::Tool => rgb(0xf0, 0xa5, 0x00),
        ActivityKind::Brain => rgb(0x9b, 0x7b, 0xe0),
        ActivityKind::Voice => rgb(0xd0, 0x6a, 0xa8),
    }
}

// ---------------------------------------------------------------------------------------
// Code: syntax colours in ink on white. Code is highlighted with iced's `Base16Ocean`
// theme (the one chat code blocks use) and each of its colours is mapped to one of these.

pub const CODE_KEYWORD: Color = rgb(0x6b, 0x2f, 0xd6);
pub const CODE_STRING: Color = LINK;
pub const CODE_NUMBER: Color = rgb(0xc2, 0x41, 0x0c);
pub const CODE_FUNCTION: Color = rgb(0x1d, 0x4e, 0xd8);
pub const CODE_TYPE: Color = rgb(0x0f, 0x76, 0x6e);
pub const CODE_VARIABLE: Color = rgb(0xc0, 0x26, 0x3a);

/// The ink colour for a `Base16Ocean` syntax colour; anything unknown reads as plain text.
pub fn code_colour(c: Color) -> Color {
    let [r, g, b, _] = c.into_rgba8();
    match (r, g, b) {
        (0x65, 0x73, 0x7e) | (0x4f, 0x5b, 0x66) => FAINT, // comments
        (0xb4, 0x8e, 0xad) => CODE_KEYWORD,
        (0xa3, 0xbe, 0x8c) => CODE_STRING,
        (0xd0, 0x87, 0x70) | (0xab, 0x79, 0x67) => CODE_NUMBER,
        (0x8f, 0xa1, 0xb3) => CODE_FUNCTION,
        (0xeb, 0xcb, 0x8b) | (0x96, 0xb5, 0xb4) => CODE_TYPE,
        (0xbf, 0x61, 0x6a) => CODE_VARIABLE,
        _ => TEXT,
    }
}

// ---------------------------------------------------------------------------------------
// Icons: 24×24 line drawings, tinted with the colour passed in.

macro_rules! icon_svg {
    ($name:ident, $body:expr) => {
        pub static $name: LazyLock<svg::Handle> = LazyLock::new(|| {
            svg::Handle::from_memory(
                concat!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" "#,
                    r#"stroke="black" stroke-width="1.8" stroke-linecap="round" "#,
                    r#"stroke-linejoin="round">"#,
                    $body,
                    "</svg>"
                )
                .as_bytes(),
            )
        });
    };
}

icon_svg!(CHEVRON_RIGHT, r#"<path d="M9.5 6l6 6-6 6"/>"#);
// Mnemo Quest: the streak, a freeze day, a locked idea and a badge.
icon_svg!(
    FLAME,
    r#"<path d="M12 3c1 3.5 5 5.5 5 10a5 5 0 0 1-10 0c0-2.5 1.5-4 2.5-5 .3 1.6 1 2.6 2 3 .3-3-1-5.5.5-8z"/>"#
);
icon_svg!(
    SNOW,
    r#"<path d="M12 3v18M4.2 7.5l15.6 9M4.2 16.5l15.6-9M9.5 4.5 12 6l2.5-1.5M9.5 19.5 12 18l2.5 1.5"/>"#
);
icon_svg!(
    LOCK,
    r#"<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#
);
icon_svg!(
    STAR,
    r#"<path d="M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8-4.3-4.1 5.9-.9z"/>"#
);
icon_svg!(CHEVRON_DOWN, r#"<path d="M6 9.5l6 6 6-6"/>"#);
icon_svg!(
    SEARCH,
    r#"<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/>"#
);
icon_svg!(
    COLLAPSE,
    r#"<path d="M8 3.5l4 4 4-4M8 20.5l4-4 4 4M4 12h16"/>"#
);
icon_svg!(
    HISTORY,
    r#"<path d="M3.5 12a8.5 8.5 0 1 0 2.6-6.1"/><path d="M3.5 4.5v4h4"/><path d="M12 7.5V12l3 2"/>"#
);
icon_svg!(
    TRASH,
    r#"<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5M10 10.5v6M14 10.5v6"/>"#
);
icon_svg!(CHECK, r#"<path d="M5 12.5l4.5 4.5L19 7.5"/>"#);
icon_svg!(
    BULB,
    r#"<path d="M9 17.5h6M10 21h4"/><path d="M8.5 14.5a6 6 0 1 1 7 0c-.6.5-1 1.2-1 2v1h-5v-1c0-.8-.4-1.5-1-2z"/>"#
);
icon_svg!(
    RETRY,
    r#"<path d="M20 12a8 8 0 1 1-2.4-5.7"/><path d="M20 4.5v4h-4"/>"#
);
icon_svg!(
    PENCIL,
    r#"<path d="M4.5 19.5l1-4.5L15.5 5a2.1 2.1 0 0 1 3 3l-10 10z"/><path d="M13.5 7l3 3"/>"#
);
icon_svg!(
    LIST,
    r#"<path d="M10 6.5h10M10 12h10M10 17.5h10"/><path d="M4 5.5l1.5-1v4M3.8 14.2c.3-.9 2.4-.9 2.4.3 0 .9-2.4 1.6-2.4 2.5h2.6"/>"#
);
icon_svg!(
    PANEL,
    r#"<rect x="3" y="4.5" width="18" height="15" rx="3"/><path d="M15 4.5v15"/>"#
);
icon_svg!(
    FOLDER,
    r#"<path d="M3.5 7.5a2 2 0 0 1 2-2h3.8l2 2h7.2a2 2 0 0 1 2 2v7.5a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>"#
);
icon_svg!(
    CUBE,
    r#"<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>"#
);
icon_svg!(
    DOC,
    r#"<path d="M6.5 3h7.5l4.5 4.5V21h-12z"/><path d="M14 3v4.5h4.5M9 12.5h6.5M9 16.5h6.5"/>"#
);
icon_svg!(
    FILE,
    r#"<path d="M6.5 3h7.5l4.5 4.5V21h-12z"/><path d="M14 3v4.5h4.5"/>"#
);
icon_svg!(
    CODE,
    r#"<path d="M8.5 7.5L4 12l4.5 4.5M15.5 7.5L20 12l-4.5 4.5"/>"#
);
icon_svg!(
    BRACES,
    r#"<path d="M9 4.5H8a2 2 0 0 0-2 2v3a2.5 2.5 0 0 1-2 2.5 2.5 2.5 0 0 1 2 2.5v3a2 2 0 0 0 2 2h1M15 4.5h1a2 2 0 0 1 2 2v3a2.5 2.5 0 0 0 2 2.5 2.5 2.5 0 0 0-2 2.5v3a2 2 0 0 1-2 2h-1"/>"#
);
icon_svg!(
    IMAGE,
    r#"<rect x="3.5" y="5" width="17" height="14" rx="2"/><circle cx="9" cy="10" r="1.6"/><path d="M20.5 15.5l-4.5-4.5-8.5 8"/>"#
);
icon_svg!(
    VIDEO,
    r#"<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M10.5 9.2l4.5 2.8-4.5 2.8z"/>"#
);
icon_svg!(
    AUDIO,
    r#"<path d="M9 17.5V6l10-2v11.5"/><circle cx="6.5" cy="17.5" r="2.5"/><circle cx="16.5" cy="15.5" r="2.5"/>"#
);
icon_svg!(ARROW_UP, r#"<path d="M12 19V5.5M6 11.5l6-6 6 6"/>"#);
icon_svg!(
    STOP,
    r#"<rect x="7" y="7" width="10" height="10" rx="2" fill="black"/>"#
);
icon_svg!(
    CHAT,
    r#"<path d="M4.5 6.5a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H10l-4.5 3.5v-3.5a1 1 0 0 1-1-1z"/>"#
);
icon_svg!(
    HOUSE,
    r#"<path d="M3.5 11L12 4l8.5 7"/><path d="M5.5 9.5V20h13V9.5"/><path d="M10 20v-5.5h4V20"/>"#
);
icon_svg!(
    MIC,
    r#"<rect x="9" y="3.5" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0M12 18v3"/>"#
);
icon_svg!(
    WAVE,
    r#"<path d="M4 10v4M8 6.5v11M12 4v16M16 8v8M20 10.5v3"/>"#
);
icon_svg!(
    CARDS,
    r#"<rect x="7.5" y="8.5" width="13" height="10" rx="2"/><path d="M4 14.5V7.5a2 2 0 0 1 2-2h10.5"/>"#
);
icon_svg!(CLOSE, r#"<path d="M7 7l10 10M17 7L7 17"/>"#);
icon_svg!(
    BELL,
    r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/>"#
);
icon_svg!(
    BELL_OFF,
    r#"<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0"/><path d="M4 4l16 16"/>"#
);
icon_svg!(
    EXPAND,
    r#"<path d="M4.5 9.5v-5h5M19.5 9.5v-5h-5M4.5 14.5v5h5M19.5 14.5v5h-5"/>"#
);
icon_svg!(
    SHRINK,
    r#"<path d="M9.5 4.5v5h-5M14.5 4.5v5h5M9.5 19.5v-5h-5M14.5 19.5v-5h5"/>"#
);
icon_svg!(PLUS, r#"<path d="M12 5.5v13M5.5 12h13"/>"#);
icon_svg!(
    EXTERNAL,
    r#"<path d="M14 4.5h5.5V10M19.5 4.5L11 13M17.5 14v4.5a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V8.5A1.5 1.5 0 0 1 6 7h4.5"/>"#
);

/// An icon at `size` pixels, tinted `colour`.
pub fn icon<'a, M: 'a>(handle: &LazyLock<svg::Handle>, size: f32, colour: Color) -> Element<'a, M> {
    svg((**handle).clone())
        .width(size)
        .height(size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(colour),
        })
        .into()
}

/// The icon and colour for a file, chosen by its kind and extension.
pub fn file_icon(path: &Path) -> (&'static LazyLock<svg::Handle>, Color) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match FileKind::from_path(path) {
        FileKind::Model3d => (&CUBE, rgb(0x7c, 0x5c, 0xe0)),
        FileKind::Image => (&IMAGE, rgb(0x2e, 0x9e, 0x6b)),
        FileKind::Video => (&VIDEO, rgb(0xd9, 0x48, 0x5a)),
        FileKind::Audio => (&AUDIO, rgb(0x9b, 0x59, 0xd0)),
        FileKind::Pdf => (&DOC, rgb(0xd9, 0x3a, 0x35)),
        FileKind::Text => match ext.as_str() {
            "rs" | "py" | "js" | "ts" | "html" | "css" | "wgsl" => (&CODE, rgb(0xd9, 0x70, 0x1f)),
            "json" | "toml" | "yaml" | "yml" | "csv" => (&BRACES, rgb(0xb8, 0x8a, 0x12)),
            _ => (&DOC, rgb(0x3b, 0x7d, 0xd8)),
        },
        FileKind::Other => (&FILE, MUTED),
    }
}

// ---------------------------------------------------------------------------------------
// Widget styles

/// A flat row: no background until hovered; a soft rounded highlight when selected.
pub fn row_button(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match (selected, status) {
            (true, _) => Some(SELECTED),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(HOVER),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: TEXT,
            border: border::rounded(8),
            ..button::Style::default()
        }
    }
}

/// A small icon-only button, muted until hovered.
pub fn icon_button(theme: &Theme, status: button::Status) -> button::Style {
    row_button(false)(theme, status)
}

/// A pill tab: filled when active, plain muted text otherwise.
pub fn pill(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match (active, status) {
            (true, _) => Some(ACCENT),
            (false, button::Status::Hovered | button::Status::Pressed) => Some(HOVER),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { ON_ACCENT } else { MUTED },
            border: Border {
                color: if active { LINE } else { Color::TRANSPARENT },
                width: 1.5,
                radius: 999.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// A file tab above the main area: raised with a border when active.
pub fn file_tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, border_colour) = match (active, status) {
            (true, _) => (Some(EDITOR_BG), LINE),
            (false, button::Status::Hovered | button::Status::Pressed) => {
                (Some(HOVER), Color::TRANSPARENT)
            }
            _ => (None, Color::TRANSPARENT),
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { TEXT } else { MUTED },
            border: Border {
                color: border_colour,
                width: 1.5,
                radius: 10.0.into(),
            },
            shadow: if active {
                hard_shadow(2.0)
            } else {
                iced::Shadow::default()
            },
            ..button::Style::default()
        }
    }
}

pub fn filter_input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Background::Color(EDITOR_BG),
        border: Border {
            color: if focused { LINE } else { BORDER },
            width: 1.5,
            radius: 10.0.into(),
        },
        icon: MUTED,
        placeholder: FAINT,
        value: TEXT,
        selection: ACCENT,
    }
}

pub fn sidebar_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SIDEBAR_BG)),
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

/// A memory card's hint: a pale yellow note with an ink outline.
pub fn hint_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(USER_BUBBLE)),
        border: Border {
            color: LINE,
            width: 1.5,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

pub fn editor_panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        border: Border {
            color: LINE,
            width: 1.5,
            radius: 14.0.into(),
        },
        shadow: hard_shadow(3.0),
        ..container::Style::default()
    }
}

/// A solid block of colour, for the Activity bar segments and legend swatches.
pub fn swatch<'a, M: 'a>(
    colour: Color,
    width: Length,
    height: f32,
    radius: border::Radius,
) -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            border: Border {
                radius,
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// A one-pixel line in the given colour.
pub fn line<'a, M: 'a>(width: Length, height: Length, colour: Color) -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(width)
        .height(height)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(colour)),
            ..container::Style::default()
        })
        .into()
}

/// A small accent pill with a count, e.g. objects due for review on the Palace button.
/// Shows "99+" beyond 99.
pub fn count_badge<'a, M: 'a>(n: usize) -> Element<'a, M> {
    let label = if n > 99 {
        "99+".to_string()
    } else {
        n.to_string()
    };
    container(text(label).size(11).color(ON_ACCENT))
        .padding([0, 6])
        .style(|_: &Theme| container::Style {
            background: Some(Background::Color(ACCENT)),
            border: Border {
                color: LINE,
                width: 1.0,
                radius: 999.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// How wide `content` is, in logical pixels, on one line at `size` in `font`. Measured
/// with the same text engine that draws it, so it matches what is shown.
pub fn text_width(content: &str, size: f32, font: iced::Font) -> f32 {
    use iced::advanced::text::Paragraph as _;
    let paragraph =
        iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::text::Text {
            content,
            bounds: iced::Size::INFINITE,
            size: size.into(),
            line_height: text::LineHeight::default(),
            font,
            align_x: text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Auto,
            wrapping: text::Wrapping::None,
        });
    paragraph.min_width()
}

/// `content` shortened with "…" so that it is at most `max` wide by `width`, or unchanged
/// when it already fits. iced cannot end a line with an ellipsis itself, so one-line labels
/// that may not fit (the chat title) go through this instead of being clipped mid-letter.
/// It cuts at a word break when that keeps at least three quarters of what fits, and never
/// leaves a space or stray punctuation before the "…".
pub fn ellipsize(content: &str, max: f32, width: impl Fn(&str) -> f32) -> String {
    let content = content.trim();
    if width(content) <= max {
        return content.to_string();
    }
    let ends: Vec<usize> = content
        .char_indices()
        .map(|(i, c)| i + c.len_utf8())
        .collect();
    let shortened = |end: usize| {
        let kept = content[..end].trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | ';' | ':' | '.' | '-' | '–' | '—')
        });
        format!("{kept}…")
    };
    // The most characters that still fit with the "…" (fitting grows with length).
    let (mut lo, mut hi) = (0, ends.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&shortened(ends[mid - 1])) <= max {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        return "…".to_string();
    }
    let end = ends[lo - 1];
    let cut_inside_word = content[end..]
        .chars()
        .next()
        .is_some_and(|c| !c.is_whitespace());
    if cut_inside_word {
        if let Some(space) = content[..end].rfind(char::is_whitespace) {
            if content[..space].chars().count() * 4 >= lo * 3 {
                return shortened(space);
            }
        }
    }
    shortened(end)
}

/// The box behind a hover tooltip.
pub fn tooltip_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(TEXT)),
        text_color: Some(ACCENT),
        border: border::rounded(8),
        ..container::Style::default()
    }
}

/// A pale wash of the accent behind the learner's own messages.
pub const USER_BUBBLE: Color = rgb(0xfb, 0xfd, 0xb8);

/// A bordered chip that stays pressed while `active` (the chat's 3D and Chats buttons).
pub fn toggle_chip(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = chip(theme, status);
        if active {
            style.background = Some(Background::Color(ACCENT));
            style.text_color = ON_ACCENT;
        }
        style
    }
}

/// An outlined chip, used for suggested questions.
pub fn chip(_: &Theme, status: button::Status) -> button::Style {
    let (bg, shadow) = match status {
        button::Status::Hovered => (ACCENT, hard_shadow(2.0)),
        button::Status::Pressed => (ACCENT, iced::Shadow::default()),
        button::Status::Disabled => (EDITOR_BG, iced::Shadow::default()),
        button::Status::Active => (EDITOR_BG, hard_shadow(2.0)),
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: if matches!(status, button::Status::Disabled) {
            FAINT
        } else {
            TEXT
        },
        border: Border {
            color: if matches!(status, button::Status::Disabled) {
                BORDER
            } else {
                LINE
            },
            width: 1.5,
            radius: 999.0.into(),
        },
        shadow,
        ..button::Style::default()
    }
}

/// One of a set of answers the learner can still change (the questions before a lesson):
/// a chip that stays filled with the accent while it is the chosen one.
pub fn choice(chosen: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = chip(theme, status);
        if chosen {
            style.background = Some(Background::Color(ACCENT));
            style.text_color = ON_ACCENT;
        }
        style
    }
}

/// A slider: an ink rail (filled part black, the rest a quiet line) and a yellow handle
/// with a black outline that grows when hovered or dragged.
pub fn slider(_: &Theme, status: iced::widget::slider::Status) -> iced::widget::slider::Style {
    use iced::widget::slider;
    let radius = match status {
        slider::Status::Active => 7.0,
        slider::Status::Hovered | slider::Status::Dragged => 8.5,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (Background::Color(LINE), Background::Color(BORDER)),
            width: 3.0,
            border: border::rounded(2),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: Background::Color(ACCENT),
            border_width: 1.5,
            border_color: LINE,
        },
    }
}

/// A filled primary button (send, Save, Start…): `fill` with a black outline and a hard
/// shadow that sinks in when pressed. Text on it should be [`on`] of the fill.
pub fn round(fill: Color, enabled: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let mut c = fill;
        let mut outline = LINE;
        let shadow = match status {
            _ if !enabled => {
                c.a = 0.4;
                outline = Color { a: 0.3, ..LINE };
                iced::Shadow::default()
            }
            button::Status::Pressed => iced::Shadow::default(),
            button::Status::Hovered => hard_shadow(3.0),
            _ => hard_shadow(2.0),
        };
        button::Style {
            background: Some(Background::Color(c)),
            text_color: on(fill),
            border: Border {
                color: outline,
                width: 1.5,
                radius: 999.0.into(),
            },
            shadow,
            ..button::Style::default()
        }
    }
}

/// Black or white, whichever reads on `fill`.
pub fn on(fill: Color) -> Color {
    let luma = 0.299 * fill.r + 0.587 * fill.g + 0.114 * fill.b;
    if luma > 0.55 {
        ON_ACCENT
    } else {
        Color::WHITE
    }
}

/// The composer box: white, a black outline and a hard shadow.
pub fn composer_box(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(EDITOR_BG)),
        border: Border {
            color: LINE,
            width: 1.5,
            radius: 20.0.into(),
        },
        shadow: hard_shadow(4.0),
        ..container::Style::default()
    }
}

/// A borderless picker (depth and model) inside the composer.
pub fn quiet_pick(
    _: &Theme,
    status: iced::widget::pick_list::Status,
) -> iced::widget::pick_list::Style {
    let hovered = !matches!(status, iced::widget::pick_list::Status::Active);
    iced::widget::pick_list::Style {
        text_color: MUTED,
        placeholder_color: FAINT,
        handle_color: FAINT,
        background: Background::Color(if hovered { HOVER } else { Color::TRANSPARENT }),
        border: border::rounded(8),
    }
}

/// The drop-down list of a [`quiet_pick`]: a white outlined card.
pub fn quiet_menu(_: &Theme) -> iced::overlay::menu::Style {
    iced::overlay::menu::Style {
        background: Background::Color(Color::WHITE),
        border: Border {
            color: LINE,
            width: 1.5,
            radius: 12.0.into(),
        },
        text_color: TEXT,
        selected_text_color: ON_ACCENT,
        selected_background: Background::Color(SELECTED),
        shadow: hard_shadow(3.0),
    }
}

#[cfg(test)]
mod tests {
    use super::ellipsize;

    /// Every character is 10 px wide, so `max` reads as a character count times ten.
    fn width(s: &str) -> f32 {
        s.chars().count() as f32 * 10.0
    }

    #[test]
    fn short_titles_are_left_alone() {
        assert_eq!(ellipsize("Engines", 200.0, width), "Engines");
        assert_eq!(ellipsize("  Engines ", 70.0, width), "Engines");
    }

    #[test]
    fn long_titles_end_with_an_ellipsis_at_a_word_break() {
        let title = "why does the camshaft turn at half the speed";
        let short = ellipsize(title, 230.0, width);
        assert_eq!(short, "why does the camshaft…");
        assert!(width(&short) <= 230.0);
        // The last word break would drop over a quarter of what fits, so cut mid-word.
        assert_eq!(ellipsize(title, 200.0, width), "why does the camsha…");
        // Cutting mid-word only when a word break would throw away too much.
        assert_eq!(
            ellipsize("Turbochargerwastegatecontrol", 120.0, width),
            "Turbocharge…"
        );
        assert_eq!(
            ellipsize("a Turbochargerwastegate", 120.0, width),
            "a Turbochar…"
        );
    }

    #[test]
    fn no_space_or_punctuation_before_the_ellipsis() {
        assert_eq!(
            ellipsize("Valves, cams and springs", 100.0, width),
            "Valves…"
        );
        assert_eq!(ellipsize("Cams — how they work", 80.0, width), "Cams…");
    }

    #[test]
    fn too_narrow_for_any_text_leaves_just_the_ellipsis() {
        assert_eq!(ellipsize("Camshaft", 15.0, width), "…");
        assert_eq!(ellipsize("Camshaft", 0.0, width), "…");
    }

    #[test]
    fn handles_text_beyond_ascii() {
        let short = ellipsize("Über die Nockenwelle und ihre Drehzahl", 150.0, width);
        assert!(short.ends_with('…'));
        assert!(width(&short) <= 150.0);
    }
}
