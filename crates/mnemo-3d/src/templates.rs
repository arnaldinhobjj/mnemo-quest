//! Hand-built template models (PLAN.md §8.1 step 2). The AI picks and parameterizes one of
//! these when a template fits, which is far more reliable than a freeform spec.
//!
//! Units are centimetres. Axes: X = crankshaft axis (timing end at -X, flywheel at +X),
//! Y = up, Z = intake side (+Z) / exhaust side (-Z).

use glam::{Vec2, Vec3};

use crate::mesh::{circle_outline, convex_hull, rounded_rect};
use crate::spec::{AssemblySpec, ExplodeSpec, Finish, Material, PartSpec, Shape, SubShape};

// ---------------------------------------------------------------------------------------------
// Small builders
// ---------------------------------------------------------------------------------------------

/// Rotation that turns a shape's local Y axis into world X. For an extrusion, an outline point
/// (u, v) then lands at world (y = -u, z = v); use [`zy`] to write outlines as (z, y).
const ALONG_X: [f32; 3] = [0.0, 0.0, -90.0];
const NO_ROT: [f32; 3] = [0.0; 3];

fn zy(p: Vec2) -> [f32; 2] {
    [-p.y, p.x]
}
fn ring_zy(points: &[Vec2]) -> Vec<[f32; 2]> {
    points.iter().map(|p| zy(*p)).collect()
}
fn ring_xz(points: &[Vec2]) -> Vec<[f32; 2]> {
    points.iter().map(|p| p.to_array()).collect()
}

fn cyl(radius: f32, height: f32) -> Shape {
    Shape::Cylinder {
        radius,
        height,
        segments: 40,
    }
}
fn hex(radius: f32, height: f32) -> Shape {
    Shape::Lathe {
        profile: vec![[0.0, 0.0], [radius, 0.0], [radius, height], [0.0, height]],
        segments: 6,
    }
}
fn lathe(profile: &[[f32; 2]], segments: u32) -> Shape {
    Shape::Lathe {
        profile: profile.to_vec(),
        segments,
    }
}
fn rbox(size: [f32; 3], radius: f32) -> Shape {
    Shape::RoundedBox { size, radius }
}
fn bx(size: [f32; 3]) -> Shape {
    Shape::Box { size }
}
fn extrude(outline: Vec<[f32; 2]>, holes: Vec<Vec<[f32; 2]>>, height: f32) -> Shape {
    Shape::Extrude {
        outline,
        holes,
        height,
    }
}
fn tube(path: &[Vec3], radius: f32, sides: u32) -> Shape {
    Shape::Tube {
        path: path.iter().map(|p| p.to_array()).collect(),
        radius,
        sides,
        closed: false,
    }
}
fn at(shape: Shape, position: [f32; 3], rotation_deg: [f32; 3]) -> SubShape {
    SubShape {
        shape,
        position,
        rotation_deg,
        color: None,
    }
}
fn painted(shape: Shape, position: [f32; 3], rotation_deg: [f32; 3], color: [f32; 3]) -> SubShape {
    SubShape {
        shape,
        position,
        rotation_deg,
        color: Some(color),
    }
}

fn bezier(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, steps: usize) -> Vec<Vec3> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            p0 * u * u * u + p1 * 3.0 * u * u * t + p2 * 3.0 * u * t * t + p3 * t * t * t
        })
        .collect()
}

/// Material presets.
pub(crate) struct Mat {
    pub(crate) color: [f32; 3],
    pub(crate) metallic: f32,
    pub(crate) roughness: f32,
    pub(crate) finish: Finish,
}
pub(crate) const CAST_ALUMINIUM: Mat = Mat {
    color: [0.7, 0.71, 0.73],
    metallic: 0.55,
    roughness: 0.6,
    finish: Finish::Cast,
};
pub(crate) const MACHINED_ALUMINIUM: Mat = Mat {
    color: [0.74, 0.75, 0.77],
    metallic: 0.95,
    roughness: 0.38,
    finish: Finish::Brushed,
};
pub(crate) const POLISHED_STEEL: Mat = Mat {
    color: [0.62, 0.63, 0.65],
    metallic: 1.0,
    roughness: 0.2,
    finish: Finish::Smooth,
};
pub(crate) const FORGED_STEEL: Mat = Mat {
    color: [0.5, 0.51, 0.54],
    metallic: 1.0,
    roughness: 0.35,
    finish: Finish::Cast,
};
pub(crate) const DARK_STEEL: Mat = Mat {
    color: [0.3, 0.31, 0.33],
    metallic: 1.0,
    roughness: 0.38,
    finish: Finish::Brushed,
};
pub(crate) const RED_POWDERCOAT: Mat = Mat {
    color: [0.62, 0.05, 0.04],
    metallic: 0.1,
    roughness: 0.35,
    finish: Finish::Wrinkle,
};
pub(crate) const BLACK_PLASTIC: Mat = Mat {
    color: [0.07, 0.07, 0.08],
    metallic: 0.0,
    roughness: 0.5,
    finish: Finish::Moulded,
};
pub(crate) const RUBBER: Mat = Mat {
    color: [0.035, 0.035, 0.04],
    metallic: 0.0,
    roughness: 0.85,
    finish: Finish::Moulded,
};
pub(crate) const BLACK_SATIN: Mat = Mat {
    color: [0.1, 0.1, 0.11],
    metallic: 0.5,
    roughness: 0.45,
    finish: Finish::Smooth,
};
pub(crate) const HEAT_TINTED_STEEL: Mat = Mat {
    color: [0.52, 0.44, 0.38],
    metallic: 1.0,
    roughness: 0.42,
    finish: Finish::Cast,
};
pub(crate) const CERAMIC: Mat = Mat {
    color: [0.93, 0.92, 0.88],
    metallic: 0.0,
    roughness: 0.25,
    finish: Finish::Smooth,
};
pub(crate) const BLUE_PAINT: Mat = Mat {
    color: [0.08, 0.22, 0.55],
    metallic: 0.2,
    roughness: 0.35,
    finish: Finish::Smooth,
};
pub(crate) const GASKET: Mat = Mat {
    color: [0.3, 0.32, 0.31],
    metallic: 0.7,
    roughness: 0.4,
    finish: Finish::Brushed,
};

const BOLT_TINT: [f32; 3] = [0.28, 0.28, 0.3];

struct PartBuilder(PartSpec);

impl PartBuilder {
    fn new(id: impl Into<String>, name: impl Into<String>, description: &str, mat: &Mat) -> Self {
        Self(PartSpec {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            shape: None,
            shapes: vec![],
            position: [0.0; 3],
            rotation_deg: [0.0; 3],
            scale: 1.0,
            color: mat.color,
            material: Material {
                metallic: mat.metallic,
                roughness: mat.roughness,
                finish: mat.finish,
            },
            explode: ExplodeSpec::default(),
            motion: None,
            cutaway: false,
        })
    }
    fn placed(mut self, position: [f32; 3], rotation_deg: [f32; 3]) -> Self {
        self.0.position = position;
        self.0.rotation_deg = rotation_deg;
        self
    }
    fn with(mut self, shape: SubShape) -> Self {
        self.0.shapes.push(shape);
        self
    }
    fn with_all(mut self, shapes: impl IntoIterator<Item = SubShape>) -> Self {
        self.0.shapes.extend(shapes);
        self
    }
    fn explode(mut self, dir: [f32; 3], stage: u32, scale: f32) -> PartSpec {
        self.0.explode = ExplodeSpec { dir, stage, scale };
        self.0
    }
}

mod engine;
mod palace;
pub use engine::engine_demo;
pub use palace::{
    demo_houses, item_facing, item_floor, item_view, items_through_floor, lookup, object_shapes,
    palace, palace_plan, palace_with_roofs, rooms_for, Block, FloorPlan, HousePlan, PalaceHouse,
    PalaceObject, PalacePick, PalacePlan, Stand, BASES, COVERINGS, EYE_HEIGHT, STAND_RADIUS,
    STYLES, TOPPERS,
};
