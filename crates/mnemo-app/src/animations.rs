//! Small teaching animations shown inside chat replies.
//!
//! A reply asks for one with a fenced block:
//!
//! ````text
//! ```animation
//! four-stroke
//! ```
//! ````
//!
//! Each animation is a 2D diagram drawn with iced's `canvas` (vector paths, no images), so
//! it stays sharp at any size and costs nothing to ship. They loop slowly, with a caption
//! under the drawing that says what is happening at that moment, and can be paused or
//! restarted. The engine numbers match the demo engine (firing order 1-3-4-2, cams at half
//! crank speed, the same stroke colours as the run panel).

use std::f32::consts::PI;

use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::{Color, Font, Pixels, Point, Rectangle, Renderer, Size, Theme};

use crate::stroke::Stroke as EngineStroke;

/// Size of the drawing space every animation is designed in; it is scaled to fit.
const W: f32 = 320.0;
const H: f32 = 200.0;

/// Firing angles of the demo engine (crank degrees at which each cylinder fires).
const FIRE_DEG: [f32; 4] = [0.0, 540.0, 180.0, 360.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Animation {
    /// One cylinder going through intake, compression, power and exhaust.
    FourStroke,
    /// How a crank and connecting rod turn up-and-down into rotation.
    SliderCrank,
    /// A cam lobe opening a valve against its spring.
    CamValve,
    /// Four cylinders firing in the order 1-3-4-2.
    FiringOrder,
    /// The timing chain: the cam sprocket turns at half crank speed.
    TimingChain,
}

impl Animation {
    pub const ALL: [Animation; 5] = [
        Animation::FourStroke,
        Animation::SliderCrank,
        Animation::CamValve,
        Animation::FiringOrder,
        Animation::TimingChain,
    ];

    /// The name used in an ```` ```animation ```` block.
    pub fn name(self) -> &'static str {
        match self {
            Animation::FourStroke => "four-stroke",
            Animation::SliderCrank => "slider-crank",
            Animation::CamValve => "cam-valve",
            Animation::FiringOrder => "firing-order",
            Animation::TimingChain => "timing-chain",
        }
    }

    pub fn from_name(name: &str) -> Option<Animation> {
        let n = name.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        Animation::ALL.into_iter().find(|a| a.name() == n)
    }

    pub fn title(self) -> &'static str {
        match self {
            Animation::FourStroke => "The four-stroke cycle",
            Animation::SliderCrank => "Crank and connecting rod",
            Animation::CamValve => "How a cam opens a valve",
            Animation::FiringOrder => "Firing order 1-3-4-2",
            Animation::TimingChain => "Timing chain: cams at half speed",
        }
    }

    /// What the animation teaches, in one line (for the AI's list of animations).
    pub fn summary(self) -> &'static str {
        match self {
            Animation::FourStroke => {
                "one cylinder through intake, compression, power and exhaust, with valves, \
                 spark and gas"
            }
            Animation::SliderCrank => {
                "a crank and connecting rod turning rotation into the piston's up-and-down \
                 motion, with a graph of piston height against crank angle"
            }
            Animation::CamValve => {
                "a turning cam lobe pressing a bucket and valve open against its spring, with \
                 a graph of valve lift"
            }
            Animation::FiringOrder => {
                "four cylinders firing in the order 1-3-4-2, each coloured by its stroke"
            }
            Animation::TimingChain => {
                "the timing chain turning the camshaft sprocket at half crank speed"
            }
        }
    }

    /// Seconds per loop.
    pub fn period(self) -> f32 {
        match self {
            Animation::FourStroke => 8.0,
            Animation::SliderCrank => 4.0,
            Animation::CamValve => 4.0,
            Animation::FiringOrder => 8.0,
            Animation::TimingChain => 8.0,
        }
    }

    /// Where in its loop the animation is, 0..1.
    fn phase(self, t: f32) -> f32 {
        (t / self.period()).rem_euclid(1.0)
    }

    /// What is happening at time `t`, in one or two sentences.
    pub fn caption(self, t: f32) -> String {
        let u = self.phase(t);
        match self {
            Animation::FourStroke => {
                let a = u * 720.0;
                match stroke_of(a) {
                    EngineStroke::Intake => "Intake: the piston moves down and the open intake \
                        valve lets fresh air and fuel in."
                        .into(),
                    EngineStroke::Compression => "Compression: both valves are shut, and the \
                        rising piston squeezes the mixture to about a tenth of its volume."
                        .into(),
                    EngineStroke::Power => "Power: the spark lights the mixture, and the hot gas \
                        pushes the piston down and turns the crank. Only this stroke makes power."
                        .into(),
                    EngineStroke::Exhaust => "Exhaust: the exhaust valve opens and the rising \
                        piston pushes the burnt gas out. Then the cycle starts again."
                        .into(),
                }
            }
            Animation::SliderCrank => {
                let a = u * 360.0;
                if !(15.0..345.0).contains(&a) {
                    "Top dead centre: the crank pin points straight up, the piston stops for an \
                     instant and turns round."
                        .into()
                } else if (165.0..195.0).contains(&a) {
                    "Bottom dead centre: the crank pin points straight down and the piston is as \
                     low as it goes."
                        .into()
                } else if a < 180.0 {
                    "Going down: the crank pin swings round and the rod pulls the piston down. \
                     It moves fastest well before halfway, because the rod tilts."
                        .into()
                } else {
                    "Going up: the rod pushes the piston back up. One crank turn is one trip \
                     down and back: the stroke is twice the crank's throw."
                        .into()
                }
            }
            Animation::CamValve => {
                let lift = cam_lift(u * 360.0);
                if lift > 0.02 {
                    format!(
                        "The lobe presses the bucket down and opens the valve ({:.0}% open). \
                         The spring is squeezed and will close it again.",
                        lift * 100.0
                    )
                } else {
                    "Base circle: the valve is shut and the spring holds it on its seat. The cam \
                     turns at half crank speed, so each valve opens once every two crank turns."
                        .into()
                }
            }
            Animation::FiringOrder => {
                let a = u * 720.0;
                let firing = (0..4)
                    .find(|&c| (a - FIRE_DEG[c]).rem_euclid(720.0) < 180.0)
                    .unwrap_or(0);
                format!(
                    "Cylinder {} is on its power stroke. One cylinder fires every half turn, in \
                     the order 1-3-4-2, so one is always pushing. Pistons 1 and 4 move together, \
                     as do 2 and 3.",
                    firing + 1
                )
            }
            Animation::TimingChain => {
                let crank_turns = u * 4.0;
                format!(
                    "Crank: {:.1} turns · camshaft: {:.2} turns. The cam sprocket has twice the \
                     teeth of the crank sprocket, so it turns once for every two crank turns.",
                    crank_turns,
                    crank_turns / 2.0
                )
            }
        }
    }

    /// The canvas program that draws this animation at time `t` (seconds).
    pub fn diagram(self, t: f32) -> Diagram {
        Diagram { anim: self, t }
    }
}

/// Instructions for an AI model on how to put an animation in a reply, listing every
/// animation. Goes in the system prompt so the model can pick one that fits the question.
pub fn prompt_catalog() -> String {
    let mut out = String::from(
        "You can show a short looping animation inside your reply to make a mechanism easier \
         to understand. Put a fenced block on its own lines, with the language `animation` and \
         one name inside:\n\n```animation\nfour-stroke\n```\n\n\
         Use at most two per reply, only where they fit the question, and explain in your text \
         what to watch for. Available animations:\n",
    );
    for a in Animation::ALL {
        out.push_str(&format!("- `{}`: {}.\n", a.name(), a.summary()));
    }
    out
}

/// A piece of a reply: Markdown text, or an animation asked for by a fenced block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment<'a> {
    Text(&'a str),
    Animation(Animation),
}

/// Splits reply text at its ```` ```animation ```` blocks. A block still streaming in (no
/// closing fence yet) is held back rather than shown as raw text, and a block naming an
/// animation that doesn't exist is dropped.
pub fn split(reply: &str) -> Vec<Segment<'_>> {
    const OPEN: &str = "```animation";
    let mut out = Vec::new();
    let mut rest = reply;
    loop {
        let Some(start) = find_fence(rest, OPEN) else {
            if !rest.trim().is_empty() {
                out.push(Segment::Text(rest));
            }
            return out;
        };
        let before = &rest[..start];
        if !before.trim().is_empty() {
            out.push(Segment::Text(before));
        }
        let body_start = start + OPEN.len();
        let Some(close) = rest.get(body_start..).and_then(|b| b.find("```")) else {
            // Still streaming: hide the half-written block.
            return out;
        };
        let name = &rest[body_start..body_start + close];
        if let Some(a) = Animation::from_name(name) {
            out.push(Segment::Animation(a));
        }
        rest = &rest[body_start + close + 3..];
    }
}

/// Where a fence starts at the beginning of a line, if anywhere.
pub fn find_fence(s: &str, fence: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = s[from..].find(fence) {
        let at = from + i;
        if at == 0 || s[..at].ends_with('\n') {
            return Some(at);
        }
        from = at + fence.len();
    }
    // A reply may end in a partial "```anim…" while streaming; hide that too.
    let tail = s.rsplit('\n').next().unwrap_or("");
    if !tail.is_empty() && fence.starts_with(tail.trim_end()) && tail.len() > 3 {
        return Some(s.len() - tail.len());
    }
    None
}

/// Picks up to two animations that fit a question, for replies that teach a mechanism.
pub fn for_question(question: &str) -> Vec<Animation> {
    let q = question.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| q.contains(w));
    let mut out = Vec::new();
    let rules: [(&[&str], Animation); 4] = [
        (
            &["piston", "crank", "rod", "stroke"],
            Animation::SliderCrank,
        ),
        (&["valve", "cam", "head"], Animation::CamValve),
        (
            &["firing", "order", "cylinders", "inline", "four-cylinder"],
            Animation::FiringOrder,
        ),
        (
            &["chain", "timing", "belt", "sprocket"],
            Animation::TimingChain,
        ),
    ];
    if has(&[
        "how does",
        "how do",
        "work",
        "engine",
        "cycle",
        "animation",
        "four-stroke",
    ]) {
        out.push(Animation::FourStroke);
    }
    for (words, a) in rules {
        if out.len() < 2 && has(words) && !out.contains(&a) {
            out.push(a);
        }
    }
    out
}

/// The stroke of a single cylinder at crank angle `a`, counted from the start of intake.
fn stroke_of(a: f32) -> EngineStroke {
    match a.rem_euclid(720.0) {
        a if a < 180.0 => EngineStroke::Intake,
        a if a < 360.0 => EngineStroke::Compression,
        a if a < 540.0 => EngineStroke::Power,
        _ => EngineStroke::Exhaust,
    }
}

/// Distance from the crank centre to the wrist pin, for crank angle `deg` (0 = top).
fn slider(deg: f32, r: f32, l: f32) -> f32 {
    let th = deg.to_radians();
    r * th.cos() + (l * l - (r * th.sin()).powi(2)).sqrt()
}

/// A smooth 0..1 bump centred on `centre` (degrees), `half` degrees either side, repeating
/// every `cycle` degrees.
fn bump(a: f32, centre: f32, half: f32, cycle: f32) -> f32 {
    let d = (a - centre + cycle / 2.0).rem_euclid(cycle) - cycle / 2.0;
    if d.abs() >= half {
        0.0
    } else {
        (d / half * PI / 2.0).cos().powi(2)
    }
}

/// Cam lift 0..1 when the cam has turned `deg` degrees (lobe pointing down at 180°).
fn cam_lift(deg: f32) -> f32 {
    bump(deg, 180.0, 70.0, 360.0)
}

fn rgb(c: [f32; 3]) -> Color {
    Color::from_rgb(c[0], c[1], c[2])
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

const INK: Color = Color::from_rgb(0.12, 0.12, 0.11);
const MUTED: Color = Color::from_rgb(0.45, 0.45, 0.42);
const METAL: Color = Color::from_rgb(0.62, 0.63, 0.66);
const DARK_METAL: Color = Color::from_rgb(0.33, 0.34, 0.37);
const CASTING: Color = Color::from_rgb(0.84, 0.84, 0.82);
const SPARK: Color = Color::from_rgb(1.0, 0.82, 0.2);

/// How a path is painted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Paint {
    Fill,
    /// An outline `width` design units wide, optionally dashed (4 on, 4 off).
    Stroke {
        width: f32,
        dashed: bool,
    },
}

/// A shape's outline, in design units (the 320 × 200 box, y down).
#[derive(Debug, Clone, PartialEq)]
pub enum Geom {
    Poly {
        pts: Vec<(f32, f32)>,
        closed: bool,
    },
    Circle {
        c: (f32, f32),
        r: f32,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    },
}

/// One drawing instruction. An animation frame is a list of these, drawn in order, so the
/// same frame can go to the app's canvas, to an SVG or PNG file, or into a test.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Path {
        geom: Geom,
        paint: Paint,
        color: Color,
    },
    /// Text centred vertically on `at`; centred horizontally too, or starting at `at`.
    Text {
        at: (f32, f32),
        text: String,
        size: f32,
        color: Color,
        centred: bool,
    },
}

impl Shape {
    /// Every point that defines the shape (text gives only its anchor).
    pub fn points(&self) -> Vec<(f32, f32)> {
        match self {
            Shape::Path {
                geom: Geom::Poly { pts, .. },
                ..
            } => pts.clone(),
            Shape::Path {
                geom: Geom::Circle { c, r },
                ..
            } => {
                vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 + r)]
            }
            Shape::Path {
                geom: Geom::Rect { x, y, w, h, .. },
                ..
            } => {
                vec![(*x, *y), (x + w, y + h)]
            }
            Shape::Text { at, .. } => vec![*at],
        }
    }
}

/// The size of the design box every animation is drawn in.
pub const DESIGN_SIZE: (f32, f32) = (W, H);

/// Draws `anim` as it looks `t` seconds into its loop.
pub fn draw(anim: Animation, t: f32) -> Vec<Shape> {
    let mut pen = Pen::default();
    let u = anim.phase(t);
    match anim {
        Animation::FourStroke => four_stroke(&mut pen, u * 720.0, t),
        Animation::SliderCrank => slider_crank(&mut pen, u * 360.0),
        Animation::CamValve => cam_valve(&mut pen, u * 360.0),
        Animation::FiringOrder => firing_order(&mut pen, u * 720.0),
        Animation::TimingChain => timing_chain(&mut pen, u * 4.0 * 2.0 * PI),
    }
    pen.shapes
}

fn svg_colour(c: Color) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "rgb({},{},{})\" opacity=\"{:.3}",
        b(c.r),
        b(c.g),
        b(c.b),
        c.a
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The shapes as SVG elements in design units (no `<svg>` wrapper), for [`to_svg`] or for
/// placing several frames on one sheet.
pub fn svg_elements(shapes: &[Shape]) -> String {
    let mut out = String::new();
    for shape in shapes {
        match shape {
            Shape::Path { geom, paint, color } => {
                let paint = match paint {
                    Paint::Fill => format!("fill=\"{}\"", svg_colour(*color)),
                    Paint::Stroke { width, dashed } => format!(
                        "fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\" \
                         stroke-width=\"{width}\"{} stroke=\"{}\"",
                        if *dashed {
                            " stroke-dasharray=\"4 4\""
                        } else {
                            ""
                        },
                        svg_colour(*color)
                    ),
                };
                let el = match geom {
                    Geom::Poly { pts, closed } => {
                        let d: Vec<String> =
                            pts.iter().map(|(x, y)| format!("{x:.2},{y:.2}")).collect();
                        let tag = if *closed { "polygon" } else { "polyline" };
                        format!("<{tag} points=\"{}\" {paint}/>", d.join(" "))
                    }
                    Geom::Circle { c, r } => {
                        format!(
                            "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{r:.2}\" {paint}/>",
                            c.0, c.1
                        )
                    }
                    Geom::Rect { x, y, w, h, radius } => format!(
                        "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{:.2}\" height=\"{:.2}\" \
                         rx=\"{radius:.2}\" {paint}/>",
                        w.max(0.0),
                        h.max(0.0)
                    ),
                };
                out.push_str(&el);
            }
            Shape::Text {
                at,
                text,
                size,
                color,
                centred,
            } => {
                out.push_str(&format!(
                    "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"sans-serif\" font-size=\"{size}\" \
                     dominant-baseline=\"central\" text-anchor=\"{}\" fill=\"{}\">{}</text>",
                    at.0,
                    at.1,
                    if *centred { "middle" } else { "start" },
                    svg_colour(*color),
                    xml_escape(text)
                ));
            }
        }
        out.push('\n');
    }
    out
}

/// One frame as a standalone SVG document, `scale` pixels per design unit, on white.
pub fn to_svg(shapes: &[Shape], scale: f32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {W} {H}\">\n\
         <rect width=\"{W}\" height=\"{H}\" fill=\"white\"/>\n{}</svg>\n",
        W * scale,
        H * scale,
        svg_elements(shapes)
    )
}

/// Records drawing calls as [`Shape`]s, in design units.
#[derive(Default)]
struct Pen {
    shapes: Vec<Shape>,
}

impl Pen {
    fn path(&mut self, geom: Geom, paint: Paint, color: Color) {
        self.shapes.push(Shape::Path { geom, paint, color });
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) {
        self.stroke_poly(&[a, b], w, c, false);
    }
    fn dashed(&mut self, a: (f32, f32), b: (f32, f32), c: Color) {
        let geom = Geom::Poly {
            pts: vec![a, b],
            closed: false,
        };
        self.path(
            geom,
            Paint::Stroke {
                width: 1.0,
                dashed: true,
            },
            c,
        );
    }
    fn fill_poly(&mut self, pts: &[(f32, f32)], c: Color) {
        let geom = Geom::Poly {
            pts: pts.to_vec(),
            closed: true,
        };
        self.path(geom, Paint::Fill, c);
    }
    fn stroke_poly(&mut self, pts: &[(f32, f32)], w: f32, c: Color, close: bool) {
        let geom = Geom::Poly {
            pts: pts.to_vec(),
            closed: close,
        };
        self.path(
            geom,
            Paint::Stroke {
                width: w,
                dashed: false,
            },
            c,
        );
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.rrect(x, y, w, h, 0.0, c);
    }
    fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color) {
        self.path(
            Geom::Rect {
                x,
                y,
                w,
                h,
                radius: r,
            },
            Paint::Fill,
            c,
        );
    }
    fn outline_rect(&mut self, x: f32, y: f32, w: f32, h: f32, lw: f32, c: Color) {
        let geom = Geom::Rect {
            x,
            y,
            w,
            h,
            radius: 0.0,
        };
        self.path(
            geom,
            Paint::Stroke {
                width: lw,
                dashed: false,
            },
            c,
        );
    }
    fn disc(&mut self, x: f32, y: f32, r: f32, c: Color) {
        self.path(Geom::Circle { c: (x, y), r }, Paint::Fill, c);
    }
    fn ring(&mut self, x: f32, y: f32, r: f32, w: f32, c: Color) {
        let paint = Paint::Stroke {
            width: w,
            dashed: false,
        };
        self.path(Geom::Circle { c: (x, y), r }, paint, c);
    }
    fn text(&mut self, x: f32, y: f32, s: &str, size: f32, c: Color, centred: bool) {
        self.shapes.push(Shape::Text {
            at: (x, y),
            text: s.to_string(),
            size,
            color: c,
            centred,
        });
    }
    /// A small star burst (the spark or a firing flash).
    fn burst(&mut self, x: f32, y: f32, r: f32, c: Color) {
        let pts: Vec<(f32, f32)> = (0..16)
            .map(|i| {
                let a = i as f32 * PI / 8.0;
                let rr = if i % 2 == 0 { r } else { r * 0.4 };
                (x + rr * a.cos(), y + rr * a.sin())
            })
            .collect();
        self.fill_poly(&pts, c);
    }
    /// A gear or sprocket, rotated `rot` radians anticlockwise.
    fn gear(&mut self, cx: f32, cy: f32, r: f32, teeth: usize, rot: f32, c: Color) {
        let n = teeth * 2;
        let pts: Vec<(f32, f32)> = (0..n)
            .map(|i| {
                let a = rot + i as f32 * 2.0 * PI / n as f32;
                let rr = if i % 2 == 0 { r + 2.2 } else { r - 0.8 };
                (cx + rr * a.cos(), cy - rr * a.sin())
            })
            .collect();
        self.fill_poly(&pts, c);
    }
}

/// The canvas program for one animation at one moment: draws [`draw`]'s shapes scaled to
/// fit and centred.
pub struct Diagram {
    anim: Animation,
    t: f32,
}

impl<Message> canvas::Program<Message> for Diagram {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let s = (bounds.width / W).min(bounds.height / H);
        let (ox, oy) = ((bounds.width - W * s) / 2.0, (bounds.height - H * s) / 2.0);
        let pt = |(x, y): (f32, f32)| Point::new(ox + x * s, oy + y * s);
        for shape in draw(self.anim, self.t) {
            match shape {
                Shape::Path { geom, paint, color } => {
                    let path = match geom {
                        Geom::Poly { pts, closed } => Path::new(|b| {
                            for (i, &p) in pts.iter().enumerate() {
                                if i == 0 {
                                    b.move_to(pt(p));
                                } else {
                                    b.line_to(pt(p));
                                }
                            }
                            if closed {
                                b.close();
                            }
                        }),
                        Geom::Circle { c, r } => Path::circle(pt(c), r * s),
                        Geom::Rect { x, y, w, h, radius } => Path::rounded_rectangle(
                            pt((x, y)),
                            Size::new(w * s, h * s),
                            (radius * s).into(),
                        ),
                    };
                    match paint {
                        Paint::Fill => frame.fill(&path, color),
                        Paint::Stroke { width, dashed } => {
                            let mut st = Stroke::default()
                                .with_width((width * s).max(1.0))
                                .with_color(color)
                                .with_line_cap(canvas::LineCap::Round)
                                .with_line_join(canvas::LineJoin::Round);
                            if dashed {
                                st.line_dash = LineDash {
                                    segments: &[4.0, 4.0],
                                    offset: 0,
                                };
                            }
                            frame.stroke(&path, st);
                        }
                    }
                }
                Shape::Text {
                    at,
                    text,
                    size,
                    color,
                    centred,
                } => frame.fill_text(Text {
                    content: text,
                    position: pt(at),
                    color,
                    size: Pixels((size * s).max(9.0)),
                    font: Font::DEFAULT,
                    align_x: if centred {
                        iced::widget::text::Alignment::Center
                    } else {
                        iced::widget::text::Alignment::Left
                    },
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                }),
            }
        }
        vec![frame.into_geometry()]
    }
}

// ---- four-stroke --------------------------------------------------------------------------

fn four_stroke(p: &mut Pen, a: f32, t: f32) {
    let (cx, cy, r, l) = (110.0, 168.0, 21.0, 62.0);
    let wrist = cy - slider(a, r, l);
    let piston_top = wrist - 11.0;
    let (bore_l, bore_r) = (80.0, 140.0);
    let deck = 40.0;
    let stroke = stroke_of(a);
    let colour = rgb(stroke.colour());

    // Gas in the cylinder, coloured by stroke; denser as it is squeezed, fading as it expands.
    let gas_alpha = match stroke {
        EngineStroke::Intake => 0.22,
        EngineStroke::Compression => 0.2 + 0.35 * ((a - 180.0) / 180.0),
        EngineStroke::Power => 0.75 - 0.45 * ((a - 360.0) / 180.0),
        EngineStroke::Exhaust => 0.35 - 0.2 * ((a - 540.0) / 180.0),
    };
    p.rect(
        bore_l,
        deck,
        bore_r - bore_l,
        piston_top - deck,
        alpha(colour, gas_alpha),
    );

    // Ports: intake on the left, exhaust on the right.
    let intake_lift = bump(a, 90.0, 115.0, 720.0) * 8.0;
    let exhaust_lift = bump(a, 630.0, 115.0, 720.0) * 8.0;
    p.line(
        (92.0, 34.0),
        (64.0, 10.0),
        11.0,
        alpha(rgb(EngineStroke::Intake.colour()), 0.35),
    );
    p.line(
        (128.0, 34.0),
        (156.0, 10.0),
        11.0,
        alpha(rgb(EngineStroke::Exhaust.colour()), 0.35),
    );
    // Flow along the ports while each valve is open.
    for k in 0..4 {
        let v = (t * 0.9 + k as f32 / 4.0).rem_euclid(1.0);
        if intake_lift > 1.5 {
            let (x, y) = (64.0 + (92.0 - 64.0) * v, 10.0 + (40.0 - 10.0) * v);
            p.disc(x, y + v * 6.0, 2.0, rgb(EngineStroke::Intake.colour()));
        }
        if exhaust_lift > 1.5 {
            let (x, y) = (128.0 + (156.0 - 128.0) * v, 40.0 - (40.0 - 10.0) * v);
            p.disc(x, y, 2.0, rgb(EngineStroke::Exhaust.colour()));
        }
    }

    // Cylinder head (with the two port holes cut by drawing the valves over it).
    p.fill_poly(
        &[
            (58.0, 22.0),
            (162.0, 22.0),
            (162.0, deck),
            (bore_r, deck),
            (bore_r, deck - 2.0),
            (bore_l, deck - 2.0),
            (bore_l, deck),
            (58.0, deck),
        ],
        alpha(CASTING, 0.9),
    );
    p.stroke_poly(
        &[(58.0, 22.0), (162.0, 22.0), (162.0, deck), (58.0, deck)],
        1.0,
        MUTED,
        true,
    );
    // Valves: stem and head, moving down into the cylinder as they open.
    for (x, lift) in [(92.0, intake_lift), (128.0, exhaust_lift)] {
        p.line((x, 6.0 + lift), (x, deck - 2.0 + lift), 2.2, DARK_METAL);
        p.fill_poly(
            &[
                (x - 9.0, deck + lift),
                (x + 9.0, deck + lift),
                (x + 3.0, deck - 4.0 + lift),
                (x - 3.0, deck - 4.0 + lift),
            ],
            DARK_METAL,
        );
    }
    // Spark plug, sparking at the top of compression.
    p.rect(107.0, 12.0, 6.0, deck - 13.0, CASTING);
    p.outline_rect(107.0, 12.0, 6.0, deck - 13.0, 0.8, MUTED);
    p.line((110.0, deck - 1.0), (110.0, deck + 2.0), 1.4, DARK_METAL);
    if bump(a, 360.0, 14.0, 720.0) > 0.0 {
        p.burst(110.0, deck + 5.0, 9.0, SPARK);
    }

    // Cylinder walls.
    p.rect(bore_l - 5.0, deck, 5.0, 108.0, alpha(CASTING, 0.9));
    p.rect(bore_r, deck, 5.0, 108.0, alpha(CASTING, 0.9));

    // Piston with ring grooves, rod and crank.
    p.rrect(
        bore_l + 1.0,
        piston_top,
        bore_r - bore_l - 2.0,
        24.0,
        2.0,
        METAL,
    );
    for k in 0..3 {
        let y = piston_top + 3.5 + k as f32 * 3.2;
        p.line((bore_l + 1.5, y), (bore_r - 1.5, y), 0.8, DARK_METAL);
    }
    let th = a.to_radians();
    let pin = (cx + r * th.sin(), cy - r * th.cos());
    p.disc(cx, cy, 27.0, alpha(DARK_METAL, 0.18));
    p.ring(cx, cy, 27.0, 1.0, alpha(MUTED, 0.6));
    p.line(pin, (cx, wrist), 7.0, DARK_METAL);
    p.disc(cx, wrist, 3.0, CASTING);
    p.line((cx, cy), pin, 9.0, MUTED);
    p.disc(pin.0, pin.1, 4.0, CASTING);
    p.disc(cx, cy, 4.5, DARK_METAL);

    // The four strokes on the right, the current one highlighted.
    let names = [
        (EngineStroke::Intake, "Intake", "piston down, intake open"),
        (
            EngineStroke::Compression,
            "Compression",
            "piston up, valves shut",
        ),
        (EngineStroke::Power, "Power", "spark, piston pushed down"),
        (EngineStroke::Exhaust, "Exhaust", "piston up, exhaust open"),
    ];
    for (i, (st, name, what)) in names.iter().enumerate() {
        let y = 22.0 + i as f32 * 42.0;
        let on = *st == stroke;
        let c = rgb(st.colour());
        p.rrect(
            182.0,
            y,
            132.0,
            36.0,
            6.0,
            alpha(c, if on { 0.22 } else { 0.06 }),
        );
        p.disc(194.0, y + 11.0, 4.0, c);
        p.text(
            203.0,
            y + 11.0,
            name,
            12.0,
            if on { INK } else { MUTED },
            false,
        );
        p.text(190.0, y + 26.0, what, 9.5, MUTED, false);
    }
}

// ---- slider-crank -------------------------------------------------------------------------

fn slider_crank(p: &mut Pen, a: f32) {
    let (cx, cy, r, l) = (80.0, 150.0, 26.0, 70.0);
    let wrist = cy - slider(a, r, l);
    let th = a.to_radians();
    let pin = (cx + r * th.sin(), cy - r * th.cos());

    // Guide (cylinder walls) and piston.
    p.rect(50.0, 18.0, 4.0, 100.0, CASTING);
    p.rect(106.0, 18.0, 4.0, 100.0, CASTING);
    p.rrect(55.0, wrist - 14.0, 50.0, 24.0, 2.0, METAL);
    // Crank circle, the angle swept, rod and crank arm.
    p.ring(cx, cy, r, 1.0, alpha(MUTED, 0.5));
    p.dashed((cx, cy - r - 8.0), (cx, cy + r + 8.0), alpha(MUTED, 0.6));
    p.line(pin, (cx, wrist), 6.0, DARK_METAL);
    p.disc(cx, wrist, 3.0, CASTING);
    p.line((cx, cy), pin, 8.0, MUTED);
    p.disc(pin.0, pin.1, 3.5, CASTING);
    p.disc(cx, cy, 4.0, DARK_METAL);
    p.text(
        cx,
        cy + r + 14.0,
        &format!("crank {a:.0}°"),
        10.0,
        MUTED,
        true,
    );

    // Plot of piston height against crank angle, with a dot at the current angle.
    let (x0, x1, top, bottom) = (150.0, 310.0, 30.0, 150.0);
    let (hi, lo) = (r + l, l - r);
    let y_of = |h: f32| bottom - (h - lo) / (hi - lo) * (bottom - top);
    p.line((x0, bottom), (x1, bottom), 1.0, alpha(MUTED, 0.5));
    p.line((x0, top - 6.0), (x0, bottom), 1.0, alpha(MUTED, 0.5));
    let curve: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let d = i as f32 * 5.0;
            (x0 + d / 360.0 * (x1 - x0), y_of(slider(d, r, l)))
        })
        .collect();
    p.stroke_poly(&curve, 2.0, rgb(EngineStroke::Intake.colour()), false);
    let x = x0 + a / 360.0 * (x1 - x0);
    let y = y_of(slider(a, r, l));
    p.dashed((cx + 30.0, wrist), (x, y), alpha(MUTED, 0.5));
    p.disc(x, y, 4.0, rgb(EngineStroke::Power.colour()));
    p.text(x0 + 4.0, top - 12.0, "piston height", 10.0, MUTED, false);
    p.text(x1 - 34.0, bottom + 24.0, "crank angle →", 10.0, MUTED, true);
    p.text(x0, bottom + 12.0, "0°", 9.0, MUTED, true);
    p.text((x0 + x1) / 2.0, bottom + 12.0, "180°", 9.0, MUTED, true);
    p.text(x0 - 10.0, y_of(hi), "TDC", 9.0, MUTED, true);
    p.text(x0 - 10.0, y_of(lo), "BDC", 9.0, MUTED, true);
}

// ---- cam and valve ------------------------------------------------------------------------

fn cam_valve(p: &mut Pen, deg: f32) {
    let (cx, cy, base, lobe) = (80.0, 40.0, 17.0, 11.0);
    let lift = cam_lift(deg);
    let drop = lift * lobe;

    // Head casting around the valve stem, with the port below the seat.
    p.rect(20.0, 118.0, 120.0, 46.0, alpha(CASTING, 0.9));
    p.rect(
        64.0,
        118.0,
        32.0,
        46.0,
        alpha(rgb(EngineStroke::Intake.colour()), 0.25),
    );
    p.rect(20.0, 164.0, 120.0, 4.0, alpha(MUTED, 0.6));

    // Cam: the base circle plus the lobe, turning (lobe straight down at 180°).
    let rot = deg.to_radians();
    let outline: Vec<(f32, f32)> = (0..90)
        .map(|i| {
            let psi = i as f32 * 4.0;
            let rr = base + lobe * bump(psi, 0.0, 70.0, 360.0);
            // The lobe points down at 180° (full lift) and turns with the cam.
            let ang = psi.to_radians() + rot + PI / 2.0;
            (cx + rr * ang.cos(), cy - rr * ang.sin())
        })
        .collect();
    p.fill_poly(&outline, DARK_METAL);
    p.disc(cx, cy, 5.0, METAL);

    // Bucket, stem, retainer, spring and valve head, all pushed down by the lift.
    let bucket = cy + base + drop;
    p.rrect(cx - 17.0, bucket, 34.0, 14.0, 2.0, METAL);
    p.line((cx, bucket + 14.0), (cx, 164.0 + drop), 3.0, DARK_METAL);
    let retainer = bucket + 22.0;
    p.rect(cx - 13.0, retainer, 26.0, 3.0, METAL);
    let turns = 7;
    let spring: Vec<(f32, f32)> = (0..=turns * 2)
        .map(|i| {
            let y = retainer + 3.0 + (118.0 - retainer - 3.0) * i as f32 / (turns * 2) as f32;
            (if i % 2 == 0 { cx - 12.0 } else { cx + 12.0 }, y)
        })
        .collect();
    p.stroke_poly(&spring, 1.6, rgb(EngineStroke::Intake.colour()), false);
    p.fill_poly(
        &[
            (cx - 16.0, 168.0 + drop),
            (cx + 16.0, 168.0 + drop),
            (cx + 4.0, 160.0 + drop),
            (cx - 4.0, 160.0 + drop),
        ],
        DARK_METAL,
    );
    // Gas flowing past the open valve.
    if lift > 0.2 {
        for k in 0..3 {
            let v = (deg / 40.0 + k as f32 / 3.0).rem_euclid(1.0);
            p.disc(
                cx - 22.0 + v * 6.0,
                170.0 + v * 22.0,
                2.0,
                rgb(EngineStroke::Intake.colour()),
            );
            p.disc(
                cx + 22.0 - v * 6.0,
                170.0 + v * 22.0,
                2.0,
                rgb(EngineStroke::Intake.colour()),
            );
        }
    }

    // Lift curve against cam angle.
    let (x0, x1, top, bottom) = (170.0, 310.0, 40.0, 140.0);
    p.line((x0, bottom), (x1, bottom), 1.0, alpha(MUTED, 0.5));
    let curve: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let d = i as f32 * 5.0;
            (
                x0 + d / 360.0 * (x1 - x0),
                bottom - cam_lift(d) * (bottom - top),
            )
        })
        .collect();
    p.stroke_poly(&curve, 2.0, rgb(EngineStroke::Intake.colour()), false);
    let x = x0 + deg / 360.0 * (x1 - x0);
    p.disc(
        x,
        bottom - lift * (bottom - top),
        4.0,
        rgb(EngineStroke::Power.colour()),
    );
    p.text(x0, top - 12.0, "valve lift", 10.0, MUTED, false);
    p.text(x1 - 30.0, bottom + 14.0, "cam angle →", 10.0, MUTED, true);
}

// ---- firing order -------------------------------------------------------------------------

fn firing_order(p: &mut Pen, a: f32) {
    let xs = [62.0, 127.0, 192.0, 257.0];
    let (cy, r, l) = (180.0, 13.0, 40.0);
    let deck = 66.0;
    p.line((30.0, cy), (290.0, cy), 5.0, MUTED);
    let mut firing = 0;
    for (c, &x) in xs.iter().enumerate() {
        let local = (a - FIRE_DEG[c]).rem_euclid(720.0);
        let stroke = EngineStroke::at(FIRE_DEG[c], a);
        if stroke == EngineStroke::Power {
            firing = c;
        }
        // Local angle 0 is top dead centre at firing.
        let wrist = cy - slider(local, r, l);
        let top = wrist - 9.0;
        let colour = rgb(stroke.colour());
        p.rect(x - 22.0, deck, 44.0, top - deck, alpha(colour, 0.25));
        p.rect(x - 26.0, deck - 6.0, 4.0, 76.0, CASTING);
        p.rect(x + 22.0, deck - 6.0, 4.0, 76.0, CASTING);
        p.rect(x - 26.0, deck - 8.0, 52.0, 4.0, alpha(MUTED, 0.6));
        p.rrect(x - 21.0, top, 42.0, 18.0, 2.0, colour);
        let th = local.to_radians();
        let pin = (x + r * th.sin(), cy - r * th.cos());
        p.line(pin, (x, wrist), 5.0, DARK_METAL);
        p.line((x, cy), pin, 6.0, MUTED);
        p.disc(pin.0, pin.1, 2.5, CASTING);
        if local < 28.0 {
            p.burst(x, deck + 6.0, 10.0, SPARK);
        }
        p.text(x, deck - 18.0, stroke.name(), 10.0, colour, true);
        p.text(x, 196.0, &(c + 1).to_string(), 11.0, INK, true);
    }
    // The order, with the cylinder now firing highlighted.
    let order = [0usize, 2, 3, 1];
    for (k, &c) in order.iter().enumerate() {
        let x = 120.0 + k as f32 * 24.0;
        let on = c == firing;
        if on {
            p.disc(x, 18.0, 9.0, alpha(rgb(EngineStroke::Power.colour()), 0.25));
        }
        p.text(
            x,
            18.0,
            &(c + 1).to_string(),
            12.0,
            if on { INK } else { MUTED },
            true,
        );
    }
    p.text(30.0, 18.0, "Firing order", 11.0, MUTED, false);
}

// ---- timing chain -------------------------------------------------------------------------

fn timing_chain(p: &mut Pen, crank_rad: f32) {
    // Math coordinates (y up) for the chain path, flipped when drawn.
    let (cx, c1y, r1): (f32, f32, f32) = (110.0, 165.0, 17.0);
    let (c2y, r2): (f32, f32) = (55.0, 34.0);
    let d = c1y - c2y;
    let alpha_t = ((r1 - r2) / d).asin();
    let straight = (d * d - (r2 - r1) * (r2 - r1)).sqrt();
    let top_arc = r2 * (PI - 2.0 * alpha_t);
    let bottom_arc = r1 * (PI + 2.0 * alpha_t);
    let total = 2.0 * straight + top_arc + bottom_arc;
    // Screen point at distance s along the chain (anticlockwise, starting at the bottom
    // sprocket's right tangent point).
    let at = |s: f32| -> (f32, f32) {
        let s = s.rem_euclid(total);
        let (ca, sa) = (alpha_t.cos(), alpha_t.sin());
        let p1r = (cx + r1 * ca, c1y - r1 * sa);
        let p2r = (cx + r2 * ca, c2y - r2 * sa);
        let p2l = (cx - r2 * ca, c2y - r2 * sa);
        let p1l = (cx - r1 * ca, c1y - r1 * sa);
        let lerp =
            |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        if s < straight {
            lerp(p1r, p2r, s / straight)
        } else if s < straight + top_arc {
            let ang = alpha_t + (s - straight) / r2;
            (cx + r2 * ang.cos(), c2y - r2 * ang.sin())
        } else if s < 2.0 * straight + top_arc {
            lerp(p2l, p1l, (s - straight - top_arc) / straight)
        } else {
            let ang = PI - alpha_t + (s - 2.0 * straight - top_arc) / r1;
            (cx + r1 * ang.cos(), c1y - r1 * ang.sin())
        }
    };

    // Sprockets (the cam one has twice the teeth), each with a timing mark.
    let cam_rad = crank_rad / 2.0;
    p.gear(cx, c2y, r2, 36, cam_rad, METAL);
    p.disc(cx, c2y, r2 - 7.0, alpha(DARK_METAL, 0.3));
    p.disc(cx, c2y, 6.0, DARK_METAL);
    p.gear(cx, c1y, r1, 18, crank_rad, METAL);
    p.disc(cx, c1y, 4.5, DARK_METAL);
    for (y, r, ang) in [(c2y, r2 - 10.0, cam_rad), (c1y, r1 - 6.0, crank_rad)] {
        let a = ang + PI / 2.0;
        p.disc(
            cx + r * a.cos(),
            y - r * a.sin(),
            3.0,
            rgb(EngineStroke::Power.colour()),
        );
    }

    // Chain links moving with the sprockets' rims.
    let links = 46;
    let shift = crank_rad * r1;
    for i in 0..links {
        let (x, y) = at(shift + i as f32 * total / links as f32);
        p.disc(x, y, 2.0, DARK_METAL);
    }

    // Labels and turn counters.
    let crank_turns = crank_rad / (2.0 * PI);
    p.text(180.0, c2y - 10.0, "Camshaft sprocket", 11.0, INK, false);
    p.text(
        180.0,
        c2y + 6.0,
        &format!("36 teeth · {:.2} turns", crank_turns / 2.0),
        10.0,
        MUTED,
        false,
    );
    p.text(180.0, c1y - 10.0, "Crank sprocket", 11.0, INK, false);
    p.text(
        180.0,
        c1y + 6.0,
        &format!("18 teeth · {crank_turns:.1} turns"),
        10.0,
        MUTED,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for a in Animation::ALL {
            assert_eq!(Animation::from_name(a.name()), Some(a));
        }
        assert_eq!(
            Animation::from_name(" Four_Stroke "),
            Some(Animation::FourStroke)
        );
        assert_eq!(Animation::from_name("warp-drive"), None);
    }

    #[test]
    fn four_stroke_follows_the_cycle() {
        let at = |a: f32| Animation::FourStroke.caption(a / 720.0 * 8.0);
        assert!(at(90.0).starts_with("Intake"));
        assert!(at(270.0).starts_with("Compression"));
        assert!(at(450.0).starts_with("Power"));
        assert!(at(630.0).starts_with("Exhaust"));
        // The valves open in their own strokes only.
        assert!(bump(90.0, 90.0, 115.0, 720.0) > 0.99);
        assert_eq!(bump(450.0, 90.0, 115.0, 720.0), 0.0);
        assert_eq!(bump(270.0, 630.0, 115.0, 720.0), 0.0);
        assert!(
            bump(700.0, 630.0, 115.0, 720.0) > 0.0,
            "overlap at the end of exhaust"
        );
    }

    #[test]
    fn slider_crank_spans_the_stroke() {
        let (r, l) = (26.0, 70.0);
        assert!((slider(0.0, r, l) - (r + l)).abs() < 1e-4);
        assert!((slider(180.0, r, l) - (l - r)).abs() < 1e-4);
        // Halfway down in crank angle is more than halfway down in travel.
        let mid = (r + l + l - r) / 2.0;
        assert!(slider(90.0, r, l) < mid);
    }

    #[test]
    fn firing_order_caption_matches_the_engine() {
        // One cylinder on power at a time, in the order 1-3-4-2.
        let order: Vec<char> = [90.0, 270.0, 450.0, 630.0]
            .iter()
            .map(|a| {
                Animation::FiringOrder
                    .caption(a / 720.0 * 8.0)
                    .chars()
                    .nth(9)
                    .unwrap()
            })
            .collect();
        assert_eq!(order, vec!['1', '3', '4', '2']);
    }

    #[test]
    fn cam_opens_once_per_turn() {
        assert_eq!(cam_lift(0.0), 0.0);
        assert!((cam_lift(180.0) - 1.0).abs() < 1e-6);
        let open = (0..360).filter(|d| cam_lift(*d as f32) > 0.0).count();
        assert!(open > 100 && open < 160, "open for {open}°");
    }
    #[test]
    fn split_finds_animation_blocks() {
        let r = "Intro\n\n```animation\nfour-stroke\n```\n\nAfter.";
        assert_eq!(
            split(r),
            vec![
                Segment::Text("Intro\n\n"),
                Segment::Animation(Animation::FourStroke),
                Segment::Text("\n\nAfter."),
            ]
        );
        // Unknown names are dropped; other code blocks stay text.
        assert_eq!(split("```animation\nwarp\n```"), vec![]);
        assert_eq!(
            split("```rust\nfn x() {}\n```"),
            vec![Segment::Text("```rust\nfn x() {}\n```")]
        );
    }

    #[test]
    fn split_hides_a_block_still_streaming() {
        assert_eq!(
            split("Intro\n\n```animation\nfour-st"),
            vec![Segment::Text("Intro\n\n")]
        );
        assert_eq!(split("Intro\n\n```ani"), vec![Segment::Text("Intro\n\n")]);
    }

    #[test]
    fn questions_pick_fitting_animations() {
        assert_eq!(
            for_question("How does the inline four-cylinder engine work?"),
            vec![Animation::FourStroke, Animation::FiringOrder]
        );
        assert_eq!(
            for_question("What does the camshaft do?"),
            vec![Animation::CamValve]
        );
        assert_eq!(
            for_question("What is a timing chain?"),
            vec![Animation::TimingChain]
        );
        assert!(for_question("Quiz me on the parts").is_empty());
    }

    #[test]
    fn every_frame_stays_in_the_design_box() {
        for a in Animation::ALL {
            for k in 0..96 {
                let t = a.period() * k as f32 / 96.0;
                let shapes = draw(a, t);
                assert!(!shapes.is_empty());
                for shape in &shapes {
                    for (x, y) in shape.points() {
                        assert!(
                            (-1.0..=W + 1.0).contains(&x) && (-1.0..=H + 1.0).contains(&y),
                            "{} at t={t}: point ({x}, {y}) outside the {W}×{H} box",
                            a.name()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn frames_export_as_valid_svg() {
        for a in Animation::ALL {
            let svg = to_svg(&draw(a, a.period() * 0.3), 2.0);
            resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())
                .unwrap_or_else(|e| panic!("{}: {e}", a.name()));
        }
    }

    #[test]
    fn captions_change_through_the_loop() {
        for a in Animation::ALL {
            let captions: std::collections::HashSet<String> = (0..16)
                .map(|k| a.caption(a.period() * k as f32 / 16.0))
                .collect();
            assert!(
                captions.len() >= 2,
                "{} has one caption for the whole loop",
                a.name()
            );
        }
    }

    #[test]
    fn prompt_catalog_lists_every_animation_and_round_trips() {
        let catalog = prompt_catalog();
        for a in Animation::ALL {
            assert!(catalog.contains(&format!("`{}`", a.name())));
            // The block format the catalog teaches is what `split` reads.
            let reply = format!("Look:\n\n```animation\n{}\n```\n", a.name());
            assert!(split(&reply).contains(&Segment::Animation(a)));
        }
    }
}
