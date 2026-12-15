//! Orbit camera used by the viewer (drag = orbit, pinch/scroll modifier = zoom).

use glam::{Mat4, Vec2, Vec3};

use crate::pick::Ray;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// Radians around the world Y axis.
    pub yaw: f32,
    /// Radians above the horizon, clamped to avoid flipping over the poles.
    pub pitch: f32,
    pub distance: f32,
    pub fov_y: f32,
}

const MIN_DISTANCE: f32 = 0.05;
const MAX_PITCH: f32 = 1.55;

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: 0.6,
            pitch: 0.4,
            distance: 10.0,
            fov_y: 45f32.to_radians(),
        }
    }
}

impl OrbitCamera {
    /// Frames a sphere of `radius` around `centre` so it fits the view with a margin.
    pub fn framing(centre: Vec3, radius: f32) -> Self {
        let mut c = Self::default();
        c.target = centre;
        c.distance = (radius / (c.fov_y * 0.5).tan() * 1.25).max(MIN_DISTANCE);
        c
    }

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }

    /// Drag in pixels (or any consistent unit) rotates the camera.
    pub fn orbit(&mut self, delta: Vec2, radians_per_unit: f32) {
        self.yaw -= delta.x * radians_per_unit;
        self.pitch = (self.pitch + delta.y * radians_per_unit).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// `factor` > 1 zooms out, < 1 zooms in.
    pub fn zoom(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance * factor).clamp(MIN_DISTANCE, 1.0e4);
        }
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let far = (self.distance * 20.0).max(100.0);
        Mat4::perspective_rh(
            self.fov_y,
            aspect.max(1e-3),
            (self.distance * 0.01).max(0.01),
            far,
        )
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// World-space ray through a point given in normalized device coordinates
    /// (x right, y up, both in -1..=1).
    pub fn ray_from_ndc(&self, ndc: Vec2, aspect: f32) -> Ray {
        let inv = self.view_proj(aspect).inverse();
        let near = inv.project_point3(Vec3::new(ndc.x, ndc.y, 0.0));
        let far = inv.project_point3(Vec3::new(ndc.x, ndc.y, 1.0));
        Ray {
            origin: near,
            dir: (far - near).normalize(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_ray_points_at_target() {
        let cam = OrbitCamera::default();
        let ray = cam.ray_from_ndc(Vec2::ZERO, 1.5);
        let to_target = (cam.target - cam.eye()).normalize();
        assert!(ray.dir.dot(to_target) > 0.9999);
        // The ray passes through the target.
        let closest = ray.origin + ray.dir * (cam.target - ray.origin).dot(ray.dir);
        assert!((closest - cam.target).length() < 1e-3);
    }

    #[test]
    fn pitch_is_clamped_and_zoom_is_bounded() {
        let mut cam = OrbitCamera::default();
        cam.orbit(Vec2::new(0.0, 1.0e6), 0.01);
        assert!(cam.pitch <= MAX_PITCH);
        cam.zoom(0.0);
        cam.zoom(f32::NAN);
        assert!(cam.distance > 0.0);
        for _ in 0..200 {
            cam.zoom(0.5);
        }
        assert!(cam.distance >= MIN_DISTANCE);
    }

    #[test]
    fn framing_fits_the_sphere() {
        let cam = OrbitCamera::framing(Vec3::new(1.0, 2.0, 3.0), 4.0);
        assert!(cam.distance > 4.0);
        assert_eq!(cam.target, Vec3::new(1.0, 2.0, 3.0));
    }
}
