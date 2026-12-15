//! iced `shader` widget: draws the scene and turns mouse input into viewer messages
//! (drag = orbit, scroll = explode, Cmd/Ctrl+scroll = zoom, hover = highlight, click = select).

use std::sync::Arc;

use glam::{Vec2, Vec3};
use iced::mouse;
use iced::widget::shader::{self, Viewport};
use iced::{keyboard, wgpu, Event, Rectangle};
use mnemo_3d::{OrbitCamera, Pose, Scene};

use crate::renderer::{
    blend_cameras, fitted_camera, fitted_camera_on, frame_parts, staging, Frame, PartDraw,
    SceneRenderer, Staging,
};

/// A fresh key for [`Viewer::scene_key`]. Every viewer shares one GPU cache, so keys must be
/// unique across the explorer and the editor.
pub fn next_scene_key() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Pixels of drag before a press counts as an orbit instead of a click.
const CLICK_SLOP: f32 = 4.0;

#[derive(Debug, Clone)]
pub enum ViewerMessage {
    Orbit(Vec2),
    /// Change of explode amount (already scaled; positive pulls apart).
    ExplodeBy(f32),
    /// Zoom factor, > 1 zooms out.
    ZoomBy(f32),
    Hover(Option<usize>),
    /// Sent instead of `Hover` by viewers that track the pointer: the part under it and
    /// where the pointer is inside the view, on every move over a part (for tooltips).
    HoverAt(Option<usize>, iced::Point),
    Select(Option<usize>),
}

/// Everything the viewer needs for one frame. Cheap to build every `view()` call.
pub struct Viewer {
    pub scene: Arc<Scene>,
    pub scene_key: u64,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    /// Explode amount, crank angle and whether the engine is running.
    pub pose: Pose,
    /// Slice the cutaway parts open (the intake half, z > 0, is removed).
    pub cutaway: bool,
    pub hovered: Option<usize>,
    pub selected: Option<usize>,
    /// Colour overrides (part index, sRGB), e.g. pistons tinted by stroke.
    pub tints: Vec<(usize, [f32; 3])>,
    /// Report the pointer position with hovers ([`ViewerMessage::HoverAt`]).
    pub track_pointer: bool,
    /// Frame this part instead of the whole scene (`zoom` > 1 shows what is around it).
    pub frame_part: Option<usize>,
    /// A camera move under way from another framing to this one (`frame_part` at the
    /// move's end angles). `yaw` and `pitch` above are the move's current angles.
    pub camera_move: Option<CameraMove>,
    /// Look through this camera instead of framing anything (walking through the scene
    /// in first person).
    pub eye: Option<OrbitCamera>,
    /// How much of the full resolution to draw the scene at (1 = every pixel). Lower
    /// values keep the frame rate up on a slow graphics card while the camera moves.
    pub scale: f32,
}

/// A glide from one framing to another. Both ends are framed once, at their own angles,
/// and the camera blends between them, so the distance doesn't jump about as the angle
/// changes mid-way.
#[derive(Debug, Clone, Copy)]
pub struct CameraMove {
    /// What the move started from: a part, or the whole scene.
    pub from_part: Option<usize>,
    /// (yaw, pitch, zoom) at the start and at the end.
    pub from: (f32, f32, f32),
    pub to: (f32, f32, f32),
    /// How much of the start is still mixed in: 1 at the start, 0 on arrival.
    pub w: f32,
    /// Distance multiplier at this moment (> 1 steps back mid-way).
    pub step_back: f32,
}

/// The cutaway plane: removes the intake half (z > 0) of parts marked as cutaway.
pub const CUT_PLANE: (Vec3, f32) = (Vec3::Z, 0.0);

#[derive(Default)]
pub struct ViewerState {
    dragging: bool,
    last: Option<iced::Point>,
    travelled: f32,
    hovered: Option<usize>,
    zoom_modifier: bool,
}

impl Viewer {
    /// The camera for a view of this size (the fit depends on its aspect ratio).
    pub fn camera(&self, bounds: Rectangle) -> OrbitCamera {
        if let Some(eye) = self.eye {
            return eye;
        }
        let Some(m) = self.camera_move else {
            return self.framed(self.frame_part, (self.yaw, self.pitch, self.zoom), bounds);
        };
        let from = self.framed(m.from_part, m.from, bounds);
        let to = self.framed(self.frame_part, m.to, bounds);
        let mut cam = blend_cameras(&from, &to, m.w);
        cam.yaw = self.yaw;
        cam.pitch = self.pitch;
        cam.distance *= m.step_back;
        cam
    }

    /// The camera framing `part`, or the whole scene, at (yaw, pitch, zoom).
    fn framed(
        &self,
        part: Option<usize>,
        (yaw, pitch, zoom): (f32, f32, f32),
        bounds: Rectangle,
    ) -> OrbitCamera {
        let aspect = bounds.width.max(1.0) / bounds.height.max(1.0);
        let (explode, distance) = (self.pose.explode, self.pose.distance);
        match part {
            Some(part) => fitted_camera_on(
                &self.scene,
                part,
                explode,
                distance,
                yaw,
                pitch,
                zoom,
                aspect,
            ),
            None => fitted_camera(&self.scene, explode, distance, yaw, pitch, zoom, aspect),
        }
    }

    fn pick_at(&self, bounds: Rectangle, pos_in_bounds: iced::Point) -> Option<usize> {
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return None;
        }
        let ndc = Vec2::new(
            2.0 * pos_in_bounds.x / bounds.width - 1.0,
            1.0 - 2.0 * pos_in_bounds.y / bounds.height,
        );
        let ray = self
            .camera(bounds)
            .ray_from_ndc(ndc, bounds.width / bounds.height);
        let pose = Pose {
            cut: self.cutaway.then_some(CUT_PLANE),
            ..self.pose
        };
        self.scene.pick_at(&ray, &pose).map(|h| h.index)
    }
}

impl shader::Program<ViewerMessage> for Viewer {
    type State = ViewerState;
    type Primitive = ScenePrimitive;

    fn update(
        &self,
        state: &mut ViewerState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<shader::Action<ViewerMessage>> {
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.zoom_modifier = m.command() || m.control();
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.dragging {
                    let last = state.last.replace(*position).unwrap_or(*position);
                    let delta = Vec2::new(position.x - last.x, position.y - last.y);
                    state.travelled += delta.length();
                    return Some(
                        shader::Action::publish(ViewerMessage::Orbit(delta)).and_capture(),
                    );
                }
                if self.eye.is_some() {
                    // On foot nothing is hovered: the object in reach is outlined instead.
                    return None;
                }
                let at = cursor.position_in(bounds);
                let hovered = at.and_then(|p| self.pick_at(bounds, p));
                if self.track_pointer && (hovered.is_some() || hovered != state.hovered) {
                    state.hovered = hovered;
                    let at = at.unwrap_or_default();
                    return Some(shader::Action::publish(ViewerMessage::HoverAt(hovered, at)));
                }
                if hovered != state.hovered {
                    state.hovered = hovered;
                    return Some(shader::Action::publish(ViewerMessage::Hover(hovered)));
                }
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                cursor.position_in(bounds)?;
                state.dragging = true;
                state.travelled = 0.0;
                state.last = cursor.position();
                Some(shader::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                state.last = None;
                if state.travelled < CLICK_SLOP {
                    let hit = cursor
                        .position_in(bounds)
                        .and_then(|p| self.pick_at(bounds, p));
                    return Some(shader::Action::publish(ViewerMessage::Select(hit)).and_capture());
                }
                Some(shader::Action::capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                cursor.position_in(bounds)?;
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y * 0.06,
                    mouse::ScrollDelta::Pixels { y, .. } => *y * 0.002,
                };
                let msg = if state.zoom_modifier {
                    ViewerMessage::ZoomBy((1.0 - dy * 4.0).clamp(0.5, 2.0))
                } else {
                    ViewerMessage::ExplodeBy(dy)
                };
                Some(shader::Action::publish(msg).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &ViewerState,
        _cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> ScenePrimitive {
        let mut parts = frame_parts(&self.scene, &self.pose, self.hovered, self.selected);
        for &(i, colour) in &self.tints {
            if let Some(p) = parts.get_mut(i) {
                p.color = colour;
            }
        }
        let staging = staging(&self.scene, self.pose.explode, self.pose.distance);
        ScenePrimitive {
            scene: self.scene.clone(),
            scene_key: self.scene_key,
            camera: self.camera(bounds),
            parts,
            staging,
            cut: self.cutaway.then_some(CUT_PLANE),
            scale: self.scale.clamp(0.25, 1.0),
        }
    }

    fn mouse_interaction(
        &self,
        state: &ViewerState,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if state.hovered.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::Grab
        }
    }
}

#[derive(Debug)]
pub struct ScenePrimitive {
    scene: Arc<Scene>,
    scene_key: u64,
    camera: OrbitCamera,
    parts: Vec<PartDraw>,
    staging: Staging,
    cut: Option<(Vec3, f32)>,
    scale: f32,
}

pub struct ViewerPipeline {
    renderer: SceneRenderer,
    /// (x, y, w, h) of the widget in physical pixels, set in `prepare`, used in `render`.
    viewport: (f32, f32, f32, f32),
}

impl shader::Pipeline for ViewerPipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self {
            renderer: SceneRenderer::new(device, format),
            viewport: (0.0, 0.0, 0.0, 0.0),
        }
    }
}

impl shader::Primitive for ScenePrimitive {
    type Pipeline = ViewerPipeline;

    fn prepare(
        &self,
        pipeline: &mut ViewerPipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        if pipeline.renderer.scene_key() != Some(self.scene_key) {
            pipeline
                .renderer
                .set_scene(device, &self.scene, self.scene_key);
        }
        let scale = viewport.scale_factor();
        let (w, h) = (bounds.width * scale, bounds.height * scale);
        pipeline.viewport = (bounds.x * scale, bounds.y * scale, w, h);
        let frame = Frame {
            view: self.camera.view(),
            proj: self.camera.projection(w.max(1.0) / h.max(1.0)),
            eye: self.camera.eye(),
            parts: &self.parts,
            viewport_size: (
                (w * self.scale).round() as u32,
                (h * self.scale).round() as u32,
            ),
            scene_centre: self.staging.centre,
            scene_radius: self.staging.radius,
            ground_y: self.staging.ground_y,
            cut: self.cut,
        };
        pipeline.renderer.update(device, queue, &frame);
    }

    fn render(
        &self,
        pipeline: &ViewerPipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        pipeline.renderer.render(
            encoder,
            target,
            pipeline.viewport,
            (
                clip_bounds.x,
                clip_bounds.y,
                clip_bounds.width,
                clip_bounds.height,
            ),
            None,
        );
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn is<T: Send + Sync>() {}
    is::<ViewerPipeline>();
}
