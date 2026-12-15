//! Headless check of the chat's teaching animations: renders every animation (or the ones
//! named) at evenly spaced moments through one loop, without opening a window or needing a
//! GPU, and writes for each:
//!
//! - `<name>.png`: a contact sheet, frames left to right then top to bottom, each with its
//!   time and the caption the chat shows at that moment;
//! - `<name>_<k>.svg`: every frame as a standalone SVG.
//!
//! Usage: cargo run -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]
//! (frames defaults to 8; names are those of `Animation::name`, e.g. `cam-valve`).

use mnemo_app::animations::{draw, svg_elements, to_svg, Animation, DESIGN_SIZE};
use resvg::{tiny_skia, usvg};

const COLUMNS: usize = 4;
const CAPTION_H: f32 = 56.0;

fn main() {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| ".".into());
    let frames: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(8).max(1);
    let names: Vec<String> = args.collect();
    let chosen: Vec<Animation> = if names.is_empty() {
        Animation::ALL.to_vec()
    } else {
        names
            .iter()
            .map(|n| Animation::from_name(n).unwrap_or_else(|| panic!("unknown animation {n}")))
            .collect()
    };
    std::fs::create_dir_all(&out).unwrap();

    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();

    let (w, h) = DESIGN_SIZE;
    for anim in chosen {
        let cols = COLUMNS.min(frames);
        let rows = frames.div_ceil(cols);
        let cell_h = h + CAPTION_H;
        let mut sheet = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{sw}\" height=\"{sh}\">\n\
             <rect width=\"{sw}\" height=\"{sh}\" fill=\"white\"/>\n",
            sw = w * cols as f32,
            sh = cell_h * rows as f32,
        );
        for k in 0..frames {
            let t = anim.period() * k as f32 / frames as f32;
            let shapes = draw(anim, t);
            std::fs::write(
                format!("{out}/{}_{k}.svg", anim.name()),
                to_svg(&shapes, 1.0),
            )
            .unwrap();
            let (x, y) = ((k % cols) as f32 * w, (k / cols) as f32 * cell_h);
            sheet.push_str(&format!(
                "<g transform=\"translate({x},{y})\">\n\
                 <rect x=\"0.5\" y=\"0.5\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"#ddd\"/>\n{}",
                w - 1.0,
                cell_h - 1.0,
                svg_elements(&shapes)
            ));
            // Time and caption under the drawing, wrapped by hand (SVG has no wrapping).
            let mut lines = vec![format!("t = {t:.2} s")];
            let mut line = String::new();
            for word in anim.caption(t).split_whitespace() {
                if line.len() + word.len() > 62 {
                    lines.push(std::mem::take(&mut line));
                }
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
            }
            lines.push(line);
            for (i, l) in lines.iter().take(5).enumerate() {
                sheet.push_str(&format!(
                    "<text x=\"6\" y=\"{}\" font-family=\"sans-serif\" font-size=\"8.5\" fill=\"#555\">{}</text>\n",
                    h + 10.0 + i as f32 * 10.5,
                    l.replace('&', "&amp;").replace('<', "&lt;")
                ));
            }
            sheet.push_str("</g>\n");
        }
        sheet.push_str("</svg>\n");

        let tree = usvg::Tree::from_str(&sheet, &options).expect("valid SVG");
        let scale = 2.0;
        let size = tree.size();
        let mut pixmap = tiny_skia::Pixmap::new(
            (size.width() * scale).ceil() as u32,
            (size.height() * scale).ceil() as u32,
        )
        .unwrap();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let path = format!("{out}/{}.png", anim.name());
        pixmap.save_png(&path).unwrap();
        println!("{path}  ({frames} frames, {:.1} s loop)", anim.period());
    }
}
