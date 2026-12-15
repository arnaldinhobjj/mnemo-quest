//! Captions while the engine runs: one cylinder is followed through its four-stroke cycle,
//! and the caption names what is happening right now and outlines the part that matters
//! (the spark plug as it fires, the piston as it is driven down, the valves as they open).
//!
//! Moments come from the model itself: the valve timing is read from the valves' motions,
//! so the captions say "the exhaust valves open" exactly when they start to move.

use std::time::{Duration, Instant};

use iced::widget::{column, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector};
use mnemo_3d::spec::Motion;
use mnemo_3d::Scene;

use crate::engine_run::Stroke;
use crate::ui::{self, BORDER, MUTED, TEXT};
use crate::Message;

/// Above this crank speed on screen (degrees per second) the moments go by too fast to read.
pub const MAX_READABLE_DEG_PER_S: f32 = 400.0;
/// A caption stays up at least this long, so short moments don't flicker past.
pub const MIN_HOLD: Duration = Duration::from_millis(1100);

#[derive(Debug, Clone, PartialEq)]
pub struct Caption {
    /// 1-based cylinder number.
    pub cylinder: usize,
    pub stroke: Stroke,
    pub title: String,
    pub body: String,
    /// Part to outline.
    pub part: Option<usize>,
}

/// When one cylinder's valves open and close, in degrees after it fires.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ValveTiming {
    exhaust_open: f32,
    exhaust_close: f32,
    intake_open: f32,
    intake_close: f32,
}

fn part(scene: &Scene, id: &str) -> Option<usize> {
    scene.parts.iter().position(|p| p.id == id)
}

/// Opening and closing angle of a valve part, relative to the firing angle.
fn valve_window(scene: &Scene, id: &str, fire: f32, cycle: f32) -> Option<(f32, f32)> {
    match &scene.parts[part(scene, id)?].motion {
        Some(Motion::Valve {
            peak_deg,
            duration_deg,
            ..
        }) => Some((
            (peak_deg - duration_deg * 0.5 - fire).rem_euclid(cycle),
            (peak_deg + duration_deg * 0.5 - fire).rem_euclid(cycle),
        )),
        _ => None,
    }
}

fn timing(scene: &Scene, n: usize, fire: f32, cycle: f32) -> ValveTiming {
    // Typical figures if the model has no valves for this cylinder.
    let (exhaust_open, exhaust_close) =
        valve_window(scene, &format!("exhaust_valves_{n}"), fire, cycle).unwrap_or((130.0, 370.0));
    let (intake_open, intake_close) =
        valve_window(scene, &format!("intake_valves_{n}"), fire, cycle).unwrap_or((350.0, 590.0));
    ValveTiming {
        exhaust_open,
        exhaust_close,
        intake_open,
        intake_close,
    }
}

/// The caption for cylinder `n` (1-based) at `crank_deg`, with the crank turning
/// `deg_per_s` on screen. `None` for a model without a mechanism.
pub fn caption(scene: &Scene, n: usize, crank_deg: f32, deg_per_s: f32) -> Option<Caption> {
    let m = scene.mechanism.as_ref()?;
    let fire = *m.firing_deg.get(n.checked_sub(1)?)?;
    let cycle = m.cycle_deg;
    let a = (crank_deg - fire).rem_euclid(cycle);
    let stroke = Stroke::at(fire, crank_deg);
    let piston = part(scene, &format!("piston_{n}"));
    let plug = part(scene, &format!("spark_plug_{n}"));
    let intake = part(scene, &format!("intake_valves_{n}"));
    let exhaust = part(scene, &format!("exhaust_valves_{n}"));
    let make = |title: &str, body: String, part: Option<usize>| Caption {
        cylinder: n,
        stroke,
        title: title.into(),
        body,
        part,
    };

    if deg_per_s > MAX_READABLE_DEG_PER_S {
        let turns = deg_per_s / 360.0;
        let fires = deg_per_s / cycle;
        return Some(make(
            "Too fast to follow",
            format!(
                "On screen the crank turns {turns:.1} times a second and cylinder {n} fires \
                 {fires:.1} times a second. Pick a slower speed to watch each stroke."
            ),
            None,
        ));
    }

    let t = timing(scene, n, fire, cycle);
    let squeeze = m.compression_ratio;
    Some(if a >= cycle - 8.0 || a < 25.0 {
        make(
            "Spark",
            format!(
                "Just before piston {n} reaches the top, spark plug {n} fires. The squeezed \
                 fuel and air catch light and the pressure in the cylinder shoots up."
            ),
            plug,
        )
    } else if a < t.exhaust_open {
        make(
            "Power stroke",
            format!(
                "The burning gas pushes piston {n} down, and the connecting rod turns the \
                 crankshaft. This is the only stroke that makes power; the flywheel carries \
                 the engine through the other three."
            ),
            piston,
        )
    } else if a < 180.0 {
        make(
            "Exhaust valves open",
            "Before the piston reaches the bottom, the exhaust valves start to open. The \
             gas is still under pressure, so it rushes out into the exhaust header on its own."
                .into(),
            exhaust,
        )
    } else if a < t.intake_open {
        make(
            "Exhaust stroke",
            format!("Piston {n} rises and pushes the burnt gas out past the open exhaust valves."),
            exhaust,
        )
    } else if a < t.exhaust_close {
        make(
            "Valve overlap",
            "At the top, both sets of valves are open for a moment: the exhaust rushing out \
             helps pull the fresh charge in."
                .into(),
            intake,
        )
    } else if a < 540.0 {
        make(
            "Intake stroke",
            format!(
                "Piston {n} falls and draws air in through the open intake valves. The \
                 injector sprays fuel into the air on its way in."
            ),
            intake,
        )
    } else if a < t.intake_close {
        make(
            "Intake valves close",
            "Past the bottom, the intake valves stay open a little longer: the moving air \
             keeps packing in. Then they snap shut."
                .into(),
            intake,
        )
    } else {
        make(
            "Compression stroke",
            format!(
                "Both valves are shut. Piston {n} rises and squeezes the mixture to about \
                 1/{squeeze:.0} of its volume, which heats it up and makes it burn fast."
            ),
            piston,
        )
    })
}

/// Keeps each caption up for at least [`MIN_HOLD`] while the engine runs.
#[derive(Debug, Clone, Default)]
pub struct CaptionHold {
    shown: Option<(Caption, Instant)>,
}

impl CaptionHold {
    /// Offers the caption for this moment; returns the one to show. When `hold` is false
    /// (paused or stepping) the new caption shows at once.
    pub fn offer(&mut self, next: Option<Caption>, now: Instant, hold: bool) -> Option<&Caption> {
        let replace = match (&self.shown, &next) {
            (None, _) | (_, None) => true,
            (Some((cur, since)), Some(new)) => {
                (cur.title != new.title || cur.cylinder != new.cylinder)
                    && (!hold || now.saturating_duration_since(*since) >= MIN_HOLD)
            }
        };
        if replace {
            self.shown = next.map(|c| (c, now));
        } else if let (Some((cur, _)), Some(new)) = (&mut self.shown, next) {
            // Same moment: keep its start time, refresh the text.
            if cur.title == new.title {
                *cur = new;
            }
        }
        self.shown.as_ref().map(|(c, _)| c)
    }

    pub fn current(&self) -> Option<&Caption> {
        self.shown.as_ref().map(|(c, _)| c)
    }

    pub fn clear(&mut self) {
        self.shown = None;
    }
}

/// The caption card drawn over the top-left corner of the 3D view.
pub fn card(c: &Caption) -> Element<'_, Message> {
    let [r, g, b] = c.stroke.colour();
    let header = row![
        ui::swatch(
            Color::from_rgb(r, g, b),
            Length::Fixed(9.0),
            9.0,
            5.0.into()
        ),
        text(format!("Cylinder {} · {}", c.cylinder, c.stroke.name()))
            .size(12)
            .color(MUTED),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    container(
        column![
            header,
            text(c.title.clone()).size(17).font(Font {
                weight: iced::font::Weight::Semibold,
                ..Font::DEFAULT
            }),
            text(c.body.clone()).size(14).color(TEXT),
        ]
        .spacing(5),
    )
    .padding([12, 14])
    .max_width(340)
    .style(|_: &Theme| container::Style {
        background: Some(Background::Color(Color {
            a: 0.94,
            ..Color::WHITE
        })),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.08),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 10.0,
        },
        text_color: Some(TEXT),
        ..container::Style::default()
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mnemo_3d::templates;

    fn scene() -> Scene {
        Scene::from_spec(&templates::engine_demo())
    }

    fn title(s: &Scene, n: usize, after_fire: f32) -> String {
        let fire = s.mechanism.as_ref().unwrap().firing_deg[n - 1];
        caption(s, n, fire + after_fire, 50.0).unwrap().title
    }

    #[test]
    fn captions_walk_through_the_cycle_for_every_cylinder() {
        let s = scene();
        for n in 1..=4 {
            let seen: Vec<String> = [0.0, 60.0, 150.0, 250.0, 360.0, 450.0, 560.0, 650.0, 716.0]
                .iter()
                .map(|&a| title(&s, n, a))
                .collect();
            assert_eq!(
                seen,
                [
                    "Spark",
                    "Power stroke",
                    "Exhaust valves open",
                    "Exhaust stroke",
                    "Valve overlap",
                    "Intake stroke",
                    "Intake valves close",
                    "Compression stroke",
                    "Spark",
                ],
                "cylinder {n}"
            );
        }
    }

    /// The caption says the valves are open only while the model's valves are actually open.
    #[test]
    fn valve_captions_match_the_valves_in_the_model() {
        let s = scene();
        for n in 1..=4 {
            let fire = s.mechanism.as_ref().unwrap().firing_deg[n - 1];
            let ex = part(&s, &format!("exhaust_valves_{n}")).unwrap();
            let lift = |i: usize, a: f32| {
                s.motion_matrix(i, fire + a)
                    .transform_point3(glam::Vec3::ZERO)
                    .length()
            };
            let t = timing(&s, n, fire, 720.0);
            assert!(lift(ex, t.exhaust_open - 2.0) < 1e-5);
            assert!(lift(ex, t.exhaust_open + 10.0) > 1e-3);
            let c = caption(&s, n, fire + t.exhaust_open + 1.0, 50.0).unwrap();
            assert_eq!(c.part, Some(ex));
            assert_eq!(
                s.parts[caption(&s, n, fire + 2.0, 50.0).unwrap().part.unwrap()].id,
                format!("spark_plug_{n}")
            );
        }
    }

    #[test]
    fn too_fast_and_no_mechanism() {
        let s = scene();
        let c = caption(&s, 1, 0.0, 800.0 * 6.0).unwrap();
        assert_eq!(c.title, "Too fast to follow");
        assert!(c.part.is_none());
        assert!(caption(&s, 9, 0.0, 10.0).is_none());
        let mut spec = templates::engine_demo();
        spec.mechanism = None;
        assert!(caption(&Scene::from_spec(&spec), 1, 0.0, 10.0).is_none());
    }

    #[test]
    fn captions_are_held_long_enough_to_read() {
        let s = scene();
        let mut hold = CaptionHold::default();
        let t0 = Instant::now();
        let first = caption(&s, 1, 0.0, 50.0);
        assert_eq!(hold.offer(first, t0, true).unwrap().title, "Spark");
        let later = caption(&s, 1, 60.0, 50.0);
        // Too soon: still the spark.
        let shown = hold.offer(later.clone(), t0 + Duration::from_millis(300), true);
        assert_eq!(shown.unwrap().title, "Spark");
        // Held long enough: moves on.
        let shown = hold.offer(later.clone(), t0 + MIN_HOLD, true);
        assert_eq!(shown.unwrap().title, "Power stroke");
        // Stepping by hand shows the new moment at once.
        let step = caption(&s, 1, 250.0, 50.0);
        let shown = hold.offer(step, t0 + MIN_HOLD, false);
        assert_eq!(shown.unwrap().title, "Exhaust stroke");
    }
}
