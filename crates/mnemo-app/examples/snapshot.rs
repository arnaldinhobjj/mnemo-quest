//! Headless render check: draws the demo engine at several explode amounts, sliced open and
//! running, into PNG files.
//! Usage: cargo run -p mnemo-app --example snapshot -- <out_dir> [model.glb | palace | object]
//! `palace` renders the sample memory palace; `object` renders a single palace object (bed
//! covered in chocolate with a radio on top) close up.

use iced::wgpu;
use mnemo_3d::{gltf_load, templates, Pose, Scene};
use mnemo_app::renderer::{fitted_camera, frame_parts, staging, Frame, SceneRenderer};
use mnemo_app::viewer::CUT_PLANE;

const W: u32 = 960;
const H: u32 = 640;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Every palace object type on a 4 × 4 grid, without houses, to judge them close up. The
/// first is the bed covered in chocolate with a radio on top.
fn catalogue() -> mnemo_3d::AssemblySpec {
    use templates::{object_shapes, PalaceObject, BASES, COVERINGS, TOPPERS};
    let parts = (0..16)
        .map(|i| {
            let o = PalaceObject {
                title: format!("Object {i}"),
                base: BASES[i % BASES.len()].into(),
                covering: Some(COVERINGS[i % COVERINGS.len()].into()),
                on_top: Some(TOPPERS[i].into()),
            };
            let mut shapes = object_shapes(&o);
            for s in &mut shapes {
                s.position[0] += (i % 4) as f32 * 24.0;
                s.position[2] += (i / 4) as f32 * 24.0;
            }
            mnemo_3d::PartSpec {
                id: format!("o{i}"),
                name: o.title,
                description: String::new(),
                shape: None,
                shapes,
                position: [0.0; 3],
                rotation_deg: [0.0; 3],
                scale: 1.0,
                color: [0.8; 3],
                material: Default::default(),
                explode: Default::default(),
                motion: None,
                cutaway: false,
            }
        })
        .collect();
    mnemo_3d::AssemblySpec {
        name: "Palace objects".into(),
        parts,
        mechanism: None,
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| ".".into());
    let which = args.next();
    let prefix = match which.as_deref() {
        Some("palace") => "palace",
        Some("object") => "object",
        _ => "engine",
    };
    let scene = match which.as_deref() {
        Some("palace") => {
            Scene::from_spec_detailed(&templates::palace(&templates::demo_houses()).0)
        }
        Some("object") => Scene::from_spec_detailed(&catalogue()),
        Some(path) => gltf_load::load_glb_file(path).expect("load glb"),
        None => Scene::from_spec(&templates::engine_demo()),
    };
    std::fs::create_dir_all(&out).unwrap();

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: false,
        ..Default::default()
    }))
    .expect("no GPU adapter (install a Vulkan driver, e.g. mesa lavapipe)");
    println!("adapter: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        // Match the app: iced asks for a device with only two bind groups.
        required_limits: wgpu::Limits {
            max_bind_groups: 2,
            ..wgpu::Limits::downlevel_defaults()
        },
        ..Default::default()
    }))
    .unwrap();

    let mut renderer = SceneRenderer::new(&device, FORMAT);
    renderer.set_scene(&device, &scene, 1);

    let distance = scene.default_explode_distance();

    // Default view: from the timing end and the intake side (as the app opens).
    let (yaw, pitch) = (-0.75f32, 0.32f32);
    // (name, explode, selected part, yaw, pitch, zoom, crank angle, running, cutaway)
    for (name, t, selected, yaw, pitch, zoom, crank, running, cutaway) in [
        (
            "assembled",
            0.0f32,
            None,
            yaw,
            pitch,
            1.0f32,
            0.0f32,
            false,
            false,
        ),
        ("half", 0.5, None, yaw, pitch, 1.0, 0.0, false, false),
        (
            "exploded",
            1.0,
            Some(1usize),
            yaw,
            pitch,
            1.0,
            0.0,
            false,
            false,
        ),
        ("closeup", 0.0, None, -0.45, 0.25, 0.55, 0.0, false, false),
        ("rear", 0.0, None, 2.35, 0.3, 1.0, 0.0, false, false),
        ("cutaway", 0.0, None, -0.35, 0.18, 1.0, 0.0, false, true),
        ("running", 0.0, None, -0.35, 0.18, 1.0, 20.0, true, true),
        (
            "running_closeup",
            0.0,
            None,
            -0.2,
            0.12,
            0.6,
            200.0,
            true,
            true,
        ),
    ] {
        let pose = Pose {
            explode: t,
            distance,
            crank_deg: crank,
            running,
            cut: cutaway.then_some(CUT_PLANE),
        };
        let draws = frame_parts(&scene, &pose, None, selected);
        let cam = fitted_camera(&scene, t, distance, yaw, pitch, zoom, W as f32 / H as f32);
        let st = staging(&scene, t, distance);
        let frame = Frame {
            view: cam.view(),
            proj: cam.projection(W as f32 / H as f32),
            eye: cam.eye(),
            parts: &draws,
            viewport_size: (W, H),
            scene_centre: st.centre,
            scene_radius: st.radius,
            ground_y: st.ground_y,
            cut: pose.cut,
        };
        renderer.update(&device, &queue, &frame);

        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("target"),
            size: wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(
            &mut enc,
            &view,
            (0.0, 0.0, W as f32, H as f32),
            (0, 0, W, H),
            Some(wgpu::Color {
                r: 0.004,
                g: 0.005,
                b: 0.008,
                a: 1.0,
            }),
        );
        let bytes_per_row = (W * 4).div_ceil(256) * 256;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (bytes_per_row * H) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(H),
                },
            },
            wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        let data = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((W * H * 4) as usize);
        for row in 0..H {
            let s = (row * bytes_per_row) as usize;
            pixels.extend_from_slice(&data[s..s + (W * 4) as usize]);
        }
        drop(data);
        buf.unmap();

        let path = format!("{out}/{prefix}_{name}.png");
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), W, H);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
        let lit = pixels
            .chunks(4)
            .filter(|p| p[0] as u32 + p[1] as u32 + p[2] as u32 > 30)
            .count();
        println!("wrote {path} ({} lit pixels of {})", lit, W * H);
    }
}
