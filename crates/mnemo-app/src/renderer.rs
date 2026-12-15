//! wgpu renderer for `mnemo_3d::Scene`. It knows nothing about iced: it takes a device, an
//! output format and per-frame data, so the same code runs inside the app window and in the
//! headless snapshot example (which is how it is checked without a display).
//!
//! Frame structure:
//! 1. Shadow pass: depth from the key light into a 2048² shadow map. It is drawn again
//!    only when a part or the light has moved, so a camera move alone doesn't pay for it.
//! 2. Scene pass (4× MSAA): ground + parts with GGX shading and procedural surface finishes
//!    into an HDR target, plus a selection mask and a view-space normal/depth buffer, all
//!    resolved to single-sample textures. Parts outside the camera's view are skipped.
//! 3. Ambient-occlusion pass: screen-space AO from the normal/depth buffer, so creases,
//!    joints and contact points darken the way they do in real light.
//! 4. Composite pass: background, blurred AO, ACES tone mapping and selection outlines,
//!    drawn into the caller's target inside the given viewport.
//!
//! Only two bind groups are used per pipeline: iced creates its device with that limit.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use iced::wgpu;
use iced::wgpu::util::DeviceExt;
use mnemo_3d::{Aabb, Pose, Scene};

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const ND_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const AO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;
const SAMPLES: u32 = 4;
const SHADOW_SIZE: u32 = 2048;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    view: [[f32; 4]; 4],
    light_vp: [[f32; 4]; 4],
    eye: [f32; 4],
    key_dir: [f32; 4],
    ground: [f32; 4],
    /// Cutaway plane: xyz = normal, w = offset. Parts marked `cutaway` lose everything on
    /// the side the normal points to. A zero normal turns the cut off.
    cut: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PartUniform {
    model: [[f32; 4]; 4],
    n0: [f32; 4],
    n1: [f32; 4],
    n2: [f32; 4],
    color: [f32; 4],
    params: [f32; 4],
    /// x = surface finish code, y = detail scale (1 = template units), z = 1 if the part is
    /// cut away by the cutaway plane, w = emissive glow 0..1
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PostParams {
    /// xy = 1 / size, z = 1 if the output is sRGB, w = AO radius (view units)
    texel: [f32; 4],
    /// x = proj[0][0], y = proj[1][1], z = AO strength, w = unused
    proj: [f32; 4],
}

/// How a part is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Highlight {
    #[default]
    None,
    Hovered,
    Selected,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartDraw {
    pub model: Mat4,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    /// `mnemo_3d::Finish::code()`.
    pub finish: f32,
    pub highlight: Highlight,
    /// 0 = normal, 1 = fully faded back.
    pub dim: f32,
    /// Sliced open by the frame's cutaway plane.
    pub cutaway: bool,
    /// Self-lit glow 0..1 (combustion).
    pub emissive: f32,
    /// False skips the part entirely (a glow outside its moment).
    pub visible: bool,
}

pub struct Frame<'a> {
    pub view: Mat4,
    pub proj: Mat4,
    pub eye: Vec3,
    pub parts: &'a [PartDraw],
    /// Size in pixels of the area being drawn.
    pub viewport_size: (u32, u32),
    /// Bounding sphere of the visible model (used to fit the shadow map, floor and AO).
    pub scene_centre: Vec3,
    pub scene_radius: f32,
    /// Height of the floor.
    pub ground_y: f32,
    /// Cutaway plane (normal, offset): parts with `cutaway` lose the side the normal points
    /// to. `None` draws everything whole.
    pub cut: Option<(Vec3, f32)>,
}

struct DrawRange {
    first_index: u32,
    index_count: u32,
    base_vertex: i32,
}

struct Targets {
    size: (u32, u32),
    hdr_msaa: wgpu::TextureView,
    mask_msaa: wgpu::TextureView,
    nd_msaa: wgpu::TextureView,
    depth_msaa: wgpu::TextureView,
    hdr: wgpu::TextureView,
    mask: wgpu::TextureView,
    nd: wgpu::TextureView,
    ao: wgpu::TextureView,
    ao_bg: wgpu::BindGroup,
    composite_bg: wgpu::BindGroup,
}

pub struct SceneRenderer {
    scene_pipeline: wgpu::RenderPipeline,
    shadow_pipeline: wgpu::RenderPipeline,
    ao_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    globals_buf: wgpu::Buffer,
    globals_bg: wgpu::BindGroup,
    part_layout: wgpu::BindGroupLayout,
    part_buf: wgpu::Buffer,
    part_bg: wgpu::BindGroup,
    part_stride: u64,
    part_capacity: usize,
    shadow_view: wgpu::TextureView,
    scene_globals_bg: wgpu::BindGroup,
    ao_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    post_buf: wgpu::Buffer,
    linear_sampler: wgpu::Sampler,
    ground_vb: wgpu::Buffer,
    ground_ib: wgpu::Buffer,
    vertex_buf: Option<wgpu::Buffer>,
    index_buf: Option<wgpu::Buffer>,
    /// Each part's index ranges: its full mesh, then its simpler versions.
    draws: Vec<Vec<DrawRange>>,
    scene_key: Option<u64>,
    targets: Option<Targets>,
    output_srgb: bool,
    part_count: usize,
    frame_parts: usize,
    /// Which of this frame's parts are drawn.
    frame_visible: Vec<bool>,
    /// Each part's box in its own space, and where it is in the world this frame.
    local_bounds: Vec<Aabb>,
    world_bounds: Vec<Aabb>,
    /// The parts in view this frame, and the level of detail each is drawn at.
    in_view: Vec<(u32, u8)>,
    /// The level each part was last drawn at (a part changes level only once it is
    /// clearly past the size where the levels meet, so it never flickers between two).
    levels: Vec<u8>,
    /// Triangles drawn by the last `render`.
    triangles: AtomicUsize,
    /// What the part uniforms and the shadow map were last made from. While only the
    /// camera moves (walking through a palace), neither is made again.
    last_parts: Vec<PartDraw>,
    last_ground: [f32; 4],
    last_shadow: Option<(Mat4, [f32; 4])>,
    shadow_stale: AtomicBool,
    /// Draw calls made by the last `render`.
    drawn: AtomicUsize,
}

/// The six planes of a view-projection matrix (depth 0..1), pointing inwards.
fn frustum(view_proj: Mat4) -> [Vec4; 6] {
    let (x, y, z, w) = (
        view_proj.row(0),
        view_proj.row(1),
        view_proj.row(2),
        view_proj.row(3),
    );
    [w + x, w - x, w + y, w - y, z, w - z]
}

/// A part's radius on screen, in pixels, under which its simpler versions are drawn: the
/// first under [`NEAR_PIXELS`], the second under [`FAR_PIXELS`].
const NEAR_PIXELS: f32 = 90.0;
const FAR_PIXELS: f32 = 34.0;

/// The level of detail for a part `pixels` in radius on screen that was last drawn at
/// level `was`. A part moves to another level only 12% past the size where the two meet.
fn detail_level(pixels: f32, was: u8) -> u8 {
    let level = |slack: f32| match pixels {
        p if p >= NEAR_PIXELS * slack => 0,
        p if p >= FAR_PIXELS * slack => 1,
        _ => 2,
    };
    let (sharper, simpler) = (level(1.12), level(0.88));
    was.clamp(simpler.min(sharper), sharper.max(simpler))
}

/// False only when the box is wholly outside one of the planes.
fn in_frustum(planes: &[Vec4; 6], b: &Aabb) -> bool {
    planes.iter().all(|p| {
        let n = p.truncate();
        let far = Vec3::select(n.cmpge(Vec3::ZERO), b.max, b.min);
        n.dot(far) + p.w >= 0.0
    })
}

fn uniform_entry(binding: u32, dynamic: bool, min: Option<u64>) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: dynamic,
            min_binding_size: min.and_then(wgpu::BufferSize::new),
        },
        count: None,
    }
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32, ty: wgpu::SamplerBindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(ty),
        count: None,
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    samples: u32,
    sampled: bool,
) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if sampled {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0.max(1),
                height: size.1.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn view_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

fn fullscreen_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[layout],
                push_constant_ranges: &[],
            }),
        ),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

impl SceneRenderer {
    pub fn new(device: &wgpu::Device, output_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mnemo scene shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let ao_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mnemo ao shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ao.wgsl").into()),
        });
        let composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mnemo composite shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("composite.wgsl").into()),
        });

        // Group 0 for the shadow pass: globals only.
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals layout"),
            entries: &[uniform_entry(0, false, None)],
        });
        let part_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("part layout"),
            entries: &[uniform_entry(
                0,
                true,
                Some(std::mem::size_of::<PartUniform>() as u64),
            )],
        });
        // Group 0 for the scene pass: globals + the shadow map it samples.
        let scene_globals_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("scene globals layout"),
                entries: &[
                    uniform_entry(0, false, None),
                    texture_entry(1, wgpu::TextureSampleType::Depth),
                    sampler_entry(2, wgpu::SamplerBindingType::Comparison),
                ],
            });
        let unfiltered = wgpu::TextureSampleType::Float { filterable: false };
        let filtered = wgpu::TextureSampleType::Float { filterable: true };
        let ao_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ao layout"),
            entries: &[texture_entry(0, unfiltered), uniform_entry(1, false, None)],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite layout"),
            entries: &[
                texture_entry(0, filtered),
                texture_entry(1, filtered),
                sampler_entry(2, wgpu::SamplerBindingType::Filtering),
                uniform_entry(3, false, None),
                texture_entry(4, unfiltered),
                texture_entry(5, unfiltered),
            ],
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x4],
        };
        let depth_state = |bias: wgpu::DepthBiasState| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias,
        };
        let primitive = wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None, // two-sided: imported glTF winding is not always trustworthy
            ..Default::default()
        };
        let target = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };

        let scene_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("scene pipeline"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("scene layout"),
                    bind_group_layouts: &[&scene_globals_layout, &part_layout],
                    push_constant_ranges: &[],
                }),
            ),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vertex_layout),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[target(HDR_FORMAT), target(MASK_FORMAT), target(ND_FORMAT)],
            }),
            primitive,
            depth_stencil: Some(depth_state(Default::default())),
            multisample: wgpu::MultisampleState {
                count: SAMPLES,
                ..Default::default()
            },
            multiview: None,
            cache: None,
        });

        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow pipeline"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("shadow layout"),
                    bind_group_layouts: &[&globals_layout, &part_layout],
                    push_constant_ranges: &[],
                }),
            ),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                compilation_options: Default::default(),
                buffers: std::slice::from_ref(&vertex_layout),
            },
            // Only discards fragments on the cut-away side, so cut parts cast cut shadows.
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_shadow"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            primitive,
            depth_stencil: Some(depth_state(wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            })),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        let ao_pipeline =
            fullscreen_pipeline(device, "ao pipeline", &ao_layout, &ao_shader, AO_FORMAT);
        let composite_pipeline = fullscreen_pipeline(
            device,
            "composite pipeline",
            &composite_layout,
            &composite_shader,
            output_format,
        );

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals bg"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            }],
        });

        let align = device.limits().min_uniform_buffer_offset_alignment as u64;
        let part_stride = (std::mem::size_of::<PartUniform>() as u64).div_ceil(align) * align;
        let (part_buf, part_bg) = make_part_buffer(device, &part_layout, part_stride, 128);

        let shadow_view = texture(
            device,
            "shadow map",
            (SHADOW_SIZE, SHADOW_SIZE),
            DEPTH_FORMAT,
            1,
            true,
        );
        let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shadow sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let scene_globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene globals bg"),
            layout: &scene_globals_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: globals_buf.as_entire_binding(),
                },
                view_entry(1, &shadow_view),
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                },
            ],
        });

        let post_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("post params"),
            size: std::mem::size_of::<PostParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("composite sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        // Unit ground quad in XZ; scaled and placed by its model matrix every frame.
        let ground: Vec<Vertex> = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
            .iter()
            .map(|[x, z]| Vertex {
                pos: [*x, 0.0, *z],
                normal: [0.0, 1.0, 0.0],
                color: [0.0; 4],
            })
            .collect();
        let ground_vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ground vertices"),
            contents: bytemuck::cast_slice(&ground),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ground_ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ground indices"),
            contents: bytemuck::cast_slice(&[0u32, 1, 2, 0, 2, 3]),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            scene_pipeline,
            shadow_pipeline,
            ao_pipeline,
            composite_pipeline,
            globals_buf,
            globals_bg,
            part_layout,
            part_buf,
            part_bg,
            part_stride,
            part_capacity: 128,
            shadow_view,
            scene_globals_bg,
            ao_layout,
            composite_layout,
            post_buf,
            linear_sampler,
            ground_vb,
            ground_ib,
            vertex_buf: None,
            index_buf: None,
            draws: Vec::new(),
            scene_key: None,
            targets: None,
            output_srgb: output_format.is_srgb(),
            part_count: 0,
            frame_parts: 0,
            frame_visible: Vec::new(),
            local_bounds: Vec::new(),
            world_bounds: Vec::new(),
            in_view: Vec::new(),
            levels: Vec::new(),
            triangles: AtomicUsize::new(0),
            last_parts: Vec::new(),
            last_ground: [f32::NAN; 4],
            last_shadow: None,
            shadow_stale: AtomicBool::new(true),
            drawn: AtomicUsize::new(0),
        }
    }

    pub fn scene_key(&self) -> Option<u64> {
        self.scene_key
    }

    /// How many draw calls the last frame made (for the frame-time check).
    pub fn drawn(&self) -> usize {
        self.drawn.load(Ordering::Relaxed)
    }

    /// How many triangles the last frame drew (for the frame-time check).
    pub fn triangles(&self) -> usize {
        self.triangles.load(Ordering::Relaxed)
    }

    /// Uploads the scene's geometry. Call again only when the scene itself changes.
    pub fn set_scene(&mut self, device: &wgpu::Device, scene: &Scene, key: u64) {
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        self.draws.clear();
        for part in &scene.parts {
            let mut ranges = Vec::with_capacity(1 + part.lods.len());
            for m in std::iter::once(&part.mesh).chain(&part.lods) {
                let base_vertex = vertices.len() as i32;
                let first_index = indices.len() as u32;
                vertices.extend((0..m.positions.len()).map(|i| Vertex {
                    pos: m.positions[i],
                    normal: m.normals[i],
                    color: m.colors.get(i).copied().unwrap_or([0.0; 4]),
                }));
                indices.extend_from_slice(&m.indices);
                ranges.push(DrawRange {
                    first_index,
                    index_count: m.indices.len() as u32,
                    base_vertex,
                });
            }
            self.draws.push(ranges);
        }
        self.levels = vec![0; scene.parts.len()];
        let make = |label, contents: &[u8], usage| {
            (!contents.is_empty()).then(|| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(label),
                    contents,
                    usage,
                })
            })
        };
        self.vertex_buf = make(
            "scene vertices",
            bytemuck::cast_slice(&vertices),
            wgpu::BufferUsages::VERTEX,
        );
        self.index_buf = make(
            "scene indices",
            bytemuck::cast_slice(&indices),
            wgpu::BufferUsages::INDEX,
        );
        self.part_count = scene.parts.len();
        self.scene_key = Some(key);
        self.local_bounds = scene.parts.iter().map(|p| p.bounds).collect();
        // New geometry: the uniforms and the shadow map are made again on the next frame.
        self.last_parts.clear();
        self.last_ground = [f32::NAN; 4];
        self.last_shadow = None;
    }

    /// Uploads per-frame uniforms and (re)creates offscreen targets for the viewport size.
    pub fn update(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) {
        let key_dir = Vec3::new(0.45, 0.85, 0.35).normalize();
        let r = frame.scene_radius.max(1e-3);
        let c = frame.scene_centre;
        let light_eye = c + key_dir * r * 2.0;
        let up = if key_dir.y.abs() > 0.99 {
            Vec3::Z
        } else {
            Vec3::Y
        };
        let light_vp =
            Mat4::orthographic_rh(-r, r, -r, r, 0.01, r * 4.0) * Mat4::look_at_rh(light_eye, c, up);
        let ground_radius = r * 2.6;
        let globals = Globals {
            view_proj: (frame.proj * frame.view).to_cols_array_2d(),
            view: frame.view.to_cols_array_2d(),
            light_vp: light_vp.to_cols_array_2d(),
            eye: frame.eye.extend(1.0).into(),
            key_dir: key_dir.extend(0.0).into(),
            ground: [c.x, frame.ground_y, c.z, ground_radius],
            cut: frame
                .cut
                .map_or([0.0; 4], |(n, d)| n.normalize_or_zero().extend(d).into()),
        };
        queue.write_buffer(&self.globals_buf, 0, bytemuck::bytes_of(&globals));

        // One uniform slot per part, plus one for the ground.
        let n = frame.parts.len().min(self.part_count);
        let parts = &frame.parts[..n];
        let ground = [c.x, frame.ground_y, c.z, ground_radius];
        let mut same = self.last_parts == parts && self.last_ground == ground;
        // The shadow map only depends on where the parts and the light are.
        let cut = globals.cut;
        let placed = |p: &PartDraw| (p.model, p.visible, p.cutaway);
        if self.last_shadow != Some((light_vp, cut))
            || self.last_parts.len() != n
            || self
                .last_parts
                .iter()
                .zip(parts)
                .any(|(a, b)| placed(a) != placed(b))
        {
            self.last_shadow = Some((light_vp, cut));
            self.shadow_stale.store(true, Ordering::Relaxed);
            self.world_bounds = parts
                .iter()
                .zip(&self.local_bounds)
                .map(|(p, b)| b.transformed(p.model))
                .collect();
        }
        if n + 1 > self.part_capacity {
            same = false;
            self.part_capacity = (n + 1).next_power_of_two();
            let (buf, bg) = make_part_buffer(
                device,
                &self.part_layout,
                self.part_stride,
                self.part_capacity,
            );
            self.part_buf = buf;
            self.part_bg = bg;
        }
        self.frame_parts = n;
        self.cull(frame);
        let size = (frame.viewport_size.0.max(1), frame.viewport_size.1.max(1));
        if self.targets.as_ref().map(|t| t.size) != Some(size) {
            self.targets = Some(self.make_targets(device, size));
        }
        let params = PostParams {
            texel: [
                1.0 / size.0 as f32,
                1.0 / size.1 as f32,
                if self.output_srgb { 1.0 } else { 0.0 },
                r * 0.06,
            ],
            proj: [frame.proj.x_axis.x, frame.proj.y_axis.y, 1.0, 0.0],
        };
        queue.write_buffer(&self.post_buf, 0, bytemuck::bytes_of(&params));
        if same {
            return;
        }
        self.last_parts = parts.to_vec();
        self.last_ground = ground;
        self.frame_visible = parts.iter().map(|p| p.visible).collect();

        let stride = self.part_stride as usize;
        let mut bytes = vec![0u8; (n + 1) * stride];
        let write = |bytes: &mut [u8],
                     slot: usize,
                     model: Mat4,
                     color: [f32; 3],
                     params: [f32; 4],
                     extra: [f32; 4]| {
            let nm = model.inverse().transpose();
            let u = PartUniform {
                model: model.to_cols_array_2d(),
                n0: nm.x_axis.truncate().extend(0.0).into(),
                n1: nm.y_axis.truncate().extend(0.0).into(),
                n2: nm.z_axis.truncate().extend(0.0).into(),
                color: [color[0], color[1], color[2], 1.0],
                params,
                extra,
            };
            bytes[slot * stride..slot * stride + std::mem::size_of::<PartUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&u));
        };
        for (i, p) in frame.parts.iter().take(n).enumerate() {
            let h = match p.highlight {
                Highlight::None => 0.0,
                Highlight::Hovered => 1.0,
                Highlight::Selected => 2.0,
            };
            write(
                &mut bytes,
                i,
                p.model,
                p.color,
                [h, p.dim.clamp(0.0, 1.0), p.metallic, p.roughness],
                [
                    p.finish,
                    1.0,
                    if p.cutaway { 1.0 } else { 0.0 },
                    p.emissive.clamp(0.0, 1.0),
                ],
            );
        }
        let ground_model = Mat4::from_translation(Vec3::new(c.x, frame.ground_y, c.z))
            * Mat4::from_scale(Vec3::new(ground_radius, 1.0, ground_radius));
        write(
            &mut bytes,
            n,
            ground_model,
            [0.0; 3],
            [3.0, 0.0, 0.0, 1.0],
            [0.0; 4],
        );
        queue.write_buffer(&self.part_buf, 0, &bytes);
    }

    /// Lists the parts the camera can see this frame, each with the level of detail its
    /// size on screen calls for. They keep the scene's order, so which of two touching
    /// surfaces shows never depends on where the camera is.
    fn cull(&mut self, frame: &Frame) {
        let planes = frustum(frame.proj * frame.view);
        // Pixels a length of 1 covers at a distance of 1.
        let zoom = frame.proj.y_axis.y * frame.viewport_size.1 as f32 * 0.5;
        self.in_view.clear();
        for (i, (b, p)) in self.world_bounds.iter().zip(frame.parts).enumerate() {
            if !p.visible || !in_frustum(&planes, b) {
                continue;
            }
            let most = self.draws.get(i).map_or(0, |d| d.len().saturating_sub(1));
            let level = if most == 0 {
                0
            } else {
                let away = (b.center() - frame.eye).length().max(1e-3);
                let pixels = b.radius() * zoom / away;
                let was = self.levels[i];
                let level = detail_level(pixels, was).min(most as u8);
                self.levels[i] = level;
                level
            };
            self.in_view.push((i as u32, level));
        }
    }

    fn make_targets(&self, device: &wgpu::Device, size: (u32, u32)) -> Targets {
        let hdr = texture(device, "hdr", size, HDR_FORMAT, 1, true);
        let mask = texture(device, "mask", size, MASK_FORMAT, 1, true);
        let nd = texture(device, "normal depth", size, ND_FORMAT, 1, true);
        let ao = texture(device, "ao", size, AO_FORMAT, 1, true);
        let ao_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ao bg"),
            layout: &self.ao_layout,
            entries: &[
                view_entry(0, &nd),
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.post_buf.as_entire_binding(),
                },
            ],
        });
        let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("composite bg"),
            layout: &self.composite_layout,
            entries: &[
                view_entry(0, &hdr),
                view_entry(1, &mask),
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: self.post_buf.as_entire_binding(),
                },
                view_entry(4, &ao),
                view_entry(5, &nd),
            ],
        });
        Targets {
            size,
            hdr_msaa: texture(device, "hdr msaa", size, HDR_FORMAT, SAMPLES, false),
            mask_msaa: texture(device, "mask msaa", size, MASK_FORMAT, SAMPLES, false),
            nd_msaa: texture(device, "nd msaa", size, ND_FORMAT, SAMPLES, false),
            depth_msaa: texture(device, "depth msaa", size, DEPTH_FORMAT, SAMPLES, false),
            hdr,
            mask,
            nd,
            ao,
            ao_bg,
            composite_bg,
        }
    }

    /// Draws into `target`. `viewport` is (x, y, w, h) in target pixels; `scissor` clips it.
    /// With `clear = None` the target's existing pixels outside the viewport are untouched.
    pub fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        viewport: (f32, f32, f32, f32),
        scissor: (u32, u32, u32, u32),
        clear: Option<wgpu::Color>,
    ) {
        let (Some(t), Some(vb), Some(ib)) = (&self.targets, &self.vertex_buf, &self.index_buf)
        else {
            return;
        };
        if scissor.2 == 0 || scissor.3 == 0 || viewport.2 < 1.0 || viewport.3 < 1.0 {
            return;
        }
        let n = self.frame_parts.min(self.draws.len());
        let slot = |i: usize| (i as u64 * self.part_stride) as u32;

        // 1. Shadow map, only when a part or the light has moved since it was drawn.
        let mut drawn = 3 + self.in_view.len();
        let mut triangles = 2;
        if self.shadow_stale.swap(false, Ordering::Relaxed) {
            drawn += self.frame_visible.iter().take(n).filter(|v| **v).count();
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shadow pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.shadow_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.globals_bg, &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            for (i, d) in self.draws.iter().enumerate().take(n) {
                // Shadows are cast by the full meshes: the map is drawn so rarely that
                // it costs nothing, and a simpler caster would shade its own full mesh.
                let Some(d) = d.first().filter(|_| self.frame_visible[i]) else {
                    continue;
                };
                triangles += d.index_count as usize / 3;
                pass.set_bind_group(1, &self.part_bg, &[slot(i)]);
                pass.draw_indexed(
                    d.first_index..d.first_index + d.index_count,
                    d.base_vertex,
                    0..1,
                );
            }
        }

        // 2. Scene into the multisampled targets, resolved for the post passes.
        {
            let colour = |view, resolve| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: Some(resolve),
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene pass"),
                color_attachments: &[
                    colour(&t.hdr_msaa, &t.hdr),
                    colour(&t.mask_msaa, &t.mask),
                    colour(&t.nd_msaa, &t.nd),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth_msaa,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_bind_group(0, &self.scene_globals_bg, &[]);
            // Ground first.
            pass.set_bind_group(1, &self.part_bg, &[slot(n)]);
            pass.set_vertex_buffer(0, self.ground_vb.slice(..));
            pass.set_index_buffer(self.ground_ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..6, 0, 0..1);
            // Parts.
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            for &(i, level) in &self.in_view {
                let Some(d) = self
                    .draws
                    .get(i as usize)
                    .filter(|_| (i as usize) < n)
                    .and_then(|d| d.get(level as usize))
                else {
                    continue;
                };
                triangles += d.index_count as usize / 3;
                pass.set_bind_group(1, &self.part_bg, &[slot(i as usize)]);
                pass.draw_indexed(
                    d.first_index..d.first_index + d.index_count,
                    d.base_vertex,
                    0..1,
                );
            }
        }
        self.drawn.store(drawn, Ordering::Relaxed);
        self.triangles.store(triangles, Ordering::Relaxed);

        // 3. Ambient occlusion.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ao pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.ao,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.ao_pipeline);
            pass.set_bind_group(0, &t.ao_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // 4. Composite into the caller's target.
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("composite pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: clear.map_or(wgpu::LoadOp::Load, wgpu::LoadOp::Clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_viewport(viewport.0, viewport.1, viewport.2, viewport.3, 0.0, 1.0);
        pass.set_scissor_rect(scissor.0, scissor.1, scissor.2, scissor.3);
        pass.set_pipeline(&self.composite_pipeline);
        pass.set_bind_group(0, &t.composite_bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn make_part_buffer(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    stride: u64,
    capacity: usize,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("part uniforms"),
        size: stride * capacity as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("part bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buf,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<PartUniform>() as u64),
            }),
        }],
    });
    (buf, bg)
}

/// Everything the renderer needs from a scene for one frame. Shared by the app and the
/// snapshot tool so both frame and light the model the same way.
pub fn frame_parts(
    scene: &Scene,
    pose: &Pose,
    hovered: Option<usize>,
    selected: Option<usize>,
) -> Vec<PartDraw> {
    (0..scene.parts.len())
        .map(|i| {
            let p = &scene.parts[i];
            PartDraw {
                model: scene.part_matrix_at(i, pose),
                color: p.color,
                metallic: p.metallic,
                roughness: p.roughness,
                finish: p.finish.code(),
                highlight: if selected == Some(i) {
                    Highlight::Selected
                } else if hovered == Some(i) {
                    Highlight::Hovered
                } else {
                    Highlight::None
                },
                dim: if selected.is_some() && selected != Some(i) {
                    0.6
                } else {
                    0.0
                },
                cutaway: p.cutaway,
                emissive: scene.glow(i, pose.crank_deg),
                visible: scene.shown(i, pose),
            }
        })
        .collect()
}

/// Where the light, shadow map and floor should sit for the scene at an explode amount.
#[derive(Debug, Clone, Copy)]
pub struct Staging {
    pub centre: Vec3,
    pub radius: f32,
    pub ground_y: f32,
}

pub fn staging(scene: &Scene, explode: f32, distance: f32) -> Staging {
    let now = scene.bounds_at(explode, distance);
    // The floor stays put while exploding: it sits under the fully exploded model.
    let full = scene.bounds_at(1.0, distance).union(&scene.bounds());
    Staging {
        centre: now.center(),
        radius: now.radius(),
        ground_y: full.min.y - full.radius() * 0.04,
    }
}

/// Camera that keeps the model (at its current explode amount) filling the view. Every
/// part's box is projected for the actual viewport `aspect`, so wide exploded layouts use
/// the width of the view instead of shrinking to fit a bounding sphere. `zoom` multiplies
/// the fitted distance so the user's zoom survives exploding.
pub fn fitted_camera(
    scene: &Scene,
    explode: f32,
    distance: f32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    aspect: f32,
) -> mnemo_3d::OrbitCamera {
    fit_camera(scene, None, explode, distance, yaw, pitch, zoom, aspect)
}

/// Like [`fitted_camera`], but framing one part (e.g. the object a palace walk stops at);
/// `zoom` > 1 leaves room around it.
#[allow(clippy::too_many_arguments)]
pub fn fitted_camera_on(
    scene: &Scene,
    part: usize,
    explode: f32,
    distance: f32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    aspect: f32,
) -> mnemo_3d::OrbitCamera {
    fit_camera(
        scene,
        Some(part),
        explode,
        distance,
        yaw,
        pitch,
        zoom,
        aspect,
    )
}

/// A camera part-way from `from` to `to`: `w` of `from` (1) down to none of it (0). The
/// target moves in a straight line and the distance changes in proportion, so the view
/// glides rather than swinging; angles and field of view are taken from `to`.
pub fn blend_cameras(
    from: &mnemo_3d::OrbitCamera,
    to: &mnemo_3d::OrbitCamera,
    w: f32,
) -> mnemo_3d::OrbitCamera {
    let w = w.clamp(0.0, 1.0);
    let mut cam = *to;
    cam.target = to.target.lerp(from.target, w);
    // Distances can differ tenfold (a house, then one chair in it): blend them evenly in
    // scale so neither end of the move rushes.
    cam.distance = (to.distance.ln() * (1.0 - w) + from.distance.max(1e-4).ln() * w).exp();
    cam
}

#[allow(clippy::too_many_arguments)]
fn fit_camera(
    scene: &Scene,
    only: Option<usize>,
    explode: f32,
    distance: f32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    aspect: f32,
) -> mnemo_3d::OrbitCamera {
    // Fit the parked pose (crank 0) so the camera holds still while the engine runs.
    let pose = Pose {
        explode,
        distance,
        crank_deg: 0.0,
        running: false,
        cut: None,
    };
    let only = only.filter(|&i| i < scene.parts.len());
    let b = match only {
        Some(i) => scene.parts[i]
            .bounds
            .transformed(scene.part_matrix_at(i, &pose)),
        None => scene.bounds_at(explode, distance),
    };
    let mut cam = mnemo_3d::OrbitCamera::framing(b.center(), b.radius() * 0.72);
    cam.yaw = yaw;
    cam.pitch = pitch;
    let view = cam.view();
    let (right, up, back) = (
        view.row(0).truncate(),
        view.row(1).truncate(),
        view.row(2).truncate(),
    );
    let corners: Vec<Vec3> = (0..scene.parts.len())
        .filter(|&i| scene.shown(i, &pose) && only.is_none_or(|o| o == i))
        .flat_map(|i| {
            let bb = scene.parts[i]
                .bounds
                .transformed(scene.part_matrix_at(i, &pose));
            (0..8).map(move |k| {
                Vec3::new(
                    if k & 1 == 0 { bb.min.x } else { bb.max.x },
                    if k & 2 == 0 { bb.min.y } else { bb.max.y },
                    if k & 4 == 0 { bb.min.z } else { bb.max.z },
                )
            })
        })
        .collect();
    if corners.is_empty() {
        cam.zoom(zoom);
        return cam;
    }
    let rel = |p: Vec3| {
        let d = p - cam.target;
        (d.dot(right), d.dot(up), d.dot(back))
    };
    let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for &p in &corners {
        let (x, y, _) = rel(p);
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let tan_v = (cam.fov_y * 0.5).tan();
    let tan_h = tan_v * aspect.max(0.1);
    // Each corner needs depth >= its offset from the centre line / tan(half fov).
    let mut d = 0.0f32;
    for &p in &corners {
        let (x, y, z) = rel(p);
        d = d
            .max((x - cx).abs() / tan_h + z)
            .max((y - cy).abs() / tan_v + z);
    }
    cam.target += right * cx + up * cy;
    cam.distance = d * 1.08;
    cam.zoom(zoom);
    cam
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_parts_are_drawn_simpler_and_never_flicker_between_levels() {
        // Big on screen: the full mesh. Small: the simplest.
        assert_eq!(detail_level(400.0, 0), 0);
        assert_eq!(detail_level(400.0, 2), 0);
        assert_eq!(detail_level(60.0, 0), 1);
        assert_eq!(detail_level(60.0, 2), 1);
        assert_eq!(detail_level(5.0, 0), 2);
        // Right where two levels meet, a part keeps the one it has.
        for was in [0, 1] {
            assert_eq!(detail_level(NEAR_PIXELS * 1.05, was), was);
            assert_eq!(detail_level(NEAR_PIXELS * 0.95, was), was);
        }
        for was in [1, 2] {
            assert_eq!(detail_level(FAR_PIXELS * 1.05, was), was);
            assert_eq!(detail_level(FAR_PIXELS * 0.95, was), was);
        }
    }

    #[test]
    fn a_box_is_out_of_view_only_when_wholly_outside() {
        let view = Mat4::look_at_rh(Vec3::new(0.0, 0.0, 10.0), Vec3::ZERO, Vec3::Y);
        let planes = frustum(Mat4::perspective_rh(1.0, 1.5, 0.1, 100.0) * view);
        let cube = |at: Vec3| Aabb {
            min: at - Vec3::ONE,
            max: at + Vec3::ONE,
        };
        assert!(in_frustum(&planes, &cube(Vec3::ZERO)));
        // Half in at the edge of the view still counts.
        assert!(in_frustum(&planes, &cube(Vec3::new(8.0, 0.0, 0.0))));
        assert!(!in_frustum(&planes, &cube(Vec3::new(40.0, 0.0, 0.0))));
        // Behind the camera.
        assert!(!in_frustum(&planes, &cube(Vec3::new(0.0, 0.0, 20.0))));
    }
}
