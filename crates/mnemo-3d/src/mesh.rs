//! Triangle meshes and the shape builders the Assembly Spec uses.
//!
//! Every builder emits triangles through [`Mesh::push_tri_facing`], which orients each
//! triangle to agree with its vertex normals. That keeps winding correct by construction
//! for lathes, extrusions with holes and swept tubes, and a test checks it for all shapes.

use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};

use crate::pick::Aabb;

/// Vertex colour whose alpha is 0 means "use the part's colour".
pub const NO_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Per-vertex colour override (alpha 1 = use this colour, alpha 0 = use the part colour).
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn aabb(&self) -> Aabb {
        Aabb::from_points(self.positions.iter().map(|p| Vec3::from(*p)))
    }

    pub fn push_vertex(&mut self, p: Vec3, n: Vec3) -> u32 {
        self.positions.push(p.into());
        self.normals.push(n.normalize_or_zero().into());
        self.colors.push(NO_COLOR);
        (self.positions.len() - 1) as u32
    }

    /// Adds a triangle wound so its face normal agrees with its vertex normals.
    /// Degenerate (zero-area) triangles are dropped.
    pub fn push_tri_facing(&mut self, a: u32, b: u32, c: u32) {
        let p = |i: u32| Vec3::from(self.positions[i as usize]);
        let n = |i: u32| Vec3::from(self.normals[i as usize]);
        let face = (p(b) - p(a)).cross(p(c) - p(a));
        if face.length_squared() < 1e-14 {
            return;
        }
        let hint = n(a) + n(b) + n(c);
        if face.dot(hint) >= 0.0 {
            self.indices.extend_from_slice(&[a, b, c]);
        } else {
            self.indices.extend_from_slice(&[a, c, b]);
        }
    }

    /// Appends `other` transformed by `m`, optionally painting it a fixed colour.
    pub fn append(&mut self, other: &Mesh, m: Mat4, color: Option<[f32; 3]>) {
        let base = self.positions.len() as u32;
        let nm = m.inverse().transpose();
        for (i, (p, n)) in other.positions.iter().zip(&other.normals).enumerate() {
            self.positions
                .push(m.transform_point3(Vec3::from(*p)).into());
            self.normals.push(
                nm.transform_vector3(Vec3::from(*n))
                    .normalize_or_zero()
                    .into(),
            );
            self.colors.push(match color {
                Some(c) => [c[0], c[1], c[2], 1.0],
                None => other.colors.get(i).copied().unwrap_or(NO_COLOR),
            });
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    pub fn transformed(&self, m: Mat4) -> Mesh {
        let mut out = Mesh::default();
        out.append(self, m, None);
        out
    }

    /// Basic structural checks (used by tests and the spec repair loop).
    pub fn is_valid(&self) -> bool {
        self.positions.len() == self.normals.len()
            && self.positions.len() == self.colors.len()
            && self.indices.len().is_multiple_of(3)
            && self
                .indices
                .iter()
                .all(|&i| (i as usize) < self.positions.len())
            && self
                .positions
                .iter()
                .all(|p| p.iter().all(|v| v.is_finite()))
            && self.normals.iter().all(|p| p.iter().all(|v| v.is_finite()))
    }

    fn push_quad(&mut self, corners: [Vec3; 4], normal: Vec3) {
        let i: Vec<u32> = corners
            .iter()
            .map(|c| self.push_vertex(*c, normal))
            .collect();
        self.push_tri_facing(i[0], i[1], i[2]);
        self.push_tri_facing(i[0], i[2], i[3]);
    }
}

/// Euler (degrees, X then Y then Z) + translation, the convention the spec uses everywhere.
pub fn transform(position: [f32; 3], rotation_deg: [f32; 3]) -> Mat4 {
    let [rx, ry, rz] = rotation_deg.map(f32::to_radians);
    Mat4::from_rotation_translation(
        Quat::from_euler(EulerRot::XYZ, rx, ry, rz),
        Vec3::from(position),
    )
}

// ---------------------------------------------------------------------------------------------
// Primitive builders
// ---------------------------------------------------------------------------------------------

/// Axis-aligned box centred on the origin.
pub fn box_mesh(size: [f32; 3]) -> Mesh {
    let h = Vec3::from(size) * 0.5;
    let mut m = Mesh::default();
    let (x, y, z) = (h.x, h.y, h.z);
    m.push_quad(
        [
            Vec3::new(x, -y, z),
            Vec3::new(x, -y, -z),
            Vec3::new(x, y, -z),
            Vec3::new(x, y, z),
        ],
        Vec3::X,
    );
    m.push_quad(
        [
            Vec3::new(-x, -y, -z),
            Vec3::new(-x, -y, z),
            Vec3::new(-x, y, z),
            Vec3::new(-x, y, -z),
        ],
        -Vec3::X,
    );
    m.push_quad(
        [
            Vec3::new(-x, y, z),
            Vec3::new(x, y, z),
            Vec3::new(x, y, -z),
            Vec3::new(-x, y, -z),
        ],
        Vec3::Y,
    );
    m.push_quad(
        [
            Vec3::new(-x, -y, -z),
            Vec3::new(x, -y, -z),
            Vec3::new(x, -y, z),
            Vec3::new(-x, -y, z),
        ],
        -Vec3::Y,
    );
    m.push_quad(
        [
            Vec3::new(-x, -y, z),
            Vec3::new(x, -y, z),
            Vec3::new(x, y, z),
            Vec3::new(-x, y, z),
        ],
        Vec3::Z,
    );
    m.push_quad(
        [
            Vec3::new(x, -y, -z),
            Vec3::new(-x, -y, -z),
            Vec3::new(-x, y, -z),
            Vec3::new(x, y, -z),
        ],
        -Vec3::Z,
    );
    m
}

/// Box with rounded vertical edges and chamfered top/bottom rims, centred on the origin.
pub fn rounded_box_mesh(size: [f32; 3], radius: f32) -> Mesh {
    let r = radius.clamp(0.0, 0.5 * size[0].min(size[2]) * 0.999);
    if r <= 1e-4 {
        return box_mesh(size);
    }
    let outline = rounded_rect(size[0], size[2], r, 6);
    let bevel = (r * 0.5).min(size[1] * 0.25);
    let inner = rounded_rect(
        size[0] - 2.0 * bevel,
        size[2] - 2.0 * bevel,
        (r - bevel).max(1e-3),
        6,
    );
    let h = size[1] * 0.5;
    let mut m = Mesh::default();
    // Side wall.
    side_walls(&mut m, &outline, -h + bevel, h - bevel, false, 40.0);
    // Chamfer rings between the outline and the slightly smaller top/bottom faces.
    for (y_out, y_in, up) in [(h - bevel, h, 1.0f32), (-h + bevel, -h, -1.0)] {
        let n = outline.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let o0 = Vec3::new(outline[i].x, y_out, outline[i].y);
            let o1 = Vec3::new(outline[j].x, y_out, outline[j].y);
            let i0 = Vec3::new(inner[i].x, y_in, inner[i].y);
            let i1 = Vec3::new(inner[j].x, y_in, inner[j].y);
            let side = Vec3::new(outline[i].x, 0.0, outline[i].y).normalize_or_zero();
            let nrm = (side + Vec3::Y * up).normalize();
            let a = m.push_vertex(o0, nrm);
            let b = m.push_vertex(o1, nrm);
            let c = m.push_vertex(i1, nrm);
            let d = m.push_vertex(i0, nrm);
            m.push_tri_facing(a, b, c);
            m.push_tri_facing(a, c, d);
        }
    }
    cap(&mut m, &inner, &[], h, Vec3::Y);
    cap(&mut m, &inner, &[], -h, -Vec3::Y);
    m
}

/// Cylinder along the Y axis, centred on the origin.
pub fn cylinder_mesh(radius: f32, height: f32, segments: u32) -> Mesh {
    let h = height * 0.5;
    lathe_mesh(
        &[[0.0, -h], [radius, -h], [radius, h], [0.0, h]],
        segments,
        30.0,
    )
}

/// Sphere centred on the origin.
pub fn sphere_mesh(radius: f32, rings: u32, segments: u32) -> Mesh {
    let rings = rings.clamp(3, 64);
    let profile: Vec<[f32; 2]> = (0..=rings)
        .map(|i| {
            let t = i as f32 / rings as f32 * std::f32::consts::PI;
            [radius * t.sin(), -radius * t.cos()]
        })
        .collect();
    lathe_mesh(&profile, segments, 60.0)
}

/// Surface of revolution around the Y axis. `profile` is a list of (radius, y) points,
/// walked so that the material is on the left (e.g. bottom-centre → out → up → back to the
/// axis at the top for a solid). Corners sharper than `smooth_deg` stay crisp.
pub fn lathe_mesh(profile: &[[f32; 2]], segments: u32, smooth_deg: f32) -> Mesh {
    let segs = segments.clamp(3, 256);
    let pts: Vec<Vec2> = profile
        .iter()
        .map(|p| Vec2::new(p[0].max(0.0), p[1]))
        .collect();
    let mut m = Mesh::default();
    if pts.len() < 2 {
        return m;
    }
    let edge_normal = |a: Vec2, b: Vec2| -> Option<Vec2> {
        let d = b - a;
        (d.length_squared() > 1e-12).then(|| Vec2::new(d.y, -d.x).normalize())
    };
    let edges: Vec<Option<Vec2>> = pts.windows(2).map(|w| edge_normal(w[0], w[1])).collect();
    let cos_limit = smooth_deg.to_radians().cos();
    let blend = |a: Vec2, b: Option<Vec2>| match b {
        Some(b) if a.dot(b) >= cos_limit => (a + b).normalize_or(a),
        _ => a,
    };
    for (i, w) in pts.windows(2).enumerate() {
        let Some(n) = edges[i] else { continue };
        let prev = if i > 0 { edges[i - 1] } else { None };
        let next = edges.get(i + 1).copied().flatten();
        let (n0, n1) = (blend(n, prev), blend(n, next));
        let (a, b) = (w[0], w[1]);
        if a.x < 1e-6 && b.x < 1e-6 {
            continue;
        }
        let start = m.positions.len() as u32;
        for k in 0..=segs {
            let ang = k as f32 / segs as f32 * std::f32::consts::TAU;
            let (s, c) = ang.sin_cos();
            m.push_vertex(
                Vec3::new(a.x * c, a.y, a.x * s),
                Vec3::new(n0.x * c, n0.y, n0.x * s),
            );
            m.push_vertex(
                Vec3::new(b.x * c, b.y, b.x * s),
                Vec3::new(n1.x * c, n1.y, n1.x * s),
            );
        }
        for k in 0..segs {
            let v = start + k * 2;
            m.push_tri_facing(v, v + 1, v + 3);
            m.push_tri_facing(v, v + 3, v + 2);
        }
    }
    m
}

/// Prism along Y (centred, total `height`) from an outline in the XZ plane, with holes.
pub fn extrude_mesh(outline: &[[f32; 2]], holes: &[Vec<[f32; 2]>], height: f32) -> Mesh {
    let outer: Vec<Vec2> = outline.iter().map(|p| Vec2::from(*p)).collect();
    let holes: Vec<Vec<Vec2>> = holes
        .iter()
        .map(|h| h.iter().map(|p| Vec2::from(*p)).collect())
        .collect();
    let h = height * 0.5;
    let mut m = Mesh::default();
    if outer.len() < 3 {
        return m;
    }
    side_walls(&mut m, &outer, -h, h, false, 40.0);
    for hole in &holes {
        if hole.len() >= 3 {
            side_walls(&mut m, hole, -h, h, true, 40.0);
        }
    }
    cap(&mut m, &outer, &holes, h, Vec3::Y);
    cap(&mut m, &outer, &holes, -h, -Vec3::Y);
    m
}

/// Spur gear (or sprocket / ring gear) lying in the XZ plane, `thickness` along Y.
pub fn gear_mesh(
    teeth: u32,
    root_radius: f32,
    tip_radius: f32,
    thickness: f32,
    bore_radius: f32,
) -> Mesh {
    let outline = gear_outline(teeth, root_radius, tip_radius);
    let holes = if bore_radius > 0.0 {
        vec![circle_outline(bore_radius, 48, Vec2::ZERO)]
    } else {
        vec![]
    };
    let holes: Vec<Vec<[f32; 2]>> = holes
        .iter()
        .map(|h| h.iter().map(|p| p.to_array()).collect())
        .collect();
    let outline: Vec<[f32; 2]> = outline.iter().map(|p| p.to_array()).collect();
    extrude_mesh(&outline, &holes, thickness)
}

/// Circular tube swept along a 3D path (springs, pipes, belts). Open tubes get end caps.
pub fn tube_mesh(path: &[Vec3], radius: f32, sides: u32, closed: bool) -> Mesh {
    let sides = sides.clamp(3, 64);
    let mut m = Mesh::default();
    let mut pts: Vec<Vec3> = Vec::with_capacity(path.len());
    for p in path {
        if pts
            .last()
            .is_none_or(|l: &Vec3| l.distance_squared(*p) > 1e-10)
        {
            pts.push(*p);
        }
    }
    if closed && pts.len() > 2 && pts[0].distance_squared(*pts.last().unwrap()) < 1e-10 {
        pts.pop();
    }
    let n = pts.len();
    if n < 2 {
        return m;
    }
    let tangent = |i: usize| -> Vec3 {
        let (a, b) = if closed {
            (pts[(i + n - 1) % n], pts[(i + 1) % n])
        } else {
            (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)])
        };
        (b - a).normalize_or(Vec3::X)
    };
    // Parallel-transported frames so the tube does not twist.
    let t0 = tangent(0);
    let helper = if t0.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let mut normal = t0.cross(helper).normalize();
    let mut frames = Vec::with_capacity(n);
    for i in 0..n {
        let t = tangent(i);
        normal = (normal - t * normal.dot(t)).normalize_or(t.any_orthonormal_vector());
        frames.push((t, normal, t.cross(normal)));
    }
    let ring_start = |i: usize| (i * (sides as usize + 1)) as u32;
    for (i, p) in pts.iter().enumerate() {
        let (_, nn, bb) = frames[i];
        for k in 0..=sides {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            let dir = nn * a.cos() + bb * a.sin();
            m.push_vertex(*p + dir * radius, dir);
        }
    }
    let rings = if closed { n } else { n - 1 };
    for i in 0..rings {
        let (r0, r1) = (ring_start(i), ring_start((i + 1) % n));
        for k in 0..sides {
            m.push_tri_facing(r0 + k, r1 + k, r1 + k + 1);
            m.push_tri_facing(r0 + k, r1 + k + 1, r0 + k + 1);
        }
    }
    if !closed {
        for (i, sign) in [(0usize, -1.0f32), (n - 1, 1.0)] {
            let (t, nn, bb) = frames[i];
            let centre = m.push_vertex(pts[i], t * sign);
            let ring: Vec<u32> = (0..sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                    m.push_vertex(pts[i] + (nn * a.cos() + bb * a.sin()) * radius, t * sign)
                })
                .collect();
            for k in 0..sides as usize {
                m.push_tri_facing(centre, ring[k], ring[(k + 1) % sides as usize]);
            }
        }
    }
    m
}

/// Torus around the Y axis.
pub fn torus_mesh(major_radius: f32, minor_radius: f32) -> Mesh {
    let path: Vec<Vec3> = (0..64)
        .map(|i| {
            let a = i as f32 / 64.0 * std::f32::consts::TAU;
            Vec3::new(a.cos() * major_radius, 0.0, a.sin() * major_radius)
        })
        .collect();
    tube_mesh(&path, minor_radius, 20, true)
}

// ---------------------------------------------------------------------------------------------
// 2D helpers (outlines in the XZ plane, as (x, z))
// ---------------------------------------------------------------------------------------------

pub fn circle_outline(radius: f32, segments: u32, centre: Vec2) -> Vec<Vec2> {
    let segs = segments.max(3);
    (0..segs)
        .map(|i| {
            let a = i as f32 / segs as f32 * std::f32::consts::TAU;
            centre + Vec2::new(a.cos(), a.sin()) * radius
        })
        .collect()
}

pub fn rounded_rect(width: f32, depth: f32, radius: f32, corner_segments: u32) -> Vec<Vec2> {
    let (hw, hd) = (width * 0.5, depth * 0.5);
    let r = radius.clamp(0.0, hw.min(hd));
    let mut out = Vec::new();
    let corners = [
        (hw - r, hd - r, 0.0f32),
        (-hw + r, hd - r, 90.0),
        (-hw + r, -hd + r, 180.0),
        (hw - r, -hd + r, 270.0),
    ];
    for (cx, cz, start) in corners {
        for s in 0..=corner_segments {
            let a = (start + 90.0 * s as f32 / corner_segments.max(1) as f32).to_radians();
            out.push(Vec2::new(cx + r * a.cos(), cz + r * a.sin()));
        }
    }
    out.dedup_by(|a, b| a.distance_squared(*b) < 1e-10);
    out
}

pub fn gear_outline(teeth: u32, root_radius: f32, tip_radius: f32) -> Vec<Vec2> {
    let teeth = teeth.clamp(3, 512);
    let pitch = std::f32::consts::TAU / teeth as f32;
    let mut out = Vec::with_capacity(teeth as usize * 4);
    for k in 0..teeth {
        let a0 = k as f32 * pitch;
        for (f, r) in [
            (0.0, root_radius),
            (0.18, tip_radius),
            (0.42, tip_radius),
            (0.6, root_radius),
        ] {
            let a = a0 + f * pitch;
            out.push(Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    out
}

/// Convex hull (Andrew's monotone chain), counter-clockwise.
pub fn convex_hull(points: &[Vec2]) -> Vec<Vec2> {
    let mut pts: Vec<Vec2> = points.to_vec();
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.distance_squared(*b) < 1e-12);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut lower: Vec<Vec2> = Vec::new();
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<Vec2> = Vec::new();
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn signed_area(ring: &[Vec2]) -> f32 {
    let n = ring.len();
    (0..n)
        .map(|i| ring[i].perp_dot(ring[(i + 1) % n]))
        .sum::<f32>()
        * 0.5
}

/// Vertical walls for a closed ring between y0 and y1. Normals point away from the material:
/// outward for an outline, into the opening for a hole. Gentle corners are smoothed.
fn side_walls(m: &mut Mesh, ring: &[Vec2], y0: f32, y1: f32, is_hole: bool, smooth_deg: f32) {
    let mut ring = ring.to_vec();
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let n = ring.len();
    let sign = if is_hole { -1.0 } else { 1.0 };
    let edge_n: Vec<Vec2> = (0..n)
        .map(|i| {
            let d = ring[(i + 1) % n] - ring[i];
            Vec2::new(d.y, -d.x).normalize_or_zero() * sign
        })
        .collect();
    let cos_limit = smooth_deg.to_radians().cos();
    for i in 0..n {
        let j = (i + 1) % n;
        let en = edge_n[i];
        if en == Vec2::ZERO {
            continue;
        }
        let at = |other: Vec2| {
            if en.dot(other) >= cos_limit {
                (en + other).normalize_or(en)
            } else {
                en
            }
        };
        let (na, nb) = (at(edge_n[(i + n - 1) % n]), at(edge_n[j]));
        let (a, b) = (ring[i], ring[j]);
        let v0 = m.push_vertex(Vec3::new(a.x, y0, a.y), Vec3::new(na.x, 0.0, na.y));
        let v1 = m.push_vertex(Vec3::new(b.x, y0, b.y), Vec3::new(nb.x, 0.0, nb.y));
        let v2 = m.push_vertex(Vec3::new(b.x, y1, b.y), Vec3::new(nb.x, 0.0, nb.y));
        let v3 = m.push_vertex(Vec3::new(a.x, y1, a.y), Vec3::new(na.x, 0.0, na.y));
        m.push_tri_facing(v0, v1, v2);
        m.push_tri_facing(v0, v2, v3);
    }
}

/// Flat cap at height `y` (outline with holes), triangulated with earcut.
fn cap(m: &mut Mesh, outer: &[Vec2], holes: &[Vec<Vec2>], y: f32, normal: Vec3) {
    let mut flat: Vec<f32> = Vec::new();
    let mut hole_starts = Vec::new();
    let mut all: Vec<Vec2> = Vec::new();
    for p in outer {
        flat.extend_from_slice(&[p.x, p.y]);
        all.push(*p);
    }
    for h in holes.iter().filter(|h| h.len() >= 3) {
        hole_starts.push(all.len());
        for p in h {
            flat.extend_from_slice(&[p.x, p.y]);
            all.push(*p);
        }
    }
    let Ok(tris) = earcutr::earcut(&flat, &hole_starts, 2) else {
        return;
    };
    let base = m.positions.len() as u32;
    for p in &all {
        m.push_vertex(Vec3::new(p.x, y, p.y), normal);
    }
    for t in tris.chunks_exact(3) {
        m.push_tri_facing(base + t[0] as u32, base + t[1] as u32, base + t[2] as u32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_shapes() -> Vec<(&'static str, Mesh)> {
        let helix: Vec<Vec3> = (0..200)
            .map(|i| {
                let a = i as f32 * 0.2;
                Vec3::new(a.cos(), i as f32 * 0.02, a.sin())
            })
            .collect();
        let hole = |c: Vec2| {
            circle_outline(0.5, 24, c)
                .iter()
                .map(|p| p.to_array())
                .collect::<Vec<_>>()
        };
        let block: Vec<[f32; 2]> = rounded_rect(6.0, 2.0, 0.3, 4)
            .iter()
            .map(|p| p.to_array())
            .collect();
        vec![
            ("box", box_mesh([1.0, 2.0, 3.0])),
            ("rounded box", rounded_box_mesh([4.0, 1.0, 2.0], 0.4)),
            ("cylinder", cylinder_mesh(1.0, 2.0, 16)),
            ("sphere", sphere_mesh(1.0, 8, 16)),
            (
                "lathe",
                lathe_mesh(
                    &[
                        [0.0, 0.0],
                        [1.0, 0.0],
                        [1.0, 0.5],
                        [0.8, 0.5],
                        [0.8, 0.7],
                        [1.0, 0.7],
                        [1.0, 1.0],
                        [0.0, 1.0],
                    ],
                    24,
                    30.0,
                ),
            ),
            (
                "extrude with holes",
                extrude_mesh(
                    &block,
                    &[hole(Vec2::new(-1.5, 0.0)), hole(Vec2::new(1.5, 0.0))],
                    1.0,
                ),
            ),
            ("gear", gear_mesh(24, 2.0, 2.3, 0.5, 0.6)),
            ("helix tube", tube_mesh(&helix, 0.1, 8, false)),
            ("torus", torus_mesh(2.0, 0.3)),
        ]
    }

    #[test]
    fn all_shapes_are_valid_and_non_empty() {
        for (name, m) in all_shapes() {
            assert!(m.is_valid(), "{name} invalid");
            assert!(m.triangle_count() > 0, "{name} empty");
        }
        assert_eq!(box_mesh([1.0; 3]).triangle_count(), 12);
    }

    #[test]
    fn box_aabb_matches_size() {
        let b = box_mesh([2.0, 4.0, 6.0]).aabb();
        assert_eq!(b.min, Vec3::new(-1.0, -2.0, -3.0));
        assert_eq!(b.max, Vec3::new(1.0, 2.0, 3.0));
    }

    /// Every triangle's geometric normal agrees with its vertex normals (no inside-out faces).
    #[test]
    fn winding_matches_normals_for_every_shape() {
        for (name, m) in all_shapes() {
            for t in m.indices.chunks(3) {
                let p = |i: u32| Vec3::from(m.positions[i as usize]);
                let n = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
                let stored: Vec3 = t.iter().map(|&i| Vec3::from(m.normals[i as usize])).sum();
                assert!(n.dot(stored) >= 0.0, "{name}: inward-facing triangle");
            }
        }
    }

    /// Wall normals of a hole point into the hole, away from the material.
    #[test]
    fn hole_walls_face_into_the_hole() {
        let outer: Vec<[f32; 2]> = rounded_rect(4.0, 4.0, 0.0, 1)
            .iter()
            .map(|p| p.to_array())
            .collect();
        let hole: Vec<[f32; 2]> = circle_outline(1.0, 32, Vec2::ZERO)
            .iter()
            .map(|p| p.to_array())
            .collect();
        let m = extrude_mesh(&outer, &[hole], 1.0);
        let mut checked = 0;
        for (p, n) in m.positions.iter().zip(&m.normals) {
            let p = Vec3::from(*p);
            let radial = Vec3::new(p.x, 0.0, p.z);
            if (radial.length() - 1.0).abs() < 1e-3 && n[1].abs() < 0.5 {
                assert!(
                    radial.dot(Vec3::from(*n)) < 0.0,
                    "hole wall normal points into material"
                );
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn convex_hull_of_square_points() {
        let pts = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(0.5, 0.5),
        ];
        let hull = convex_hull(&pts);
        assert_eq!(hull.len(), 4);
        assert!(signed_area(&hull) > 0.0);
    }

    #[test]
    fn append_applies_transform_and_colour() {
        let mut m = Mesh::default();
        m.append(
            &box_mesh([1.0; 3]),
            Mat4::from_translation(Vec3::X * 5.0),
            Some([1.0, 0.0, 0.0]),
        );
        assert!((m.aabb().center() - Vec3::X * 5.0).length() < 1e-5);
        assert!(m.colors.iter().all(|c| c == &[1.0, 0.0, 0.0, 1.0]));
    }
}
