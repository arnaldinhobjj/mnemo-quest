//! glTF / GLB import (PLAN.md §8.1 step 4 and §8.1b: models exported from Blender).
//! Every glTF node that carries a mesh becomes one explodable, selectable part,
//! named after the node, so models exported with one node per real part work well.

use glam::{Mat4, Vec3};
use thiserror::Error;

use crate::mesh::Mesh;
use crate::scene::{Scene, ScenePart};

#[derive(Debug, Error)]
pub enum LoadError {
    #[error("glTF error: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("file contained no meshes")]
    NoMeshes,
}

pub fn load_glb_file(path: impl AsRef<std::path::Path>) -> Result<Scene, LoadError> {
    let (doc, buffers, _images) = gltf::import(path.as_ref())?;
    build(
        doc,
        buffers,
        path.as_ref()
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("model"),
    )
}

pub fn load_glb_bytes(bytes: &[u8], name: &str) -> Result<Scene, LoadError> {
    let (doc, buffers, _images) = gltf::import_slice(bytes)?;
    build(doc, buffers, name)
}

fn build(
    doc: gltf::Document,
    buffers: Vec<gltf::buffer::Data>,
    name: &str,
) -> Result<Scene, LoadError> {
    let mut parts = Vec::new();
    let scenes: Vec<_> = match doc.default_scene() {
        Some(s) => vec![s],
        None => doc.scenes().collect(),
    };
    for scene in scenes {
        for node in scene.nodes() {
            visit(&node, Mat4::IDENTITY, &buffers, &mut parts);
        }
    }
    if parts.is_empty() {
        return Err(LoadError::NoMeshes);
    }
    // Explode away from the model centre unless the file says otherwise.
    let centres: Vec<Vec3> = parts
        .iter()
        .map(|p| p.mesh.aabb().transformed(p.rest).center())
        .collect();
    let model_centre = centres.iter().copied().sum::<Vec3>() / centres.len() as f32;
    for (p, c) in parts.iter_mut().zip(centres) {
        let away = (c - model_centre).normalize_or_zero();
        p.explode_dir = if away == Vec3::ZERO { Vec3::Y } else { away };
    }
    Ok(Scene {
        name: name.to_string(),
        parts,
        mechanism: None,
    })
}

fn visit(
    node: &gltf::Node,
    parent: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut Vec<ScenePart>,
) {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(mesh) = node.mesh() {
        let mut merged = Mesh::default();
        let mut colour = [0.7, 0.7, 0.75];
        let (mut metallic, mut roughness) = (0.0, 0.6);
        for prim in mesh.primitives() {
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let base = merged.positions.len() as u32;
            let positions: Vec<[f32; 3]> = positions.collect();
            let count = positions.len();
            merged.positions.extend(positions);
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|n| n.collect())
                .unwrap_or_default();
            merged.normals.extend(if normals.len() == count {
                normals
            } else {
                vec![[0.0, 1.0, 0.0]; count]
            });
            merged
                .colors
                .extend(std::iter::repeat_n(crate::mesh::NO_COLOR, count));
            match reader.read_indices() {
                Some(idx) => merged.indices.extend(idx.into_u32().map(|i| i + base)),
                None => merged.indices.extend((0..count as u32).map(|i| i + base)),
            }
            let pbr = prim.material().pbr_metallic_roughness();
            let f = pbr.base_color_factor();
            colour = [f[0], f[1], f[2]];
            metallic = pbr.metallic_factor().clamp(0.0, 1.0);
            roughness = pbr.roughness_factor().clamp(0.0, 1.0);
        }
        if merged.is_valid() && merged.triangle_count() > 0 {
            let idx = out.len();
            out.push(ScenePart {
                bounds: merged.aabb(),
                id: format!("node{}", node.index()),
                name: node
                    .name()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Part {}", idx + 1)),
                description: String::new(),
                mesh: merged,
                lods: Vec::new(),
                rest: world,
                color: colour,
                metallic,
                roughness,
                finish: crate::spec::Finish::Smooth,
                explode_dir: Vec3::Y,
                explode_scale: 1.0,
                stage: 0,
                motion: None,
                cutaway: false,
            });
        }
    }
    for child in node.children() {
        visit(&child, world, buffers, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal GLB with two named triangle nodes.
    fn two_triangle_glb() -> Vec<u8> {
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let bin: Vec<u8> = positions
            .iter()
            .flatten()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let json = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0, 1]}],
            "nodes": [
                {"name": "Left", "mesh": 0, "translation": [-2.0, 0.0, 0.0]},
                {"name": "Right", "mesh": 0, "translation": [2.0, 0.0, 0.0]}
            ],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                           "min": [0.0, 0.0, 0.0], "max": [1.0, 1.0, 0.0]}],
            "bufferViews": [{"buffer": 0, "byteLength": 36}],
            "buffers": [{"byteLength": 36}]
        })
        .to_string();
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::new();
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"JSON");
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(b"BIN\0");
        glb.extend_from_slice(&bin);
        glb
    }

    #[test]
    fn imports_named_parts_and_explodes_apart() {
        let scene = load_glb_bytes(&two_triangle_glb(), "test").unwrap();
        assert_eq!(scene.parts.len(), 2);
        assert_eq!(scene.parts[0].name, "Left");
        assert_eq!(scene.parts[1].name, "Right");
        assert!(scene.parts[0].explode_dir.x < -0.9);
        assert!(scene.parts[1].explode_dir.x > 0.9);
        assert!(scene.parts.iter().all(|p| p.mesh.is_valid()));
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(load_glb_bytes(b"definitely not a glb", "x").is_err());
        assert!(load_glb_bytes(&[], "x").is_err());
    }
}
