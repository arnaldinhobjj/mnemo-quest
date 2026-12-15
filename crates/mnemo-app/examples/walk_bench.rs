//! Frame-time check for walking the memory palace on foot: walks the sample palace in
//! through the front door for a few seconds and prints what each frame costs.
//! Usage: cargo run --release -p mnemo-app --example walk_bench -- [out_dir] [frames] [WxH] [scale]
//! With `out_dir` (`-` for none), the first and last frames are saved as PNG files to compare
//! by eye. `scale` draws the scene at that share of the resolution, as the app does on foot
//! when frames come too slowly.
//! The numbers from a software renderer (lavapipe) only compare one build with another:
//! the frame rate on a real GPU has to be read on the Mac itself.

use std::time::{Duration, Instant};

use iced::wgpu;
use mnemo_3d::explore::{Stride, Walker};
use mnemo_3d::{templates, Pose, Scene};
use mnemo_app::renderer::{frame_parts, staging, Frame, SceneRenderer};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().filter(|o| o != "-");
    let frames: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(120);
    let (w, h) = args
        .next()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((1280u32, 800u32));
    let scale: f32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let drawn_at = (
        (w as f32 * scale).round() as u32,
        (h as f32 * scale).round() as u32,
    );

    let houses = templates::demo_houses();
    let scene = Scene::from_spec_detailed(&templates::palace(&houses).0);
    let plan = templates::palace_plan(&houses);
    println!(
        "scene: {} parts, {} triangles ({} and {} at the simpler levels), view {w}x{h} drawn at {}x{}",
        scene.parts.len(),
        scene.triangle_count(),
        scene.triangle_count_at(1),
        scene.triangle_count_at(2),
        drawn_at.0,
        drawn_at.1
    );

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("no GPU adapter (install a Vulkan driver, e.g. mesa lavapipe)");
    println!("adapter: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits {
            max_bind_groups: 2,
            ..wgpu::Limits::downlevel_defaults()
        },
        ..Default::default()
    }))
    .unwrap();

    let mut renderer = SceneRenderer::new(&device, FORMAT);
    renderer.set_scene(&device, &scene, 1);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("target"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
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

    let pose = Pose::new(0.0, scene.default_explode_distance(), 0.0);
    let mut walker = Walker::at_door(&plan, 0);
    let aspect = w as f32 / h as f32;
    let (mut cpu, mut gpu) = (Duration::ZERO, Duration::ZERO);
    let (mut worst, mut drawn, mut triangles) = (Duration::ZERO, 0usize, 0usize);
    // The first frame pays for pipeline warm-up: it is drawn but not counted.
    for i in 0..=frames {
        let start = Instant::now();
        // Walk in, turning a little, so the view changes every frame as it does on foot.
        let stride = Stride {
            ahead: 1.0,
            right: 0.0,
            turn: if (i / 40) % 2 == 0 { 0.25 } else { -0.25 },
        };
        walker.step(&plan, stride, 1.0 / 60.0);
        let cam = walker.camera(&plan);
        let parts = frame_parts(&scene, &pose, None, None);
        let st = staging(&scene, pose.explode, pose.distance);
        renderer.update(
            &device,
            &queue,
            &Frame {
                view: cam.view(),
                proj: cam.projection(aspect),
                eye: cam.eye(),
                parts: &parts,
                viewport_size: drawn_at,
                scene_centre: st.centre,
                scene_radius: st.radius,
                ground_y: st.ground_y,
                cut: None,
            },
        );
        let mut enc = device.create_command_encoder(&Default::default());
        renderer.render(
            &mut enc,
            &view,
            (0.0, 0.0, w as f32, h as f32),
            (0, 0, w, h),
            Some(wgpu::Color::BLACK),
        );
        let commands = enc.finish();
        let prepared = start.elapsed();
        queue.submit([commands]);
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .unwrap();
        let whole = start.elapsed();
        if i > 0 {
            cpu += prepared;
            gpu += whole - prepared;
            worst = worst.max(whole);
            drawn += renderer.drawn();
            triangles += renderer.triangles();
        }
        if let Some(out) = out.as_deref().filter(|_| i == 0 || i == frames) {
            save(
                &device,
                &queue,
                &tex,
                (w, h),
                &format!("{out}/walk_{i}.png"),
            );
        }
    }
    let n = frames.max(1) as f64;
    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / n;
    println!(
        "per frame: prepare {:.3} ms (app side), draw {:.2} ms (renderer side), worst {:.2} ms",
        ms(cpu),
        ms(gpu),
        worst.as_secs_f64() * 1000.0
    );
    println!(
        "draw calls per frame: {:.0}; triangles per frame: {:.0}; frames per second here: {:.1}",
        drawn as f64 / n,
        triangles as f64 / n,
        n / (cpu + gpu).as_secs_f64()
    );
}

fn save(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tex: &wgpu::Texture,
    (w, h): (u32, u32),
    path: &str,
) {
    let bytes_per_row = (w * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (bytes_per_row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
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
    let mut pixels = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        let s = (row * bytes_per_row) as usize;
        pixels.extend_from_slice(&data[s..s + (w * 4) as usize]);
    }
    drop(data);
    buf.unmap();
    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    println!("wrote {path}");
}
