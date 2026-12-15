//! Assembly Spec: the constrained JSON the AI writes to describe a model (PLAN.md §8.1).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_PARTS: usize = 2000;
pub const MAX_SUBSHAPES: usize = 256;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblySpec {
    pub name: String,
    pub parts: Vec<PartSpec>,
    /// Facts about the mechanism the parts' motions belong to (an engine's cycle, bore and
    /// stroke…), used for run controls and readouts. `None` for models that do not move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanism: Option<Mechanism>,
}

/// A crank-driven mechanism such as a four-stroke engine. Every [`Motion`] is a function of
/// the crank angle in degrees; the cycle repeats every `cycle_deg`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mechanism {
    /// Crank degrees per working cycle: 720 for a four-stroke engine.
    #[serde(default = "four_stroke_cycle")]
    pub cycle_deg: f32,
    /// Crank angle at which each cylinder fires (top dead centre, start of its power
    /// stroke), cylinder 1 first.
    #[serde(default)]
    pub firing_deg: Vec<f32>,
    #[serde(default)]
    pub bore_mm: f32,
    #[serde(default)]
    pub stroke_mm: f32,
    #[serde(default)]
    pub compression_ratio: f32,
    #[serde(default)]
    pub idle_rpm: f32,
    #[serde(default)]
    pub redline_rpm: f32,
}

impl Mechanism {
    /// Swept volume of all cylinders in cubic centimetres.
    pub fn displacement_cc(&self) -> f32 {
        let r = self.bore_mm / 20.0;
        std::f32::consts::PI * r * r * (self.stroke_mm / 10.0) * self.firing_deg.len() as f32
    }
}

/// How a part moves while the mechanism runs. All angles are crank degrees, and parts are
/// modelled in their crank-angle-0 position (rotating parts, pistons and rods) or at rest
/// (valves closed, springs at installed length, glows hidden).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Motion {
    /// Turns about `axis` through `pivot`, `ratio` turns per crank turn (crankshaft 1,
    /// camshafts 0.5, a pulley driven by a belt its own ratio).
    Rotate {
        axis: [f32; 3],
        pivot: [f32; 3],
        #[serde(default = "one")]
        ratio: f32,
    },
    /// The piston of a slider-crank: slides along the crank's `slide` direction.
    Piston { crank: Crank },
    /// The connecting rod of a slider-crank: its big end follows the crank pin, its small
    /// end follows the piston.
    Rod { crank: Crank },
    /// A cam-driven poppet valve: moves `lift` along `dir` (the opening direction) in a
    /// smooth bump centred on `peak_deg`, lasting `duration_deg`.
    Valve {
        dir: [f32; 3],
        lift: f32,
        peak_deg: f32,
        duration_deg: f32,
    },
    /// A valve spring: squashed towards `base` along `dir` by the same lift as its valve.
    Spring {
        dir: [f32; 3],
        base: [f32; 3],
        length: f32,
        lift: f32,
        peak_deg: f32,
        duration_deg: f32,
    },
    /// Combustion glow: visible only from `start_deg` for `duration_deg`, brightest at the
    /// start and fading as the gas expands.
    Glow {
        start_deg: f32,
        duration_deg: f32,
        /// Stretch the glow down to follow a piston as it falls (see [`GlowFill`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<GlowFill>,
    },
}

/// A glow that fills a cylinder above its piston. The glow is modelled with the piston at
/// top dead centre, `height` tall below `top`; as the piston falls it stretches along the
/// slide so its bottom stays on the crown.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GlowFill {
    pub crank: Crank,
    /// The fixed top of the glow (the roof of the combustion chamber).
    pub top: [f32; 3],
    /// Height of the glow at top dead centre.
    pub height: f32,
}

/// One throw of a crankshaft driving a piston through a connecting rod.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crank {
    /// Crankshaft axis (positive rotation follows the right-hand rule).
    pub axis: [f32; 3],
    /// A point on the crankshaft axis in line with this cylinder.
    pub centre: [f32; 3],
    /// Direction from the crankshaft towards the cylinder.
    pub slide: [f32; 3],
    /// Half the stroke.
    pub radius: f32,
    /// Centre-to-centre length of the connecting rod.
    pub rod_length: f32,
    /// Angle of this throw at crank angle 0 (0 = crank pin pointing at the cylinder).
    #[serde(default)]
    pub phase_deg: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartSpec {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Single shape at the part origin (shortcut for simple parts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    /// Shapes merged into this part (journals, ribs, bolts, ...), each placed in the part's
    /// local space with an optional colour. A part needs `shape`, `shapes`, or both.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<SubShape>,
    #[serde(default)]
    pub position: [f32; 3],
    /// Euler rotation in degrees, applied X then Y then Z.
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    /// Uniform size multiplier, applied before the rotation (1 = as modelled).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f32,
    #[serde(default = "default_color")]
    pub color: [f32; 3],
    #[serde(default)]
    pub material: Material,
    #[serde(default)]
    pub explode: ExplodeSpec,
    /// How the part moves while the mechanism runs; `None` for parts that stay still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
    /// A housing (block, head, covers) that the cutaway view slices open so the moving
    /// parts inside can be seen.
    #[serde(default, skip_serializing_if = "is_false")]
    pub cutaway: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SubShape {
    pub shape: Shape,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// 0 = paint/plastic/rubber, 1 = bare metal.
    #[serde(default)]
    pub metallic: f32,
    /// 0 = mirror, 1 = fully matte.
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Surface texture the renderer adds procedurally (no image textures needed).
    #[serde(default)]
    pub finish: Finish,
}

/// Procedural surface finish, so large surfaces do not look like flat plastic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    /// Perfectly smooth (paint, polished metal, glass).
    #[default]
    Smooth,
    /// Sand-cast metal: fine, even grain.
    Cast,
    /// Brushed or turned metal: fine streaks.
    Brushed,
    /// Wrinkle/crinkle paint, as on valve covers.
    Wrinkle,
    /// Moulded plastic or rubber: very soft texture.
    Moulded,
}

impl Finish {
    pub fn code(self) -> f32 {
        match self {
            Finish::Smooth => 0.0,
            Finish::Cast => 1.0,
            Finish::Brushed => 2.0,
            Finish::Wrinkle => 3.0,
            Finish::Moulded => 4.0,
        }
    }
}

impl Default for Material {
    fn default() -> Self {
        Self {
            metallic: 0.0,
            roughness: default_roughness(),
            finish: Finish::Smooth,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExplodeSpec {
    /// Direction the part moves when the assembly is pulled apart (any length; normalized later).
    /// All zeros = move away from the model centre.
    #[serde(default)]
    pub dir: [f32; 3],
    /// Assembly stage. Stage 0 separates first.
    #[serde(default)]
    pub stage: u32,
    /// How far this part travels relative to the others. 0 keeps it in place.
    #[serde(default = "one")]
    pub scale: f32,
}

impl Default for ExplodeSpec {
    fn default() -> Self {
        Self {
            dir: [0.0; 3],
            stage: 0,
            scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Shape {
    Box {
        size: [f32; 3],
    },
    /// Box with rounded vertical edges and bevelled rims.
    RoundedBox {
        size: [f32; 3],
        radius: f32,
    },
    /// Along Y, centred.
    Cylinder {
        radius: f32,
        height: f32,
        #[serde(default = "default_segments")]
        segments: u32,
    },
    Sphere {
        radius: f32,
    },
    /// Revolve a (radius, y) profile around Y. Walk the profile with the material on the left.
    Lathe {
        profile: Vec<[f32; 2]>,
        #[serde(default = "default_lathe_segments")]
        segments: u32,
    },
    /// Extrude an outline in the XZ plane along Y (centred), optionally with holes.
    Extrude {
        outline: Vec<[f32; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f32; 2]>>,
        height: f32,
    },
    /// Circular tube swept along a 3D path (springs, pipes, belts).
    Tube {
        path: Vec<[f32; 3]>,
        radius: f32,
        #[serde(default = "default_sides")]
        sides: u32,
        #[serde(default)]
        closed: bool,
    },
    Torus {
        major_radius: f32,
        minor_radius: f32,
    },
    /// Spur gear / sprocket in the XZ plane, thickness along Y.
    Gear {
        teeth: u32,
        root_radius: f32,
        tip_radius: f32,
        thickness: f32,
        #[serde(default)]
        bore_radius: f32,
    },
    /// A model made in Blender and built into the app ([`crate::assets::model`]), standing
    /// on the origin, at `scale` times its own size. It carries its own colours and
    /// simpler versions of itself for when it is far away.
    Asset {
        name: String,
        #[serde(default = "one")]
        scale: f32,
    },
}

fn default_color() -> [f32; 3] {
    [0.7, 0.7, 0.75]
}
fn default_roughness() -> f32 {
    0.6
}
fn default_segments() -> u32 {
    32
}
fn default_lathe_segments() -> u32 {
    48
}
fn default_sides() -> u32 {
    12
}
fn one() -> f32 {
    1.0
}
fn four_stroke_cycle() -> f32 {
    720.0
}
fn is_one(v: &f32) -> bool {
    *v == 1.0
}
fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Error, PartialEq)]
pub enum SpecError {
    #[error("spec has no parts")]
    Empty,
    #[error("too many parts ({0}, max {MAX_PARTS})")]
    TooManyParts(usize),
    #[error("duplicate part id `{0}`")]
    DuplicateId(String),
    #[error("part `{0}` has an empty name")]
    EmptyName(String),
    #[error("part `{0}`: {1}")]
    BadValue(String, &'static str),
    #[error("mechanism: {0}")]
    BadMechanism(&'static str),
}

fn finite3(a: &[f32; 3]) -> bool {
    a.iter().all(|v| v.is_finite())
}

fn size_ok(v: f32) -> bool {
    v.is_finite() && v > 0.0 && v < 1.0e4
}

fn unit_ok(v: &[f32; 3]) -> bool {
    finite3(v) && v.iter().map(|c| c * c).sum::<f32>() > 1e-6
}

impl Motion {
    /// The same motion for a part moved by `d` in world space (pivots, crank centres and
    /// spring bases move with it; directions stay the same).
    pub fn translated(&self, d: [f32; 3]) -> Motion {
        let add = |p: [f32; 3]| [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        let mut m = self.clone();
        match &mut m {
            Motion::Rotate { pivot, .. } => *pivot = add(*pivot),
            Motion::Piston { crank } | Motion::Rod { crank } => crank.centre = add(crank.centre),
            Motion::Valve { .. } => {}
            Motion::Spring { base, .. } => *base = add(*base),
            Motion::Glow { fill, .. } => {
                if let Some(f) = fill {
                    f.top = add(f.top);
                    f.crank.centre = add(f.crank.centre);
                }
            }
        }
        m
    }

    /// Checks a motion. Returns a short reason on failure.
    pub fn check(&self) -> Result<(), &'static str> {
        let angle_ok = |a: f32| a.is_finite() && a.abs() < 1.0e5;
        match self {
            Motion::Rotate { axis, pivot, ratio } => {
                (unit_ok(axis) && finite3(pivot) && ratio.is_finite() && ratio.abs() <= 100.0)
                    .then_some(())
                    .ok_or("rotate needs a non-zero axis, a finite pivot and |ratio| <= 100")
            }
            Motion::Piston { crank } | Motion::Rod { crank } => {
                let a = glam::Vec3::from(crank.axis);
                let s = glam::Vec3::from(crank.slide);
                if !unit_ok(&crank.axis) || !unit_ok(&crank.slide) || !finite3(&crank.centre) {
                    return Err("crank needs finite axis, slide and centre");
                }
                if a.normalize().cross(s.normalize()).length() < 0.5 {
                    return Err("crank slide must be roughly perpendicular to its axis");
                }
                (size_ok(crank.radius)
                    && size_ok(crank.rod_length)
                    && crank.rod_length > crank.radius * 1.2
                    && angle_ok(crank.phase_deg))
                .then_some(())
                .ok_or("crank needs 0 < radius and a rod longer than 1.2 x the radius")
            }
            Motion::Valve {
                dir,
                lift,
                peak_deg,
                duration_deg,
            } => (unit_ok(dir)
                && size_ok(*lift)
                && angle_ok(*peak_deg)
                && duration_deg.is_finite()
                && (1.0..=720.0).contains(duration_deg))
            .then_some(())
            .ok_or("valve needs a direction, lift > 0 and a duration of 1..=720 degrees"),
            Motion::Spring {
                dir,
                base,
                length,
                lift,
                peak_deg,
                duration_deg,
            } => (unit_ok(dir)
                && finite3(base)
                && size_ok(*length)
                && size_ok(*lift)
                && lift < length
                && angle_ok(*peak_deg)
                && (1.0..=720.0).contains(duration_deg))
            .then_some(())
            .ok_or("spring needs a direction, length > lift > 0 and a duration of 1..=720"),
            Motion::Glow {
                start_deg,
                duration_deg,
                fill,
            } => (angle_ok(*start_deg)
                && (1.0..=720.0).contains(duration_deg)
                && fill.is_none_or(|f| {
                    size_ok(f.height)
                        && finite3(&f.top)
                        && Motion::Piston { crank: f.crank }.check().is_ok()
                }))
            .then_some(())
            .ok_or("glow needs a duration of 1..=720 degrees"),
        }
    }
}

impl Shape {
    /// Checks a single shape. Returns a short reason on failure.
    pub fn check(&self) -> Result<(), &'static str> {
        match self {
            Shape::Box { size } => size
                .iter()
                .all(|&s| size_ok(s))
                .then_some(())
                .ok_or("box size must be positive"),
            Shape::RoundedBox { size, radius } => {
                if !size.iter().all(|&s| size_ok(s)) {
                    return Err("box size must be positive");
                }
                (radius.is_finite() && *radius >= 0.0)
                    .then_some(())
                    .ok_or("radius must be >= 0")
            }
            Shape::Cylinder {
                radius,
                height,
                segments,
            } => {
                if !size_ok(*radius) || !size_ok(*height) {
                    return Err("cylinder size must be positive");
                }
                (3..=256)
                    .contains(segments)
                    .then_some(())
                    .ok_or("segments must be 3..=256")
            }
            Shape::Sphere { radius } => size_ok(*radius)
                .then_some(())
                .ok_or("sphere radius must be positive"),
            Shape::Lathe { profile, segments } => {
                if !(2..=1024).contains(&profile.len()) {
                    return Err("lathe profile needs 2..=1024 points");
                }
                if !profile
                    .iter()
                    .all(|p| p[0].is_finite() && p[1].is_finite() && p[0] >= 0.0 && p[0] < 1e4)
                {
                    return Err("lathe profile radii must be finite and >= 0");
                }
                (3..=256)
                    .contains(segments)
                    .then_some(())
                    .ok_or("segments must be 3..=256")
            }
            Shape::Extrude {
                outline,
                holes,
                height,
            } => {
                if !(3..=4096).contains(&outline.len()) || holes.len() > 64 {
                    return Err("extrude needs 3..=4096 outline points and at most 64 holes");
                }
                let ok =
                    |pts: &Vec<[f32; 2]>| pts.iter().all(|p| p[0].is_finite() && p[1].is_finite());
                if !ok(outline)
                    || !holes
                        .iter()
                        .all(|h| h.len() >= 3 && h.len() <= 4096 && ok(h))
                {
                    return Err("extrude points must be finite; holes need 3..=4096 points");
                }
                size_ok(*height)
                    .then_some(())
                    .ok_or("extrude height must be positive")
            }
            Shape::Tube {
                path,
                radius,
                sides,
                ..
            } => {
                if !(2..=8192).contains(&path.len()) || !path.iter().all(finite3) {
                    return Err("tube path needs 2..=8192 finite points");
                }
                if !size_ok(*radius) || !(3..=64).contains(sides) {
                    return Err("tube radius must be positive and sides 3..=64");
                }
                Ok(())
            }
            Shape::Torus {
                major_radius,
                minor_radius,
            } => (size_ok(*major_radius) && size_ok(*minor_radius))
                .then_some(())
                .ok_or("torus radii must be positive"),
            Shape::Asset { name, scale } => {
                if !size_ok(*scale) {
                    return Err("a model's scale must be positive");
                }
                crate::assets::model(name)
                    .map(|_| ())
                    .ok_or("no built-in model has that name")
            }
            Shape::Gear {
                teeth,
                root_radius,
                tip_radius,
                thickness,
                bore_radius,
            } => {
                if !(3..=512).contains(teeth) {
                    return Err("gear teeth must be 3..=512");
                }
                if !size_ok(*root_radius)
                    || !size_ok(*thickness)
                    || !(tip_radius > root_radius && tip_radius.is_finite())
                {
                    return Err("gear needs 0 < root_radius < tip_radius and positive thickness");
                }
                (bore_radius.is_finite() && *bore_radius >= 0.0 && bore_radius < root_radius)
                    .then_some(())
                    .ok_or("gear bore must be smaller than the root radius")
            }
        }
    }
}

impl AssemblySpec {
    pub fn from_json(json: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let spec: AssemblySpec = serde_json::from_str(json)?;
        spec.validate()?;
        Ok(spec)
    }

    /// Checks everything a mesh builder or the renderer would otherwise choke on.
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.parts.is_empty() {
            return Err(SpecError::Empty);
        }
        if self.parts.len() > MAX_PARTS {
            return Err(SpecError::TooManyParts(self.parts.len()));
        }
        let mut seen = HashSet::new();
        for p in &self.parts {
            let bad = |why: &'static str| SpecError::BadValue(p.id.clone(), why);
            if !seen.insert(p.id.as_str()) {
                return Err(SpecError::DuplicateId(p.id.clone()));
            }
            if p.name.trim().is_empty() {
                return Err(SpecError::EmptyName(p.id.clone()));
            }
            if !finite3(&p.position) || !finite3(&p.rotation_deg) || !finite3(&p.explode.dir) {
                return Err(bad("non-finite number"));
            }
            if !(p.scale.is_finite() && (0.05..=20.0).contains(&p.scale)) {
                return Err(bad("scale must be 0.05..=20"));
            }
            let colour_ok = |c: &[f32; 3]| finite3(c) && c.iter().all(|v| (0.0..=1.0).contains(v));
            if !colour_ok(&p.color) {
                return Err(bad("color must be 0..=1"));
            }
            let m = p.material;
            if !(0.0..=1.0).contains(&m.metallic) || !(0.0..=1.0).contains(&m.roughness) {
                return Err(bad("metallic and roughness must be 0..=1"));
            }
            if !(p.explode.scale.is_finite() && (0.0..=10.0).contains(&p.explode.scale)) {
                return Err(bad("explode scale must be 0..=10"));
            }
            if p.shape.is_none() && p.shapes.is_empty() {
                return Err(bad("part has no shape"));
            }
            if let Some(shape) = &p.shape {
                shape.check().map_err(bad)?;
            }
            if p.shapes.len() > MAX_SUBSHAPES {
                return Err(bad("too many shapes"));
            }
            if let Some(m) = &p.motion {
                m.check().map_err(bad)?;
            }
            for s in &p.shapes {
                s.shape.check().map_err(bad)?;
                if !finite3(&s.position)
                    || !finite3(&s.rotation_deg)
                    || !s.color.as_ref().is_none_or(colour_ok)
                {
                    return Err(bad("shape has a bad position, rotation or colour"));
                }
            }
        }
        if let Some(m) = &self.mechanism {
            let ok = |v: f32| (0.0..1.0e5).contains(&v);
            if !(m.cycle_deg.is_finite() && (90.0..=1440.0).contains(&m.cycle_deg)) {
                return Err(SpecError::BadMechanism("cycle must be 90..=1440 degrees"));
            }
            if m.firing_deg.len() > 64 || !m.firing_deg.iter().all(|a| a.is_finite()) {
                return Err(SpecError::BadMechanism("at most 64 finite firing angles"));
            }
            if ![
                m.bore_mm,
                m.stroke_mm,
                m.compression_ratio,
                m.idle_rpm,
                m.redline_rpm,
            ]
            .into_iter()
            .all(ok)
                || m.redline_rpm < m.idle_rpm
            {
                return Err(SpecError::BadMechanism(
                    "sizes and speeds must be >= 0, redline >= idle",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: &str) -> PartSpec {
        PartSpec {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            shape: Some(Shape::Box {
                size: [1.0, 1.0, 1.0],
            }),
            shapes: vec![],
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: 1.0,
            color: default_color(),
            material: Material::default(),
            explode: ExplodeSpec::default(),
            motion: None,
            cutaway: false,
        }
    }

    fn spec(parts: Vec<PartSpec>) -> AssemblySpec {
        AssemblySpec {
            name: "x".into(),
            parts,
            mechanism: None,
        }
    }

    #[test]
    fn checks_motions_and_mechanism() {
        let crank = Crank {
            axis: [1.0, 0.0, 0.0],
            centre: [0.0; 3],
            slide: [0.0, 1.0, 0.0],
            radius: 4.0,
            rod_length: 14.0,
            phase_deg: 0.0,
        };
        let mut p = part("a");
        p.motion = Some(Motion::Piston { crank });
        assert!(spec(vec![p.clone()]).validate().is_ok());
        // Slide along the crank axis is not a slider-crank.
        p.motion = Some(Motion::Piston {
            crank: Crank {
                slide: [1.0, 0.0, 0.0],
                ..crank
            },
        });
        assert!(spec(vec![p.clone()]).validate().is_err());
        p.motion = Some(Motion::Rod {
            crank: Crank {
                rod_length: 4.0,
                ..crank
            },
        });
        assert!(spec(vec![p.clone()]).validate().is_err());
        p.motion = Some(Motion::Spring {
            dir: [0.0, 1.0, 0.0],
            base: [0.0; 3],
            length: 1.0,
            lift: 2.0,
            peak_deg: 0.0,
            duration_deg: 200.0,
        });
        assert!(spec(vec![p.clone()]).validate().is_err());
        p.motion = Some(Motion::Rotate {
            axis: [0.0; 3],
            pivot: [0.0; 3],
            ratio: 1.0,
        });
        assert!(spec(vec![p.clone()]).validate().is_err());

        let mut s = spec(vec![part("b")]);
        s.mechanism = Some(Mechanism {
            cycle_deg: 720.0,
            firing_deg: vec![0.0, 540.0, 180.0, 360.0],
            bore_mm: 86.0,
            stroke_mm: 86.0,
            compression_ratio: 11.0,
            idle_rpm: 800.0,
            redline_rpm: 8000.0,
        });
        assert!(s.validate().is_ok());
        let cc = s.mechanism.as_ref().unwrap().displacement_cc();
        assert!((cc - 1998.0).abs() < 5.0, "{cc}");
        s.mechanism.as_mut().unwrap().redline_rpm = 100.0;
        assert!(s.validate().is_err());
    }

    #[test]
    fn rejects_empty_and_duplicate() {
        assert_eq!(spec(vec![]).validate(), Err(SpecError::Empty));
        assert_eq!(
            spec(vec![part("a"), part("a")]).validate(),
            Err(SpecError::DuplicateId("a".into()))
        );
    }

    #[test]
    fn rejects_nan_and_zero_size() {
        let mut p = part("a");
        p.position = [f32::NAN, 0.0, 0.0];
        assert!(spec(vec![p]).validate().is_err());
        let mut p = part("b");
        p.shape = Some(Shape::Box {
            size: [1.0, 0.0, 1.0],
        });
        assert!(spec(vec![p]).validate().is_err());
    }

    #[test]
    fn rejects_bad_new_shapes() {
        let bad_shapes = [
            Shape::Lathe {
                profile: vec![[0.0, 0.0]],
                segments: 32,
            },
            Shape::Lathe {
                profile: vec![[-1.0, 0.0], [1.0, 1.0]],
                segments: 32,
            },
            Shape::Extrude {
                outline: vec![[0.0, 0.0], [1.0, 0.0]],
                holes: vec![],
                height: 1.0,
            },
            Shape::Tube {
                path: vec![[0.0; 3]],
                radius: 1.0,
                sides: 8,
                closed: false,
            },
            Shape::Gear {
                teeth: 20,
                root_radius: 2.0,
                tip_radius: 1.0,
                thickness: 1.0,
                bore_radius: 0.0,
            },
            Shape::Gear {
                teeth: 20,
                root_radius: 2.0,
                tip_radius: 3.0,
                thickness: 1.0,
                bore_radius: 2.5,
            },
        ];
        for s in bad_shapes {
            let mut p = part("a");
            p.shape = Some(s.clone());
            assert!(spec(vec![p]).validate().is_err(), "accepted {s:?}");
        }
        let mut p = part("a");
        p.shapes.push(SubShape {
            shape: Shape::Sphere { radius: -1.0 },
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            color: None,
        });
        assert!(spec(vec![p]).validate().is_err());
        let mut p = part("a");
        p.shape = None;
        assert!(
            spec(vec![p]).validate().is_err(),
            "part without shapes accepted"
        );
        let mut p = part("a");
        p.material.metallic = 2.0;
        assert!(spec(vec![p]).validate().is_err());
    }

    #[test]
    fn parses_json_with_defaults() {
        let json = r#"{"name":"t","parts":[{"id":"p","name":"Piston",
            "shape":{"type":"cylinder","radius":1.0,"height":2.0}}]}"#;
        let spec = AssemblySpec::from_json(json).unwrap();
        assert!(matches!(
            spec.parts[0].shape,
            Some(Shape::Cylinder { segments: 32, .. })
        ));
        assert_eq!(spec.parts[0].explode.scale, 1.0);
        assert_eq!(spec.parts[0].material.roughness, 0.6);
    }

    #[test]
    fn garbage_json_is_an_error_not_a_panic() {
        assert!(AssemblySpec::from_json("{not json").is_err());
        assert!(AssemblySpec::from_json(r#"{"name":"t","parts":[{"id":"p"}]}"#).is_err());
    }
}
