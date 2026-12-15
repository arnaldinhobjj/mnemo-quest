//! The engine editor: build an assembly from a library of reusable parts.
//!
//! The library holds every part family of the demo engine (one piston stands for all four)
//! plus parts the user saved. Clicking a library part adds a copy to the design, in the
//! spot it has in the engine ("home"), so an engine can be rebuilt part by part. Each copy
//! can then be moved, turned, resized, re-coloured, duplicated or repeated along an axis
//! (four pistons 9.4 cm apart), and any part can be saved back to the library for reuse.
//!
//! Parts that move with the crank keep their motion when they are moved (it moves with
//! them), so a design built from library parts can be run in the explorer. Turning or
//! resizing a moving part removes its motion, since it no longer fits the crank.

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use glam::Vec3;
use iced::widget::{
    button, column, container, pick_list, row, scrollable, shader, slider, text, text_input,
    Column, Space,
};
use iced::{Alignment, Color, Element, Font, Length};
use mnemo_3d::library::{self, LibraryPart, Timing, MATERIALS, MY_PARTS};
use mnemo_3d::scene::{rest_matrix, ScenePart};
use mnemo_3d::spec::{Material, PartSpec};
use mnemo_3d::{templates, AssemblySpec, Pose, Scene};
use mnemo_app::viewer::{self, Viewer, ViewerMessage};
use mnemo_core::project::ASSEMBLY_SUFFIX;

use crate::ui::{self, FAINT, MUTED, TEXT};
use crate::Message;

/// The engine's cylinder pitch, the default spacing for repeated parts.
const DEFAULT_SPACING: f32 = 9.4;
const DEFAULT_YAW: f32 = 0.6;
const DEFAULT_PITCH: f32 = 0.35;

/// Colours offered as one-click swatches (sRGB).
const SWATCHES: &[[f32; 3]] = &[
    [0.62, 0.05, 0.04],
    [0.08, 0.22, 0.55],
    [0.85, 0.62, 0.08],
    [0.1, 0.42, 0.24],
    [0.74, 0.75, 0.77],
    [0.5, 0.51, 0.54],
    [0.3, 0.31, 0.33],
    [0.07, 0.07, 0.08],
    [0.93, 0.92, 0.88],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];
    fn index(self) -> usize {
        self as usize
    }
    fn unit(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
        }
    }
}

impl fmt::Display for Axis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Axis::X => "along X",
            Axis::Y => "along Y",
            Axis::Z => "along Z",
        })
    }
}

/// How far one press of a move button goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step(pub f32);

impl Step {
    pub const ALL: [Step; 4] = [Step(0.1), Step(0.5), Step(1.0), Step(5.0)];
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Step {} cm", self.0)
    }
}

/// A material preset, by index into [`MATERIALS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaterialChoice(pub usize);

impl fmt::Display for MaterialChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(MATERIALS[self.0].name)
    }
}

/// A saved design file, offered in the "Open design" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignFile(pub PathBuf);

impl fmt::Display for DesignFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = self
            .0
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("design");
        f.write_str(name.strip_suffix(ASSEMBLY_SUFFIX).unwrap_or(name))
    }
}

#[derive(Debug, Clone)]
pub enum EditorMsg {
    Viewer(ViewerMessage),
    ResetView,
    Filter(String),
    ToggleCategory(String),
    /// Add a copy of library part `i`.
    Add(usize),
    /// Delete user library part `i` (built-in parts can't be removed).
    RemoveFromLibrary(usize),
    Select(Option<usize>),
    Move(Axis, f32),
    SetStep(Step),
    Rotate(Axis, f32),
    SetScale(f32),
    SetMaterial(MaterialChoice),
    SetColour([f32; 3]),
    Rename(String),
    Home,
    Duplicate,
    Delete,
    SetCopies(u32),
    SetRepeatAxis(Axis),
    SetSpacing(f32),
    SetCylinder(usize),
    Repeat,
    SaveToLibrary,
    DesignName(String),
    New,
    LoadDemo,
    Save,
    Open(DesignFile),
    OpenInExplorer,
}

/// What the app should do after an editor message.
pub enum Effect {
    None,
    /// Show this assembly in the explorer.
    Explore(AssemblySpec),
    /// A file was written (log it and refresh the file tree).
    Wrote(PathBuf, String),
}

/// One part of the design.
struct Item {
    part: PartSpec,
    /// Where the part sits in the engine it came from, if it came from one.
    home: Option<[f32; 3]>,
    /// The library part it is a copy of.
    key: Option<String>,
    /// Whose timing it runs with, for parts that work once per cylinder.
    cylinder: Option<usize>,
}

/// A cylinder whose timing a part runs with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cylinder(pub usize);

impl fmt::Display for Cylinder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cylinder {}", self.0)
    }
}

pub struct Editor {
    pub name: String,
    items: Vec<Item>,
    pub library: Vec<LibraryPart>,
    scene: Arc<Scene>,
    key: u64,
    pub selected: Option<usize>,
    hovered: Option<usize>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    explode: f32,
    filter: String,
    collapsed: HashSet<String>,
    step: Step,
    copies: u32,
    repeat_axis: Axis,
    spacing: f32,
    /// Last thing that happened, and whether it went well.
    status: Option<(String, bool)>,
    library_dir: PathBuf,
    designs_dir: PathBuf,
    designs: Vec<DesignFile>,
}

impl Editor {
    /// `library_dir` holds the user's saved parts; designs are saved in `designs_dir`.
    pub fn new(library_dir: PathBuf, designs_dir: PathBuf) -> Self {
        let mut lib = library::builtin();
        let (mine, errors) = library::load_dir(&library_dir);
        lib.extend(mine);
        let mut e = Self {
            name: "My engine".into(),
            items: Vec::new(),
            library: lib,
            scene: Arc::new(empty_scene("My engine")),
            key: viewer::next_scene_key(),
            selected: None,
            hovered: None,
            yaw: DEFAULT_YAW,
            pitch: DEFAULT_PITCH,
            zoom: 1.0,
            explode: 0.0,
            filter: String::new(),
            collapsed: HashSet::new(),
            step: Step(1.0),
            copies: 3,
            repeat_axis: Axis::X,
            spacing: DEFAULT_SPACING,
            status: None,
            library_dir,
            designs_dir,
            designs: Vec::new(),
        };
        if !errors.is_empty() {
            e.status = Some((
                format!("Skipped broken library files: {}", errors.join("; ")),
                false,
            ));
        }
        e.refresh_designs();
        e
    }

    #[cfg(test)]
    fn part_count(&self) -> usize {
        self.items.len()
    }

    /// The design as an assembly: the parts in order, and the demo engine's mechanism if
    /// any part moves with the crank.
    pub fn assembly(&self) -> AssemblySpec {
        let parts: Vec<PartSpec> = self.items.iter().map(|i| i.part.clone()).collect();
        let moves = parts.iter().any(|p| p.motion.is_some());
        AssemblySpec {
            name: if self.name.trim().is_empty() {
                "Untitled design".into()
            } else {
                self.name.trim().to_string()
            },
            parts,
            mechanism: if moves {
                library::builtin_mechanism()
            } else {
                None
            },
        }
    }

    fn say(&mut self, msg: impl Into<String>, ok: bool) {
        self.status = Some((msg.into(), ok));
    }

    // ---- scene upkeep --------------------------------------------------------------------

    /// Rebuilds the scene after parts were added or removed (new GPU upload).
    fn rebuild(&mut self) {
        let mut scene = empty_scene(&self.name);
        scene.parts = self
            .items
            .iter()
            .map(|i| ScenePart::from_spec(&i.part))
            .collect();
        scene.fill_missing_explode_dirs();
        self.scene = Arc::new(scene);
        self.key = viewer::next_scene_key();
        self.hovered = None;
    }

    /// Updates one part's placement and look in place (no GPU upload needed).
    fn refresh(&mut self, i: usize) {
        let p = &self.items[i].part;
        let s = Arc::make_mut(&mut self.scene);
        let sp = &mut s.parts[i];
        sp.rest = rest_matrix(p);
        sp.color = p.color;
        sp.metallic = p.material.metallic;
        sp.roughness = p.material.roughness;
        sp.finish = p.material.finish;
        sp.name = p.name.clone();
        sp.motion = p.motion.clone();
    }

    fn unique_id(&self, base: &str) -> String {
        let taken: HashSet<&str> = self.items.iter().map(|i| i.part.id.as_str()).collect();
        (1..)
            .map(|n| format!("{base}_{n}"))
            .find(|id| !taken.contains(id.as_str()))
            .expect("unbounded")
    }

    /// The next free "Name n" for copies of a part.
    fn numbered_name(&self, base: &str) -> String {
        let base = strip_number(base);
        let taken: HashSet<&str> = self.items.iter().map(|i| i.part.name.as_str()).collect();
        if !taken.contains(base) {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|n| !taken.contains(n.as_str()))
            .expect("unbounded")
    }

    /// True if some part's centre is within 0.5 cm of `p`.
    fn occupied(&self, p: Vec3) -> bool {
        self.items
            .iter()
            .any(|i| Vec3::from(i.part.position).distance(p) < 0.5)
    }

    /// The per-cylinder timings of the library part item `i` was copied from.
    fn timings(&self, i: usize) -> &[Timing] {
        self.items[i]
            .key
            .as_deref()
            .and_then(|k| self.library.iter().find(|l| l.key == k))
            .map_or(&[], |l| l.timings.as_slice())
    }

    /// Gives item `i` cylinder `n`'s timing (1-based). Only for parts that are not turned
    /// or resized, since only those still fit the crank.
    fn set_cylinder(&mut self, i: usize, n: usize) -> bool {
        let Some(t) = self.timings(i).get(n.wrapping_sub(1)).cloned() else {
            return false;
        };
        let from = self.items[i]
            .cylinder
            .and_then(|c| self.timings(i).get(c - 1))
            .map(|t| t.home);
        let item = &mut self.items[i];
        if item.part.rotation_deg != [0.0; 3] || item.part.scale != 1.0 {
            return false;
        }
        // Each cylinder's copy is modelled in its own pose at crank angle 0 (piston 2 at the
        // bottom of its stroke), so the part keeps its place along the crank (X) and takes
        // the new cylinder's height and depth, plus any offset it had from the old one.
        if let Some(from) = from {
            let p = &mut item.part.position;
            p[1] += t.home[1] - from[1];
            p[2] += t.home[2] - from[2];
        }
        item.part.motion = Some(t.motion_at(item.part.position));
        item.home = Some(t.home);
        item.cylinder = Some(n);
        true
    }

    /// Moves part `i` by `d`, taking its motion along.
    fn translate(&mut self, i: usize, d: Vec3) {
        let p = &mut self.items[i].part;
        p.position = (Vec3::from(p.position) + d).to_array();
        p.motion = p.motion.take().map(|m| m.translated(d.to_array()));
    }

    /// Copies of part `i`, `n` of them, each `spacing` further along `axis`.
    fn copies_of(&mut self, i: usize, n: u32, axis: Axis, spacing: f32) -> usize {
        let mut last = i;
        for k in 1..=n {
            let src = &self.items[i];
            let mut part = src.part.clone();
            let (home, key, cylinder) = (src.home, src.key.clone(), src.cylinder);
            part.id = self.unique_id(library::family(&src.part.id));
            part.name = self.numbered_name(&src.part.name);
            self.items.push(Item {
                part,
                home,
                key,
                cylinder,
            });
            last = self.items.len() - 1;
            self.translate(last, axis.unit() * spacing * k as f32);
            // Copies of a per-cylinder part take the next cylinders' timing in turn.
            let count = self.timings(last).len();
            if let Some(c) = cylinder.filter(|_| count > 0) {
                self.set_cylinder(last, (c - 1 + k as usize) % count + 1);
            }
        }
        last
    }

    fn refresh_designs(&mut self) {
        let mut files: Vec<DesignFile> = std::fs::read_dir(&self.designs_dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with(ASSEMBLY_SUFFIX))
            })
            .map(DesignFile)
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        self.designs = files;
    }

    fn load(&mut self, spec: AssemblySpec, homes: bool) {
        self.name = spec.name.clone();
        self.items = spec
            .parts
            .iter()
            .map(|p| {
                let part = library::recentred(p);
                let home = homes.then_some(part.position);
                let family = library::family(&p.id);
                let lib = self.library.iter().find(|l| l.key == family);
                let cylinder = lib.filter(|l| !l.timings.is_empty()).and_then(|l| {
                    let n: usize = p.id.rsplit_once('_')?.1.parse().ok()?;
                    (1..=l.timings.len()).contains(&n).then_some(n)
                });
                Item {
                    part,
                    home,
                    key: lib.map(|l| l.key.clone()),
                    cylinder,
                }
            })
            .collect();
        self.selected = None;
        self.explode = 0.0;
        self.rebuild();
    }

    // ---- update --------------------------------------------------------------------------

    pub fn update(&mut self, msg: EditorMsg) -> Effect {
        match msg {
            EditorMsg::Viewer(m) => match m {
                ViewerMessage::Orbit(d) => {
                    self.yaw -= d.x * 0.008;
                    self.pitch = (self.pitch + d.y * 0.008).clamp(-1.4, 1.4);
                }
                ViewerMessage::ExplodeBy(d) => self.explode = (self.explode + d).clamp(0.0, 1.0),
                ViewerMessage::ZoomBy(f) => self.zoom = (self.zoom * f).clamp(0.15, 4.0),
                ViewerMessage::Hover(h) | ViewerMessage::HoverAt(h, _) => self.hovered = h,
                ViewerMessage::Select(s) => self.selected = s,
            },
            EditorMsg::ResetView => {
                self.yaw = DEFAULT_YAW;
                self.pitch = DEFAULT_PITCH;
                self.zoom = 1.0;
                self.explode = 0.0;
            }
            EditorMsg::Filter(f) => self.filter = f,
            EditorMsg::ToggleCategory(c) => {
                if !self.collapsed.remove(&c) {
                    self.collapsed.insert(c);
                }
            }
            EditorMsg::Add(li) => {
                let Some(lp) = self.library.get(li).cloned() else {
                    return Effect::None;
                };
                // A per-cylinder part goes to the first cylinder without one; anything else
                // goes home, or to the next free spot along X if a copy is already there.
                let free = lp
                    .timings
                    .iter()
                    .position(|t| !self.occupied(Vec3::from(t.home)));
                let mut at = Vec3::from(lp.home);
                match free {
                    Some(n) => at = Vec3::from(lp.timings[n].home),
                    None => {
                        let step = Vec3::X * (lp.size[0] + 1.0);
                        while self.occupied(at) {
                            at += step;
                        }
                    }
                }
                let mut part = lp.instance(self.unique_id(&lp.key), at.to_array());
                part.name = self.numbered_name(&lp.name);
                self.items.push(Item {
                    part,
                    home: Some(lp.home),
                    key: Some(lp.key.clone()),
                    // Set below when it takes a free cylinder's timing (it is already in
                    // that cylinder's place); otherwise it keeps cylinder 1's.
                    cylinder: (!lp.timings.is_empty() && free.is_none()).then_some(1),
                });
                let i = self.items.len() - 1;
                if let Some(n) = free {
                    self.set_cylinder(i, n + 1);
                }
                self.rebuild();
                self.selected = Some(i);
                self.say(format!("Added {}", self.items[i].part.name), true);
            }
            EditorMsg::RemoveFromLibrary(li) => {
                let Some(lp) = self.library.get(li) else {
                    return Effect::None;
                };
                if lp.builtin {
                    return Effect::None;
                }
                let path = self.library_dir.join(lp.file_name());
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        let lp = self.library.remove(li);
                        self.say(format!("Removed {} from the library", lp.name), true);
                    }
                    Err(e) => self.say(format!("Couldn't remove {}: {e}", path.display()), false),
                }
            }
            EditorMsg::Select(s) => self.selected = s.filter(|&i| i < self.items.len()),
            EditorMsg::Move(axis, sign) => {
                if let Some(i) = self.selected {
                    self.translate(i, axis.unit() * sign * self.step.0);
                    self.refresh(i);
                }
            }
            EditorMsg::SetStep(s) => self.step = s,
            EditorMsg::Rotate(axis, deg) => {
                if let Some(i) = self.selected {
                    let r = &mut self.items[i].part.rotation_deg[axis.index()];
                    *r = wrap_deg(*r + deg);
                    self.stop_motion(i, "turned");
                    self.refresh(i);
                }
            }
            EditorMsg::SetScale(s) => {
                if let Some(i) = self.selected {
                    self.items[i].part.scale = s.clamp(0.25, 3.0);
                    self.stop_motion(i, "resized");
                    self.refresh(i);
                }
            }
            EditorMsg::SetMaterial(MaterialChoice(m)) => {
                if let (Some(i), Some(preset)) = (self.selected, MATERIALS.get(m)) {
                    let p = &mut self.items[i].part;
                    p.color = preset.color;
                    p.material = Material {
                        metallic: preset.metallic,
                        roughness: preset.roughness,
                        finish: preset.finish,
                    };
                    self.refresh(i);
                }
            }
            EditorMsg::SetColour(c) => {
                if let Some(i) = self.selected {
                    self.items[i].part.color = c;
                    self.refresh(i);
                }
            }
            EditorMsg::Rename(name) => {
                if let Some(i) = self.selected {
                    // An empty name is not valid; keep typing into it, save the old one.
                    self.items[i].part.name = name;
                    self.refresh(i);
                }
            }
            EditorMsg::Home => {
                if let Some(i) = self.selected {
                    if let Some(home) = self.items[i].home {
                        let d = Vec3::from(home) - Vec3::from(self.items[i].part.position);
                        self.translate(i, d);
                        self.refresh(i);
                    }
                }
            }
            EditorMsg::Duplicate => {
                if let Some(i) = self.selected {
                    let last = self.copies_of(i, 1, self.repeat_axis, self.spacing);
                    self.rebuild();
                    self.selected = Some(last);
                    self.say(format!("Duplicated {}", self.items[i].part.name), true);
                }
            }
            EditorMsg::Delete => {
                if let Some(i) = self.selected.take() {
                    let item = self.items.remove(i);
                    self.rebuild();
                    self.say(format!("Deleted {}", item.part.name), true);
                }
            }
            EditorMsg::SetCopies(n) => self.copies = n.clamp(1, 16),
            EditorMsg::SetRepeatAxis(a) => self.repeat_axis = a,
            EditorMsg::SetSpacing(s) => self.spacing = (s * 10.0).round() / 10.0,
            EditorMsg::SetCylinder(n) => {
                if let Some(i) = self.selected {
                    if self.set_cylinder(i, n) {
                        self.refresh(i);
                        self.say(
                            format!(
                                "{} now runs with cylinder {n}'s timing",
                                self.items[i].part.name
                            ),
                            true,
                        );
                    } else {
                        self.say(
                            "Turn it back to 0° and 100% size to run it with the crank",
                            false,
                        );
                    }
                }
            }
            EditorMsg::Repeat => {
                if let Some(i) = self.selected {
                    let n = self.copies;
                    let last = self.copies_of(i, n, self.repeat_axis, self.spacing);
                    self.rebuild();
                    self.selected = Some(last);
                    self.say(
                        format!(
                            "Made {n} copies of {}, {} cm apart {}",
                            self.items[i].part.name, self.spacing, self.repeat_axis
                        ),
                        true,
                    );
                }
            }
            EditorMsg::SaveToLibrary => {
                let Some(i) = self.selected else {
                    return Effect::None;
                };
                return self.save_to_library(i);
            }
            EditorMsg::DesignName(n) => {
                self.name = n;
                Arc::make_mut(&mut self.scene).name = self.name.clone();
            }
            EditorMsg::New => {
                self.items.clear();
                self.selected = None;
                self.name = "My engine".into();
                self.rebuild();
                self.say("Started a new design", true);
            }
            EditorMsg::LoadDemo => {
                self.load(templates::engine_demo(), true);
                self.name = "My engine".into();
                self.say(
                    format!(
                        "Loaded the demo engine: {} parts, each one editable",
                        self.items.len()
                    ),
                    true,
                );
            }
            EditorMsg::Save => return self.save(),
            EditorMsg::Open(DesignFile(path)) => match read_design(&path) {
                Ok(spec) => {
                    self.load(spec, false);
                    self.say(format!("Opened {}", path.display()), true);
                }
                Err(e) => self.say(e, false),
            },
            EditorMsg::OpenInExplorer => {
                let spec = self.assembly();
                match spec.validate() {
                    Ok(()) => return Effect::Explore(spec),
                    Err(e) => self.say(format!("Can't show this design: {e}"), false),
                }
            }
        }
        Effect::None
    }

    fn stop_motion(&mut self, i: usize, what: &str) {
        self.items[i].cylinder = None;
        let p = &mut self.items[i].part;
        if p.motion.take().is_some() {
            let name = p.name.clone();
            self.say(
                format!("{name} was {what}, so it no longer moves with the crank"),
                false,
            );
        }
    }

    fn save_to_library(&mut self, i: usize) -> Effect {
        let part = &self.items[i].part;
        if part.name.trim().is_empty() {
            self.say("Give the part a name first", false);
            return Effect::None;
        }
        let name = part.name.trim().to_string();
        let base = library::key_from_name(&name);
        let taken: HashSet<&str> = self.library.iter().map(|l| l.key.as_str()).collect();
        let key = std::iter::once(base.clone())
            .chain((2..).map(|n| format!("{base}_{n}")))
            .find(|k| !taken.contains(k.as_str()))
            .expect("unbounded");
        let mut part = part.clone();
        part.name = name.clone();
        let lp = LibraryPart::from_part(&part, &key, &name, MY_PARTS);
        match library::save(&self.library_dir, &lp) {
            Ok(path) => {
                self.library.push(lp);
                self.collapsed.remove(MY_PARTS);
                self.say(format!("Saved {name} to My parts"), true);
                Effect::Wrote(path, format!("Save “{name}” to the parts library"))
            }
            Err(e) => {
                self.say(format!("Couldn't save the part: {e}"), false);
                Effect::None
            }
        }
    }

    fn save(&mut self) -> Effect {
        let spec = self.assembly();
        if let Err(e) = spec.validate() {
            self.say(format!("Can't save yet: {e}"), false);
            return Effect::None;
        }
        let path = self.designs_dir.join(format!(
            "{}{ASSEMBLY_SUFFIX}",
            library::key_from_name(&spec.name)
        ));
        let written = std::fs::create_dir_all(&self.designs_dir)
            .and_then(|()| serde_json::to_vec_pretty(&spec).map_err(std::io::Error::other))
            .and_then(|json| std::fs::write(&path, json));
        match written {
            Ok(()) => {
                self.refresh_designs();
                let folder = self
                    .designs_dir
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                let file = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.say(format!("Saved {file} in {folder}"), true);
                Effect::Wrote(path, format!("Save the design “{}”", spec.name))
            }
            Err(e) => {
                self.say(format!("Couldn't save: {e}"), false);
                Effect::None
            }
        }
    }

    /// Where designs are saved (the open project's folder, or the designs folder).
    pub fn set_designs_dir(&mut self, dir: PathBuf) {
        if dir != self.designs_dir {
            self.designs_dir = dir;
            self.refresh_designs();
        }
    }

    // ---- view ----------------------------------------------------------------------------

    pub fn view(&self) -> Element<'_, Message> {
        let toolbar = row![
            text_input("Design name", &self.name)
                .on_input(|s| Message::Editor(EditorMsg::DesignName(s)))
                .size(14)
                .padding([6, 10])
                .width(Length::Fill)
                .style(ui::filter_input),
            chip("New", EditorMsg::New),
            chip("Demo engine", EditorMsg::LoadDemo),
            pick_list(self.designs.clone(), None::<DesignFile>, |d| {
                Message::Editor(EditorMsg::Open(d))
            })
            .placeholder("Open design")
            .text_size(13)
            .padding([5, 8])
            .style(ui::quiet_pick)
            .menu_style(ui::quiet_menu),
            chip("Save", EditorMsg::Save),
            button(
                text("Explore")
                    .size(13)
                    .color(ui::ON_ACCENT)
                    .wrapping(text::Wrapping::None)
            )
            .padding([6, 14])
            .style(ui::round(ui::ACCENT, !self.items.is_empty()))
            .on_press_maybe(
                (!self.items.is_empty()).then_some(Message::Editor(EditorMsg::OpenInExplorer))
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let stage: Element<'_, Message> = if self.items.is_empty() {
            container(
                column![
                    text("Build an engine from reusable parts").size(20),
                    text(
                        "Pick parts from the library below. Each one goes where it sits in \
                         the engine, so you can rebuild it piece by piece, or start from the \
                         whole engine and change it."
                    )
                    .size(14)
                    .color(MUTED)
                    .width(Length::Fixed(440.0))
                    .align_x(Alignment::Center),
                    chip("Start from the demo engine", EditorMsg::LoadDemo),
                ]
                .spacing(12)
                .align_x(Alignment::Center),
            )
            .center(Length::Fill)
            .style(ui::editor_panel)
            .into()
        } else {
            let viewer = shader(Viewer {
                scene: self.scene.clone(),
                scene_key: self.key,
                yaw: self.yaw,
                pitch: self.pitch,
                zoom: self.zoom,
                pose: Pose {
                    explode: self.explode,
                    distance: self.scene.default_explode_distance(),
                    crank_deg: 0.0,
                    running: false,
                    cut: None,
                },
                cutaway: false,
                hovered: self.hovered,
                selected: self.selected,
                tints: Vec::new(),
                track_pointer: false,
                frame_part: None,
                camera_move: None,
                eye: None,
                scale: 1.0,
            })
            .width(Length::Fill)
            .height(Length::Fill);
            Element::from(viewer).map(|m| Message::Editor(EditorMsg::Viewer(m)))
        };

        let (hint, colour) = match (self.hovered.and_then(|i| self.items.get(i)), &self.status) {
            (Some(item), _) => (format!("Hover: {}", item.part.name), MUTED),
            (None, Some((msg, ok))) => (msg.clone(), if *ok { ui::OK } else { ui::BAD }),
            (None, None) => (
                format!(
                    "{} parts · {} triangles · drag to orbit, scroll to pull apart, click a part",
                    self.items.len(),
                    self.scene.triangle_count()
                ),
                MUTED,
            ),
        };
        let mut info =
            row![text(hint).size(13).color(colour).width(Length::Fill)].align_y(Alignment::Center);
        info = info.push(chip("Reset view", EditorMsg::ResetView));

        let panels = row![
            card(self.library_panel()).width(Length::FillPortion(1)),
            card(self.inspector()).width(Length::FillPortion(1)),
        ]
        .spacing(10)
        .height(Length::Fixed(300.0));

        column![toolbar, stage, info.spacing(10), panels]
            .spacing(8)
            .into()
    }

    fn library_panel(&self) -> Element<'_, Message> {
        let needle = self.filter.trim().to_lowercase();
        let mut list = Column::new().spacing(2);
        for &category in library::CATEGORIES {
            let entries: Vec<(usize, &LibraryPart)> = self
                .library
                .iter()
                .enumerate()
                .filter(|(_, l)| l.category == category)
                .filter(|(_, l)| needle.is_empty() || l.name.to_lowercase().contains(&needle))
                .collect();
            if entries.is_empty() {
                continue;
            }
            let open = !self.collapsed.contains(category) || !needle.is_empty();
            list = list.push(
                button(
                    row![
                        text(if open { "▾" } else { "▸" }).size(12).color(FAINT),
                        text(category).size(13).font(Font {
                            weight: iced::font::Weight::Semibold,
                            ..Font::DEFAULT
                        }),
                        text(entries.len().to_string()).size(12).color(FAINT),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([4, 6])
                .width(Length::Fill)
                .style(ui::row_button(false))
                .on_press(Message::Editor(EditorMsg::ToggleCategory(
                    category.to_string(),
                ))),
            );
            if !open {
                continue;
            }
            for (i, l) in entries {
                let size = format!(
                    "{} × {} × {} cm",
                    cm(l.size[0]),
                    cm(l.size[1]),
                    cm(l.size[2])
                );
                let mut r = row![
                    text(l.name.as_str())
                        .size(13)
                        .color(TEXT)
                        .wrapping(text::Wrapping::None),
                    Space::new().width(Length::Fill),
                    text(size)
                        .size(12)
                        .color(FAINT)
                        .wrapping(text::Wrapping::None),
                    text("+").size(15).color(ui::ACCENT_INK),
                ]
                .spacing(10)
                .align_y(Alignment::Center);
                if !l.builtin {
                    r = r.push(
                        button(text("×").size(13).color(MUTED))
                            .padding([0, 4])
                            .style(ui::icon_button)
                            .on_press(Message::Editor(EditorMsg::RemoveFromLibrary(i))),
                    );
                }
                list = list.push(
                    button(r)
                        .padding(iced::Padding {
                            top: 4.0,
                            right: 6.0,
                            bottom: 4.0,
                            left: 22.0,
                        })
                        .width(Length::Fill)
                        .style(ui::row_button(false))
                        .on_press(Message::Editor(EditorMsg::Add(i))),
                );
            }
        }
        column![
            row![
                heading("Parts library"),
                Space::new().width(Length::Fill),
                text_input("Filter parts…", &self.filter)
                    .on_input(|s| Message::Editor(EditorMsg::Filter(s)))
                    .size(13)
                    .padding([4, 8])
                    .width(Length::Fixed(160.0))
                    .style(ui::filter_input),
            ]
            .align_y(Alignment::Center),
            scrollable(container(list).padding(iced::Padding {
                right: 14.0,
                ..iced::Padding::ZERO
            }))
            .height(Length::Fill),
        ]
        .spacing(6)
        .into()
    }

    fn inspector(&self) -> Element<'_, Message> {
        let Some((i, item)) = self
            .selected
            .and_then(|i| self.items.get(i).map(|it| (i, it)))
        else {
            return self.parts_list();
        };
        let p = &item.part;
        let e = Message::Editor;

        // One line per axis: move it, then turn it.
        let mut axes = Column::new().spacing(5);
        axes = axes.push(
            row![
                Space::new().width(14),
                label("Move").width(Length::Fixed(118.0)),
                label("Turn"),
                Space::new().width(Length::Fill),
                pick_list(&Step::ALL[..], Some(self.step), move |s| e(
                    EditorMsg::SetStep(s)
                ))
                .text_size(12)
                .padding([3, 6])
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        for axis in Axis::ALL {
            axes = axes.push(
                row![
                    text(axis_letter(axis)).size(13).color(MUTED).width(14),
                    small("−", e(EditorMsg::Move(axis, -1.0))),
                    text(format!("{:.1}", p.position[axis.index()]))
                        .size(13)
                        .width(48)
                        .align_x(Alignment::Center),
                    small("+", e(EditorMsg::Move(axis, 1.0))),
                    Space::new().width(12),
                    small("⟲", e(EditorMsg::Rotate(axis, -15.0))),
                    text(format!("{:.0}°", p.rotation_deg[axis.index()]))
                        .size(13)
                        .width(44)
                        .align_x(Alignment::Center),
                    small("⟳", e(EditorMsg::Rotate(axis, 15.0))),
                ]
                .spacing(3)
                .align_y(Alignment::Center),
            );
        }

        let size = row![
            label("Size"),
            slider(0.25..=3.0, p.scale, move |s| e(EditorMsg::SetScale(s)))
                .style(ui::slider)
                .step(0.05f32)
                .width(Length::Fill),
            text(format!("{:.0}%", p.scale * 100.0)).size(13).width(44),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        let current = MATERIALS.iter().position(|m| {
            m.metallic == p.material.metallic
                && m.roughness == p.material.roughness
                && m.finish == p.material.finish
        });
        let material = row![
            label("Material"),
            pick_list(
                (0..MATERIALS.len()).map(MaterialChoice).collect::<Vec<_>>(),
                current.map(MaterialChoice),
                move |m| e(EditorMsg::SetMaterial(m)),
            )
            .placeholder("Custom")
            .text_size(13)
            .padding([4, 8])
            .style(ui::quiet_pick)
            .menu_style(ui::quiet_menu),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut swatches = row![label("Colour")].spacing(3).align_y(Alignment::Center);
        for &c in SWATCHES {
            let colour = Color::from_rgb(c[0], c[1], c[2]);
            let on = p.color == c;
            swatches = swatches.push(
                button(ui::swatch(colour, Length::Fixed(16.0), 16.0, 8.0.into()))
                    .padding(2)
                    .style(ui::pill(on))
                    .on_press(e(EditorMsg::SetColour(c))),
            );
        }

        let mut actions = row![
            chip("Duplicate", EditorMsg::Duplicate),
            chip("Save to library", EditorMsg::SaveToLibrary),
            chip("Delete", EditorMsg::Delete),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if item.home.is_some_and(|h| h != p.position) {
            actions = actions.push(chip("Put back", EditorMsg::Home));
        }

        let copies = row![
            label("Copies"),
            small("−", e(EditorMsg::SetCopies(self.copies.saturating_sub(1)))),
            text(self.copies.to_string())
                .size(13)
                .width(22)
                .align_x(Alignment::Center),
            small("+", e(EditorMsg::SetCopies(self.copies + 1))),
            pick_list(&Axis::ALL[..], Some(self.repeat_axis), move |a| e(
                EditorMsg::SetRepeatAxis(a)
            ))
            .text_size(13)
            .padding([4, 8])
            .style(ui::quiet_pick)
            .menu_style(ui::quiet_menu),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        let every = row![
            label("every"),
            small("−", e(EditorMsg::SetSpacing(self.spacing - 0.1))),
            text(format!("{:.1} cm", self.spacing))
                .size(13)
                .width(56)
                .align_x(Alignment::Center),
            small("+", e(EditorMsg::SetSpacing(self.spacing + 0.1))),
            chip("Repeat", EditorMsg::Repeat),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let count = self.timings(i).len();
        let timing = (count > 0).then(|| {
            row![
                label("Timing"),
                pick_list(
                    (1..=count).map(Cylinder).collect::<Vec<_>>(),
                    item.cylinder.map(Cylinder),
                    move |c: Cylinder| e(EditorMsg::SetCylinder(c.0)),
                )
                .placeholder("Not running")
                .text_size(13)
                .padding([4, 8])
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
                text("which crank throw and valve timing it follows")
                    .size(12)
                    .color(FAINT),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
        });
        let mut body = column![axes, size];
        if let Some(t) = timing {
            body = body.push(t);
        }
        let body = body
            .push(material)
            .push(swatches)
            .push(copies)
            .push(every)
            .push(actions)
            .push(text(p.description.as_str()).size(12).color(MUTED));
        let moving = if p.motion.is_some() {
            "Moves with the crank"
        } else {
            "Fixed"
        };
        column![
            row![
                text_input("Part name", &p.name)
                    .on_input(move |s| e(EditorMsg::Rename(s)))
                    .size(14)
                    .padding([5, 8])
                    .style(ui::filter_input),
                small("Done", e(EditorMsg::Select(None))),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(format!("{moving} · part {} of {}", i + 1, self.items.len()))
                .size(12)
                .color(FAINT),
            scrollable(body.spacing(7).padding(iced::Padding {
                right: 10.0,
                ..iced::Padding::ZERO
            }))
            .height(Length::Fill),
        ]
        .spacing(6)
        .into()
    }

    /// The design's parts, when none is selected.
    fn parts_list(&self) -> Element<'_, Message> {
        let mut list = Column::new().spacing(1);
        for (i, item) in self.items.iter().enumerate() {
            list = list.push(
                button(
                    row![
                        text(item.part.name.as_str()).size(13).color(TEXT),
                        Space::new().width(Length::Fill),
                        text(if item.part.motion.is_some() {
                            "moves"
                        } else {
                            ""
                        })
                        .size(12)
                        .color(FAINT),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding([3, 6])
                .width(Length::Fill)
                .style(ui::row_button(false))
                .on_press(Message::Editor(EditorMsg::Select(Some(i)))),
            );
        }
        let body: Element<'_, Message> = if self.items.is_empty() {
            text("No parts yet. Add one from the library.")
                .size(13)
                .color(MUTED)
                .into()
        } else {
            scrollable(container(list).padding(iced::Padding {
                right: 14.0,
                ..iced::Padding::ZERO
            }))
            .height(Length::Fill)
            .into()
        };
        column![
            heading(format!("In this design ({})", self.items.len())),
            text("Click a part here or in the view to move, turn, resize, re-colour, copy or save it.")
                .size(12)
                .color(FAINT),
            body
        ]
        .spacing(6)
        .into()
    }
}

fn empty_scene(name: &str) -> Scene {
    Scene::from_spec(&AssemblySpec {
        name: name.to_string(),
        parts: vec![],
        mechanism: None,
    })
}

fn read_design(path: &Path) -> Result<AssemblySpec, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec: AssemblySpec = serde_json::from_slice(&bytes)
        .map_err(|e| format!("{} is not a valid design: {e}", path.display()))?;
    spec.validate()
        .map_err(|e| format!("{} is not a valid design: {e}", path.display()))?;
    Ok(spec)
}

/// "Piston 3" → "Piston"; names without a trailing number are unchanged.
fn strip_number(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((head, tail)) if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) => head,
        _ => name,
    }
}

/// A length for the size column: one decimal below 10 cm.
fn cm(v: f32) -> String {
    if v < 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.0}")
    }
}

fn wrap_deg(d: f32) -> f32 {
    let w = d.rem_euclid(360.0);
    if w > 180.0 {
        w - 360.0
    } else {
        w
    }
}

fn axis_letter(a: Axis) -> &'static str {
    match a {
        Axis::X => "X",
        Axis::Y => "Y",
        Axis::Z => "Z",
    }
}

fn label(s: &'static str) -> iced::widget::Text<'static> {
    text(s).size(13).color(MUTED)
}

fn heading<'a>(s: impl text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    text(s).size(14).font(Font {
        weight: iced::font::Weight::Semibold,
        ..Font::DEFAULT
    })
}

fn chip(label: &str, msg: EditorMsg) -> iced::widget::Button<'_, Message> {
    button(text(label).size(13))
        .padding([6, 10])
        .style(ui::chip)
        .on_press(Message::Editor(msg))
}

fn small(label: &str, msg: Message) -> iced::widget::Button<'_, Message> {
    button(text(label).size(13))
        .padding([2, 7])
        .style(ui::chip)
        .on_press(msg)
}

fn card<'a>(content: Element<'a, Message>) -> iced::widget::Container<'a, Message> {
    container(content)
        .padding(12)
        .height(Length::Fill)
        .style(ui::editor_panel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        let dir = std::env::temp_dir().join(format!("mnemo-editor-{}", std::process::id()));
        Editor::new(dir.join("parts"), dir.join("designs"))
    }

    fn lib_index(e: &Editor, key: &str) -> usize {
        e.library.iter().position(|l| l.key == key).unwrap()
    }

    #[test]
    fn adding_places_parts_at_home_then_beside() {
        let mut e = editor();
        let piston = lib_index(&e, "piston");
        e.update(EditorMsg::Add(piston));
        e.update(EditorMsg::Add(piston));
        assert_eq!(e.items.len(), 2);
        assert_eq!(e.items[0].part.id, "piston_1");
        assert_eq!(e.items[1].part.id, "piston_2");
        assert_eq!(e.items[1].part.name, "Piston 2");
        assert_eq!(e.items[0].part.position, e.library[piston].home);
        assert!(e.items[1].part.position[0] > e.items[0].part.position[0]);
        assert_eq!(e.scene.parts.len(), 2);
        assert!(e.assembly().validate().is_ok());
        assert!(e.assembly().mechanism.is_some(), "pistons run");
    }

    #[test]
    fn repeat_spaces_copies_and_keeps_them_running() {
        let mut e = editor();
        e.update(EditorMsg::Add(lib_index(&e, "rod")));
        e.update(EditorMsg::Repeat);
        assert_eq!(e.items.len(), 4);
        let x0 = e.items[0].part.position[0];
        for (k, item) in e.items.iter().enumerate() {
            assert!((item.part.position[0] - x0 - 9.4 * k as f32).abs() < 1e-3);
            assert!(item.part.motion.is_some());
        }
        assert_eq!(e.selected, Some(3));
        let ids: HashSet<_> = e.items.iter().map(|i| i.part.id.clone()).collect();
        assert_eq!(ids.len(), 4, "ids are unique");
    }

    #[test]
    fn rebuilt_cylinders_run_exactly_like_the_engine() {
        let engine = templates::engine_demo();
        let original = |id: &str| engine.parts.iter().find(|p| p.id == id).unwrap();
        // Pistons added one by one fill cylinders 1-4; rods made with Repeat follow.
        let mut e = editor();
        let piston = lib_index(&e, "piston");
        for _ in 0..4 {
            e.update(EditorMsg::Add(piston));
        }
        e.update(EditorMsg::Add(lib_index(&e, "rod")));
        e.update(EditorMsg::Repeat);
        for n in 1..=4 {
            for key in ["piston", "rod"] {
                let id = format!("{key}_{n}");
                let item = e.items.iter().find(|i| i.part.id == id).unwrap();
                assert_eq!(item.cylinder, Some(n), "{id}");
                let o = library::recentred(original(&id));
                assert!(
                    (Vec3::from(item.part.position) - Vec3::from(o.position)).length() < 1e-3,
                    "{id} sits where it does in the engine"
                );
                let both = Scene::from_spec(&AssemblySpec {
                    name: "t".into(),
                    parts: vec![item.part.clone(), o.clone()],
                    mechanism: engine.mechanism.clone(),
                });
                for deg in [0.0, 100.0, 270.0, 500.0] {
                    let (m0, m1) = (both.motion_matrix(0, deg), both.motion_matrix(1, deg));
                    assert!(
                        m0.abs_diff_eq(m1, 1e-4),
                        "{id} runs with its own timing at {deg}°"
                    );
                }
            }
        }
        // Choosing another cylinder's timing in the inspector.
        e.update(EditorMsg::Select(Some(0)));
        e.update(EditorMsg::SetCylinder(2));
        assert_eq!(e.items[0].cylinder, Some(2));
        e.update(EditorMsg::Rotate(Axis::X, 15.0));
        e.update(EditorMsg::SetCylinder(1));
        assert_eq!(e.items[0].part.motion, None, "a turned part can't run");
    }

    #[test]
    fn moving_updates_the_scene_without_a_new_upload() {
        let mut e = editor();
        e.update(EditorMsg::Add(lib_index(&e, "alternator")));
        let key = e.key;
        let before = e.scene.parts[0].rest.w_axis;
        e.update(EditorMsg::SetStep(Step(5.0)));
        e.update(EditorMsg::Move(Axis::Y, 1.0));
        assert_eq!(e.key, key, "same GPU geometry");
        assert!((e.scene.parts[0].rest.w_axis.y - before.y - 5.0).abs() < 1e-4);
        e.update(EditorMsg::Home);
        assert!((e.scene.parts[0].rest.w_axis - before).length() < 1e-4);
    }

    #[test]
    fn turning_a_moving_part_stops_its_motion() {
        let mut e = editor();
        e.update(EditorMsg::Add(lib_index(&e, "piston")));
        e.update(EditorMsg::Rotate(Axis::Z, 15.0));
        assert!(e.items[0].part.motion.is_none());
        assert!(e.assembly().mechanism.is_none());
        assert_eq!(e.items[0].part.rotation_deg, [0.0, 0.0, 15.0]);
    }

    #[test]
    fn demo_engine_loads_in_place_and_saves_and_reopens() {
        let mut e = editor();
        e.update(EditorMsg::LoadDemo);
        let demo = templates::engine_demo();
        assert_eq!(e.items.len(), demo.parts.len());
        for (item, original) in e.items.iter().zip(&demo.parts) {
            let (a, b) = (
                library::world_bounds(&item.part),
                library::world_bounds(original),
            );
            assert!((a.center() - b.center()).length() < 1e-3, "{}", original.id);
        }
        e.update(EditorMsg::DesignName("Test engine".into()));
        let Effect::Wrote(path, _) = e.update(EditorMsg::Save) else {
            panic!("saved");
        };
        assert!(path.ends_with(format!("test_engine{ASSEMBLY_SUFFIX}")));
        e.update(EditorMsg::New);
        assert_eq!(e.part_count(), 0);
        e.update(EditorMsg::Open(DesignFile(path.clone())));
        assert_eq!(e.part_count(), demo.parts.len());
        assert_eq!(e.name, "Test engine");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn saved_parts_join_the_library_and_can_be_removed() {
        let mut e = editor();
        e.update(EditorMsg::Add(lib_index(&e, "oil_filter")));
        e.update(EditorMsg::Rename("Big filter".into()));
        e.update(EditorMsg::SetScale(1.5));
        assert!(matches!(
            e.update(EditorMsg::SaveToLibrary),
            Effect::Wrote(..)
        ));
        let i = lib_index(&e, "big_filter");
        assert_eq!(e.library[i].category, MY_PARTS);
        assert!((e.library[i].part.scale - 1.5).abs() < 1e-6);
        e.update(EditorMsg::Add(i));
        assert_eq!(e.items.len(), 2);
        e.update(EditorMsg::RemoveFromLibrary(i));
        assert!(e.library.iter().all(|l| l.key != "big_filter"));
    }

    #[test]
    fn delete_and_names() {
        let mut e = editor();
        e.update(EditorMsg::Add(lib_index(&e, "spark_plug")));
        e.update(EditorMsg::Delete);
        assert_eq!(e.items.len(), 0);
        assert_eq!(e.selected, None);
        assert_eq!(strip_number("Piston 12"), "Piston");
        assert_eq!(strip_number("Oil pan"), "Oil pan");
        assert_eq!(wrap_deg(195.0), -165.0);
    }
}
