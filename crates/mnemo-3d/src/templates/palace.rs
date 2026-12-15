//! The memory palace: one odd house per topic, filled with strange memorable objects.
//!
//! Each remembered idea becomes one object, built from three picks out of a fixed
//! catalogue: a piece of **furniture** ([`BASES`]), something it is **covered in**
//! ([`COVERINGS`]) and something **on top** ([`TOPPERS`]), e.g. "a bed covered in chocolate
//! with a radio on top". The AI chooses the picks by name; unknown names fall back to a
//! default so a reply can never break the palace.
//!
//! Houses grow: four objects per room, rooms fill a 2 × 2 floor, then a new floor goes on
//! top. Every topic gets its own house in one of several styles (candy cottage, mushroom,
//! teapot, wizard tower), set side by side on lawns. The front and right walls are left out
//! (a doll's house), so the rooms are visible; pulling the model apart lifts the roof and
//! the upper floors off.
//!
//! Units are decimetres (10 cm). Axes: Y up, houses in a row along +X, fronts facing +Z.
//! An object's local frame has its origin on the floor at the centre of its footprint,
//! front facing +Z.

use glam::{Vec2, Vec3};

use super::{bezier, bx, cyl, extrude, lathe, painted, rbox, ring_xz, tube, PartBuilder};
use crate::mesh::rounded_rect;
use crate::spec::{AssemblySpec, Finish, Material, PartSpec, Shape, SubShape};

// ---------------------------------------------------------------------------------------
// Catalogue

/// Furniture an idea can be built on.
pub const BASES: &[&str] = &[
    "bed",
    "sofa",
    "armchair",
    "table",
    "bathtub",
    "fridge",
    "piano",
    "bookshelf",
    "wardrobe",
    "stove",
    "toilet",
    "grandfather clock",
];

/// What the furniture can be covered in.
pub const COVERINGS: &[&str] = &[
    "chocolate",
    "honey",
    "ketchup",
    "slime",
    "snow",
    "ice",
    "moss",
    "gold",
    "whipped cream",
    "spaghetti",
];

/// What can sit on top.
pub const TOPPERS: &[&str] = &[
    "radio",
    "rubber duck",
    "trumpet",
    "lightbulb",
    "gear",
    "magnet",
    "apple",
    "umbrella",
    "trophy",
    "globe",
    "alarm clock",
    "cake",
    "rocket",
    "teapot",
    "crown",
    "cactus",
];

/// House styles, in the order new topics get them.
pub const STYLES: &[&str] = &[
    "candy cottage",
    "mushroom house",
    "teapot house",
    "wizard tower",
];

/// Finds a catalogue entry by name, forgiving case, spaces and a plural "s".
pub fn lookup(list: &[&'static str], name: &str) -> Option<&'static str> {
    let norm = |s: &str| {
        s.trim()
            .to_lowercase()
            .replace(['-', '_'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let n = norm(name);
    let singular = n.strip_suffix('s').unwrap_or(&n).to_string();
    list.iter()
        .copied()
        .find(|e| *e == n || *e == singular || n.ends_with(*e))
}

/// One remembered idea, as the 3D builder needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct PalaceObject {
    pub title: String,
    pub base: String,
    pub covering: Option<String>,
    pub on_top: Option<String>,
}

/// One topic's house.
#[derive(Debug, Clone, PartialEq)]
pub struct PalaceHouse {
    pub topic: String,
    /// Index into [`STYLES`] (wraps).
    pub style: usize,
    pub objects: Vec<PalaceObject>,
}

/// What a part of the palace scene stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PalacePick {
    /// Object `item` in house `house`.
    Item { house: usize, item: usize },
    /// Walls, roof, sign or lawn of a house.
    House(usize),
}

// ---------------------------------------------------------------------------------------
// Sizes (decimetres)

const ROOM: f32 = 40.0;
const STOREY: f32 = 28.0;
const SLAB: f32 = 1.5;
const WALL: f32 = 1.2;
const ROOMS_PER_FLOOR: usize = 4;
const ITEMS_PER_ROOM: usize = 4;
/// Largest footprint an object may take in a room slot.
const SLOT: f32 = 18.0;
const GAP: f32 = 30.0;
/// Height the thing on top is scaled to (deliberately oversized).
const TOPPER_HEIGHT: f32 = 8.0;

/// Number of rooms a house needs for `items` objects (at least one).
pub fn rooms_for(items: usize) -> usize {
    items.div_ceil(ITEMS_PER_ROOM).max(1)
}

/// (floor, column, row) of room `k`: rooms fill a 2 × 2 floor front-left first.
fn room_cell(k: usize) -> (usize, usize, usize) {
    let c = k % ROOMS_PER_FLOOR;
    (k / ROOMS_PER_FLOOR, c % 2, c / 2)
}

/// Centre of room `k`'s floor, in house space (house front-left corner at the origin).
fn room_centre(k: usize) -> Vec3 {
    let (f, cx, cz) = room_cell(k);
    Vec3::new(
        ROOM * (cx as f32 + 0.5),
        f as f32 * STOREY,
        -ROOM * (cz as f32 + 0.5),
    )
}

/// Slot `s` in a room: (offset from the room centre, rotation about Y in degrees). Two
/// objects stand against the back wall facing forward, two against the side walls facing
/// in.
fn slot(s: usize) -> (Vec3, f32) {
    match s % ITEMS_PER_ROOM {
        0 => (Vec3::new(-9.5, 0.0, -10.5), 0.0),
        1 => (Vec3::new(9.5, 0.0, -10.5), 0.0),
        2 => (Vec3::new(-11.0, 0.0, 8.5), 90.0),
        _ => (Vec3::new(11.0, 0.0, 8.5), -90.0),
    }
}

/// Width (along X) and depth of a house footprint holding `rooms` rooms.
fn footprint(rooms: usize) -> (f32, f32) {
    let first_floor = rooms.min(ROOMS_PER_FLOOR);
    let cols = if first_floor > 1 { 2.0 } else { 1.0 };
    let rows = if first_floor > 2 { 2.0 } else { 1.0 };
    (cols * ROOM, rows * ROOM)
}

// ---------------------------------------------------------------------------------------
// Colours

type Rgb = [f32; 3];
const WOOD: Rgb = [0.56, 0.37, 0.22];
const DARK_WOOD: Rgb = [0.3, 0.18, 0.1];
const ENAMEL: Rgb = [0.93, 0.93, 0.9];
const LINEN: Rgb = [0.95, 0.94, 0.9];
const STEEL: Rgb = [0.72, 0.73, 0.75];
const BLACK: Rgb = [0.06, 0.06, 0.07];
const BRASS: Rgb = [0.86, 0.66, 0.26];

fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// A small, stable hash so drips and spots vary between objects but never between runs.
fn hash(s: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16_777_619);
    }
    h
}

fn unit(h: u32, i: u32) -> f32 {
    let x = h ^ i.wrapping_mul(0x9e37_79b9);
    let x = x.wrapping_mul(0x85eb_ca6b) ^ (x >> 13);
    (x % 10_000) as f32 / 10_000.0
}

fn sphere(r: f32) -> Shape {
    Shape::Sphere { radius: r }
}
fn torus(major: f32, minor: f32) -> Shape {
    Shape::Torus {
        major_radius: major,
        minor_radius: minor,
    }
}
fn cone(r: f32, h: f32) -> Shape {
    lathe(&[[0.0, 0.0], [r, 0.0], [0.0, h]], 28)
}

const ALONG_X: [f32; 3] = [0.0, 0.0, -90.0];
const ALONG_Z: [f32; 3] = [90.0, 0.0, 0.0];
const UP: [f32; 3] = [0.0; 3];

fn p(x: f32, y: f32, z: f32) -> [f32; 3] {
    [x, y, z]
}

// ---------------------------------------------------------------------------------------
// Furniture

/// The surface a covering spreads over and the thing on top sits on.
struct Top {
    y: f32,
    half: Vec2,
}

struct Built {
    shapes: Vec<SubShape>,
    top: Top,
    /// Footprint (x, z) before scaling to the slot.
    size: Vec2,
}

fn turned_leg(h: f32, r: f32) -> Shape {
    lathe(
        &[
            [0.0, 0.0],
            [r * 0.7, 0.0],
            [r * 0.8, h * 0.15],
            [r, h * 0.3],
            [r * 0.6, h * 0.55],
            [r * 0.9, h * 0.8],
            [r * 0.9, h],
            [0.0, h],
        ],
        18,
    )
}

fn base(name: &str) -> Built {
    let mut s = Vec::new();
    let mut add = |shape: Shape, pos: [f32; 3], rot: [f32; 3], c: Rgb| {
        s.push(painted(shape, pos, rot, c));
    };
    let (top, size) = match name {
        "sofa" | "armchair" => {
            let w = if name == "sofa" { 18.0 } else { 9.0 };
            let fabric = if name == "sofa" {
                rgb(58, 96, 140)
            } else {
                rgb(150, 70, 60)
            };
            add(rbox([w, 3.0, 8.0], 0.8), p(0.0, 2.5, 0.0), UP, fabric);
            let seats = if name == "sofa" { 3 } else { 1 };
            let sw = (w - 3.6) / seats as f32;
            for i in 0..seats {
                let x = -w / 2.0 + 1.8 + sw * (i as f32 + 0.5);
                add(rbox([sw - 0.3, 1.8, 6.2], 0.7), p(x, 4.9, 0.8), UP, fabric);
                add(rbox([sw - 0.4, 5.0, 1.8], 0.8), p(x, 7.0, -2.9), UP, fabric);
            }
            add(rbox([w, 6.5, 2.0], 0.9), p(0.0, 6.0, -3.5), UP, fabric);
            for sx in [-1.0, 1.0] {
                add(
                    rbox([1.8, 5.5, 8.0], 0.8),
                    p(sx * (w / 2.0 - 0.9), 4.5, 0.0),
                    UP,
                    fabric,
                );
                for sz in [-1.0, 1.0] {
                    add(
                        turned_leg(1.0, 0.45),
                        p(sx * (w / 2.0 - 1.0), 0.0, sz * 3.2),
                        UP,
                        DARK_WOOD,
                    );
                }
            }
            (
                Top {
                    y: 5.8,
                    half: Vec2::new(w / 2.0 - 2.0, 3.0),
                },
                Vec2::new(w, 8.0),
            )
        }
        "table" => {
            add(rbox([16.0, 0.8, 10.0], 0.35), p(0.0, 7.4, 0.0), UP, WOOD);
            add(rbox([14.6, 1.0, 8.6], 0.2), p(0.0, 6.6, 0.0), UP, DARK_WOOD);
            for sx in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    add(turned_leg(7.0, 0.55), p(sx * 6.8, 0.0, sz * 3.8), UP, WOOD);
                }
            }
            (
                Top {
                    y: 7.8,
                    half: Vec2::new(7.6, 4.6),
                },
                Vec2::new(16.0, 10.0),
            )
        }
        "bathtub" => {
            let outer = rounded_rect(16.0, 8.0, 3.5, 6);
            let inner = rounded_rect(14.4, 6.4, 2.8, 6);
            add(
                extrude(ring_xz(&outer), vec![ring_xz(&inner)], 4.6),
                p(0.0, 3.5, 0.0),
                UP,
                ENAMEL,
            );
            add(rbox([16.0, 1.4, 8.0], 3.5), p(0.0, 1.6, 0.0), UP, ENAMEL);
            for sx in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    // Claw feet.
                    add(sphere(0.8), p(sx * 6.2, 0.7, sz * 2.6), UP, BRASS);
                }
            }
            add(
                tube(
                    &bezier(
                        Vec3::new(-7.6, 5.8, 0.0),
                        Vec3::new(-7.6, 8.5, 0.0),
                        Vec3::new(-6.0, 8.5, 0.0),
                        Vec3::new(-5.8, 7.0, 0.0),
                        10,
                    ),
                    0.35,
                    12,
                ),
                UP,
                UP,
                STEEL,
            );
            (
                Top {
                    y: 5.6,
                    half: Vec2::new(7.0, 3.0),
                },
                Vec2::new(16.0, 8.0),
            )
        }
        "fridge" => {
            add(rbox([8.0, 17.0, 7.0], 0.8), p(0.0, 9.0, 0.0), UP, ENAMEL);
            add(
                bx([7.9, 0.15, 7.05]),
                p(0.0, 12.0, 0.05),
                UP,
                rgb(170, 170, 168),
            );
            for (y, h) in [(14.5, 3.5), (6.5, 6.0)] {
                add(
                    tube(
                        &[
                            Vec3::new(3.0, y - h / 2.0, 3.6),
                            Vec3::new(3.0, y + h / 2.0, 3.6),
                        ],
                        0.25,
                        10,
                    ),
                    UP,
                    UP,
                    STEEL,
                );
            }
            add(rbox([8.2, 0.5, 7.2], 0.2), p(0.0, 0.25, 0.0), UP, BLACK);
            (
                Top {
                    y: 17.5,
                    half: Vec2::new(3.8, 3.3),
                },
                Vec2::new(8.0, 7.0),
            )
        }
        "piano" => {
            let lacquer = rgb(25, 22, 24);
            add(rbox([14.0, 11.0, 5.0], 0.4), p(0.0, 7.5, -1.0), UP, lacquer);
            add(rbox([14.4, 0.6, 5.4], 0.2), p(0.0, 13.2, -1.0), UP, lacquer);
            add(rbox([13.0, 1.0, 3.2], 0.2), p(0.0, 6.5, 2.6), UP, lacquer);
            add(bx([12.4, 0.4, 2.2]), p(0.0, 7.15, 2.9), UP, ENAMEL);
            for k in 0..17 {
                if matches!(k % 7, 2 | 6) {
                    continue;
                }
                let x = -5.8 + k as f32 * 0.72;
                add(bx([0.38, 0.35, 1.3]), p(x, 7.5, 2.3), UP, BLACK);
            }
            for sx in [-1.0, 1.0] {
                add(
                    rbox([0.8, 6.5, 4.0], 0.2),
                    p(sx * 6.4, 3.25, 2.4),
                    UP,
                    lacquer,
                );
            }
            add(rbox([14.0, 2.0, 5.0], 0.3), p(0.0, 1.0, -1.0), UP, lacquer);
            (
                Top {
                    y: 13.5,
                    half: Vec2::new(6.8, 2.3),
                },
                Vec2::new(14.0, 7.0),
            )
        }
        "bookshelf" => {
            for sx in [-1.0, 1.0] {
                add(bx([0.8, 18.0, 4.0]), p(sx * 4.6, 9.0, 0.0), UP, WOOD);
            }
            add(bx([10.0, 18.0, 0.4]), p(0.0, 9.0, -1.8), UP, DARK_WOOD);
            let spines = [
                rgb(160, 50, 45),
                rgb(40, 90, 140),
                rgb(220, 180, 60),
                rgb(60, 120, 70),
                rgb(110, 60, 130),
                rgb(230, 230, 220),
            ];
            for shelf in 0..5 {
                let y = 0.4 + shelf as f32 * 4.3;
                add(bx([10.0, 0.7, 4.0]), p(0.0, y, 0.0), UP, WOOD);
                if shelf == 4 {
                    break;
                }
                let mut x = -4.0;
                let mut i = shelf * 5;
                while x < 3.6 {
                    let w = 0.6 + (i % 3) as f32 * 0.15;
                    let h = 2.6 + (i % 4) as f32 * 0.25;
                    add(
                        bx([w, h, 3.0]),
                        p(x + w / 2.0, y + 0.35 + h / 2.0, 0.2),
                        UP,
                        spines[i % spines.len()],
                    );
                    x += w + 0.08;
                    i += 1;
                }
            }
            (
                Top {
                    y: 17.6,
                    half: Vec2::new(4.6, 1.8),
                },
                Vec2::new(10.0, 4.0),
            )
        }
        "wardrobe" => {
            let paint = rgb(120, 160, 150);
            add(rbox([12.0, 19.0, 6.0], 0.4), p(0.0, 10.5, 0.0), UP, paint);
            add(rbox([12.8, 0.8, 6.8], 0.3), p(0.0, 20.2, 0.0), UP, WOOD);
            add(rbox([12.4, 1.0, 6.4], 0.3), p(0.0, 0.5, 0.0), UP, WOOD);
            add(bx([0.12, 17.0, 0.1]), p(0.0, 10.5, 3.02), UP, DARK_WOOD);
            for sx in [-1.0, 1.0] {
                add(
                    rbox([4.6, 14.0, 0.3], 0.2),
                    p(sx * 3.0, 11.0, 3.05),
                    UP,
                    rgb(140, 180, 170),
                );
                add(sphere(0.35), p(sx * 0.6, 11.0, 3.35), UP, BRASS);
            }
            (
                Top {
                    y: 20.6,
                    half: Vec2::new(6.0, 3.0),
                },
                Vec2::new(12.0, 6.0),
            )
        }
        "stove" => {
            add(rbox([8.0, 8.6, 7.0], 0.5), p(0.0, 4.3, 0.0), UP, ENAMEL);
            add(rbox([6.0, 3.8, 0.3], 0.4), p(0.0, 3.8, 3.5), UP, BLACK);
            add(
                tube(
                    &[Vec3::new(-2.6, 6.4, 3.9), Vec3::new(2.6, 6.4, 3.9)],
                    0.22,
                    10,
                ),
                UP,
                UP,
                STEEL,
            );
            for (i, x) in [-2.4, -0.8, 0.8, 2.4].into_iter().enumerate() {
                add(cyl(0.4, 0.6), p(x, 7.6, 3.6), ALONG_Z, BLACK);
                let _ = i;
            }
            for sx in [-1.0, 1.0] {
                for sz in [-1.0, 1.0] {
                    add(torus(1.1, 0.18), p(sx * 1.9, 8.7, sz * 1.6), UP, BLACK);
                }
            }
            (
                Top {
                    y: 8.7,
                    half: Vec2::new(3.8, 3.3),
                },
                Vec2::new(8.0, 7.0),
            )
        }
        "toilet" => {
            add(
                lathe(
                    &[
                        [0.0, 0.0],
                        [1.6, 0.0],
                        [1.4, 1.5],
                        [2.0, 3.0],
                        [2.7, 4.6],
                        [2.6, 4.9],
                        [0.0, 4.9],
                    ],
                    32,
                ),
                p(0.0, 0.0, 0.8),
                UP,
                ENAMEL,
            );
            add(torus(2.2, 0.35), p(0.0, 5.1, 0.8), UP, ENAMEL);
            add(rbox([6.0, 5.5, 2.4], 0.5), p(0.0, 7.0, -2.6), UP, ENAMEL);
            add(rbox([6.4, 0.6, 2.8], 0.3), p(0.0, 10.0, -2.6), UP, ENAMEL);
            add(cyl(0.3, 0.6), p(2.2, 9.2, -1.3), ALONG_Z, STEEL);
            (
                Top {
                    y: 10.3,
                    half: Vec2::new(3.0, 1.3),
                },
                Vec2::new(6.4, 7.0),
            )
        }
        "grandfather clock" => {
            add(rbox([4.6, 15.0, 3.0], 0.3), p(0.0, 8.5, 0.0), UP, WOOD);
            add(rbox([5.6, 1.0, 3.8], 0.3), p(0.0, 0.5, 0.0), UP, DARK_WOOD);
            add(rbox([5.6, 5.0, 3.6], 0.5), p(0.0, 18.5, 0.0), UP, WOOD);
            add(cyl(2.0, 0.3), p(0.0, 18.5, 1.9), ALONG_Z, ENAMEL);
            add(torus(2.0, 0.2), p(0.0, 18.5, 1.95), ALONG_Z, BRASS);
            add(bx([0.2, 1.6, 0.1]), p(0.0, 19.2, 2.1), UP, BLACK);
            add(bx([1.2, 0.2, 0.1]), p(0.5, 18.5, 2.1), UP, BLACK);
            add(bx([2.6, 9.0, 0.2]), p(0.0, 9.5, 1.5), UP, rgb(60, 40, 30));
            add(cyl(0.12, 6.0), p(0.0, 10.5, 1.65), UP, BRASS);
            add(cyl(0.9, 0.2), p(0.0, 7.4, 1.7), ALONG_Z, BRASS);
            add(
                lathe(&[[0.0, 0.0], [2.8, 0.0], [0.0, 1.6]], 4),
                p(0.0, 21.0, 0.0),
                UP,
                DARK_WOOD,
            );
            (
                Top {
                    y: 22.3,
                    half: Vec2::new(1.6, 1.4),
                },
                Vec2::new(5.6, 3.8),
            )
        }
        // "bed", and the fallback for anything unknown.
        _ => {
            add(rbox([20.0, 2.4, 14.0], 0.5), p(0.0, 2.6, 0.0), UP, WOOD);
            add(rbox([19.4, 2.6, 13.4], 1.0), p(0.0, 5.0, 0.0), UP, LINEN);
            add(
                rbox([11.0, 0.8, 13.8], 0.4),
                p(3.8, 6.4, 0.0),
                UP,
                rgb(200, 80, 90),
            );
            add(rbox([1.0, 9.0, 14.4], 0.5), p(-10.2, 6.0, 0.0), UP, WOOD);
            add(rbox([1.0, 5.0, 14.4], 0.5), p(10.2, 4.0, 0.0), UP, WOOD);
            for sz in [-1.0, 1.0] {
                add(
                    rbox([3.6, 1.4, 5.0], 0.7),
                    p(-7.4, 6.8, sz * 3.2),
                    UP,
                    LINEN,
                );
                for sx in [-1.0, 1.0] {
                    add(
                        turned_leg(1.5, 0.6),
                        p(sx * 9.4, 0.0, sz * 6.4),
                        UP,
                        DARK_WOOD,
                    );
                }
            }
            (
                Top {
                    y: 6.8,
                    half: Vec2::new(9.0, 6.4),
                },
                Vec2::new(21.0, 14.4),
            )
        }
    };
    Built {
        shapes: s,
        top,
        size,
    }
}

// ---------------------------------------------------------------------------------------
// Coverings

struct Covering {
    colour: Rgb,
    metallic: f32,
    roughness: f32,
    finish: Finish,
    /// Thickness of the layer on top.
    thick: f32,
    drips: bool,
}

fn covering_style(name: &str) -> Covering {
    let c = |colour, metallic, roughness, finish, thick, drips| Covering {
        colour,
        metallic,
        roughness,
        finish,
        thick,
        drips,
    };
    match name {
        "honey" => c(rgb(222, 150, 30), 0.0, 0.15, Finish::Smooth, 0.6, true),
        "ketchup" => c(rgb(185, 25, 20), 0.0, 0.2, Finish::Smooth, 0.5, true),
        "slime" => c(rgb(120, 210, 60), 0.0, 0.12, Finish::Smooth, 0.7, true),
        "snow" => c(rgb(248, 250, 255), 0.0, 0.8, Finish::Cast, 1.4, false),
        "ice" => c(rgb(170, 215, 240), 0.1, 0.08, Finish::Smooth, 0.6, true),
        "moss" => c(rgb(70, 120, 40), 0.0, 0.95, Finish::Cast, 0.8, false),
        "gold" => c(rgb(235, 185, 60), 0.6, 0.3, Finish::Brushed, 0.35, true),
        "whipped cream" => c(rgb(252, 248, 236), 0.0, 0.5, Finish::Smooth, 1.0, false),
        "spaghetti" => c(rgb(235, 200, 110), 0.0, 0.5, Finish::Smooth, 0.4, false),
        // "chocolate", and anything unknown.
        _ => c(rgb(92, 52, 28), 0.0, 0.25, Finish::Smooth, 0.6, true),
    }
}

/// The covering's shapes over `top`, and the height the thing on top sits at.
fn covering_shapes(name: &str, top: &Top, seed: u32) -> (Vec<SubShape>, f32) {
    let style = covering_style(name);
    let mut s = Vec::new();
    let col = style.colour;
    let (hx, hz) = (top.half.x + 0.25, top.half.y + 0.25);
    let t = style.thick;
    let surface = top.y + t;
    // The layer itself, a little wider than the surface so it overhangs.
    s.push(painted(
        rbox([hx * 2.0, t, hz * 2.0], (t * 0.5).min(hx).min(hz)),
        p(0.0, top.y + t / 2.0, 0.0),
        UP,
        col,
    ));
    match name {
        "snow" | "moss" | "whipped cream" => {
            // Mounds and dollops on top.
            let n = 7;
            for i in 0..n {
                let x = (unit(seed, i) * 2.0 - 1.0) * hx * 0.8;
                let z = (unit(seed, i + 50) * 2.0 - 1.0) * hz * 0.8;
                let r = 0.6 + unit(seed, i + 100) * 0.8;
                if name == "whipped cream" {
                    s.push(painted(
                        lathe(
                            &[
                                [0.0, 0.0],
                                [r, 0.0],
                                [r * 0.9, r * 0.5],
                                [r * 0.5, r * 0.9],
                                [r * 0.2, r * 1.5],
                                [0.0, r * 1.7],
                            ],
                            8,
                        ),
                        p(x, surface - 0.1, z),
                        UP,
                        col,
                    ));
                } else {
                    s.push(painted(sphere(r), p(x, surface - r * 0.4, z), UP, col));
                }
            }
            if name == "snow" {
                // Snow piles up along the front edge.
                s.push(painted(
                    rbox([hx * 2.0, 0.9, 1.2], 0.45),
                    p(0.0, top.y - 0.3, hz - 0.2),
                    UP,
                    col,
                ));
            }
        }
        "spaghetti" => {
            for i in 0..6 {
                let z0 = (unit(seed, i) * 2.0 - 1.0) * hz * 0.7;
                let pts: Vec<Vec3> = (0..=16)
                    .map(|k| {
                        let u = k as f32 / 16.0;
                        Vec3::new(
                            (u * 2.0 - 1.0) * hx * 0.9,
                            surface + 0.15,
                            z0 + (u * 12.0 + i as f32).sin() * 0.9,
                        )
                    })
                    .collect();
                s.push(painted(tube(&pts, 0.15, 6), UP, UP, col));
            }
            // A blob of tomato sauce and a meatball.
            s.push(painted(
                lathe(&[[0.0, 0.0], [1.8, 0.0], [1.2, 0.4], [0.0, 0.5]], 20),
                p(0.0, surface, 0.0),
                UP,
                rgb(190, 40, 25),
            ));
            s.push(painted(
                sphere(0.6),
                p(0.4, surface + 0.6, 0.2),
                UP,
                rgb(100, 55, 35),
            ));
        }
        _ => {}
    }
    if style.drips {
        // Runny puddles and blobs on top, so it looks poured on rather than painted.
        for i in 0..5 {
            let x = (unit(seed, i + 500) * 2.0 - 1.0) * hx * 0.75;
            let z = (unit(seed, i + 550) * 2.0 - 1.0) * hz * 0.75;
            let r = (1.0 + unit(seed, i + 600) * 1.6).min(hx).min(hz);
            s.push(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [r, 0.0],
                        [r * 0.85, r * 0.2],
                        [r * 0.4, r * 0.32],
                        [0.0, r * 0.34],
                    ],
                    20,
                ),
                p(x, surface - 0.05, z),
                UP,
                col,
            ));
        }
        // Drips running down the front and the sides.
        let mut i = 0;
        let mut drip = |x: f32, z: f32, len: f32| {
            let r = 0.28 + unit(seed, i + 300) * 0.2;
            let y_top = top.y + t * 0.5;
            if name == "ice" {
                // Icicles.
                s.push(painted(
                    lathe(&[[0.0, 0.0], [0.0, 0.0], [r * 1.3, len], [0.0, len]], 10),
                    p(x, y_top - len, z),
                    UP,
                    col,
                ));
            } else {
                s.push(painted(cyl(r, len), p(x, y_top - len / 2.0, z), UP, col));
                s.push(painted(sphere(r * 1.35), p(x, y_top - len, z), UP, col));
            }
            i += 1;
        };
        let max = (top.y * 0.55).clamp(1.0, 5.0);
        let nx = (hx * 0.9).max(2.0) as u32;
        for k in 0..nx {
            let x = -hx + (k as f32 + 0.5) * (2.0 * hx / nx as f32);
            let len = 0.6 + unit(seed, k) * max;
            drip(x, hz, len);
        }
        let nz = (hz * 0.7).max(1.0) as u32;
        for k in 0..nz {
            let z = -hz + (k as f32 + 0.5) * (2.0 * hz / nz as f32);
            drip(hx, z, 0.5 + unit(seed, k + 20) * max * 0.8);
            drip(-hx, z, 0.5 + unit(seed, k + 40) * max * 0.8);
        }
    }
    let rest = match name {
        "snow" | "moss" => surface + 0.4,
        _ => surface,
    };
    (s, rest)
}

// ---------------------------------------------------------------------------------------
// Things on top. Built at their natural size with the origin under their centre, then
// scaled to `TOPPER_HEIGHT`.

fn topper(name: &str) -> (Vec<SubShape>, f32) {
    let mut s = Vec::new();
    let mut add = |shape: Shape, pos: [f32; 3], rot: [f32; 3], c: Rgb| {
        s.push(painted(shape, pos, rot, c));
    };
    let height = match name {
        "rubber duck" => {
            let yellow = rgb(250, 205, 30);
            add(
                lathe(
                    &[
                        [0.0, 0.0],
                        [1.6, 0.0],
                        [2.4, 0.8],
                        [2.5, 1.6],
                        [2.0, 2.4],
                        [0.0, 2.6],
                    ],
                    28,
                ),
                p(0.0, 0.0, 0.0),
                UP,
                yellow,
            );
            add(sphere(1.4), p(0.0, 3.4, 0.8), UP, yellow);
            add(cone(0.6, 1.3), p(0.0, 3.2, 2.0), ALONG_Z, rgb(240, 120, 20));
            for sx in [-1.0, 1.0] {
                add(sphere(0.22), p(sx * 0.55, 3.8, 2.0), UP, BLACK);
            }
            add(
                cone(0.9, 1.4),
                p(0.0, 1.6, -2.0),
                [-120.0, 0.0, 0.0],
                yellow,
            );
            4.8
        }
        "trumpet" => {
            add(
                lathe(
                    &[
                        [0.25, 0.0],
                        [0.3, 3.0],
                        [0.45, 4.2],
                        [0.9, 5.0],
                        [1.7, 5.4],
                        [1.6, 5.45],
                        [0.2, 0.0],
                    ],
                    28,
                ),
                p(-2.2, 1.6, 0.0),
                ALONG_X,
                BRASS,
            );
            add(torus(0.9, 0.22), p(-0.4, 1.6, -0.9), ALONG_Z, BRASS);
            for k in 0..3 {
                add(cyl(0.3, 2.0), p(-0.8 + k as f32 * 0.7, 2.3, 0.0), UP, BRASS);
                add(
                    cyl(0.38, 0.3),
                    p(-0.8 + k as f32 * 0.7, 3.4, 0.0),
                    UP,
                    ENAMEL,
                );
            }
            add(
                lathe(&[[0.0, 0.0], [0.45, 0.0], [0.3, 0.8], [0.0, 0.9]], 16),
                p(-3.0, 1.6, 0.0),
                [0.0, 0.0, 90.0],
                STEEL,
            );
            3.6
        }
        "lightbulb" => {
            add(
                lathe(
                    &[
                        [0.9, 0.0],
                        [1.0, 1.2],
                        [1.6, 2.4],
                        [2.2, 3.6],
                        [2.0, 4.6],
                        [1.2, 5.3],
                        [0.0, 5.5],
                    ],
                    32,
                ),
                p(0.0, 1.6, 0.0),
                UP,
                rgb(255, 238, 150),
            );
            for k in 0..4 {
                add(
                    torus(0.92, 0.14),
                    p(0.0, 0.3 + k as f32 * 0.38, 0.0),
                    UP,
                    STEEL,
                );
            }
            add(cyl(0.88, 1.6), p(0.0, 0.8, 0.0), UP, rgb(160, 162, 165));
            add(sphere(0.5), p(0.0, 0.0, 0.0), UP, BLACK);
            7.1
        }
        "gear" => {
            add(
                Shape::Gear {
                    teeth: 14,
                    root_radius: 2.4,
                    tip_radius: 3.0,
                    thickness: 1.0,
                    bore_radius: 0.8,
                },
                p(0.0, 3.0, 0.0),
                ALONG_Z,
                STEEL,
            );
            add(rbox([3.0, 0.6, 2.0], 0.2), p(0.0, 0.3, 0.0), UP, DARK_WOOD);
            6.0
        }
        "magnet" => {
            let path: Vec<Vec3> = (0..=20)
                .map(|k| {
                    let a = std::f32::consts::PI * k as f32 / 20.0;
                    Vec3::new(-1.8 * a.cos(), 2.0 + 1.8 * a.sin(), 0.0)
                })
                .collect();
            let mut path = path;
            path.insert(0, Vec3::new(-1.8, 0.6, 0.0));
            path.push(Vec3::new(1.8, 0.6, 0.0));
            add(tube(&path, 0.75, 16), UP, UP, rgb(205, 30, 30));
            for sx in [-1.0, 1.0] {
                add(cyl(0.78, 1.0), p(sx * 1.8, 0.5, 0.0), UP, STEEL);
            }
            4.6
        }
        "apple" => {
            add(
                lathe(
                    &[
                        [0.0, 0.3],
                        [1.2, 0.0],
                        [2.4, 0.9],
                        [2.7, 2.4],
                        [2.3, 3.8],
                        [1.0, 4.1],
                        [0.0, 3.6],
                    ],
                    32,
                ),
                p(0.0, 0.0, 0.0),
                UP,
                rgb(200, 30, 35),
            );
            add(
                cyl(0.15, 1.4),
                p(0.1, 4.0, 0.0),
                [0.0, 0.0, -12.0],
                rgb(90, 60, 30),
            );
            add(
                rbox([1.6, 0.12, 0.8], 0.06),
                p(0.8, 4.3, 0.0),
                [0.0, 0.0, 25.0],
                rgb(60, 150, 50),
            );
            4.7
        }
        "umbrella" => {
            add(
                lathe(
                    &[[0.0, 0.0], [3.6, 0.0], [3.0, 1.1], [1.8, 2.0], [0.0, 2.4]],
                    8,
                ),
                p(0.0, 4.2, 0.0),
                UP,
                rgb(220, 50, 120),
            );
            add(cyl(0.12, 6.0), p(0.0, 3.5, 0.0), UP, BLACK);
            add(sphere(0.25), p(0.0, 6.7, 0.0), UP, BLACK);
            let hook = bezier(
                Vec3::new(0.0, 0.6, 0.0),
                Vec3::new(0.0, -0.3, 0.0),
                Vec3::new(1.2, -0.3, 0.0),
                Vec3::new(1.2, 0.5, 0.0),
                10,
            );
            add(tube(&hook, 0.18, 10), UP, UP, DARK_WOOD);
            6.9
        }
        "trophy" => {
            add(rbox([2.6, 1.0, 2.6], 0.2), p(0.0, 0.5, 0.0), UP, DARK_WOOD);
            add(
                lathe(
                    &[
                        [0.0, 1.0],
                        [0.9, 1.0],
                        [0.3, 1.4],
                        [0.25, 2.4],
                        [0.6, 2.7],
                        [1.6, 3.4],
                        [2.0, 4.8],
                        [1.9, 4.9],
                        [0.0, 4.6],
                    ],
                    32,
                ),
                UP,
                UP,
                rgb(240, 190, 60),
            );
            for sx in [-1.0, 1.0] {
                add(
                    torus(0.7, 0.16),
                    p(sx * 2.0, 3.9, 0.0),
                    ALONG_Z,
                    rgb(240, 190, 60),
                );
            }
            4.9
        }
        "globe" => {
            add(
                lathe(
                    &[
                        [0.0, 0.0],
                        [1.6, 0.0],
                        [1.2, 0.4],
                        [0.3, 0.8],
                        [0.3, 1.2],
                        [0.0, 1.2],
                    ],
                    24,
                ),
                UP,
                UP,
                DARK_WOOD,
            );
            add(sphere(2.2), p(0.0, 3.6, 0.0), UP, rgb(50, 110, 190));
            // Continents.
            for (x, y, z, r) in [
                (1.2, 4.6, 1.4, 0.9),
                (-1.5, 3.3, 1.2, 1.0),
                (0.3, 2.6, -1.9, 0.8),
                (1.7, 3.0, -0.8, 0.7),
            ] {
                add(sphere(r), p(x * 0.78, y, z * 0.78), UP, rgb(90, 160, 70));
            }
            add(torus(2.5, 0.12), p(0.0, 3.6, 0.0), [0.0, 0.0, 70.0], BRASS);
            5.9
        }
        "alarm clock" => {
            let red = rgb(215, 45, 40);
            add(cyl(2.0, 1.4), p(0.0, 2.6, 0.0), ALONG_Z, red);
            add(cyl(1.7, 0.2), p(0.0, 2.6, 0.75), ALONG_Z, ENAMEL);
            add(bx([0.18, 1.2, 0.1]), p(0.0, 3.0, 0.9), UP, BLACK);
            add(bx([0.9, 0.18, 0.1]), p(0.4, 2.6, 0.9), UP, BLACK);
            for sx in [-1.0, 1.0] {
                add(
                    lathe(&[[0.0, 0.0], [0.9, 0.0], [0.8, 0.5], [0.0, 0.9]], 20),
                    p(sx * 1.2, 4.3, 0.0),
                    [0.0, 0.0, -sx * 25.0],
                    BRASS,
                );
                add(
                    cyl(0.2, 0.9),
                    p(sx * 1.2, 0.4, 0.0),
                    [0.0, 0.0, sx * 15.0],
                    BLACK,
                );
            }
            add(cyl(0.12, 1.0), p(0.0, 4.9, 0.0), UP, STEEL);
            5.3
        }
        "cake" => {
            add(cyl(3.0, 2.0), p(0.0, 1.0, 0.0), UP, rgb(245, 170, 190));
            add(torus(3.0, 0.3), p(0.0, 2.0, 0.0), UP, ENAMEL);
            add(cyl(2.0, 1.6), p(0.0, 2.8, 0.0), UP, rgb(250, 235, 220));
            add(torus(2.0, 0.25), p(0.0, 3.6, 0.0), UP, rgb(245, 170, 190));
            for k in 0..5 {
                let a = k as f32 * 1.2566;
                let (x, z) = (a.cos() * 1.3, a.sin() * 1.3);
                add(cyl(0.12, 1.3), p(x, 4.25, z), UP, rgb(80, 150, 230));
                add(
                    lathe(&[[0.0, 0.0], [0.18, 0.15], [0.0, 0.6]], 10),
                    p(x, 4.9, z),
                    UP,
                    rgb(255, 190, 40),
                );
            }
            add(sphere(0.45), p(0.0, 4.0, 0.0), UP, rgb(200, 20, 40));
            5.5
        }
        "rocket" => {
            add(
                lathe(
                    &[
                        [0.0, 0.0],
                        [1.0, 0.0],
                        [1.3, 1.0],
                        [1.3, 5.0],
                        [1.0, 6.5],
                        [0.5, 7.5],
                        [0.0, 8.0],
                    ],
                    32,
                ),
                p(0.0, 0.8, 0.0),
                UP,
                ENAMEL,
            );
            add(
                lathe(
                    &[[0.98, 0.0], [1.15, 0.0], [0.5, 1.5], [0.0, 2.0], [0.0, 0.0]],
                    32,
                ),
                p(0.0, 6.8, 0.0),
                UP,
                rgb(215, 40, 40),
            );
            add(
                cyl(0.55, 0.2),
                p(0.0, 4.6, 1.3),
                ALONG_Z,
                rgb(120, 190, 230),
            );
            add(torus(0.55, 0.12), p(0.0, 4.6, 1.32), ALONG_Z, STEEL);
            for k in 0..3 {
                let a = k as f32 * 120.0;
                let r = a.to_radians();
                add(
                    rbox([0.2, 2.2, 1.6], 0.08),
                    p(r.sin() * 1.6, 1.6, r.cos() * 1.6),
                    [0.0, a, 0.0],
                    rgb(215, 40, 40),
                );
            }
            add(
                lathe(&[[0.0, 0.0], [0.7, 0.0], [0.9, 0.8], [0.0, 0.8]], 20),
                p(0.0, 0.0, 0.0),
                UP,
                rgb(70, 70, 75),
            );
            8.8
        }
        "teapot" => {
            let china = rgb(70, 140, 200);
            add(
                lathe(
                    &[
                        [0.0, 0.0],
                        [1.6, 0.0],
                        [2.5, 0.9],
                        [2.7, 2.0],
                        [2.2, 3.1],
                        [1.2, 3.5],
                        [0.0, 3.5],
                    ],
                    32,
                ),
                UP,
                UP,
                china,
            );
            add(
                lathe(&[[0.0, 0.0], [1.3, 0.0], [0.9, 0.5], [0.0, 0.7]], 24),
                p(0.0, 3.4, 0.0),
                UP,
                china,
            );
            add(sphere(0.35), p(0.0, 4.2, 0.0), UP, ENAMEL);
            let spout = bezier(
                Vec3::new(2.2, 1.0, 0.0),
                Vec3::new(3.4, 1.4, 0.0),
                Vec3::new(3.4, 3.0, 0.0),
                Vec3::new(4.0, 3.6, 0.0),
                12,
            );
            add(tube(&spout, 0.35, 12), UP, UP, china);
            let handle = bezier(
                Vec3::new(-2.4, 2.8, 0.0),
                Vec3::new(-4.2, 3.2, 0.0),
                Vec3::new(-4.0, 0.8, 0.0),
                Vec3::new(-2.5, 1.0, 0.0),
                12,
            );
            add(tube(&handle, 0.3, 12), UP, UP, china);
            4.4
        }
        "crown" => {
            let gold = rgb(240, 190, 50);
            let outer = crate::mesh::circle_outline(2.6, 40, Vec2::ZERO);
            let inner = crate::mesh::circle_outline(2.2, 40, Vec2::ZERO);
            add(
                extrude(ring_xz(&outer), vec![ring_xz(&inner)], 1.6),
                p(0.0, 0.8, 0.0),
                UP,
                gold,
            );
            let jewels = [rgb(200, 20, 40), rgb(30, 90, 200), rgb(30, 160, 80)];
            for k in 0..6 {
                let a = k as f32 * std::f32::consts::TAU / 6.0;
                let (x, z) = (a.cos() * 2.4, a.sin() * 2.4);
                add(cone(0.6, 2.2), p(x, 1.5, z), UP, gold);
                add(sphere(0.3), p(x, 3.7, z), UP, gold);
                add(
                    sphere(0.35),
                    p(a.cos() * 2.65, 0.8, a.sin() * 2.65),
                    UP,
                    jewels[k % 3],
                );
            }
            3.9
        }
        "cactus" => {
            add(
                lathe(
                    &[[0.0, 0.0], [1.5, 0.0], [2.0, 2.2], [2.2, 2.4], [0.0, 2.4]],
                    24,
                ),
                UP,
                UP,
                rgb(200, 100, 60),
            );
            let green = rgb(60, 140, 70);
            add(
                lathe(
                    &[[0.0, 0.0], [1.0, 0.0], [1.0, 4.6], [0.7, 5.3], [0.0, 5.5]],
                    12,
                ),
                p(0.0, 2.2, 0.0),
                UP,
                green,
            );
            for (sx, y) in [(1.0, 4.0), (-1.0, 5.0)] {
                let arm = bezier(
                    Vec3::new(0.0, y, 0.0),
                    Vec3::new(sx * 2.2, y, 0.0),
                    Vec3::new(sx * 2.0, y + 0.5, 0.0),
                    Vec3::new(sx * 2.0, y + 2.0, 0.0),
                    10,
                );
                add(tube(&arm, 0.55, 12), UP, UP, green);
                add(sphere(0.55), p(sx * 2.0, y + 2.0, 0.0), UP, green);
            }
            add(sphere(0.45), p(0.0, 7.6, 0.0), UP, rgb(240, 80, 150));
            8.0
        }
        // "radio", and anything unknown.
        _ => {
            let body = rgb(200, 70, 50);
            add(rbox([6.0, 3.6, 2.4], 0.5), p(0.0, 1.8, 0.0), UP, body);
            add(cyl(1.2, 0.3), p(-1.4, 1.8, 1.15), ALONG_Z, rgb(40, 35, 35));
            add(torus(1.2, 0.15), p(-1.4, 1.8, 1.3), ALONG_Z, STEEL);
            for k in 0..4 {
                add(
                    bx([2.0, 0.08, 0.05]),
                    p(-1.4, 1.2 + k as f32 * 0.4, 1.33),
                    UP,
                    rgb(90, 85, 85),
                );
            }
            add(
                rbox([2.2, 1.0, 0.2], 0.1),
                p(1.6, 2.4, 1.2),
                UP,
                rgb(250, 230, 160),
            );
            add(
                bx([0.08, 0.8, 0.05]),
                p(1.4, 2.4, 1.32),
                UP,
                rgb(200, 30, 30),
            );
            for x in [1.0, 2.2] {
                add(cyl(0.35, 0.4), p(x, 1.1, 1.3), ALONG_Z, ENAMEL);
            }
            add(
                tube(
                    &[Vec3::new(2.4, 3.4, -0.6), Vec3::new(4.2, 7.0, -0.6)],
                    0.08,
                    8,
                ),
                UP,
                UP,
                STEEL,
            );
            add(sphere(0.2), p(4.2, 7.0, -0.6), UP, STEEL);
            let handle = bezier(
                Vec3::new(-2.4, 3.5, 0.0),
                Vec3::new(-2.4, 5.0, 0.0),
                Vec3::new(2.0, 5.0, 0.0),
                Vec3::new(2.0, 3.5, 0.0),
                12,
            );
            add(tube(&handle, 0.22, 10), UP, UP, BLACK);
            5.0
        }
    };
    (s, height)
}

/// Moves and scales sub-shapes (rotation is kept; only uniform scale is possible, so the
/// shape parameters are scaled too).
fn transform(shapes: Vec<SubShape>, scale: f32, offset: Vec3) -> Vec<SubShape> {
    shapes
        .into_iter()
        .map(|mut s| {
            s.shape = scale_shape(s.shape, scale);
            let pos = Vec3::from(s.position) * scale + offset;
            s.position = pos.to_array();
            s
        })
        .collect()
}

fn scale_shape(shape: Shape, k: f32) -> Shape {
    let v = |a: [f32; 3]| [a[0] * k, a[1] * k, a[2] * k];
    let v2 = |a: &Vec<[f32; 2]>| a.iter().map(|q| [q[0] * k, q[1] * k]).collect::<Vec<_>>();
    match shape {
        Shape::Box { size } => Shape::Box { size: v(size) },
        Shape::RoundedBox { size, radius } => Shape::RoundedBox {
            size: v(size),
            radius: radius * k,
        },
        Shape::Cylinder {
            radius,
            height,
            segments,
        } => Shape::Cylinder {
            radius: radius * k,
            height: height * k,
            segments,
        },
        Shape::Sphere { radius } => Shape::Sphere { radius: radius * k },
        Shape::Lathe { profile, segments } => Shape::Lathe {
            profile: v2(&profile),
            segments,
        },
        Shape::Extrude {
            outline,
            holes,
            height,
        } => Shape::Extrude {
            outline: v2(&outline),
            holes: holes.iter().map(v2).collect(),
            height: height * k,
        },
        Shape::Tube {
            path,
            radius,
            sides,
            closed,
        } => Shape::Tube {
            path: path.into_iter().map(v).collect(),
            radius: radius * k,
            sides,
            closed,
        },
        Shape::Torus {
            major_radius,
            minor_radius,
        } => Shape::Torus {
            major_radius: major_radius * k,
            minor_radius: minor_radius * k,
        },
        Shape::Gear {
            teeth,
            root_radius,
            tip_radius,
            thickness,
            bore_radius,
        } => Shape::Gear {
            teeth,
            root_radius: root_radius * k,
            tip_radius: tip_radius * k,
            thickness: thickness * k,
            bore_radius: bore_radius * k,
        },
    }
}

/// The sub-shapes of one object in its own frame, already scaled to fit a room slot.
pub fn object_shapes(o: &PalaceObject) -> Vec<SubShape> {
    let base_name = lookup(BASES, &o.base).unwrap_or("bed");
    let built = base(base_name);
    let mut shapes = built.shapes;
    let mut rest = built.top.y;
    let seed = hash(&o.title);
    if let Some(c) = o.covering.as_deref() {
        let (cover, y) = covering_shapes(
            lookup(COVERINGS, c).unwrap_or("chocolate"),
            &built.top,
            seed,
        );
        shapes.extend(cover);
        rest = y;
    }
    if let Some(t) = o.on_top.as_deref() {
        let (thing, h) = topper(lookup(TOPPERS, t).unwrap_or("radio"));
        shapes.extend(transform(
            thing,
            TOPPER_HEIGHT / h,
            Vec3::new(0.0, rest, 0.0),
        ));
    }
    let fit = (SLOT / built.size.max_element()).min(1.0);
    if fit < 1.0 {
        shapes = transform(shapes, fit, Vec3::ZERO);
    }
    shapes
}

fn object_material(o: &PalaceObject) -> Material {
    match o.covering.as_deref().and_then(|c| lookup(COVERINGS, c)) {
        Some(c) => {
            let s = covering_style(c);
            Material {
                metallic: s.metallic * 0.6,
                roughness: (s.roughness + 0.45) * 0.5,
                finish: s.finish,
            }
        }
        None => Material {
            metallic: 0.0,
            roughness: 0.5,
            finish: Finish::Smooth,
        },
    }
}

// ---------------------------------------------------------------------------------------
// Houses

struct Look {
    walls: Rgb,
    trim: Rgb,
    floor: Rgb,
    roof: Rgb,
    lawn: Rgb,
}

fn look(style: usize) -> Look {
    match style % STYLES.len() {
        1 => Look {
            walls: rgb(245, 232, 205),
            trim: rgb(150, 110, 70),
            floor: rgb(196, 160, 120),
            roof: rgb(205, 40, 40),
            lawn: rgb(95, 160, 80),
        },
        2 => Look {
            walls: rgb(120, 190, 200),
            trim: ENAMEL,
            floor: rgb(230, 225, 210),
            roof: rgb(70, 140, 200),
            lawn: rgb(110, 170, 90),
        },
        3 => Look {
            walls: rgb(170, 160, 190),
            trim: rgb(70, 50, 100),
            floor: rgb(120, 100, 90),
            roof: rgb(90, 50, 150),
            lawn: rgb(80, 140, 85),
        },
        _ => Look {
            walls: rgb(250, 190, 210),
            trim: ENAMEL,
            floor: rgb(240, 225, 200),
            roof: rgb(130, 210, 220),
            lawn: rgb(120, 180, 90),
        },
    }
}

/// One room: floor and the walls on its back and left (the front and right stay open
/// unless another room is there).
fn room_shapes(k: usize, rooms: usize, lk: &Look) -> Vec<SubShape> {
    let mut s = Vec::new();
    let c = room_centre(k);
    let (f, cx, cz) = room_cell(k);
    let checker = if (cx + cz + f) % 2 == 0 {
        lk.floor
    } else {
        shade(lk.floor, 0.9)
    };
    s.push(painted(
        rbox([ROOM, SLAB, ROOM], 0.3),
        p(c.x, c.y + SLAB / 2.0, c.z),
        UP,
        checker,
    ));
    let behind = cz == 0 && k + 2 < rooms && room_cell(k + 2).0 == f;
    let h = STOREY - SLAB;
    // Back wall: outside walls are full height; a wall between two rooms is low, with a
    // doorway.
    let back_z = c.z - ROOM / 2.0 + WALL / 2.0;
    if behind {
        // Nothing: the room behind draws its own front? No: rooms behind are open at the
        // front, so draw a low divider with a doorway here.
        for sx in [-1.0, 1.0] {
            s.push(painted(
                bx([ROOM * 0.35, 8.0, WALL]),
                p(c.x + sx * ROOM * 0.325, c.y + SLAB + 4.0, back_z),
                UP,
                lk.walls,
            ));
        }
    } else {
        s.push(painted(
            bx([ROOM, h, WALL]),
            p(c.x, c.y + SLAB + h / 2.0, back_z),
            UP,
            lk.walls,
        ));
        // A round window with a frame.
        s.push(painted(
            cyl(4.0, 0.3),
            p(c.x, c.y + SLAB + h * 0.6, back_z + WALL / 2.0 + 0.1),
            ALONG_Z,
            rgb(180, 220, 240),
        ));
        s.push(painted(
            torus(4.0, 0.6),
            p(c.x, c.y + SLAB + h * 0.6, back_z + WALL / 2.0 + 0.2),
            ALONG_Z,
            lk.trim,
        ));
        // Skirting board.
        s.push(painted(
            bx([ROOM, 1.2, 0.5]),
            p(c.x, c.y + SLAB + 0.6, back_z + WALL / 2.0 + 0.25),
            UP,
            lk.trim,
        ));
    }
    let left_x = c.x - ROOM / 2.0 + WALL / 2.0;
    if cx == 0 {
        s.push(painted(
            bx([WALL, h, ROOM]),
            p(left_x, c.y + SLAB + h / 2.0, c.z),
            UP,
            lk.walls,
        ));
        s.push(painted(
            bx([0.5, 1.2, ROOM]),
            p(left_x + WALL / 2.0 + 0.25, c.y + SLAB + 0.6, c.z),
            UP,
            lk.trim,
        ));
        // A hanging picture.
        s.push(painted(
            bx([0.4, 7.0, 9.0]),
            p(left_x + WALL / 2.0 + 0.2, c.y + SLAB + h * 0.55, c.z),
            UP,
            lk.trim,
        ));
        s.push(painted(
            bx([0.5, 5.6, 7.6]),
            p(left_x + WALL / 2.0 + 0.3, c.y + SLAB + h * 0.55, c.z),
            UP,
            shade(lk.roof, 1.1),
        ));
    } else {
        for sz in [-1.0, 1.0] {
            s.push(painted(
                bx([WALL, 8.0, ROOM * 0.35]),
                p(left_x, c.y + SLAB + 4.0, c.z + sz * ROOM * 0.325),
                UP,
                lk.walls,
            ));
        }
    }
    s
}

fn shade(c: Rgb, k: f32) -> Rgb {
    [
        (c[0] * k).min(1.0),
        (c[1] * k).min(1.0),
        (c[2] * k).min(1.0),
    ]
}

/// The roof over the top floor, in the house's style. `w`, `d` are the top floor's
/// footprint; `y` is where it starts.
fn roof_shapes(style: usize, w: f32, d: f32, y: f32, lk: &Look, seed: u32) -> Vec<SubShape> {
    let mut s = Vec::new();
    let (cx, cz) = (w / 2.0, -d / 2.0);
    let r = (w.max(d)) * 0.5;
    // The mushroom cap overhangs, but not so far that it hides the rooms.
    let r_cap = r * 0.78;
    match style % STYLES.len() {
        // Mushroom: a red dome cap with white spots.
        1 => {
            let r = r_cap;
            s.push(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [r * 1.25, 0.0],
                        [r * 1.3, r * 0.15],
                        [r * 1.15, r * 0.45],
                        [r * 0.8, r * 0.75],
                        [r * 0.4, r * 0.92],
                        [0.0, r * 0.96],
                    ],
                    48,
                ),
                p(cx, y, cz),
                UP,
                lk.roof,
            ));
            for i in 0..12 {
                let a = unit(seed, i) * std::f32::consts::TAU;
                let h = 0.15 + unit(seed, i + 30) * 0.65;
                // Point on the cap's surface (roughly an ellipsoid).
                let rr = r * 1.2 * (1.0 - h * h).sqrt().max(0.25);
                s.push(painted(
                    sphere(r * 0.09 + unit(seed, i + 60) * r * 0.05),
                    p(cx + a.cos() * rr, y + h * r * 0.95, cz + a.sin() * rr),
                    UP,
                    ENAMEL,
                ));
            }
        }
        // Teapot: a lid with a knob.
        2 => {
            s.push(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [r * 1.05, 0.0],
                        [r * 0.95, r * 0.3],
                        [r * 0.6, r * 0.5],
                        [r * 0.2, r * 0.56],
                        [0.0, r * 0.56],
                    ],
                    48,
                ),
                p(cx, y, cz),
                UP,
                lk.roof,
            ));
            s.push(painted(
                sphere(r * 0.14),
                p(cx, y + r * 0.62, cz),
                UP,
                lk.trim,
            ));
            s.push(painted(
                torus(r * 1.03, r * 0.04),
                p(cx, y + r * 0.02, cz),
                UP,
                lk.trim,
            ));
        }
        // Wizard tower: a tall crooked cone with a star.
        3 => {
            let h = r * 2.4;
            s.push(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [r * 1.1, 0.0],
                        [r * 0.7, h * 0.3],
                        [r * 0.35, h * 0.65],
                        [r * 0.1, h * 0.95],
                        [0.0, h],
                    ],
                    40,
                ),
                p(cx, y, cz),
                [0.0, 0.0, 6.0],
                lk.roof,
            ));
            s.push(painted(
                torus(r * 1.0, r * 0.05),
                p(cx, y + r * 0.1, cz),
                UP,
                rgb(250, 210, 60),
            ));
            s.push(painted(
                sphere(r * 0.12),
                p(cx - h * 0.1, y + h * 0.99, cz),
                UP,
                rgb(250, 210, 60),
            ));
        }
        // Candy cottage: a gable roof of two slabs with icing on the eaves, a chimney and a
        // spiral of smoke rings.
        _ => {
            let pitch: f32 = 35.0;
            let run = d / 2.0 + 3.0;
            let slab = run / pitch.to_radians().cos();
            let rise = run * pitch.to_radians().tan();
            for sz in [-1.0f32, 1.0] {
                s.push(painted(
                    rbox([w + 4.0, 1.6, slab], 0.6),
                    p(cx, y + rise / 2.0 - 1.0, cz + sz * run / 2.0),
                    [sz * pitch, 0.0, 0.0],
                    lk.roof,
                ));
                // Icing dripping along the eaves.
                for k in 0..((w / 4.0) as usize) {
                    let x = 2.0 + k as f32 * 4.0;
                    s.push(painted(
                        sphere(1.1),
                        p(x, y - 1.6, cz + sz * (run - 0.5)),
                        UP,
                        ENAMEL,
                    ));
                }
            }
            // Gable ends: triangles filling the space under the roof (left side only, the
            // right stays open like the walls).
            let tri = [[-d / 2.0, 0.0], [d / 2.0, 0.0], [0.0, rise - 1.0]];
            s.push(painted(
                extrude(tri.iter().map(|q| [-q[1], q[0]]).collect(), vec![], WALL),
                p(WALL / 2.0, y, cz),
                [0.0, 0.0, -90.0],
                lk.walls,
            ));
            s.push(painted(
                rbox([w + 4.0, 1.2, 1.2], 0.5),
                p(cx, y + rise - 0.6, cz),
                UP,
                ENAMEL,
            ));
            s.push(painted(
                bx([4.0, rise * 0.8, 4.0]),
                p(cx + w * 0.25, y + rise * 0.7, cz - d * 0.2),
                UP,
                rgb(240, 120, 150),
            ));
            for k in 0..4 {
                s.push(painted(
                    torus(1.6 + k as f32 * 0.5, 0.35),
                    p(
                        cx + w * 0.25,
                        y + rise * 1.15 + k as f32 * 1.2,
                        cz - d * 0.2,
                    ),
                    UP,
                    ENAMEL,
                ));
            }
        }
    }
    s
}

/// The house's crazy extras on the outside, standing beside it.
fn extras(style: usize, w: f32, d: f32, height: f32, lk: &Look) -> Vec<SubShape> {
    let mut s = Vec::new();
    match style % STYLES.len() {
        2 => {
            // A giant spout on the right and a handle on the left.
            let spout = bezier(
                Vec3::new(w, height * 0.3, -d * 0.5),
                Vec3::new(w + 14.0, height * 0.35, -d * 0.5),
                Vec3::new(w + 12.0, height * 0.9, -d * 0.5),
                Vec3::new(w + 20.0, height * 1.05, -d * 0.5),
                16,
            );
            s.push(painted(tube(&spout, 3.2, 20), UP, UP, lk.roof));
            let handle = bezier(
                Vec3::new(0.0, height * 0.8, -d * 0.5),
                Vec3::new(-16.0, height * 0.9, -d * 0.5),
                Vec3::new(-16.0, height * 0.2, -d * 0.5),
                Vec3::new(0.0, height * 0.25, -d * 0.5),
                16,
            );
            s.push(painted(tube(&handle, 2.4, 16), UP, UP, lk.roof));
        }
        1 => {
            // Toadstools in the garden.
            for (x, z, r) in [(-8.0, 8.0, 3.0), (-5.0, 16.0, 2.0), (w + 6.0, 10.0, 2.5)] {
                s.push(painted(
                    cyl(r * 0.35, r * 1.4),
                    p(x, r * 0.7, z),
                    UP,
                    ENAMEL,
                ));
                s.push(painted(
                    lathe(
                        &[[0.0, 0.0], [r, 0.0], [r * 0.7, r * 0.5], [0.0, r * 0.7]],
                        24,
                    ),
                    p(x, r * 1.3, z),
                    UP,
                    lk.roof,
                ));
            }
        }
        3 => {
            // A crescent moon on a pole.
            s.push(painted(
                cyl(0.6, height + 8.0),
                p(-6.0, (height + 8.0) / 2.0, 6.0),
                UP,
                lk.trim,
            ));
            s.push(painted(
                torus(4.0, 1.0),
                p(-6.0, height + 12.0, 6.0),
                ALONG_Z,
                rgb(250, 210, 60),
            ));
        }
        _ => {
            // Giant lollipops.
            // Behind the house's corners, so they never block the view into the rooms.
            for (x, z, c) in [
                (-7.0, -d * 0.6, rgb(240, 80, 120)),
                (w + 7.0, -d + 4.0, rgb(120, 200, 240)),
            ] {
                s.push(painted(cyl(0.6, 18.0), p(x, 9.0, z), UP, ENAMEL));
                s.push(painted(cyl(5.0, 1.4), p(x, 20.0, z), ALONG_Z, c));
                s.push(painted(
                    torus(3.0, 0.5),
                    p(x, 20.0, z + 0.8),
                    ALONG_Z,
                    ENAMEL,
                ));
            }
        }
    }
    s
}

/// The direction (yaw about Y, radians) the object of item `i` faces in its room.
pub fn item_facing(i: usize) -> f32 {
    slot(i).1.to_radians()
}

/// Which floor item `i` is on (0 = ground).
pub fn item_floor(i: usize) -> usize {
    room_cell(i / ITEMS_PER_ROOM).0
}

/// Most objects a house holds up to and including floor `f`: a walk drops the floors above
/// the one it is on, so nothing hangs over the room being looked into.
pub fn items_through_floor(f: usize) -> usize {
    (f + 1) * ROOMS_PER_FLOOR * ITEMS_PER_ROOM
}

/// A camera angle (yaw, pitch in radians) that sees item `i` with the roof off and no
/// floor above. The camera looks in through the room's open front, along a diagonal that
/// passes between the two objects standing by the side walls (seen from the side, one side
/// object hides the other; seen straight on, they hide the back-wall objects). Back rooms,
/// walled in by the rooms in front, are looked down into from high above.
pub fn item_view(i: usize) -> (f32, f32) {
    let yaw = match i % ITEMS_PER_ROOM {
        0 => 0.45,
        1 => -0.45,
        2 => 0.6,
        _ => -0.6,
    };
    let (_, _, row) = room_cell(i / ITEMS_PER_ROOM);
    (yaw, if row == 0 { 0.5 } else { 1.15 })
}

// ---------------------------------------------------------------------------------------
// The floor plan, for walking through the palace on foot

/// A box on the floor (x and z ranges) that blocks the way: a wall, or a low divider
/// beside a doorway.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

/// Where an object stands, to walk round it and up to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stand {
    pub house: usize,
    pub item: usize,
    /// Centre on the floor (x, z).
    pub at: [f32; 2],
}

/// One floor of one house: its rooms (x and z ranges), what blocks the way, and the
/// objects standing on it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FloorPlan {
    /// Height of the walking surface.
    pub y: f32,
    pub rooms: Vec<Block>,
    pub blocks: Vec<Block>,
    pub stands: Vec<Stand>,
}

/// One house as walked: its footprint and floors, ground floor first.
#[derive(Debug, Clone, PartialEq)]
pub struct HousePlan {
    /// The footprint on the ground (x and z ranges).
    pub footprint: Block,
    pub floors: Vec<FloorPlan>,
    /// A spot on the path in front of the door, facing the house.
    pub door: [f32; 2],
}

/// The palace as walked: every house, and how far the lawns go.
#[derive(Debug, Clone, PartialEq)]
pub struct PalacePlan {
    pub houses: Vec<HousePlan>,
    /// The ground one can walk on (x and z ranges).
    pub ground: Block,
}

/// Radius an object takes on the floor when walking round it. Smaller than its slot, so
/// the way between two objects by the side walls stays open.
pub const STAND_RADIUS: f32 = 5.0;
/// Eye height of the walker above the floor (1.6 m).
pub const EYE_HEIGHT: f32 = 16.0;

/// The floor plan of the scene [`palace`] builds from the same houses: same positions,
/// walls and doorways.
pub fn palace_plan(houses: &[PalaceHouse]) -> PalacePlan {
    let mut out = Vec::new();
    let mut x0 = 0.0;
    let mut deepest: f32 = ROOM;
    for (h, house) in houses.iter().enumerate() {
        let rooms = rooms_for(house.objects.len());
        let n_floors = rooms.div_ceil(ROOMS_PER_FLOOR);
        let (w, d) = footprint(rooms);
        deepest = deepest.max(d);
        let mut floors: Vec<FloorPlan> = (0..n_floors)
            .map(|f| FloorPlan {
                y: f as f32 * STOREY + SLAB,
                ..FloorPlan::default()
            })
            .collect();
        for k in 0..rooms {
            let c = room_centre(k);
            let (f, cx, cz) = room_cell(k);
            let (cxw, czw) = (x0 + c.x, c.z);
            let half = ROOM / 2.0;
            let floor = &mut floors[f];
            floor.rooms.push(Block {
                min: [cxw - half, czw - half],
                max: [cxw + half, czw + half],
            });
            // Mirrors `room_shapes`: a full wall at the back and on the left of outside
            // rooms; between two rooms, two low dividers with a doorway in the middle.
            let behind = cz == 0 && k + 2 < rooms && room_cell(k + 2).0 == f;
            let back_z = czw - half + WALL / 2.0;
            if behind {
                for sx in [-1.0, 1.0] {
                    let mid = cxw + sx * ROOM * 0.325;
                    floor.blocks.push(Block {
                        min: [mid - ROOM * 0.175, back_z - WALL / 2.0],
                        max: [mid + ROOM * 0.175, back_z + WALL / 2.0],
                    });
                }
            } else {
                floor.blocks.push(Block {
                    min: [cxw - half, back_z - WALL / 2.0],
                    max: [cxw + half, back_z + WALL / 2.0],
                });
            }
            let left_x = cxw - half + WALL / 2.0;
            if cx == 0 {
                floor.blocks.push(Block {
                    min: [left_x - WALL / 2.0, czw - half],
                    max: [left_x + WALL / 2.0, czw + half],
                });
            } else {
                for sz in [-1.0, 1.0] {
                    let mid = czw + sz * ROOM * 0.325;
                    floor.blocks.push(Block {
                        min: [left_x - WALL / 2.0, mid - ROOM * 0.175],
                        max: [left_x + WALL / 2.0, mid + ROOM * 0.175],
                    });
                }
            }
        }
        for i in 0..house.objects.len() {
            let k = i / ITEMS_PER_ROOM;
            let (f, ..) = room_cell(k);
            let pos = room_centre(k) + slot(i).0;
            floors[f].stands.push(Stand {
                house: h,
                item: i,
                at: [x0 + pos.x, pos.z],
            });
        }
        out.push(HousePlan {
            footprint: Block {
                min: [x0, -d],
                max: [x0 + w, 0.0],
            },
            floors,
            // In front of the first room, not of the divider between two rooms.
            door: [x0 + ROOM * 0.5, 19.0],
        });
        x0 += w + GAP;
    }
    let width = (x0 - GAP).max(ROOM);
    PalacePlan {
        houses: out,
        // The lawns reach 15 to the sides, 23 in front and 11 behind each house.
        ground: Block {
            min: [-14.0, -deepest - 10.0],
            max: [width + 14.0, 22.0],
        },
    }
}

/// Builds the whole palace scene. Returns the spec and, for each part, what it stands for.
/// With no houses, an empty lot with a sign is returned so the scene is never empty.
pub fn palace(houses: &[PalaceHouse]) -> (AssemblySpec, Vec<PalacePick>) {
    palace_with_roofs(houses, true)
}

/// [`palace`], optionally without roofs (a walk through the rooms looks in from above).
pub fn palace_with_roofs(houses: &[PalaceHouse], roofs: bool) -> (AssemblySpec, Vec<PalacePick>) {
    let mut parts: Vec<PartSpec> = Vec::new();
    let mut picks = Vec::new();
    let mut x0 = 0.0;
    for (h, house) in houses.iter().enumerate() {
        let lk = look(house.style);
        let seed = hash(&house.topic);
        let rooms = rooms_for(house.objects.len());
        let floors = rooms.div_ceil(ROOMS_PER_FLOOR);
        let (w, d) = footprint(rooms);
        let off = Vec3::new(x0, 0.0, 0.0);
        let shift = |shapes: Vec<SubShape>| transform(shapes, 1.0, off);
        let describe = format!(
            "The {} house: {} idea{} in {} room{}.",
            house.topic,
            house.objects.len(),
            if house.objects.len() == 1 { "" } else { "s" },
            rooms,
            if rooms == 1 { "" } else { "s" },
        );

        // Lawn, path and a sign.
        let mut lawn = vec![
            painted(
                rbox([w + 30.0, 1.0, d + 34.0], 2.0),
                p(w / 2.0, -0.5, -d / 2.0 + 6.0),
                UP,
                lk.lawn,
            ),
            painted(
                rbox([10.0, 0.3, 16.0], 0.6),
                p(w * 0.5, 0.1, 9.0),
                UP,
                rgb(215, 200, 170),
            ),
            painted(cyl(0.6, 12.0), p(-6.0, 6.0, 14.0), UP, DARK_WOOD),
            painted(
                rbox([12.0, 5.0, 0.8], 0.4),
                p(-6.0, 12.0, 14.0),
                UP,
                lk.trim,
            ),
            painted(
                rbox([10.6, 3.6, 0.9], 0.3),
                p(-6.0, 12.0, 14.05),
                UP,
                lk.roof,
            ),
        ];
        lawn.extend(extras(house.style, w, d, floors as f32 * STOREY, &lk));
        parts.push(
            PartBuilder::new(
                format!("h{h}-grounds"),
                format!("{} house", house.topic),
                &describe,
                &MAT_PAINT,
            )
            .with_all(shift(lawn))
            .explode([0.0; 3], 0, 0.0),
        );
        picks.push(PalacePick::House(h));

        for k in 0..rooms {
            let (f, ..) = room_cell(k);
            parts.push(
                PartBuilder::new(
                    format!("h{h}-room{k}"),
                    format!("{} house", house.topic),
                    &describe,
                    &MAT_PAINT,
                )
                .with_all(shift(room_shapes(k, rooms, &lk)))
                .explode([0.0, 1.0, 0.0], 1, f as f32 * 0.15),
            );
            picks.push(PalacePick::House(h));
        }

        // The roof sits on the top floor, over that floor's rooms.
        let top_rooms = rooms - (floors - 1) * ROOMS_PER_FLOOR;
        let (tw, td) = footprint(top_rooms);
        if roofs {
            parts.push(
                PartBuilder::new(
                    format!("h{h}-roof"),
                    format!("{} house", house.topic),
                    &describe,
                    &MAT_PAINT,
                )
                .with_all(shift(roof_shapes(
                    house.style,
                    tw,
                    td,
                    floors as f32 * STOREY,
                    &lk,
                    seed,
                )))
                .explode([0.0, 1.0, 0.0], 0, 0.25 + floors as f32 * 0.15),
            );
            picks.push(PalacePick::House(h));
        }

        for (i, o) in house.objects.iter().enumerate() {
            let k = i / ITEMS_PER_ROOM;
            let (f, ..) = room_cell(k);
            let (offset, yaw) = slot(i);
            let pos = off + room_centre(k) + offset + Vec3::new(0.0, SLAB, 0.0);
            let mut part =
                PartBuilder::new(format!("h{h}-item{i}"), o.title.clone(), "", &MAT_PAINT)
                    .with_all(object_shapes(o))
                    .placed(pos.to_array(), [0.0, yaw, 0.0])
                    .explode([0.0, 1.0, 0.0], 1, f as f32 * 0.15);
            part.material = object_material(o);
            parts.push(part);
            picks.push(PalacePick::Item { house: h, item: i });
        }
        x0 += w + GAP;
    }
    if parts.is_empty() {
        parts.push(
            PartBuilder::new(
                "empty-lot",
                "Empty lot",
                "Your first house will be built here.",
                &MAT_PAINT,
            )
            .with_all(vec![
                painted(
                    rbox([60.0, 1.0, 60.0], 2.0),
                    p(0.0, -0.5, 0.0),
                    UP,
                    rgb(120, 180, 90),
                ),
                painted(cyl(0.6, 12.0), p(0.0, 6.0, 0.0), UP, DARK_WOOD),
                painted(rbox([12.0, 5.0, 0.8], 0.4), p(0.0, 12.0, 0.0), UP, ENAMEL),
            ])
            .explode([0.0; 3], 0, 0.0),
        );
        picks.push(PalacePick::House(usize::MAX));
    }
    (
        AssemblySpec {
            name: "Memory palace".into(),
            parts,
            mechanism: None,
        },
        picks,
    )
}

/// A sample palace for renders and the empty-state preview: every furniture piece, covering
/// and thing on top appears at least once, across four houses of different sizes.
pub fn demo_houses() -> Vec<PalaceHouse> {
    let topics = [
        ("Physics", 17),
        ("Biology", 6),
        ("History", 3),
        ("Music", 1),
    ];
    let mut n = 0;
    topics
        .iter()
        .enumerate()
        .map(|(h, (topic, count))| PalaceHouse {
            topic: topic.to_string(),
            style: h,
            objects: (0..*count)
                .map(|_| {
                    let o = PalaceObject {
                        title: format!("Idea {n}"),
                        base: BASES[n % BASES.len()].into(),
                        covering: Some(COVERINGS[n % COVERINGS.len()].into()),
                        on_top: Some(TOPPERS[n % TOPPERS.len()].into()),
                    };
                    n += 1;
                    o
                })
                .collect(),
        })
        .collect()
}

const MAT_PAINT: super::Mat = super::Mat {
    color: [0.8, 0.8, 0.8],
    metallic: 0.0,
    roughness: 0.55,
    finish: Finish::Smooth,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;

    fn object(title: &str, base: &str, covering: &str, on_top: &str) -> PalaceObject {
        PalaceObject {
            title: title.into(),
            base: base.into(),
            covering: Some(covering.into()),
            on_top: Some(on_top.into()),
        }
    }

    #[test]
    fn names_are_forgiving() {
        assert_eq!(
            lookup(BASES, "Grandfather-Clock"),
            Some("grandfather clock")
        );
        assert_eq!(lookup(TOPPERS, "radios"), Some("radio"));
        assert_eq!(lookup(TOPPERS, "a big rubber duck"), Some("rubber duck"));
        assert_eq!(lookup(COVERINGS, "melted chocolate"), Some("chocolate"));
        assert_eq!(lookup(BASES, "spaceship"), None);
    }

    #[test]
    fn every_combination_builds_and_fits_its_slot() {
        for (i, b) in BASES.iter().enumerate() {
            for (j, c) in COVERINGS.iter().enumerate() {
                let t = TOPPERS[(i + j) % TOPPERS.len()];
                let shapes = object_shapes(&object("x", b, c, t));
                assert!(!shapes.is_empty());
                let spec = AssemblySpec {
                    name: "t".into(),
                    parts: vec![PartBuilder::new("o", "o", "", &MAT_PAINT)
                        .with_all(shapes)
                        .explode([0.0; 3], 0, 0.0)],
                    mechanism: None,
                };
                spec.validate()
                    .unwrap_or_else(|e| panic!("{b}/{c}/{t}: {e}"));
                let bb = Scene::from_spec(&spec).bounds();
                let size = bb.max - bb.min;
                assert!(
                    size.x <= SLOT + 6.0 && size.z <= SLOT + 6.0,
                    "{b}/{c}/{t} too wide: {size}"
                );
                assert!(
                    bb.min.y > -0.5,
                    "{b}/{c}/{t} goes through the floor: {}",
                    bb.min.y
                );
            }
        }
        // Every topper builds too.
        for t in TOPPERS {
            assert!(!object_shapes(&object("x", "table", "honey", t)).is_empty());
        }
    }

    #[test]
    fn houses_grow_rooms_then_floors() {
        assert_eq!(rooms_for(0), 1);
        assert_eq!(rooms_for(4), 1);
        assert_eq!(rooms_for(5), 2);
        assert_eq!(rooms_for(17), 5);
        assert_eq!(room_cell(4), (1, 0, 0), "the fifth room starts a new floor");
        assert_eq!((item_floor(15), item_floor(16)), (0, 1));
        assert_eq!(items_through_floor(0), 16);
        assert!(
            item_view(12).1 > item_view(0).1,
            "back rooms are seen from above"
        );
        let objects: Vec<PalaceObject> = (0..17)
            .map(|i| {
                object(
                    &format!("idea {i}"),
                    BASES[i % BASES.len()],
                    "honey",
                    "apple",
                )
            })
            .collect();
        let (spec, picks) = palace(&[
            PalaceHouse {
                topic: "Physics".into(),
                style: 0,
                objects: objects.clone(),
            },
            PalaceHouse {
                topic: "Biology".into(),
                style: 1,
                objects: objects[..3].to_vec(),
            },
        ]);
        spec.validate().unwrap();
        assert_eq!(spec.parts.len(), picks.len());
        let items = picks
            .iter()
            .filter(|p| matches!(p, PalacePick::Item { .. }))
            .count();
        assert_eq!(items, 20);
        assert!(picks.contains(&PalacePick::Item { house: 1, item: 2 }));
        // The second house stands to the right of the first.
        let scene = Scene::from_spec(&spec);
        let first_item_of = |h: usize| {
            picks
                .iter()
                .position(|p| *p == PalacePick::Item { house: h, item: 0 })
                .unwrap()
        };
        assert!(
            scene.parts[first_item_of(1)].rest.w_axis.x
                > scene.parts[first_item_of(0)].rest.w_axis.x + ROOM
        );
        // An item on the second floor sits a storey up.
        let upstairs = picks
            .iter()
            .position(|p| *p == PalacePick::Item { house: 0, item: 16 })
            .unwrap();
        assert!(scene.parts[upstairs].rest.w_axis.y >= STOREY);
    }

    #[test]
    fn demo_palace_keeps_its_detail() {
        let (spec, picks) = palace(&demo_houses());
        spec.validate().unwrap();
        let scene = Scene::from_spec(&spec);
        // Four houses, 27 objects; every object a few thousand triangles.
        assert_eq!(
            picks
                .iter()
                .filter(|p| matches!(p, PalacePick::Item { .. }))
                .count(),
            27
        );
        assert!(
            scene.triangle_count() > 150_000,
            "{} triangles",
            scene.triangle_count()
        );
        let one = Scene::from_spec(&palace(&demo_houses()[3..]).0);
        assert!(one.triangle_count() > 8_000, "{}", one.triangle_count());
    }

    #[test]
    fn walks_can_leave_the_roofs_off() {
        let houses = demo_houses();
        let (with, picks_with) = palace(&houses[..1]);
        let (without, picks_without) = palace_with_roofs(&houses[..1], false);
        assert_eq!(with.parts.len(), without.parts.len() + 1);
        assert!(!without.parts.iter().any(|p| p.id.ends_with("roof")));
        let items = |p: &[PalacePick]| {
            p.iter()
                .filter(|p| matches!(p, PalacePick::Item { .. }))
                .count()
        };
        assert_eq!(items(&picks_with), items(&picks_without));
        assert_eq!(item_facing(0), 0.0);
        assert!(item_facing(2) > 1.0 && item_facing(3) < -1.0);
    }

    #[test]
    fn an_empty_palace_is_still_a_scene() {
        let (spec, picks) = palace(&[]);
        spec.validate().unwrap();
        assert_eq!(picks.len(), 1);
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;

    fn house(n: usize) -> PalaceHouse {
        PalaceHouse {
            topic: "T".into(),
            style: 0,
            objects: (0..n)
                .map(|i| PalaceObject {
                    title: format!("o{i}"),
                    base: "bed".into(),
                    covering: None,
                    on_top: None,
                })
                .collect(),
        }
    }

    #[test]
    fn the_plan_follows_the_houses() {
        // 17 objects: five rooms, so a second floor with one room; then a one-room house.
        let plan = palace_plan(&[house(17), house(2)]);
        assert_eq!(plan.houses.len(), 2);
        let big = &plan.houses[0];
        assert_eq!(big.floors.len(), 2);
        assert_eq!(big.floors[0].rooms.len(), 4);
        assert_eq!(big.floors[1].rooms.len(), 1);
        assert_eq!(big.floors[0].stands.len(), 16);
        assert_eq!(big.floors[1].stands[0].item, 16);
        assert!((big.floors[1].y - (STOREY + SLAB)).abs() < 1e-4);
        // The second house starts after the first one's two rooms and the gap.
        assert_eq!(plan.houses[1].footprint.min[0], 2.0 * ROOM + GAP);
        // Each object's stand is where the scene puts its part.
        let (spec, picks) = palace(&[house(17), house(2)]);
        for floor in plan.houses.iter().flat_map(|h| &h.floors) {
            for s in &floor.stands {
                let part = picks
                    .iter()
                    .position(|p| {
                        *p == PalacePick::Item {
                            house: s.house,
                            item: s.item,
                        }
                    })
                    .unwrap();
                let at = spec.parts[part].position;
                assert!((at[0] - s.at[0]).abs() < 1e-3 && (at[2] - s.at[1]).abs() < 1e-3);
                assert!((at[1] - floor.y).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn rooms_side_by_side_share_a_doorway() {
        let plan = palace_plan(&[house(8)]);
        let floor = &plan.houses[0].floors[0];
        // The right room's left side: two dividers, with the middle open.
        let dividers: Vec<&Block> = floor
            .blocks
            .iter()
            .filter(|b| (b.min[0] - ROOM).abs() < 1.0 && b.max[0] - b.min[0] < 2.0)
            .collect();
        assert_eq!(dividers.len(), 2);
        let mid = -ROOM / 2.0;
        assert!(dividers
            .iter()
            .all(|b| b.max[1] < mid - 5.0 || b.min[1] > mid + 5.0));
    }
}
