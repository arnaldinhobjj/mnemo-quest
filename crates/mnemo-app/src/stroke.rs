//! The four strokes of a four-stroke engine: names, explanations, colours and timing.
//! Shared by the engine run panel, the captions and the chat's teaching animations, so they
//! all agree on what each stroke is called and which colour it has.

/// The four strokes, named by what the cylinder is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    Intake,
    Compression,
    Power,
    Exhaust,
}

impl Stroke {
    /// The stroke a cylinder that fires at `fire_deg` is on at `crank_deg` (4-stroke, 720°).
    pub fn at(fire_deg: f32, crank_deg: f32) -> Stroke {
        match (crank_deg - fire_deg).rem_euclid(720.0) {
            a if a < 180.0 => Stroke::Power,
            a if a < 360.0 => Stroke::Exhaust,
            a if a < 540.0 => Stroke::Intake,
            _ => Stroke::Compression,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Stroke::Intake => "Intake",
            Stroke::Compression => "Compression",
            Stroke::Power => "Power",
            Stroke::Exhaust => "Exhaust",
        }
    }

    /// One line on what happens in this stroke.
    pub fn explain(self) -> &'static str {
        match self {
            Stroke::Intake => {
                "the piston falls and draws in air and fuel through the open intake valves"
            }
            Stroke::Compression => {
                "both valves are shut and the rising piston squeezes the mixture"
            }
            Stroke::Power => {
                "the spark has lit the mixture and the burning gas drives the piston down"
            }
            Stroke::Exhaust => {
                "the exhaust valves are open and the rising piston pushes the burnt gas out"
            }
        }
    }

    /// Colour for the UI and, in sRGB, for tinting the pistons.
    pub fn colour(self) -> [f32; 3] {
        match self {
            Stroke::Intake => [0.25, 0.52, 0.88],
            Stroke::Compression => [0.93, 0.68, 0.16],
            Stroke::Power => [0.86, 0.27, 0.2],
            Stroke::Exhaust => [0.52, 0.5, 0.56],
        }
    }
}
