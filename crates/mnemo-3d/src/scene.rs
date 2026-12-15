//! A renderable, explodable scene built from an Assembly Spec or an imported glTF.

use glam::{Mat4, Vec3};

use crate::mesh::{self, Mesh};
use crate::pick::{ray_mesh, Aabb, Ray};
use crate::spec::{AssemblySpec, Crank, Mechanism, Motion, PartSpec, Shape};

#[derive(Debug, Clone)]
pub struct ScenePart {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Mesh in the part's local space.
    pub mesh: Mesh,
    /// Simpler versions of `mesh` for when the part is far away, the least simple first.
    /// Empty when the part has only the one (see [`Scene::from_spec_detailed`]).
    pub lods: Vec<Mesh>,
    /// Cached bounds of `mesh` (local space).
    pub bounds: Aabb,
    /// Local-to-world matrix when the assembly is fully assembled.
    pub rest: Mat4,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub finish: crate::spec::Finish,
    /// Unit direction the part travels when exploded.
    pub explode_dir: Vec3,
    /// Multiplier on the travel distance (0 = the part stays put).
    pub explode_scale: f32,
    pub stage: u32,
    /// How the part moves while the mechanism runs.
    pub motion: Option<Motion>,
    /// Sliced open in the cutaway view.
    pub cutaway: bool,
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub name: String,
    pub parts: Vec<ScenePart>,
    pub mechanism: Option<Mechanism>,
}

/// Everything that places the parts for one frame: how far the model is pulled apart and
/// where the crank is.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pose {
    /// Explode amount, 0 = assembled, 1 = fully apart.
    pub explode: f32,
    /// How far parts travel at explode 1 (before each part's own scale).
    pub distance: f32,
    /// Crank angle in degrees (unbounded; motions wrap it themselves).
    pub crank_deg: f32,
    /// Whether effects that only exist while running (combustion glows) are shown.
    pub running: bool,
    /// Cutaway plane (unit normal, offset): parts marked `cutaway` lose the side the normal
    /// points to, for drawing and for picking.
    pub cut: Option<(Vec3, f32)>,
}

impl Pose {
    pub fn new(explode: f32, distance: f32, crank_deg: f32) -> Self {
        Self {
            explode,
            distance,
            crank_deg,
            running: true,
            cut: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PickHit {
    pub index: usize,
    pub distance: f32,
}

/// Fraction of the explode range spent staggering stages (0 = all parts move together).
const STAGGER: f32 = 0.5;

/// Builds the mesh for one spec shape, in its own local space.
pub fn build_shape(shape: &Shape) -> Mesh {
    build_shape_at(shape, 0)
}

/// `n` segments at a level of detail: halved for each level, but never under `least`.
fn coarser(n: u32, level: usize, least: u32) -> u32 {
    (n >> level.min(4)).max(least.min(n))
}

/// The mesh for one spec shape at a level of detail: 0 is [`build_shape`], and each next
/// level spends about half the segments on round shapes (for parts seen from far away).
/// A built-in model brings its own levels.
pub fn build_shape_at(shape: &Shape, level: usize) -> Mesh {
    if level == 0 {
        return full_shape(shape);
    }
    match shape {
        Shape::RoundedBox { size, .. } if level >= 2 => mesh::box_mesh(*size),
        Shape::Cylinder {
            radius,
            height,
            segments,
        } => mesh::cylinder_mesh(*radius, *height, coarser(*segments, level, 6)),
        Shape::Sphere { radius } => {
            mesh::sphere_mesh(*radius, coarser(16, level, 5), coarser(32, level, 8))
        }
        Shape::Lathe { profile, segments } => {
            mesh::lathe_mesh(profile, coarser(*segments, level, 8), 30.0)
        }
        Shape::Tube {
            path,
            radius,
            sides,
            closed,
        } => {
            let pts: Vec<Vec3> = path.iter().map(|p| Vec3::from(*p)).collect();
            mesh::tube_mesh(&pts, *radius, coarser(*sides, level, 4), *closed)
        }
        Shape::Torus {
            major_radius,
            minor_radius,
        } => {
            let around = coarser(64, level, 12);
            let path: Vec<Vec3> = (0..around)
                .map(|i| {
                    let a = i as f32 / around as f32 * std::f32::consts::TAU;
                    Vec3::new(a.cos() * major_radius, 0.0, a.sin() * major_radius)
                })
                .collect();
            mesh::tube_mesh(&path, *minor_radius, coarser(20, level, 5), true)
        }
        Shape::Asset { name, scale } => asset_mesh(name, *scale, level),
        other => full_shape(other),
    }
}

/// A built-in model at a level of detail (an unknown name gives an empty mesh, which
/// `Shape::check` reports).
fn asset_mesh(name: &str, scale: f32, level: usize) -> Mesh {
    crate::assets::model(name).map_or_else(Mesh::default, |m| {
        let lod = &m.lods[level.min(crate::assets::DETAIL_LEVELS - 1)];
        if scale == 1.0 {
            lod.clone()
        } else {
            lod.transformed(Mat4::from_scale(Vec3::splat(scale)))
        }
    })
}

fn full_shape(shape: &Shape) -> Mesh {
    match shape {
        Shape::Asset { name, scale } => asset_mesh(name, *scale, 0),
        Shape::Box { size } => mesh::box_mesh(*size),
        Shape::RoundedBox { size, radius } => mesh::rounded_box_mesh(*size, *radius),
        Shape::Cylinder {
            radius,
            height,
            segments,
        } => mesh::cylinder_mesh(*radius, *height, *segments),
        Shape::Sphere { radius } => mesh::sphere_mesh(*radius, 16, 32),
        Shape::Lathe { profile, segments } => mesh::lathe_mesh(profile, *segments, 30.0),
        Shape::Extrude {
            outline,
            holes,
            height,
        } => mesh::extrude_mesh(outline, holes, *height),
        Shape::Tube {
            path,
            radius,
            sides,
            closed,
        } => {
            let pts: Vec<Vec3> = path.iter().map(|p| Vec3::from(*p)).collect();
            mesh::tube_mesh(&pts, *radius, *sides, *closed)
        }
        Shape::Torus {
            major_radius,
            minor_radius,
        } => mesh::torus_mesh(*major_radius, *minor_radius),
        Shape::Gear {
            teeth,
            root_radius,
            tip_radius,
            thickness,
            bore_radius,
        } => mesh::gear_mesh(*teeth, *root_radius, *tip_radius, *thickness, *bore_radius),
    }
}

/// A part's mesh in its own local space: its shape and sub-shapes merged.
pub fn part_mesh(p: &PartSpec) -> Mesh {
    part_mesh_at(p, 0)
}

/// [`part_mesh`] at a level of detail (see [`build_shape_at`]).
pub fn part_mesh_at(p: &PartSpec, level: usize) -> Mesh {
    let mut mesh = p
        .shape
        .as_ref()
        .map(|s| build_shape_at(s, level))
        .unwrap_or_default();
    for sub in &p.shapes {
        mesh.append(
            &build_shape_at(&sub.shape, level),
            mesh::transform(sub.position, sub.rotation_deg),
            sub.color,
        );
    }
    mesh
}

/// A part's placement: scale, then rotation, then translation.
pub fn rest_matrix(p: &PartSpec) -> Mat4 {
    mesh::transform(p.position, p.rotation_deg) * Mat4::from_scale(Vec3::splat(p.scale))
}

impl ScenePart {
    /// Builds one part. Its explode direction is left as given (zero = not set);
    /// [`Scene::from_spec`] fills missing ones from the whole assembly.
    pub fn from_spec(p: &PartSpec) -> ScenePart {
        let mesh = part_mesh(p);
        ScenePart {
            bounds: mesh.aabb(),
            id: p.id.clone(),
            name: p.name.clone(),
            description: p.description.clone(),
            mesh,
            lods: Vec::new(),
            rest: rest_matrix(p),
            color: p.color,
            metallic: p.material.metallic,
            roughness: p.material.roughness,
            finish: p.material.finish,
            explode_dir: Vec3::from(p.explode.dir).normalize_or_zero(),
            explode_scale: p.explode.scale,
            stage: p.explode.stage,
            motion: p.motion.clone(),
            cutaway: p.cutaway,
        }
    }
}

impl Scene {
    pub fn from_spec(spec: &AssemblySpec) -> Scene {
        let mut parts: Vec<ScenePart> = spec.parts.iter().map(ScenePart::from_spec).collect();
        fill_missing_explode_dirs(&mut parts);
        Scene {
            name: spec.name.clone(),
            parts,
            mechanism: spec.mechanism.clone(),
        }
    }

    /// [`Scene::from_spec`], with simpler versions of each part for when it is far away
    /// (for a scene with many objects, most of them small on screen: a memory palace).
    /// A level that saves less than a fifth of the triangles of the one before is left out.
    pub fn from_spec_detailed(spec: &AssemblySpec) -> Scene {
        let mut scene = Scene::from_spec(spec);
        for (part, p) in scene.parts.iter_mut().zip(&spec.parts) {
            let mut last = part.mesh.triangle_count();
            for level in 1..crate::assets::DETAIL_LEVELS {
                let lod = part_mesh_at(p, level);
                if lod.triangle_count() * 5 > last * 4 || lod.triangle_count() == 0 {
                    break;
                }
                last = lod.triangle_count();
                part.lods.push(lod);
            }
        }
        scene
    }

    /// Triangles drawn when every part is at a level of detail (0 = the full meshes).
    pub fn triangle_count_at(&self, level: usize) -> usize {
        self.parts
            .iter()
            .map(|p| match level.min(p.lods.len()) {
                0 => p.mesh.triangle_count(),
                l => p.lods[l - 1].triangle_count(),
            })
            .sum()
    }

    /// Gives every part without an explode direction one pointing away from the model's
    /// centre (call after adding parts).
    pub fn fill_missing_explode_dirs(&mut self) {
        fill_missing_explode_dirs(&mut self.parts);
    }

    /// True if any part moves when the mechanism runs.
    pub fn can_run(&self) -> bool {
        self.parts.iter().any(|p| p.motion.is_some())
    }

    /// True if any part is sliced open in the cutaway view.
    pub fn has_cutaway(&self) -> bool {
        self.parts.iter().any(|p| p.cutaway)
    }

    fn cycle_deg(&self) -> f32 {
        self.mechanism.as_ref().map_or(720.0, |m| m.cycle_deg)
    }

    /// World-space movement of a part caused by its motion at `crank_deg`, applied after
    /// its rest matrix and before the explode offset. Identity for parts that do not move.
    pub fn motion_matrix(&self, index: usize, crank_deg: f32) -> Mat4 {
        let cycle = self.cycle_deg();
        match &self.parts[index].motion {
            None | Some(Motion::Glow { fill: None, .. }) => Mat4::IDENTITY,
            Some(Motion::Glow {
                fill: Some(fill), ..
            }) => {
                // Stretch from the fixed top so the bottom stays on the falling crown.
                let k = CrankFrame::new(&fill.crank);
                let tdc = fill.crank.radius + fill.crank.rod_length;
                let drop = tdc - k.slide_distance(crank_deg + fill.crank.phase_deg);
                stretch(
                    k.slide,
                    Vec3::from(fill.top),
                    (fill.height + drop) / fill.height,
                )
            }
            Some(Motion::Rotate { axis, pivot, ratio }) => {
                let pivot = Vec3::from(*pivot);
                Mat4::from_translation(pivot)
                    * Mat4::from_axis_angle(
                        Vec3::from(*axis).normalize(),
                        (crank_deg * ratio).to_radians(),
                    )
                    * Mat4::from_translation(-pivot)
            }
            Some(Motion::Piston { crank }) => {
                let k = CrankFrame::new(crank);
                let now = k.slide_distance(crank_deg + crank.phase_deg);
                let rest = k.slide_distance(crank.phase_deg);
                Mat4::from_translation(k.slide * (now - rest))
            }
            Some(Motion::Rod { crank }) => {
                let k = CrankFrame::new(crank);
                k.rod_pose(crank_deg + crank.phase_deg) * k.rod_pose(crank.phase_deg).inverse()
            }
            Some(Motion::Valve {
                dir,
                lift,
                peak_deg,
                duration_deg,
            }) => {
                let l = lift * valve_bump(crank_deg - peak_deg, *duration_deg, cycle);
                Mat4::from_translation(Vec3::from(*dir).normalize() * l)
            }
            Some(Motion::Spring {
                dir,
                base,
                length,
                lift,
                peak_deg,
                duration_deg,
            }) => {
                let l = lift * valve_bump(crank_deg - peak_deg, *duration_deg, cycle);
                stretch(
                    Vec3::from(*dir).normalize(),
                    Vec3::from(*base),
                    (length - l) / length,
                )
            }
        }
    }

    /// Brightness 0..=1 of a glowing part (combustion) at `crank_deg`; 0 for other parts.
    pub fn glow(&self, index: usize, crank_deg: f32) -> f32 {
        match &self.parts[index].motion {
            Some(Motion::Glow {
                start_deg,
                duration_deg,
                ..
            }) => {
                let u = (crank_deg - start_deg).rem_euclid(self.cycle_deg()) / duration_deg;
                if u >= 1.0 {
                    0.0
                } else {
                    (u * 10.0).min(1.0) * (1.0 - u).powf(1.5)
                }
            }
            _ => 0.0,
        }
    }

    /// False for parts that only exist part of the time (a glow outside its window).
    pub fn visible(&self, index: usize, crank_deg: f32) -> bool {
        match self.parts[index].motion {
            Some(Motion::Glow { .. }) => self.glow(index, crank_deg) > 0.0,
            _ => true,
        }
    }

    /// Whether a part is drawn and pickable in a pose: glows only show while running.
    pub fn shown(&self, index: usize, pose: &Pose) -> bool {
        let glow = matches!(self.parts[index].motion, Some(Motion::Glow { .. }));
        (pose.running || !glow) && self.visible(index, pose.crank_deg)
    }

    pub fn max_stage(&self) -> u32 {
        self.parts.iter().map(|p| p.stage).max().unwrap_or(0)
    }

    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.mesh.triangle_count()).sum()
    }

    /// Bounds of the assembled (t = 0) model.
    pub fn bounds(&self) -> Aabb {
        self.bounds_at(0.0, 0.0)
    }

    /// Bounds with every part at explode amount `t`.
    pub fn bounds_at(&self, t: f32, distance: f32) -> Aabb {
        (0..self.parts.len())
            .map(|i| {
                self.parts[i]
                    .bounds
                    .transformed(self.part_matrix(i, t, distance))
            })
            .fold(Aabb::EMPTY, |a, b| a.union(&b))
    }

    /// A good default for how far parts travel at t = 1 (before each part's own scale).
    pub fn default_explode_distance(&self) -> f32 {
        self.bounds().radius() * 0.9
    }

    /// Eased, stage-staggered explosion progress for one part, in 0..=1.
    pub fn part_progress(&self, index: usize, t: f32) -> f32 {
        let max = self.max_stage();
        let stage = self.parts[index].stage.min(max);
        let (stagger, start) = if max == 0 {
            (0.0, 0.0)
        } else {
            (STAGGER, STAGGER * stage as f32 / max as f32)
        };
        let local = ((t.clamp(0.0, 1.0) - start) / (1.0 - stagger)).clamp(0.0, 1.0);
        local * local * (3.0 - 2.0 * local) // smoothstep
    }

    pub fn part_offset(&self, index: usize, t: f32, distance: f32) -> Vec3 {
        let p = &self.parts[index];
        p.explode_dir * distance * p.explode_scale * self.part_progress(index, t)
    }

    /// Local-to-world matrix of a part at explode amount `t`, with the crank at 0.
    pub fn part_matrix(&self, index: usize, t: f32, distance: f32) -> Mat4 {
        self.part_matrix_at(index, &Pose::new(t, distance, 0.0))
    }

    /// Local-to-world matrix of a part in a pose: its rest placement, then its motion,
    /// then the explode offset (so a running engine can also be pulled apart).
    pub fn part_matrix_at(&self, index: usize, pose: &Pose) -> Mat4 {
        Mat4::from_translation(self.part_offset(index, pose.explode, pose.distance))
            * self.motion_matrix(index, pose.crank_deg)
            * self.parts[index].rest
    }

    /// Nearest part under `ray` at explode amount `t`, with the crank at 0.
    pub fn pick(&self, ray: &Ray, t: f32, distance: f32) -> Option<PickHit> {
        self.pick_at(ray, &Pose::new(t, distance, 0.0))
    }

    /// Nearest visible part under `ray` in a pose.
    pub fn pick_at(&self, ray: &Ray, pose: &Pose) -> Option<PickHit> {
        let mut best: Option<PickHit> = None;
        for (index, part) in self.parts.iter().enumerate() {
            if !self.shown(index, pose) {
                continue;
            }
            // Through a cut-open part the ray starts where it crosses the cut plane.
            let mut ray = *ray;
            let mut skipped = 0.0;
            if let (true, Some((n, d))) = (part.cutaway, pose.cut) {
                let side = ray.origin.dot(n) - d;
                if side > 0.0 {
                    let towards = ray.dir.dot(n);
                    if towards >= 0.0 {
                        continue;
                    }
                    skipped = -side / towards;
                    ray.origin += ray.dir * skipped;
                }
            }
            let world = self.part_matrix_at(index, pose);
            // Cheap reject with the world-space box before testing triangles.
            let Some(box_t) = part.bounds.transformed(world).intersect(&ray) else {
                continue;
            };
            if best.is_some_and(|b| skipped + box_t > b.distance) {
                continue;
            }
            let local_ray = ray.transformed(world.inverse());
            if let Some(local_t) = ray_mesh(&local_ray, &part.mesh) {
                // The local ray direction is not unit length, but t is in the same parametrization.
                let t = skipped + local_t;
                if best.is_none_or(|b| t < b.distance) {
                    best = Some(PickHit { index, distance: t });
                }
            }
        }
        best
    }
}

/// Scales by `k` along the unit direction `d` only (I + (k - 1) d dᵀ), about `origin`.
fn stretch(d: Vec3, origin: Vec3, k: f32) -> Mat4 {
    let m = Mat4::from_cols(
        (Vec3::X + d * d.x * (k - 1.0)).extend(0.0),
        (Vec3::Y + d * d.y * (k - 1.0)).extend(0.0),
        (Vec3::Z + d * d.z * (k - 1.0)).extend(0.0),
        glam::Vec4::W,
    );
    Mat4::from_translation(origin) * m * Mat4::from_translation(-origin)
}

/// A smooth valve-lift bump in 0..=1: 1 at `offset` = 0, falling to 0 at ±duration/2, and
/// 0 for the rest of the cycle.
fn valve_bump(offset_deg: f32, duration_deg: f32, cycle_deg: f32) -> f32 {
    let u = (offset_deg + cycle_deg * 0.5).rem_euclid(cycle_deg) - cycle_deg * 0.5;
    if u.abs() >= duration_deg * 0.5 {
        0.0
    } else {
        let c = (std::f32::consts::PI * u / duration_deg).cos();
        c * c
    }
}

/// A slider-crank in world space: unit crank axis, unit slide direction and the third
/// direction the crank pin swings through.
struct CrankFrame {
    centre: Vec3,
    slide: Vec3,
    swing: Vec3,
    axis: Vec3,
    radius: f32,
    rod: f32,
}

impl CrankFrame {
    fn new(c: &Crank) -> Self {
        let axis = Vec3::from(c.axis).normalize();
        // Keep only the part of the slide direction perpendicular to the axis.
        let s = Vec3::from(c.slide);
        let slide = (s - axis * s.dot(axis)).normalize();
        Self {
            centre: Vec3::from(c.centre),
            slide,
            swing: axis.cross(slide),
            axis,
            radius: c.radius,
            rod: c.rod_length,
        }
    }

    /// Crank pin centre with the throw at `deg` (0 = pointing at the cylinder).
    fn pin(&self, deg: f32) -> Vec3 {
        let (s, c) = deg.to_radians().sin_cos();
        self.centre + (self.slide * c + self.swing * s) * self.radius
    }

    /// Distance from the crank axis to the wrist pin along the slide direction.
    fn slide_distance(&self, deg: f32) -> f32 {
        let (s, c) = deg.to_radians().sin_cos();
        self.radius * c + (self.rod * self.rod - self.radius * self.radius * s * s).sqrt()
    }

    /// Wrist pin centre with the throw at `deg`.
    fn wrist(&self, deg: f32) -> Vec3 {
        self.centre + self.slide * self.slide_distance(deg)
    }

    /// Placement of a rod modelled along the slide direction with its big end at the
    /// origin: at the crank pin, tilted so its small end meets the wrist pin.
    fn rod_pose(&self, deg: f32) -> Mat4 {
        let pin = self.pin(deg);
        let dir = (self.wrist(deg) - pin) / self.rod;
        // Angle from the slide direction, measured about the crank axis.
        let tilt = dir.dot(self.swing).atan2(dir.dot(self.slide));
        Mat4::from_translation(pin) * Mat4::from_axis_angle(self.axis, tilt)
    }
}

/// Parts without an explicit direction move away from the model centre.
fn fill_missing_explode_dirs(parts: &mut [ScenePart]) {
    let centres: Vec<Vec3> = parts
        .iter()
        .map(|p| p.bounds.transformed(p.rest).center())
        .collect();
    if centres.is_empty() {
        return;
    }
    let model_centre = centres.iter().copied().sum::<Vec3>() / centres.len() as f32;
    for (p, c) in parts.iter_mut().zip(centres) {
        if p.explode_dir.length_squared() < 0.5 {
            let away = (c - model_centre).normalize_or_zero();
            p.explode_dir = if away == Vec3::ZERO { Vec3::Y } else { away };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{ExplodeSpec, PartSpec};

    fn boxed(id: &str, pos: [f32; 3], dir: [f32; 3], stage: u32) -> PartSpec {
        PartSpec {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            shape: Some(Shape::Box { size: [1.0; 3] }),
            position: pos,
            rotation_deg: [0.0; 3],
            scale: 1.0,
            color: [0.5; 3],
            shapes: vec![],
            material: Default::default(),
            explode: ExplodeSpec {
                dir,
                stage,
                scale: 1.0,
            },
            motion: None,
            cutaway: false,
        }
    }

    fn two_part_scene() -> Scene {
        Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![
                boxed("a", [0.0; 3], [0.0, 1.0, 0.0], 0),
                boxed("b", [0.0, 0.0, 3.0], [0.0, 0.0, 1.0], 1),
            ],
            mechanism: None,
        })
    }

    #[test]
    fn explode_progress_is_monotonic_and_bounded() {
        let s = two_part_scene();
        for i in 0..2 {
            let mut last = -1.0;
            for k in 0..=100 {
                let p = s.part_progress(i, k as f32 / 100.0);
                assert!((0.0..=1.0).contains(&p));
                assert!(p >= last - 1e-6, "not monotonic");
                last = p;
            }
            assert_eq!(s.part_progress(i, 0.0), 0.0);
            assert!((s.part_progress(i, 1.0) - 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn later_stages_start_later() {
        let s = two_part_scene();
        let t = 0.25;
        assert!(s.part_progress(0, t) > 0.0);
        assert_eq!(s.part_progress(1, t), 0.0);
    }

    #[test]
    fn assembled_state_is_exact() {
        let s = two_part_scene();
        for i in 0..2 {
            assert_eq!(s.part_matrix(i, 0.0, 10.0), s.parts[i].rest);
        }
    }

    #[test]
    fn zero_scale_parts_stay_put_and_bounds_grow_when_exploded() {
        let mut spec = AssemblySpec {
            name: "t".into(),
            parts: vec![
                boxed("fixed", [0.0; 3], [0.0, 1.0, 0.0], 0),
                boxed("moving", [0.0, 2.0, 0.0], [0.0, 1.0, 0.0], 0),
            ],
            mechanism: None,
        };
        spec.parts[0].explode.scale = 0.0;
        let s = Scene::from_spec(&spec);
        assert_eq!(s.part_matrix(0, 1.0, 10.0), s.parts[0].rest);
        assert!(s.bounds_at(1.0, 10.0).max.y > s.bounds().max.y + 9.0);
    }

    #[test]
    fn missing_direction_points_away_from_centre() {
        let s = Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![
                boxed("l", [-2.0, 0.0, 0.0], [0.0; 3], 0),
                boxed("r", [2.0, 0.0, 0.0], [0.0; 3], 0),
            ],
            mechanism: None,
        });
        assert!(s.parts[0].explode_dir.x < -0.9);
        assert!(s.parts[1].explode_dir.x > 0.9);
    }

    #[test]
    fn picking_hits_nearest_part_and_follows_explosion() {
        let s = two_part_scene();
        // Looking down -Z at x=0,y=0 from far away: part b (z=3) is in front of part a (z=0).
        let ray = Ray {
            origin: Vec3::new(0.0, 0.0, 10.0),
            dir: -Vec3::Z,
        };
        assert_eq!(s.pick(&ray, 0.0, 5.0).unwrap().index, 1);
        // Fully exploded: b moved to z = 3 + 5, a moved up by 5 in Y, so the ray now hits only b.
        assert_eq!(s.pick(&ray, 1.0, 5.0).unwrap().index, 1);
        // A ray through where `a` ended up (y = 5) hits `a`, not `b`.
        let ray_a = Ray {
            origin: Vec3::new(0.0, 5.0, 10.0),
            dir: -Vec3::Z,
        };
        assert_eq!(s.pick(&ray_a, 1.0, 5.0).unwrap().index, 0);
        assert!(s.pick(&ray_a, 0.0, 5.0).is_none());
    }

    fn crank() -> Crank {
        Crank {
            axis: [1.0, 0.0, 0.0],
            centre: [0.0; 3],
            slide: [0.0, 1.0, 0.0],
            radius: 4.3,
            rod_length: 13.9,
            phase_deg: 0.0,
        }
    }

    fn moving(id: &str, motion: Motion) -> PartSpec {
        let mut p = boxed(id, [0.0; 3], [0.0, 1.0, 0.0], 0);
        p.motion = Some(motion);
        p
    }

    #[test]
    fn piston_follows_slider_crank() {
        let s = Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![moving("p", Motion::Piston { crank: crank() })],
            mechanism: None,
        });
        let y = |deg: f32| s.motion_matrix(0, deg).transform_point3(Vec3::ZERO).y;
        assert!(y(0.0).abs() < 1e-5, "modelled at top dead centre");
        // Bottom dead centre is one full stroke (2 x radius) lower.
        assert!((y(180.0) + 8.6).abs() < 1e-4, "{}", y(180.0));
        assert!((y(360.0)).abs() < 1e-4);
        // At 90° the piston is past mid-stroke because the rod is tilted.
        assert!(y(90.0) < -4.3);
    }

    #[test]
    fn rod_ends_stay_on_crank_pin_and_wrist_pin() {
        let c = crank();
        let k = CrankFrame::new(&c);
        let s = Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![moving("r", Motion::Rod { crank: c })],
            mechanism: None,
        });
        // Modelled at crank 0: big end at the pin (y = r), small end at the wrist pin.
        let big = Vec3::new(0.0, 4.3, 0.0);
        let small = Vec3::new(0.0, 4.3 + 13.9, 0.0);
        for deg in [0.0f32, 37.0, 90.0, 180.0, 255.0, 719.0] {
            let m = s.motion_matrix(0, deg);
            assert!(
                m.transform_point3(big).distance(k.pin(deg)) < 1e-3,
                "big end at {deg}"
            );
            assert!(
                m.transform_point3(small).distance(k.wrist(deg)) < 1e-3,
                "small end at {deg}"
            );
        }
    }

    #[test]
    fn rotation_ratio_and_valve_timing() {
        let s = Scene::from_spec(&AssemblySpec {
            name: "t".into(),
            parts: vec![
                moving(
                    "cam",
                    Motion::Rotate {
                        axis: [1.0, 0.0, 0.0],
                        pivot: [0.0, 10.0, 0.0],
                        ratio: 0.5,
                    },
                ),
                moving(
                    "valve",
                    Motion::Valve {
                        dir: [0.0, -1.0, 0.0],
                        lift: 1.0,
                        peak_deg: 465.0,
                        duration_deg: 240.0,
                    },
                ),
                moving(
                    "spring",
                    Motion::Spring {
                        dir: [0.0, -1.0, 0.0],
                        base: [0.0, -2.0, 0.0],
                        length: 4.0,
                        lift: 1.0,
                        peak_deg: 465.0,
                        duration_deg: 240.0,
                    },
                ),
                moving(
                    "flame",
                    Motion::Glow {
                        start_deg: 0.0,
                        duration_deg: 60.0,
                        fill: None,
                    },
                ),
            ],
            mechanism: None,
        });
        // The cam turns once every two crank turns.
        let p = Vec3::new(0.0, 12.0, 0.0);
        assert!(s.motion_matrix(0, 720.0).transform_point3(p).distance(p) < 1e-3);
        assert!(s.motion_matrix(0, 360.0).transform_point3(p).distance(p) > 3.9);
        // The valve opens fully at its peak, is shut half a duration away, and repeats.
        let lift = |deg: f32| -s.motion_matrix(1, deg).transform_point3(Vec3::ZERO).y;
        assert!((lift(465.0) - 1.0).abs() < 1e-5);
        assert!((lift(465.0 + 720.0) - 1.0).abs() < 1e-4);
        assert!(lift(345.0).abs() < 1e-5 && lift(100.0) == 0.0);
        assert!(lift(400.0) > 0.2 && lift(400.0) < 1.0);
        // The spring's top (at y = 2) moves down with the valve; its base stays put.
        let top = s
            .motion_matrix(2, 465.0)
            .transform_point3(Vec3::new(0.0, 2.0, 0.0));
        assert!((top.y - 1.0).abs() < 1e-4);
        let base = s
            .motion_matrix(2, 465.0)
            .transform_point3(Vec3::new(0.0, -2.0, 0.0));
        assert!((base.y + 2.0).abs() < 1e-4);
        // The flame shows only during its window and fades out.
        assert!(s.visible(3, 5.0) && !s.visible(3, 70.0) && !s.visible(3, 700.0));
        assert!(s.glow(3, 6.0) > s.glow(3, 40.0));
    }
}
