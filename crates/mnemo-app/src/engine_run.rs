//! Running the engine: the controls under the 3D view for a model with a mechanism (the
//! engine template). Like an engine on a test bench, the user sets its speed and how far the
//! throttle is open; the model turns, the valves open on cue, each cylinder glows as it
//! fires, and the panel says which stroke every cylinder is on and roughly how much torque
//! and power it makes.
//!
//! The crank angle advances with real time (scaled down by the slow-motion setting, because
//! at 3000 rpm the crank turns 50 times a second, far faster than the screen can show).

use iced::time::Instant;
use iced::widget::{button, column, container, pick_list, row, slider, text, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Theme};
use mnemo_3d::spec::Mechanism;
use mnemo_3d::Scene;

use mnemo_app::engine_sound::{SoundMode, Status};

use crate::ui::{self, BORDER, MUTED, TEXT};
use crate::{App, Message};

pub use mnemo_app::stroke::Stroke;

/// How much slower than real time the engine is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Speed {
    RealTime,
    Tenth,
    #[default]
    Fiftieth,
    TwoHundredth,
}

impl Speed {
    pub const ALL: [Speed; 4] = [
        Speed::RealTime,
        Speed::Tenth,
        Speed::Fiftieth,
        Speed::TwoHundredth,
    ];

    pub fn factor(self) -> f32 {
        match self {
            Speed::RealTime => 1.0,
            Speed::Tenth => 0.1,
            Speed::Fiftieth => 0.02,
            Speed::TwoHundredth => 0.005,
        }
    }
}

impl std::fmt::Display for Speed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Speed::RealTime => "Real time",
            Speed::Tenth => "1/10 speed",
            Speed::Fiftieth => "1/50 speed",
            Speed::TwoHundredth => "1/200 speed",
        })
    }
}

/// The running state of the engine on screen.
#[derive(Debug, Clone)]
pub struct EngineRun {
    pub running: bool,
    /// Crank angle in degrees, kept in 0..720.
    pub crank_deg: f32,
    pub rpm: f32,
    /// Throttle opening 0..1.
    pub throttle: f32,
    pub speed: Speed,
    pub cutaway: bool,
    /// Tint each piston by the stroke its cylinder is on.
    pub stroke_colours: bool,
    /// Show captions over the view, following cylinder `follow` (1-based).
    pub captions: bool,
    pub follow: usize,
    pub sound: SoundMode,
    /// True once the engine has been run or stepped (captions wait until then).
    pub started: bool,
    last: Option<Instant>,
}

/// The cylinder the captions follow, for the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Follow(pub usize);

impl std::fmt::Display for Follow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Follow cylinder {}", self.0)
    }
}

impl EngineRun {
    pub fn new(mechanism: Option<&Mechanism>) -> Self {
        Self {
            running: false,
            crank_deg: 0.0,
            rpm: mechanism.map_or(800.0, |m| m.idle_rpm),
            throttle: 0.0,
            speed: Speed::default(),
            cutaway: false,
            stroke_colours: true,
            captions: true,
            follow: 1,
            sound: SoundMode::Engine,
            started: false,
            last: None,
        }
    }

    pub fn toggle(&mut self) {
        self.running = !self.running;
        self.started = true;
        self.last = None;
        // Running is easiest to follow with the engine sliced open.
        if self.running {
            self.cutaway = true;
        }
    }

    pub fn step(&mut self, deg: f32) {
        self.started = true;
        self.crank_deg = (self.crank_deg + deg).rem_euclid(720.0);
    }

    /// How fast the crank turns on screen, in degrees per second (0 when paused).
    pub fn screen_rate(&self) -> f32 {
        if self.running {
            self.rpm * 6.0 * self.speed.factor()
        } else {
            0.0
        }
    }

    /// Advances the crank by the time since the last frame.
    pub fn advance(&mut self, now: Instant) {
        if !self.running {
            return;
        }
        if let Some(last) = self.last {
            // Cap the step so a stalled frame doesn't jump half a cycle.
            let dt = now.saturating_duration_since(last).as_secs_f32().min(0.1);
            self.crank_deg = (self.crank_deg + self.rpm / 60.0 * 360.0 * dt * self.speed.factor())
                .rem_euclid(720.0);
        }
        self.last = Some(now);
    }
}

/// Approximate brake torque (N·m) and power (kW) of a naturally aspirated petrol engine,
/// from the usual mean-effective-pressure model: the gas pressure the cylinders produce
/// (indicated MEP, best near 6000 rpm and scaled by throttle) minus what friction and
/// pumping lose (friction MEP, rising with speed). Torque = BMEP × displacement / 4π.
pub fn performance(m: &Mechanism, rpm: f32, throttle: f32) -> (f32, f32) {
    let k = rpm / 1000.0;
    let breathing = 1.0 - ((rpm - 6000.0) / 7000.0).powi(2);
    // Even a closed throttle lets a little air past to keep the engine idling.
    let opening = 0.08 + 0.92 * throttle.clamp(0.0, 1.0);
    let imep = 14.5 * breathing.max(0.0) * opening.powf(0.8);
    let fmep = 0.9 + 0.12 * k + 0.025 * k * k;
    let bmep_pa = (imep - fmep) * 1.0e5;
    let torque = (bmep_pa * m.displacement_cc() * 1.0e-6 / (4.0 * std::f32::consts::PI)).max(0.0);
    let power_kw = torque * rpm / 60.0 * std::f32::consts::TAU / 1000.0;
    (torque, power_kw)
}

/// Pistons by cylinder (index into the scene), found by the `piston_<n>` id convention.
pub fn pistons(scene: &Scene) -> Vec<Option<usize>> {
    let cylinders = scene.mechanism.as_ref().map_or(0, |m| m.firing_deg.len());
    (1..=cylinders)
        .map(|n| {
            scene
                .parts
                .iter()
                .position(|p| p.id == format!("piston_{n}"))
        })
        .collect()
}

/// Piston tints for the current crank angle, when stroke colours are on.
pub fn tints(scene: &Scene, run: &EngineRun) -> Vec<(usize, [f32; 3])> {
    let Some(m) = scene.mechanism.as_ref().filter(|_| run.stroke_colours) else {
        return Vec::new();
    };
    pistons(scene)
        .into_iter()
        .zip(&m.firing_deg)
        .filter_map(|(p, &fire)| p.map(|i| (i, Stroke::at(fire, run.crank_deg).colour())))
        .collect()
}

fn colour(c: [f32; 3]) -> Color {
    Color::from_rgb(c[0], c[1], c[2])
}

fn card(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::WHITE)),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..container::Style::default()
    }
}

fn label(s: impl text::IntoFragment<'static>) -> iced::widget::Text<'static> {
    text(s).size(13).color(MUTED)
}

/// The engine panel under the 3D view. `None` for models that can't run.
pub fn panel(app: &App) -> Option<Element<'_, Message>> {
    let m = app
        .scene
        .mechanism
        .as_ref()
        .filter(|_| app.scene.can_run())?;
    let run = &app.engine;

    let run_button = button(
        text(if run.running { "Pause" } else { "Run engine" })
            .size(14)
            .color(ui::ON_ACCENT),
    )
    .padding([7, 16])
    .style(ui::round(ui::ACCENT, true))
    .on_press(Message::EngineToggle);
    let step = |s: &'static str, deg: f32| {
        button(text(s).size(13))
            .padding([6, 10])
            .style(ui::chip)
            .on_press(Message::EngineStep(deg))
    };
    let pill = |label: &'static str, on: bool, msg: Message| {
        button(text(label).size(13))
            .padding([6, 12])
            .style(ui::pill(on))
            .on_press(msg)
    };
    let speed = pick_list(&Speed::ALL[..], Some(run.speed), Message::SetEngineSpeed)
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
    let sound = pick_list(&SoundMode::ALL[..], Some(run.sound), Message::SetSound)
        .text_size(13)
        .padding([5, 8])
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu);
    let top = row![
        run_button,
        step("− 10°", -10.0),
        step("+ 10°", 10.0),
        Space::new().width(Length::Fill),
        speed,
        sound,
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let cylinders_n = m.firing_deg.len();
    let follow = pick_list(
        (1..=cylinders_n).map(Follow).collect::<Vec<_>>(),
        Some(Follow(run.follow)),
        |f: Follow| Message::FollowCylinder(f.0),
    )
    .text_size(13)
    .padding([5, 8])
    .style(ui::quiet_pick)
    .menu_style(ui::quiet_menu);
    let mut view_row = row![
        pill("Cutaway", run.cutaway, Message::ToggleCutaway),
        pill(
            "Stroke colours",
            run.stroke_colours,
            Message::ToggleStrokeColours
        ),
        pill("Captions", run.captions, Message::ToggleCaptions),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if run.captions {
        view_row = view_row.push(follow);
    }
    view_row = view_row.push(Space::new().width(Length::Fill));
    // The full reason goes to stderr; the panel only says that there is no sound.
    if let (SoundMode::Engine | SoundMode::InStep, Status::Unavailable(_)) =
        (run.sound, app.sound.status())
    {
        view_row = view_row.push(label("No audio output"));
    }

    let sliders = row![
        label("Engine speed"),
        slider(m.idle_rpm..=m.redline_rpm, run.rpm, Message::SetRpm)
            .style(ui::slider)
            .step(50.0f32)
            .width(Length::FillPortion(3)),
        text(format!("{:>4.0} rpm", run.rpm)).size(13).width(72),
        Space::new().width(12),
        label("Throttle"),
        slider(0.0..=1.0, run.throttle, Message::SetThrottle)
            .style(ui::slider)
            .step(0.01f32)
            .width(Length::FillPortion(2)),
        text(format!("{:>3.0}%", run.throttle * 100.0))
            .size(13)
            .width(40),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    // Which stroke each cylinder is on, in cylinder order (front to back).
    let mut cylinders = Row::new().spacing(6).align_y(Alignment::Center);
    let mut firing = None;
    for (i, &fire) in m.firing_deg.iter().enumerate() {
        let s = Stroke::at(fire, run.crank_deg);
        if s == Stroke::Power {
            firing = Some(i + 1);
        }
        cylinders = cylinders.push(
            container(
                row![
                    ui::swatch(colour(s.colour()), Length::Fixed(9.0), 9.0, 5.0.into()),
                    text(format!("{} · {}", i + 1, s.name())).size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([4, 9])
            .style(|_: &Theme| container::Style {
                background: Some(Background::Color(ui::USER_BUBBLE)),
                border: iced::border::rounded(7),
                ..container::Style::default()
            }),
        );
    }
    let cycle = run.crank_deg.rem_euclid(720.0);
    let readout = row![
        cylinders,
        Space::new().width(Length::Fill),
        label(format!(
            "Crank {:>3.0}° (turn {} of 2)",
            cycle % 360.0,
            if cycle < 360.0 { 1 } else { 2 }
        )),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let (torque, power) = performance(m, run.rpm, run.throttle);
    let story = match firing {
        Some(c) => format!(
            "Cylinder {c} is on its power stroke: {}. Firing order {}.",
            Stroke::Power.explain(),
            firing_order(m)
        ),
        None => String::new(),
    };
    let numbers = row![
        text(if torque < 1.0 {
            "Idling: just enough power to keep itself turning".to_string()
        } else {
            format!(
                "≈ {torque:.0} N·m · {power:.0} kW ({:.0} hp)",
                power * 1.341
            )
        })
        .size(13)
        .font(Font {
            weight: iced::font::Weight::Medium,
            ..Font::DEFAULT
        })
        .color(TEXT),
        label(format!(
            "{:.0} cc · {:.0} × {:.0} mm bore × stroke · {:.0}:1 compression",
            m.displacement_cc(),
            m.bore_mm,
            m.stroke_mm,
            m.compression_ratio
        )),
    ]
    .spacing(14)
    .align_y(Alignment::Center);

    Some(
        container(
            {
                let mut c = column![top, view_row, sliders, readout];
                // The captions explain the strokes in more detail; without them, one line.
                if !run.captions {
                    c = c.push(label(story));
                }
                c.push(numbers)
            }
            .spacing(10)
            .width(Length::Fill),
        )
        .padding([12, 14])
        .style(card)
        .into(),
    )
}

/// "1-3-4-2": cylinders in the order they fire.
pub fn firing_order(m: &Mechanism) -> String {
    let mut order: Vec<(usize, f32)> = m
        .firing_deg
        .iter()
        .enumerate()
        .map(|(i, &d)| (i + 1, d.rem_euclid(m.cycle_deg)))
        .collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    order
        .iter()
        .map(|(n, _)| n.to_string())
        .collect::<Vec<_>>()
        .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemo_3d::templates;

    fn mechanism() -> Mechanism {
        templates::engine_demo().mechanism.unwrap()
    }

    #[test]
    fn strokes_follow_the_cycle() {
        assert_eq!(Stroke::at(0.0, 10.0), Stroke::Power);
        assert_eq!(Stroke::at(0.0, 200.0), Stroke::Exhaust);
        assert_eq!(Stroke::at(0.0, 400.0), Stroke::Intake);
        assert_eq!(Stroke::at(0.0, 600.0), Stroke::Compression);
        assert_eq!(Stroke::at(540.0, 10.0), Stroke::Exhaust);
        assert_eq!(firing_order(&mechanism()), "1-3-4-2");
    }

    /// Exactly one cylinder is on its power stroke at any crank angle.
    #[test]
    fn one_cylinder_always_fires() {
        let m = mechanism();
        for deg in (0..720).map(|d| d as f32 + 0.5) {
            let power = m
                .firing_deg
                .iter()
                .filter(|&&f| Stroke::at(f, deg) == Stroke::Power)
                .count();
            assert_eq!(power, 1, "at {deg}");
        }
    }

    /// Plausible numbers for a 2.0 litre: around 180 N·m and 130 kW flat out, idling with
    /// the throttle shut, and more throttle always making more torque.
    #[test]
    fn performance_is_plausible() {
        let m = mechanism();
        let (t, p) = performance(&m, 7000.0, 1.0);
        assert!((150.0..230.0).contains(&t), "{t} N·m");
        assert!((100.0..170.0).contains(&p), "{p} kW");
        let (idle, _) = performance(&m, 800.0, 0.0);
        assert!(idle < 10.0);
        assert!(performance(&m, 3000.0, 0.5).0 < performance(&m, 3000.0, 1.0).0);
    }

    #[test]
    fn advancing_follows_rpm_and_speed() {
        let mut run = EngineRun::new(Some(&mechanism()));
        run.rpm = 600.0; // 10 turns a second
        run.speed = Speed::Tenth;
        run.toggle();
        assert!(run.cutaway);
        let t0 = Instant::now();
        run.advance(t0);
        run.advance(t0 + std::time::Duration::from_millis(50));
        // 3600°/s × 1/10 × 0.05 s = 18°.
        assert!((run.crank_deg - 18.0).abs() < 0.01);
        run.step(-30.0);
        assert!((run.crank_deg - 708.0).abs() < 0.01);
    }
}
