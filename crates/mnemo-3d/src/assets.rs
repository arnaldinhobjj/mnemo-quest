//! Models made in Blender and built into the app: the memory palace's furniture and the
//! things that sit on top of it. `scripts/blender/build_palace_items.py` writes them to
//! `assets/palace/` as one GLB file a piece, holding the piece at [`DETAIL_LEVELS`] levels
//! of detail (the mesh nodes `lod0`, the closest, to `lod2`), and a `manifest.json` with
//! what the palace needs to know about each piece.
//!
//! A piece's colours are its materials' base colours, kept on the vertices; the material
//! named `part` takes the colour of the part the piece ends up in.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::mesh::{Mesh, NO_COLOR};

/// How many levels of detail a model has: 0 is the full one, each next one is simpler.
pub const DETAIL_LEVELS: usize = 3;

/// One model at every level of detail, in the app's units (Y up, front +Z), standing on
/// the origin.
#[derive(Debug)]
pub struct Model {
    pub lods: [Mesh; DETAIL_LEVELS],
}

/// What the manifest says about a piece.
#[derive(Debug, Clone, Deserialize)]
pub struct Piece {
    /// `base` (furniture) or `topper` (a thing that sits on top).
    pub kind: String,
    pub name: String,
    /// The model's file name in `assets/palace/`.
    pub file: String,
    /// Furniture: the height of the surface things rest on, and its half size (x, z).
    #[serde(default)]
    pub top_y: f32,
    #[serde(default)]
    pub top_half: [f32; 2],
    /// Furniture: its footprint (x, z).
    #[serde(default)]
    pub size: [f32; 2],
    /// A thing on top: its height.
    #[serde(default)]
    pub height: f32,
    /// Triangles at each level of detail.
    pub triangles: [usize; DETAIL_LEVELS],
}

impl Piece {
    /// The name its model goes by in [`model`] and in a `Shape::Asset`.
    pub fn model_name(&self) -> &str {
        self.file.trim_end_matches(".glb")
    }
}

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../assets/palace/", $name, ".glb")) as &[u8])),*]
    };
}

const FILES: &[(&str, &[u8])] = files![
    "base_bed",
    "base_sofa",
    "base_armchair",
    "base_table",
    "base_bathtub",
    "base_fridge",
    "base_piano",
    "base_bookshelf",
    "base_wardrobe",
    "base_stove",
    "base_toilet",
    "base_grandfather_clock",
    "topper_radio",
    "topper_rubber_duck",
    "topper_trumpet",
    "topper_lightbulb",
    "topper_gear",
    "topper_magnet",
    "topper_apple",
    "topper_umbrella",
    "topper_trophy",
    "topper_globe",
    "topper_alarm_clock",
    "topper_cake",
    "topper_rocket",
    "topper_teapot",
    "topper_crown",
    "topper_cactus",
];

/// Every piece in the manifest.
pub fn pieces() -> &'static [Piece] {
    static PIECES: OnceLock<Vec<Piece>> = OnceLock::new();
    PIECES.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/palace/manifest.json"))
            .expect("assets/palace/manifest.json is written by the Blender script")
    })
}

/// The piece of a kind (`base` or `topper`) with this name, as the palace catalogue
/// spells it ("grandfather clock").
pub fn piece(kind: &str, name: &str) -> Option<&'static Piece> {
    pieces().iter().find(|p| p.kind == kind && p.name == name)
}

/// The names of the models built into the app.
pub fn model_names() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(name, _)| *name)
}

/// A built-in model by name ("base_bed"). It is read from its GLB the first time any
/// model is asked for.
pub fn model(name: &str) -> Option<&'static Model> {
    static MODELS: OnceLock<HashMap<&'static str, Model>> = OnceLock::new();
    MODELS
        .get_or_init(|| {
            FILES
                .iter()
                .filter_map(|(name, bytes)| Some((*name, read(bytes)?)))
                .collect()
        })
        .get(name)
}

/// glTF colours are linear; the app's are sRGB.
fn srgb(linear: f32) -> f32 {
    let c = linear.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn read(bytes: &[u8]) -> Option<Model> {
    let (doc, buffers, _) = gltf::import_slice(bytes).ok()?;
    let mut lods: [Mesh; DETAIL_LEVELS] = Default::default();
    for node in doc.nodes() {
        let Some(level) = node
            .name()
            .and_then(|n| n.strip_prefix("lod"))
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|l| *l < DETAIL_LEVELS)
        else {
            continue;
        };
        let Some(mesh) = node.mesh() else { continue };
        let placed = glam::Mat4::from_cols_array_2d(&node.transform().matrix());
        let mut merged = Mesh::default();
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let base = merged.positions.len() as u32;
            let positions: Vec<[f32; 3]> = positions.collect();
            let count = positions.len();
            let normals: Vec<[f32; 3]> = reader.read_normals()?.collect();
            if normals.len() != count {
                return None;
            }
            let material = prim.material();
            let colour = if material.name() == Some("part") {
                NO_COLOR
            } else {
                let f = material.pbr_metallic_roughness().base_color_factor();
                [srgb(f[0]), srgb(f[1]), srgb(f[2]), 1.0]
            };
            merged.positions.extend(positions);
            merged.normals.extend(normals);
            merged.colors.extend(std::iter::repeat_n(colour, count));
            match reader.read_indices() {
                Some(idx) => merged.indices.extend(idx.into_u32().map(|i| i + base)),
                None => merged.indices.extend((0..count as u32).map(|i| i + base)),
            }
        }
        lods[level] = merged.transformed(placed);
    }
    lods.iter()
        .all(|m| m.is_valid() && m.triangle_count() > 0)
        .then_some(Model { lods })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_has_a_model_that_gets_simpler_with_distance() {
        assert_eq!(pieces().len(), FILES.len());
        for p in pieces() {
            let m = model(p.model_name()).unwrap_or_else(|| panic!("{} has no model", p.name));
            let counts = m.lods.each_ref().map(Mesh::triangle_count);
            // (The exporter may drop a sliver that Blender counted.)
            for (have, said) in counts.iter().zip(p.triangles) {
                assert!(
                    have.abs_diff(said) <= 2 + said / 100,
                    "{}: the manifest is out of date ({counts:?})",
                    p.name
                );
            }
            assert!(
                counts[0] >= counts[1] && counts[1] >= counts[2],
                "{}: {counts:?}",
                p.name
            );
            // The far level is the cheap one, whatever the piece.
            assert!(counts[2] <= 600, "{}: {counts:?}", p.name);
            assert!(counts[0] <= 6000, "{}: {counts:?}", p.name);
        }
    }

    #[test]
    fn every_level_of_a_piece_fills_the_same_space() {
        for p in pieces() {
            let m = model(p.model_name()).unwrap();
            let full = m.lods[0].aabb();
            // A foot or a contact may dip a little into what the piece stands on.
            assert!(
                full.min.y > -0.6,
                "{} sinks into the floor: {}",
                p.name,
                full.min.y
            );
            let size = (full.max - full.min).max_element();
            for (level, lod) in m.lods.iter().enumerate().skip(1) {
                let b = lod.aabb();
                let off = (b.min - full.min).abs().max((b.max - full.max).abs());
                assert!(
                    off.max_element() < size * 0.12,
                    "{} level {level} is a different size: {off}",
                    p.name
                );
            }
        }
    }

    #[test]
    fn furniture_says_where_things_rest_and_toppers_how_tall_they_are() {
        for p in pieces() {
            let top = model(p.model_name()).unwrap().lods[0].aabb().max.y;
            match p.kind.as_str() {
                "base" => {
                    assert!(p.top_y > 0.0 && p.top_y <= top + 0.6, "{}", p.name);
                    assert!(p.size[0] > 0.0 && p.size[1] > 0.0, "{}", p.name);
                    assert!(p.top_half[0] > 0.0 && p.top_half[1] > 0.0, "{}", p.name);
                }
                "topper" => assert!(p.height > 0.0, "{}", p.name),
                other => panic!("{}: unknown kind {other}", p.name),
            }
        }
    }
}
