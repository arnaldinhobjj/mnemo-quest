//! Ray casting for hover and click selection (PLAN.md §8.2).
//! CPU ray-vs-triangle picking is plenty fast for a few hundred small parts; the GPU
//! ID-buffer pass can replace it later behind the same `Scene::pick` call.

use glam::{Mat4, Vec3};

use crate::mesh::Mesh;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray {
    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }

    pub fn transformed(&self, m: Mat4) -> Ray {
        Ray {
            origin: m.transform_point3(self.origin),
            dir: m.transform_vector3(self.dir),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    pub fn from_points(points: impl IntoIterator<Item = Vec3>) -> Aabb {
        points.into_iter().fold(Aabb::EMPTY, |b, p| Aabb {
            min: b.min.min(p),
            max: b.max.max(p),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }

    pub fn union(&self, o: &Aabb) -> Aabb {
        Aabb {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn radius(&self) -> f32 {
        if self.is_empty() {
            0.0
        } else {
            (self.max - self.min).length() * 0.5
        }
    }

    pub fn transformed(&self, m: Mat4) -> Aabb {
        if self.is_empty() {
            return *self;
        }
        let (a, b) = (self.min, self.max);
        let corners = (0..8).map(|i| {
            Vec3::new(
                if i & 1 == 0 { a.x } else { b.x },
                if i & 2 == 0 { a.y } else { b.y },
                if i & 4 == 0 { a.z } else { b.z },
            )
        });
        Aabb::from_points(corners.map(|c| m.transform_point3(c)))
    }

    /// Slab test. Returns the entry distance, or None when the ray misses.
    pub fn intersect(&self, ray: &Ray) -> Option<f32> {
        let mut t0 = 0.0f32;
        let mut t1 = f32::INFINITY;
        for axis in 0..3 {
            let (o, d) = (ray.origin[axis], ray.dir[axis]);
            if d.abs() < 1e-12 {
                if o < self.min[axis] || o > self.max[axis] {
                    return None;
                }
                continue;
            }
            let inv = 1.0 / d;
            let (mut a, mut b) = ((self.min[axis] - o) * inv, (self.max[axis] - o) * inv);
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            t0 = t0.max(a);
            t1 = t1.min(b);
            if t0 > t1 {
                return None;
            }
        }
        Some(t0)
    }
}

/// Möller–Trumbore. Two-sided, so picking works even from inside a part.
pub fn ray_triangle(ray: &Ray, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = ray.dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = ray.origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = ray.dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-6).then_some(t)
}

/// Nearest hit distance of a ray (in the mesh's local space) against a mesh.
pub fn ray_mesh(ray: &Ray, mesh: &Mesh) -> Option<f32> {
    let p = |i: u32| Vec3::from(mesh.positions[i as usize]);
    mesh.indices
        .chunks_exact(3)
        .filter_map(|t| ray_triangle(ray, p(t[0]), p(t[1]), p(t[2])))
        .min_by(|a, b| a.total_cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aabb_hit_and_miss() {
        let b = Aabb {
            min: Vec3::splat(-1.0),
            max: Vec3::splat(1.0),
        };
        let hit = Ray {
            origin: Vec3::new(0.0, 0.0, 5.0),
            dir: -Vec3::Z,
        };
        assert_eq!(b.intersect(&hit), Some(4.0));
        let miss = Ray {
            origin: Vec3::new(3.0, 0.0, 5.0),
            dir: -Vec3::Z,
        };
        assert_eq!(b.intersect(&miss), None);
        let parallel_outside = Ray {
            origin: Vec3::new(0.0, 3.0, 0.0),
            dir: Vec3::X,
        };
        assert_eq!(b.intersect(&parallel_outside), None);
    }

    #[test]
    fn triangle_hit_distance() {
        let r = Ray {
            origin: Vec3::new(0.2, 0.2, 3.0),
            dir: -Vec3::Z,
        };
        let t = ray_triangle(&r, Vec3::ZERO, Vec3::X, Vec3::Y).unwrap();
        assert!((t - 3.0).abs() < 1e-5);
        let r2 = Ray {
            origin: Vec3::new(2.0, 2.0, 3.0),
            dir: -Vec3::Z,
        };
        assert!(ray_triangle(&r2, Vec3::ZERO, Vec3::X, Vec3::Y).is_none());
    }

    #[test]
    fn empty_aabb_is_empty() {
        assert!(Aabb::from_points(std::iter::empty()).is_empty());
        assert_eq!(Aabb::EMPTY.radius(), 0.0);
    }
}
