//! A library of reusable parts for the engine editor.
//!
//! Each [`LibraryPart`] is one finished, detailed part (a piston, a camshaft, an
//! alternator…) re-centred so its local origin sits in the middle of its geometry. That
//! makes it easy to place, rotate and scale. It also remembers its **home**: where its
//! centre sits in the engine it came from. Adding it at home puts it exactly where it
//! belongs, and its motion still lines up with the crank.
//!
//! The built-in library is taken from the demo engine template, one part per family
//! (piston 1 stands for all four pistons). Users add their own parts from the editor; those
//! are stored as `*.part.json` files and loaded with [`load_dir`].

use std::path::{Path, PathBuf};

use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

use crate::pick::Aabb;
use crate::scene::{part_mesh, rest_matrix};
use crate::spec::{Finish, Mechanism, Motion, PartSpec, SubShape};
use crate::templates::{self, Mat};

/// File suffix for parts saved to the user's library.
pub const PART_SUFFIX: &str = ".part.json";

/// Category for parts the user saved themselves.
pub const MY_PARTS: &str = "My parts";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryPart {
    /// Stable key, also the start of every instance id (`piston`, `alternator`…).
    pub key: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub description: String,
    /// Where the part's centre sits in the assembly it came from.
    pub home: [f32; 3],
    /// Size of its bounding box as placed (cm).
    pub size: [f32; 3],
    /// The part, centred: its geometry's middle is at its local origin, and `position` is
    /// `home`.
    pub part: PartSpec,
    /// For parts that run once per cylinder (pistons, rods, valves, springs, glows): the
    /// motion each cylinder's copy has in the original engine, cylinder 1 first, so a copy
    /// can be given any cylinder's timing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timings: Vec<Timing>,
    /// True for parts that ship with Mnemo (not saved to disk).
    #[serde(skip)]
    pub builtin: bool,
}

/// One cylinder's motion, for a part centred at `home`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timing {
    pub home: [f32; 3],
    pub motion: Motion,
}

impl Timing {
    /// This cylinder's motion for a copy centred at `at`.
    pub fn motion_at(&self, at: [f32; 3]) -> Motion {
        self.motion.translated([
            at[0] - self.home[0],
            at[1] - self.home[1],
            at[2] - self.home[2],
        ])
    }
}

/// One built-in library family: id prefix, category and display name.
const FAMILIES: &[(&str, &str, &str)] = &[
    ("block", "Block and crankcase", "Cylinder block"),
    ("main_caps", "Block and crankcase", "Main bearing caps"),
    ("head_gasket", "Block and crankcase", "Head gasket"),
    ("oil_pan", "Block and crankcase", "Oil pan"),
    ("oil_pickup", "Block and crankcase", "Oil pickup"),
    ("oil_filter", "Block and crankcase", "Oil filter"),
    ("dipstick", "Block and crankcase", "Dipstick"),
    ("crankshaft", "Rotating assembly", "Crankshaft"),
    ("piston", "Rotating assembly", "Piston"),
    ("rod", "Rotating assembly", "Connecting rod"),
    ("flywheel", "Rotating assembly", "Flywheel"),
    ("head", "Head and valvetrain", "Cylinder head"),
    ("intake_valves", "Head and valvetrain", "Intake valve pair"),
    (
        "exhaust_valves",
        "Head and valvetrain",
        "Exhaust valve pair",
    ),
    (
        "intake_springs",
        "Head and valvetrain",
        "Intake valve springs",
    ),
    (
        "exhaust_springs",
        "Head and valvetrain",
        "Exhaust valve springs",
    ),
    ("intake_cam", "Head and valvetrain", "Intake camshaft"),
    ("exhaust_cam", "Head and valvetrain", "Exhaust camshaft"),
    (
        "intake_cam_caps",
        "Head and valvetrain",
        "Intake camshaft caps",
    ),
    (
        "exhaust_cam_caps",
        "Head and valvetrain",
        "Exhaust camshaft caps",
    ),
    ("valve_cover", "Head and valvetrain", "Valve cover"),
    ("spark_plug", "Ignition", "Spark plug"),
    ("coil", "Ignition", "Ignition coil"),
    ("timing_chain", "Timing and accessories", "Timing chain"),
    ("timing_cover", "Timing and accessories", "Timing cover"),
    ("crank_pulley", "Timing and accessories", "Crank pulley"),
    ("accessory_belt", "Timing and accessories", "Accessory belt"),
    ("water_pump", "Timing and accessories", "Water pump"),
    (
        "water_pump_pulley",
        "Timing and accessories",
        "Water pump pulley",
    ),
    ("alternator", "Timing and accessories", "Alternator"),
    (
        "alternator_pulley",
        "Timing and accessories",
        "Alternator pulley",
    ),
    ("starter", "Timing and accessories", "Starter motor"),
    ("coolant_outlet", "Timing and accessories", "Coolant outlet"),
    ("intake", "Intake, fuel and exhaust", "Intake manifold"),
    ("throttle_body", "Intake, fuel and exhaust", "Throttle body"),
    (
        "fuel_rail",
        "Intake, fuel and exhaust",
        "Fuel rail and injectors",
    ),
    ("exhaust", "Intake, fuel and exhaust", "Exhaust header"),
];

/// Categories in the order the editor lists them.
pub const CATEGORIES: &[&str] = &[
    "Block and crankcase",
    "Rotating assembly",
    "Head and valvetrain",
    "Ignition",
    "Timing and accessories",
    "Intake, fuel and exhaust",
    MY_PARTS,
];

/// The id with a trailing `_<number>` removed: `piston_3` → `piston`.
pub fn family(id: &str) -> &str {
    match id.rsplit_once('_') {
        Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) => head,
        _ => id,
    }
}

/// World-space bounds of a part as placed.
pub fn world_bounds(part: &PartSpec) -> Aabb {
    part_mesh(part).aabb().transformed(rest_matrix(part))
}

impl LibraryPart {
    /// Makes a library part from any assembly part: moves its local origin to the middle of
    /// its geometry without moving it in the world, so `home` is where it was.
    pub fn from_part(part: &PartSpec, key: &str, name: &str, category: &str) -> LibraryPart {
        let part = recentred(part);
        let b = world_bounds(&part);
        LibraryPart {
            key: key.to_string(),
            name: name.to_string(),
            category: category.to_string(),
            description: part.description.clone(),
            home: part.position,
            size: (b.max - b.min).to_array(),
            part,
            timings: Vec::new(),
            builtin: false,
        }
    }

    /// A copy of the part for an assembly, with its centre at `at`. A part that moves keeps
    /// its motion, shifted with it, so at home it runs exactly as in the original engine.
    pub fn instance(&self, id: String, at: [f32; 3]) -> PartSpec {
        let mut p = self.part.clone();
        p.id = id;
        let d = [
            at[0] - self.home[0],
            at[1] - self.home[1],
            at[2] - self.home[2],
        ];
        p.position = at;
        p.motion = p.motion.map(|m| m.translated(d));
        p
    }

    pub fn file_name(&self) -> String {
        format!("{}{PART_SUFFIX}", self.key)
    }
}

/// The same part with its local origin moved to the middle of its geometry and the
/// position adjusted so nothing moves in the world. A single `shape` becomes a sub-shape.
pub fn recentred(part: &PartSpec) -> PartSpec {
    let mut p = part.clone();
    if let Some(shape) = p.shape.take() {
        p.shapes.insert(
            0,
            SubShape {
                shape,
                position: [0.0; 3],
                rotation_deg: [0.0; 3],
                color: None,
            },
        );
    }
    let centre = part_mesh(&p).aabb().center();
    for s in &mut p.shapes {
        s.position = (Vec3::from(s.position) - centre).to_array();
    }
    // world = T(pos) R S (x - c) must equal T(pos0) R S x, so pos = pos0 + R S c.
    let rs = rest_matrix(part) * Mat4::from_translation(-Vec3::from(part.position));
    p.position = (Vec3::from(part.position) + rs.transform_vector3(centre)).to_array();
    p
}

/// The built-in parts: one of each family in the demo engine, in [`FAMILIES`] order.
pub fn builtin() -> Vec<LibraryPart> {
    let engine = templates::engine_demo();
    FAMILIES
        .iter()
        .filter_map(|&(key, category, name)| {
            let part = engine.parts.iter().find(|p| family(&p.id) == key)?;
            let mut lp = LibraryPart::from_part(part, key, name, category);
            lp.builtin = true;
            // Per-cylinder families (`piston_1` … `piston_4`): keep each one's timing.
            if part.id != key {
                lp.timings = (1..)
                    .map_while(|n| engine.parts.iter().find(|p| p.id == format!("{key}_{n}")))
                    .filter_map(|p| {
                        let r = recentred(p);
                        Some(Timing {
                            home: r.position,
                            motion: r.motion?,
                        })
                    })
                    .collect();
            }
            Some(lp)
        })
        .collect()
}

/// The mechanism parts from the built-in library run with (the demo engine's), so a
/// design built from them can be run in the explorer.
pub fn builtin_mechanism() -> Option<Mechanism> {
    templates::engine_demo().mechanism
}

/// Loads every `*.part.json` in `dir`. Files that fail to load are reported, not fatal.
pub fn load_dir(dir: &Path) -> (Vec<LibraryPart>, Vec<String>) {
    let mut parts = Vec::new();
    let mut errors = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (parts, errors);
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(PART_SUFFIX))
        })
        .collect();
    paths.sort();
    for path in paths {
        let loaded = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| serde_json::from_slice::<LibraryPart>(&b).map_err(|e| e.to_string()))
            .and_then(|lp| {
                crate::spec::AssemblySpec {
                    name: lp.name.clone(),
                    parts: vec![lp.part.clone()],
                    mechanism: None,
                }
                .validate()
                .map_err(|e| e.to_string())?;
                Ok(lp)
            });
        match loaded {
            Ok(lp) => parts.push(lp),
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    (parts, errors)
}

/// Saves a part to `dir` as `<key>.part.json`, creating the folder if needed.
pub fn save(dir: &Path, part: &LibraryPart) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(part.file_name());
    let json = serde_json::to_vec_pretty(part).map_err(std::io::Error::other)?;
    std::fs::write(&path, json)?;
    Ok(path)
}

/// A lowercase key made from a name: "My Bracket 2" → "my_bracket_2".
pub fn key_from_name(name: &str) -> String {
    let mut key = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            key.push(c.to_ascii_lowercase());
        } else if !key.ends_with('_') && !key.is_empty() {
            key.push('_');
        }
    }
    let key = key.trim_end_matches('_').to_string();
    if key.is_empty() {
        "part".into()
    } else {
        key
    }
}

/// A named material the editor offers.
pub struct MaterialPreset {
    pub name: &'static str,
    pub color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub finish: Finish,
}

const fn preset(name: &'static str, m: Mat) -> MaterialPreset {
    MaterialPreset {
        name,
        color: m.color,
        metallic: m.metallic,
        roughness: m.roughness,
        finish: m.finish,
    }
}

/// The materials used by the templates, for re-skinning parts in the editor.
pub const MATERIALS: &[MaterialPreset] = &[
    preset("Cast aluminium", templates::CAST_ALUMINIUM),
    preset("Machined aluminium", templates::MACHINED_ALUMINIUM),
    preset("Polished steel", templates::POLISHED_STEEL),
    preset("Forged steel", templates::FORGED_STEEL),
    preset("Dark steel", templates::DARK_STEEL),
    preset("Heat-tinted steel", templates::HEAT_TINTED_STEEL),
    preset("Red powder coat", templates::RED_POWDERCOAT),
    preset("Blue paint", templates::BLUE_PAINT),
    preset("Black satin", templates::BLACK_SATIN),
    preset("Black plastic", templates::BLACK_PLASTIC),
    preset("Rubber", templates::RUBBER),
    preset("Ceramic", templates::CERAMIC),
    preset("Gasket steel", templates::GASKET),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::AssemblySpec;
    use crate::Scene;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn family_strips_cylinder_numbers() {
        assert_eq!(family("piston_3"), "piston");
        assert_eq!(family("intake_valves_2"), "intake_valves");
        assert_eq!(family("intake_cam"), "intake_cam");
        assert_eq!(family("water_pump_pulley"), "water_pump_pulley");
    }

    #[test]
    fn builtin_covers_every_family_and_validates() {
        let lib = builtin();
        assert_eq!(
            lib.len(),
            FAMILIES.len(),
            "every family found in the engine"
        );
        let engine = templates::engine_demo();
        for p in &engine.parts {
            let f = family(&p.id);
            assert!(
                f == "combustion" || lib.iter().any(|l| l.key == f),
                "{} has no library entry",
                p.id
            );
        }
        for l in &lib {
            assert!(CATEGORIES.contains(&l.category.as_str()));
            assert!(l.size.iter().all(|s| *s > 0.0), "{} has a size", l.key);
            AssemblySpec {
                name: l.name.clone(),
                parts: vec![l.part.clone()],
                mechanism: None,
            }
            .validate()
            .unwrap();
        }
    }

    #[test]
    fn recentring_keeps_the_part_in_place() {
        let engine = templates::engine_demo();
        for p in &engine.parts {
            let mut rotated = p.clone();
            rotated.rotation_deg = [20.0, 35.0, -10.0];
            rotated.scale = 1.5;
            for original in [p, &rotated] {
                let r = recentred(original);
                let (a, b) = (world_bounds(original), world_bounds(&r));
                assert!(close(a.min, b.min) && close(a.max, b.max), "{} moved", p.id);
                // The local origin is now the middle of the geometry.
                assert!(part_mesh(&r).aabb().center().length() < 1e-3, "{}", p.id);
            }
        }
    }

    #[test]
    fn instances_at_home_run_like_the_original() {
        let engine = templates::engine_demo();
        let lib = builtin();
        let piston = lib.iter().find(|l| l.key == "piston").unwrap();
        let original = Scene::from_spec(&AssemblySpec {
            name: "a".into(),
            parts: vec![engine
                .parts
                .iter()
                .find(|p| p.id == "piston_1")
                .unwrap()
                .clone()],
            mechanism: engine.mechanism.clone(),
        });
        let home = piston.instance("piston_a".into(), piston.home);
        let moved = piston.instance(
            "piston_b".into(),
            [piston.home[0] + 9.4, piston.home[1], piston.home[2]],
        );
        let copy = Scene::from_spec(&AssemblySpec {
            name: "b".into(),
            parts: vec![home, moved],
            mechanism: engine.mechanism.clone(),
        });
        for deg in [0.0, 90.0, 200.0, 450.0] {
            let world = |s: &Scene, i: usize| {
                let p = &s.parts[i];
                (s.motion_matrix(i, deg) * p.rest).transform_point3(p.bounds.center())
            };
            assert!(
                close(world(&original, 0), world(&copy, 0)),
                "at home, {deg}°"
            );
            // The moved copy runs the same stroke, 9.4 cm further along the crank.
            let d = world(&copy, 1) - world(&copy, 0);
            assert!(
                close(d, Vec3::new(9.4, 0.0, 0.0)),
                "moved copy at {deg}°: {d}"
            );
        }
    }

    #[test]
    fn per_cylinder_parts_carry_every_cylinders_timing() {
        let engine = templates::engine_demo();
        let lib = builtin();
        for key in [
            "piston",
            "rod",
            "intake_valves",
            "exhaust_springs",
            "spark_plug",
        ] {
            let l = lib.iter().find(|l| l.key == key).unwrap();
            let expected = if key == "spark_plug" { 0 } else { 4 };
            assert_eq!(l.timings.len(), expected, "{key}");
            for (n, t) in l.timings.iter().enumerate() {
                let original = engine
                    .parts
                    .iter()
                    .find(|p| p.id == format!("{key}_{}", n + 1))
                    .unwrap();
                // At its own home, a copy gets exactly the original motion.
                let at = recentred(original).position;
                assert_eq!(Some(t.motion_at(at)), original.motion, "{key} {n}");
            }
        }
        assert!(lib
            .iter()
            .find(|l| l.key == "crankshaft")
            .unwrap()
            .timings
            .is_empty());
    }

    #[test]
    fn saves_and_loads_user_parts() {
        let dir = std::env::temp_dir().join(format!("mnemo-lib-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut lp = builtin()
            .into_iter()
            .find(|l| l.key == "oil_filter")
            .unwrap();
        lp.key = key_from_name("My Oil Filter!");
        lp.category = MY_PARTS.into();
        lp.builtin = false;
        save(&dir, &lp).unwrap();
        std::fs::write(dir.join("broken.part.json"), b"{").unwrap();
        let (loaded, errors) = load_dir(&dir);
        assert_eq!(loaded, vec![lp]);
        assert_eq!(errors.len(), 1, "the broken file is reported");
        assert_eq!(loaded[0].key, "my_oil_filter");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_are_safe_file_names() {
        assert_eq!(key_from_name("  Bracket (left) 2 "), "bracket_left_2");
        assert_eq!(key_from_name("../.."), "part");
    }
}
