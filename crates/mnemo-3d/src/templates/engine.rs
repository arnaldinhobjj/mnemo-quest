//! Four-cylinder DOHC petrol engine, modelled on a Honda K20-class 2.0 litre inline-four.
//!
//! References: museum photos of a GM Family II 2.0 L inline-four (Wikimedia Commons), DOHC
//! valvetrain and crankshaft renders (Wikimedia Commons), a sectioned piston and rod, and the
//! K20's published dimensions: 86 mm bore, 86 mm stroke (1998 cc), 139 mm connecting rods,
//! 212 mm deck height, 16 valves at a 35° included angle, firing order 1-3-4-2, a chain to two
//! overhead camshafts, an 8000 rpm redline.
//!
//! Units are centimetres. Axes: X = crankshaft axis (timing end at -X, flywheel at +X),
//! Y = up with the crankshaft centre at 0, Z = intake side (+Z) / exhaust side (-Z).
//!
//! # How it works (what the model shows when it runs)
//!
//! Each cylinder repeats four strokes every two crank turns (720°). Counting crank degrees
//! from the moment a cylinder fires (piston at the top, both valves shut):
//! - **Power** 0–180°: the spark lights the compressed fuel and air; the hot gas pushes the
//!   piston down, and the connecting rod turns the crankshaft.
//! - **Exhaust** 180–360°: the exhaust valves open and the rising piston pushes the burnt gas
//!   out into the header.
//! - **Intake** 360–540°: the intake valves open and the falling piston draws in fresh air,
//!   with fuel sprayed in by the injector.
//! - **Compression** 540–720°: both valves shut and the rising piston squeezes the mixture to
//!   about a tenth of its volume, ready for the next spark.
//!
//! The cylinders fire in the order 1-3-4-2, one every 180°, so there is always one cylinder
//! on its power stroke. Pistons 1 and 4 move together, as do 2 and 3. The camshafts turn at
//! half crank speed (their sprockets have twice the teeth of the crank sprocket), so each
//! valve opens once per cycle.
//!
//! # Layout and clearances (all derived from the constants below)
//! - Crank: 5 main journals at `MAIN_X`, throws at 0° (cylinders 1, 4) and 180° (2, 3),
//!   counterweights sweep a 5.8 radius; piston skirts stop 0.9 above them at bottom dead
//!   centre; rod bolts sweep 7.6, inside the crankcase walls at 9.7.
//! - Block: cylinder section from y 9.5 to the deck (21.2) with siamesed bores, crankcase
//!   walls down to the pan rail at -6.5, bulkheads and caps at each main.
//! - Head: deck slab with combustion chambers, solid port section to the tappet deck at 31.5,
//!   then the open cam box to the cam centreline (~36.0) where the cam caps bolt on.
//! - Front (-X): timing chain at x -21.35, timing cover to -23.0, accessory belt at -24.9.
//! - Rear (+X): flywheel from 21.35, starter on the exhaust side below the crank.
//! - Intake (+Z): flange 7.8–8.7, runners curve out and up into a plenum at z 17.5.
//! - Exhaust (-Z): flange, four primaries sweeping down into a 4-into-1 collector at z -15.5.

// Cylinders are numbered and looked up by index throughout (CYL_X, FIRE_DEG, crank(c)…),
// which reads closer to the engine than zipped iterators would.
#![allow(clippy::needless_range_loop)]

use glam::{Mat3, Vec2, Vec3};

use super::*;
use crate::spec::{Crank, GlowFill, Mechanism, Motion};

// ---------------------------------------------------------------------------------------------
// Dimensions
// ---------------------------------------------------------------------------------------------

const BORE_R: f32 = 4.3;
const CRANK_R: f32 = 4.3;
const ROD_L: f32 = 13.9;
/// Wrist pin to piston crown.
const COMP_H: f32 = 3.0;
const DECK_Y: f32 = CRANK_R + ROD_L + COMP_H;
const PITCH: f32 = 9.4;
const CYL_X: [f32; 4] = [-1.5 * PITCH, -0.5 * PITCH, 0.5 * PITCH, 1.5 * PITCH];
const MAIN_X: [f32; 5] = [-2.0 * PITCH, -PITCH, 0.0, PITCH, 2.0 * PITCH];
/// Half the length of the block and head.
const BLOCK_X: f32 = 19.8;
const PAN_RAIL_Y: f32 = -6.5;
const CYL_SECTION_Y: f32 = 9.5;

const MAIN_R: f32 = 2.75;
const PIN_R: f32 = 2.2;
const PIN_HALF: f32 = 1.15;
const WEB_T: f32 = 2.0;
const WEB_R: f32 = 5.8;
const SKIRT: f32 = 2.9;
// At bottom dead centre the piston skirt must clear the counterweights' sweep.
const _: () = assert!(ROD_L - CRANK_R - SKIRT > WEB_R + 0.5);

const GASKET_T: f32 = 0.15;
const HEAD_Y: f32 = DECK_Y + GASKET_T;
const CHAMBER_TOP: f32 = 23.3;
const SEAT_Y: f32 = 23.1;
const SEAT_Z: f32 = 1.75;
const VALVE_DX: f32 = 1.75;
const VALVE_TILT: f32 = 17.5;
const VALVE_LEN: f32 = 10.4;
/// Along the valve axis from the seat: top of the bucket tappet.
const BUCKET_TOP: f32 = 11.8;
const SPRING_BASE: f32 = 6.0;
const SPRING_LEN: f32 = 3.6;
const CAM_BASE_R: f32 = 1.7;
const LIFT: f32 = 1.0;
const TAPPET_DECK_Y: f32 = 31.5;
/// Roof of the combustion chamber, where the combustion glow is pinned.
const FLAME_TOP: f32 = 23.15;
const HEAD_HALF_Z: f32 = 7.8;
/// Cam journal positions (between cylinders and at the ends).
const CAM_J: [f32; 5] = [-18.3, -PITCH, 0.0, PITCH, 18.3];

const TIMING_X: f32 = -21.35;
const ACC_X: f32 = -24.9;
const CRANK_PULLEY_R: f32 = 4.0;
const PUMP: Vec2 = Vec2::new(7.0, 13.0);
const PUMP_R: f32 = 3.0;
const ALT: Vec2 = Vec2::new(-13.8, 19.0);
const ALT_R: f32 = 2.4;
const FLYWHEEL_X: f32 = 21.35;
const RING_GEAR_R: f32 = 13.5;

const PLENUM: Vec2 = Vec2::new(17.5, 33.5);
const PLENUM_R: f32 = 4.1;
const INTAKE_PORT_Y: f32 = 27.6;
const EXHAUST_PORT_Y: f32 = 27.0;

/// Crank angle at which each cylinder fires: order 1-3-4-2, one every 180°.
const FIRE_DEG: [f32; 4] = [0.0, 540.0, 180.0, 360.0];
/// Crank degrees after firing at which the valves are fully open.
const INTAKE_PEAK: f32 = 470.0;
const EXHAUST_PEAK: f32 = 250.0;
const VALVE_DURATION: f32 = 240.0;

const ALONG_Z: [f32; 3] = [90.0, 0.0, 0.0];
const POLISHED: [f32; 3] = [0.78, 0.79, 0.8];
const BRONZE: [f32; 3] = [0.72, 0.55, 0.32];
const ZINC: [f32; 3] = [0.72, 0.7, 0.62];
const BLACK: [f32; 3] = [0.05, 0.05, 0.055];
const RUBBER_C: [f32; 3] = [0.04, 0.04, 0.045];

const CAST_IRON: Mat = Mat {
    color: [0.34, 0.35, 0.37],
    metallic: 0.6,
    roughness: 0.55,
    finish: Finish::Cast,
};
const SPRING_STEEL: Mat = Mat {
    color: [0.34, 0.44, 0.6],
    metallic: 0.9,
    roughness: 0.3,
    finish: Finish::Smooth,
};
const FLAME: Mat = Mat {
    color: [1.0, 0.6, 0.2],
    metallic: 0.0,
    roughness: 1.0,
    finish: Finish::Smooth,
};

// ---------------------------------------------------------------------------------------------
// Geometry of the moving parts
// ---------------------------------------------------------------------------------------------

/// Valve axis from the seat towards the cam: tilted out to the intake (+1) or exhaust (-1).
fn valve_dir(side: f32) -> Vec3 {
    let a = VALVE_TILT.to_radians();
    Vec3::new(0.0, a.cos(), side * a.sin())
}

/// Midpoint between a cylinder's two valve seats on one side.
fn seat(cyl: usize, side: f32) -> Vec3 {
    Vec3::new(CYL_X[cyl], SEAT_Y, side * SEAT_Z)
}

/// Camshaft centre on one side (x = 0).
fn cam_centre(side: f32) -> Vec3 {
    Vec3::new(0.0, SEAT_Y, side * SEAT_Z) + valve_dir(side) * (BUCKET_TOP + CAM_BASE_R)
}

/// Angle of a cylinder's crank throw at crank angle 0 (0 = pin at the top).
fn throw_deg(cyl: usize) -> f32 {
    (-FIRE_DEG[cyl]).rem_euclid(360.0)
}

fn crank(cyl: usize) -> Crank {
    Crank {
        axis: [1.0, 0.0, 0.0],
        centre: [CYL_X[cyl], 0.0, 0.0],
        slide: [0.0, 1.0, 0.0],
        radius: CRANK_R,
        rod_length: ROD_L,
        phase_deg: throw_deg(cyl),
    }
}

/// Crank pin centre in (z, y) at crank angle 0.
fn pin_zy(cyl: usize) -> Vec2 {
    let a = throw_deg(cyl).to_radians();
    Vec2::new(a.sin(), a.cos()) * CRANK_R
}

/// Wrist pin height at crank angle 0.
fn wrist_y(cyl: usize) -> f32 {
    let a = throw_deg(cyl).to_radians();
    CRANK_R * a.cos() + (ROD_L * ROD_L - (CRANK_R * a.sin()).powi(2)).sqrt()
}

/// Crank angle at which a cylinder's intake (+1) or exhaust (-1) valves are fully open.
fn peak_deg(cyl: usize, side: f32) -> f32 {
    FIRE_DEG[cyl]
        + if side > 0.0 {
            INTAKE_PEAK
        } else {
            EXHAUST_PEAK
        }
}

/// Direction of a cam lobe's nose at crank angle 0, so that after the cam has turned half
/// of `peak_deg` it points straight down the valve axis at the bucket.
fn lobe_dir(cyl: usize, side: f32) -> Vec3 {
    Mat3::from_rotation_x((-0.5 * peak_deg(cyl, side)).to_radians()) * -valve_dir(side)
}

// ---------------------------------------------------------------------------------------------
// Shape helpers
// ---------------------------------------------------------------------------------------------

/// Prism along X from `x0` to `x1`, outline and holes given as (z, y).
fn ex_x(outline: &[Vec2], holes: &[Vec<Vec2>], x0: f32, x1: f32) -> SubShape {
    at(
        extrude(
            ring_zy(outline),
            holes.iter().map(|h| ring_zy(h)).collect(),
            (x1 - x0).abs(),
        ),
        [(x0 + x1) * 0.5, 0.0, 0.0],
        ALONG_X,
    )
}

/// Prism along Y from `y0` to `y1`, outline and holes given as (x, z).
fn ex_y(outline: &[Vec2], holes: &[Vec<Vec2>], y0: f32, y1: f32) -> SubShape {
    at(
        extrude(
            ring_xz(outline),
            holes.iter().map(|h| ring_xz(h)).collect(),
            (y1 - y0).abs(),
        ),
        [0.0, (y0 + y1) * 0.5, 0.0],
        NO_ROT,
    )
}

/// Prism along Z from `z0` to `z1`, outline and holes given as (x, y).
fn ex_z(outline: &[Vec2], holes: &[Vec<Vec2>], z0: f32, z1: f32) -> SubShape {
    let flip = |pts: &[Vec2]| -> Vec<[f32; 2]> { pts.iter().map(|p| [p.x, -p.y]).collect() };
    at(
        extrude(
            flip(outline),
            holes.iter().map(|h| flip(h)).collect(),
            (z1 - z0).abs(),
        ),
        [0.0, 0.0, (z0 + z1) * 0.5],
        ALONG_Z,
    )
}

/// Cylinder along X from `x0` to `x1`, centred on (y, z).
fn rod_x(r: f32, x0: f32, x1: f32, y: f32, z: f32) -> SubShape {
    at(cyl(r, (x1 - x0).abs()), [(x0 + x1) * 0.5, y, z], ALONG_X)
}

/// Lathe whose axis runs along +X from `origin` (profile heights become x offsets).
fn lathe_x(profile: &[[f32; 2]], origin: Vec3) -> SubShape {
    at(lathe(profile, 48), origin.to_array(), ALONG_X)
}

/// Lathe whose axis runs along +Y from `origin`.
fn lathe_y(profile: &[[f32; 2]], origin: Vec3) -> SubShape {
    at(lathe(profile, 48), origin.to_array(), NO_ROT)
}

/// Closed ring profile for a lathe (a washer or sleeve), heights `h0..h1`.
fn ring(r_in: f32, r_out: f32, h0: f32, h1: f32) -> Vec<[f32; 2]> {
    vec![[r_in, h1], [r_in, h0], [r_out, h0], [r_out, h1], [r_in, h1]]
}

fn circle(r: f32, c: Vec2, n: u32) -> Vec<Vec2> {
    circle_outline(r, n, c)
}

/// Points on an arc around `c` from `a0` to `a1` degrees (0° = +first axis, 90° = +second).
fn arc(c: Vec2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Vec2> {
    (0..=n)
        .map(|i| {
            let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
            c + Vec2::new(a.cos(), a.sin()) * r
        })
        .collect()
}

/// Convex outline around several circles (a belt, a chain, a cover).
fn hull_of(circles: &[(Vec2, f32)]) -> Vec<Vec2> {
    let pts: Vec<Vec2> = circles
        .iter()
        .flat_map(|(c, r)| circle(*r, *c, 48))
        .collect();
    convex_hull(&pts)
}

/// A tube along a world-space path.
fn tube_at(path: &[Vec3], r: f32, sides: u32) -> SubShape {
    at(tube(path, r, sides), [0.0; 3], NO_ROT)
}

/// Rounded rectangle centred on `c`.
fn rrect(w: f32, d: f32, r: f32, c: Vec2) -> Vec<Vec2> {
    rounded_rect(w, d, r, 6)
        .into_iter()
        .map(|p| p + c)
        .collect()
}

/// A hex bolt head with its washer, standing on `pos` and pointing along `rot`'s local +Y.
fn bolt(pos: Vec3, rot: [f32; 3], r: f32) -> [SubShape; 2] {
    let m = Mat3::from_euler(
        glam::EulerRot::XYZ,
        rot[0].to_radians(),
        rot[1].to_radians(),
        rot[2].to_radians(),
    );
    let place = |offset: f32| (pos + m * Vec3::new(0.0, offset, 0.0)).to_array();
    [
        painted(cyl(r * 1.4, 0.12), place(0.06), rot, ZINC),
        painted(hex(r, r * 0.85), place(0.12), rot, BOLT_TINT),
    ]
}

const UP: [f32; 3] = [0.0, 0.0, 0.0];
const DOWN: [f32; 3] = [180.0, 0.0, 0.0];
const TO_PLUS_Z: [f32; 3] = [90.0, 0.0, 0.0];
const TO_MINUS_Z: [f32; 3] = [-90.0, 0.0, 0.0];
const TO_MINUS_X: [f32; 3] = [0.0, 0.0, 90.0];
const TO_PLUS_X: [f32; 3] = [0.0, 0.0, -90.0];

/// Helical coil spring along +Y from `y0`, `turns` turns.
fn helix(r: f32, y0: f32, length: f32, turns: f32) -> Vec<Vec3> {
    let steps = (turns * 20.0) as usize;
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = t * turns * std::f32::consts::TAU;
            Vec3::new(a.cos() * r, y0 + t * length, a.sin() * r)
        })
        .collect()
}

/// A cast part's outline in the XZ plane: siamesed barrels bulging between thinner waists.
fn barrel_outline(bulge: f32, waist: f32, half_len: f32) -> Vec<Vec2> {
    let half = |x: f32| {
        CYL_X
            .iter()
            .map(|&c| (bulge * bulge - (x - c) * (x - c)).max(0.0).sqrt())
            .fold(waist, f32::max)
    };
    let n = 120;
    let xs: Vec<f32> = (0..=n)
        .map(|k| -half_len + 2.0 * half_len * k as f32 / n as f32)
        .collect();
    let mut pts: Vec<Vec2> = xs.iter().map(|&x| Vec2::new(x, half(x))).collect();
    pts.extend(xs.iter().rev().map(|&x| Vec2::new(x, -half(x))));
    pts
}

// ---------------------------------------------------------------------------------------------
// The engine
// ---------------------------------------------------------------------------------------------

pub fn engine_demo() -> AssemblySpec {
    let mut parts = vec![block(), main_caps(), crankshaft()];
    for c in 0..4 {
        parts.push(piston(c));
        parts.push(connecting_rod(c));
    }
    parts.push(head_gasket());
    parts.push(cylinder_head());
    for c in 0..4 {
        for side in [1.0, -1.0] {
            parts.push(valves(c, side));
            parts.push(valve_springs(c, side));
        }
    }
    for side in [1.0, -1.0] {
        parts.push(camshaft(side));
        parts.push(cam_caps(side));
    }
    parts.push(valve_cover());
    for c in 0..4 {
        parts.push(spark_plug(c));
        parts.push(ignition_coil(c));
        parts.push(combustion(c));
    }
    parts.extend([
        timing_chain(),
        timing_cover(),
        crank_pulley(),
        accessory_belt(),
        water_pump(),
        water_pump_pulley(),
        alternator(),
        alternator_pulley(),
        flywheel(),
        starter(),
        intake_manifold(),
        throttle_body(),
        fuel_rail(),
        exhaust_header(),
        oil_pan(),
        oil_pickup(),
        oil_filter(),
        dipstick(),
        coolant_outlet(),
    ]);
    AssemblySpec {
        name: "Inline four-cylinder engine".into(),
        parts,
        mechanism: Some(Mechanism {
            cycle_deg: 720.0,
            firing_deg: FIRE_DEG.to_vec(),
            bore_mm: BORE_R * 20.0,
            stroke_mm: CRANK_R * 20.0,
            compression_ratio: 11.0,
            idle_rpm: 800.0,
            redline_rpm: 8000.0,
        }),
    }
}

fn with_motion(mut p: PartSpec, motion: Motion) -> PartSpec {
    p.motion = Some(motion);
    p
}

fn cut(mut p: PartSpec) -> PartSpec {
    p.cutaway = true;
    p
}

fn spin(axis_point: Vec3, ratio: f32) -> Motion {
    Motion::Rotate {
        axis: [1.0, 0.0, 0.0],
        pivot: axis_point.to_array(),
        ratio,
    }
}

// ---- block ------------------------------------------------------------------------------------

fn block() -> PartSpec {
    let mut b = PartBuilder::new(
        "block",
        "Cylinder block",
        "The engine's backbone, cast in iron. The four round bores are the cylinders the \
         pistons slide in; water flows through passages around them to carry heat away. Below, \
         the crankcase holds the crankshaft in five main bearings. Everything else bolts to it.",
        &CAST_IRON,
    );

    // Cylinder section with the bores, head-bolt holes and coolant passages in the deck.
    let mut holes: Vec<Vec<Vec2>> = CYL_X
        .iter()
        .map(|&x| circle(BORE_R, Vec2::new(x, 0.0), 64))
        .collect();
    for &x in &MAIN_X {
        for z in [-2.6, 2.6] {
            holes.push(circle(0.55, Vec2::new(x, z), 12));
        }
    }
    for &x in &CYL_X {
        for dx in [-2.4, 2.4] {
            for z in [-5.1, 5.1] {
                holes.push(circle(0.35, Vec2::new(x + dx, z), 10));
            }
        }
    }
    b = b.with(ex_y(
        &barrel_outline(6.4, 5.9, BLOCK_X),
        &holes,
        CYL_SECTION_Y,
        DECK_Y,
    ));

    // Crankcase side walls, sloping out from the barrels to the pan rail.
    for s in [1.0f32, -1.0] {
        let wall = [
            Vec2::new(5.4, 9.6),
            Vec2::new(6.5, 9.6),
            Vec2::new(10.5, 2.2),
            Vec2::new(10.5, PAN_RAIL_Y),
            Vec2::new(9.7, PAN_RAIL_Y),
            Vec2::new(9.7, 2.0),
        ]
        .map(|p| Vec2::new(p.x * s, p.y));
        b = b.with(ex_x(&wall, &[], -BLOCK_X, BLOCK_X));
        // Vertical ribs on the outside at each bulkhead.
        for &x in &MAIN_X[1..4] {
            let rib = [
                Vec2::new(10.5, PAN_RAIL_Y + 0.4),
                Vec2::new(11.1, PAN_RAIL_Y + 0.4),
                Vec2::new(11.1, 1.6),
                Vec2::new(10.5, 2.6),
            ]
            .map(|p| Vec2::new(p.x * s, p.y));
            b = b.with(ex_x(&rib, &[], x - 0.3, x + 0.3));
        }
        // Core plugs in the water jacket between the barrels.
        for &x in &MAIN_X[1..4] {
            b = b.with(painted(
                cyl(0.95, 0.3),
                [x, 15.0, s * 5.95],
                if s > 0.0 { TO_PLUS_Z } else { TO_MINUS_Z },
                ZINC,
            ));
        }
    }

    // End walls (with the top half of the end main bearings) and the inner bulkheads.
    let upper_wall = |half: f32, top_half: f32| -> Vec<Vec2> {
        let mut p = vec![Vec2::new(-half, 0.0)];
        p.extend(arc(Vec2::ZERO, 2.95, 180.0, 0.0, 16));
        p.extend([
            Vec2::new(half, 0.0),
            Vec2::new(half, 2.2),
            Vec2::new(top_half, 9.6),
            Vec2::new(-top_half, 9.6),
            Vec2::new(-half, 2.2),
        ]);
        p
    };
    for (x0, x1) in [(-BLOCK_X, -18.2), (18.2, BLOCK_X)] {
        b = b.with(ex_x(&upper_wall(10.5, 6.5), &[], x0, x1));
        for s in [1.0f32, -1.0] {
            let low = [
                Vec2::new(5.7, 0.0),
                Vec2::new(10.5, 0.0),
                Vec2::new(10.5, PAN_RAIL_Y),
                Vec2::new(5.7, PAN_RAIL_Y),
            ]
            .map(|p| Vec2::new(p.x * s, p.y));
            b = b.with(ex_x(&low, &[], x0, x1));
        }
    }
    for &x in &MAIN_X[1..4] {
        b = b.with(ex_x(&upper_wall(9.7, 5.4), &[], x - 1.0, x + 1.0));
    }

    // Pan rail flange.
    b = b.with(ex_y(
        &rrect(40.8, 22.8, 1.4, Vec2::ZERO),
        &[rrect(38.0, 19.4, 1.0, Vec2::ZERO)],
        PAN_RAIL_Y,
        PAN_RAIL_Y + 0.8,
    ));

    // Oil filter boss, knock sensor, oil pressure switch.
    b = b.with(at(cyl(2.9, 0.8), [4.0, -2.5, 10.9], TO_PLUS_Z));
    b = b
        .with(painted(
            cyl(0.9, 1.0),
            [0.0, 12.0, 6.4],
            TO_PLUS_Z,
            [0.12, 0.12, 0.13],
        ))
        .with(painted(
            rbox([1.2, 0.8, 1.0], 0.2),
            [0.0, 13.2, 6.6],
            NO_ROT,
            BLACK,
        ))
        .with(painted(
            hex(0.7, 0.9),
            [-9.0, 4.0, -10.4],
            TO_MINUS_Z,
            [0.6, 0.55, 0.3],
        ));
    cut(b.explode([0.0, 1.0, 0.0], 0, 0.0))
}

fn main_caps() -> PartSpec {
    let mut b = PartBuilder::new(
        "main_caps",
        "Main bearing caps",
        "Five heavy caps bolted under the block. Each one clamps a main journal of the \
         crankshaft between two bearing shells, holding it in line while letting it spin on a \
         film of oil.",
        &CAST_IRON,
    );
    let cap = |half: f32, bottom: f32| -> Vec<Vec2> {
        let mut p = vec![Vec2::new(-half, 0.0)];
        p.extend(arc(Vec2::ZERO, 2.95, 180.0, 360.0, 16));
        p.extend([
            Vec2::new(half, 0.0),
            Vec2::new(half, bottom),
            Vec2::new(-half, bottom),
        ]);
        p
    };
    for (i, &x) in MAIN_X.iter().enumerate() {
        let end = i == 0 || i == 4;
        let (half, bottom) = if end { (5.7, PAN_RAIL_Y) } else { (5.4, -3.6) };
        let (x0, x1) = match i {
            0 => (-BLOCK_X, -18.2),
            4 => (18.2, BLOCK_X),
            _ => (x - 1.0, x + 1.0),
        };
        b = b.with(ex_x(&cap(half, bottom), &[], x0, x1));
        // Bearing shells around the journal.
        b = b.with(painted(
            lathe(&ring(MAIN_R, 2.95, x0 - x, x1 - x), 40),
            [x, 0.0, 0.0],
            ALONG_X,
            BRONZE,
        ));
        for z in [-4.2, 4.2] {
            b = b.with_all(bolt(Vec3::new(x, bottom, z), DOWN, 0.55));
        }
    }
    cut(b.explode([0.0, -1.0, 0.0], 2, 0.75))
}

// ---- rotating assembly ----------------------------------------------------------------------

fn crankshaft() -> PartSpec {
    let mut b = PartBuilder::new(
        "crankshaft",
        "Crankshaft",
        "Turns the pistons' up-and-down push into rotation. Each offset crank pin carries a \
         connecting rod; pins 1 and 4 point one way and 2 and 3 the other, so the cylinders \
         can fire evenly every half turn. The heavy counterweights opposite the pins balance \
         the swinging rods so the engine runs smoothly.",
        &FORGED_STEEL,
    );
    // Main journals.
    let mut edges = vec![-BLOCK_X - 0.55];
    for &x in &CYL_X {
        edges.push(x - PIN_HALF - WEB_T);
        edges.push(x + PIN_HALF + WEB_T);
    }
    edges.push(BLOCK_X + 0.55);
    for pair in edges.chunks(2) {
        b = b.with(painted(
            cyl(MAIN_R, pair[1] - pair[0]),
            [(pair[0] + pair[1]) * 0.5, 0.0, 0.0],
            ALONG_X,
            POLISHED,
        ));
    }
    // Throws: two webs with counterweights around each crank pin.
    for c in 0..4 {
        let x = CYL_X[c];
        let pin = pin_zy(c);
        let opposite = throw_deg(c) + 180.0;
        let mut pts = circle(3.1, Vec2::ZERO, 32);
        pts.extend(circle(PIN_R + 0.9, pin, 32));
        for k in 0..=12 {
            let a = (opposite - 62.0 + 124.0 * k as f32 / 12.0).to_radians();
            pts.push(Vec2::new(a.sin(), a.cos()) * WEB_R);
        }
        let web = convex_hull(&pts);
        b = b
            .with(ex_x(&web, &[], x - PIN_HALF - WEB_T, x - PIN_HALF))
            .with(ex_x(&web, &[], x + PIN_HALF, x + PIN_HALF + WEB_T))
            .with(painted(
                cyl(PIN_R, PIN_HALF * 2.0),
                [x, pin.y, pin.x],
                ALONG_X,
                POLISHED,
            ));
        // Oil hole in the pin.
        b = b.with(painted(
            cyl(0.3, 0.05),
            [x, pin.y + pin.y.signum() * PIN_R, pin.x],
            NO_ROT,
            BLACK,
        ));
    }
    // Front snout with the timing sprocket, rear flange for the flywheel.
    b = b
        .with(rod_x(1.9, -27.0, edges[0], 0.0, 0.0))
        .with(painted(
            Shape::Gear {
                teeth: 21,
                root_radius: 2.15,
                tip_radius: 2.55,
                thickness: 0.9,
                bore_radius: 0.0,
            },
            [TIMING_X, 0.0, 0.0],
            ALONG_X,
            [0.42, 0.43, 0.45],
        ))
        .with(lathe_x(
            &[[0.0, 0.0], [4.4, 0.0], [4.4, 1.0], [0.0, 1.0]],
            Vec3::new(BLOCK_X + 0.55, 0.0, 0.0),
        ));
    for k in 0..6 {
        let a = (k as f32 * 60.0 + 30.0).to_radians();
        b = b.with(painted(
            hex(0.45, 0.5),
            [FLYWHEEL_X + 2.2, a.cos() * 3.0, a.sin() * 3.0],
            TO_PLUS_X,
            BOLT_TINT,
        ));
    }
    with_motion(b.explode([0.0, -1.0, 0.0], 3, 0.45), spin(Vec3::ZERO, 1.0))
}

fn piston(c: usize) -> PartSpec {
    let n = c + 1;
    let profile = [
        [0.0, 2.25],
        [3.55, 2.25],
        [3.62, -SKIRT],
        [4.22, -SKIRT],
        [4.25, -2.3],
        [4.27, -0.55],
        [4.27, 0.25],
        [4.02, 0.25],
        [4.02, 0.55],
        [4.27, 0.55],
        [4.27, 0.95],
        [4.02, 0.95],
        [4.02, 1.2],
        [4.27, 1.2],
        [4.27, 1.6],
        [4.02, 1.6],
        [4.02, 1.85],
        [4.27, 1.85],
        [4.27, 2.85],
        [4.12, COMP_H],
        [2.8, COMP_H + 0.03],
        [0.0, COMP_H + 0.05],
    ];
    let ring_col = [0.26, 0.26, 0.28];
    let mut b = PartBuilder::new(
        format!("piston_{n}"),
        format!("Piston {n}"),
        "A light aluminium plug that slides up and down in its cylinder. The burning gas \
         pushes down on its crown; the three rings seal the gap to the cylinder wall (two for \
         compression, one to scrape oil back down). The wrist pin through the middle links it \
         to the connecting rod.",
        &MACHINED_ALUMINIUM,
    )
    .placed([CYL_X[c], wrist_y(c), 0.0], NO_ROT)
    .with(lathe_y(&profile, Vec3::ZERO))
    .with(painted(cyl(1.05, 6.6), [0.0, 0.0, 0.0], ALONG_X, POLISHED));
    for (h0, h1) in [(0.27, 0.53), (0.97, 1.18), (1.62, 1.83)] {
        b = b.with(painted(
            lathe(&ring(4.04, 4.285, h0, h1), 56),
            [0.0, 0.0, 0.0],
            NO_ROT,
            ring_col,
        ));
    }
    for x in [-2.65, 2.65] {
        b = b.with(at(rbox([1.3, 3.0, 3.0], 0.3), [x, 0.75, 0.0], NO_ROT));
    }
    // Valve reliefs in the crown.
    for (dx, dz) in [(-1.75, 1.75), (1.75, 1.75), (-1.75, -1.75), (1.75, -1.75)] {
        b = b.with(painted(
            cyl(1.4, 0.04),
            [dx, COMP_H + 0.02, dz],
            NO_ROT,
            [0.62, 0.63, 0.65],
        ));
    }
    with_motion(
        b.explode([0.0, 1.0, 0.0], 3, 0.42),
        Motion::Piston { crank: crank(c) },
    )
}

fn connecting_rod(c: usize) -> PartSpec {
    let n = c + 1;
    let pin = pin_zy(c);
    let mut body: Vec<Vec2> = circle(3.0, Vec2::ZERO, 40);
    body.extend(circle(1.5, Vec2::new(0.0, ROD_L), 24));
    let outline = convex_hull(&body);
    let mut b = PartBuilder::new(
        format!("rod_{n}"),
        format!("Connecting rod {n}"),
        "A forged steel I-beam linking piston and crankshaft. The small end swings on the \
         wrist pin; the big end wraps the crank pin with a bolted cap and bearing shells. It \
         turns the piston's straight push into the crank's rotation.",
        &FORGED_STEEL,
    )
    .placed([CYL_X[c], pin.y, pin.x], NO_ROT)
    .with(ex_x(
        &outline,
        &[
            circle(PIN_R + 0.05, Vec2::ZERO, 40),
            circle(1.1, Vec2::new(0.0, ROD_L), 24),
        ],
        -0.4,
        0.4,
    ))
    .with(lathe_x(
        &ring(PIN_R + 0.05, 3.0, 0.0, 2.0),
        Vec3::new(-1.0, 0.0, 0.0),
    ))
    .with(lathe_x(
        &ring(1.1, 1.55, 0.0, 2.0),
        Vec3::new(-1.0, ROD_L, 0.0),
    ))
    .with(painted(
        lathe(&ring(PIN_R, PIN_R + 0.05, 0.0, 2.0), 40),
        [-1.0, 0.0, 0.0],
        ALONG_X,
        BRONZE,
    ));
    // I-beam flanges along both edges.
    for s in [-1.0f32, 1.0] {
        b = b.with(tube_at(
            &[
                Vec3::new(0.0, 2.4, s * 2.45),
                Vec3::new(0.0, ROD_L - 1.4, s * 1.25),
            ],
            0.55,
            10,
        ));
    }
    // Cap bolts with nuts.
    for z in [-2.55, 2.55] {
        b = b
            .with(painted(cyl(0.38, 3.2), [0.0, -1.2, z], NO_ROT, BOLT_TINT))
            .with(painted(hex(0.6, 0.45), [0.0, -2.8, z], DOWN, BOLT_TINT));
    }
    with_motion(
        b.explode([0.0, 1.0, 0.0], 3, 0.42),
        Motion::Rod { crank: crank(c) },
    )
}

// ---- top end -----------------------------------------------------------------------------------

fn head_gasket() -> PartSpec {
    let mut holes: Vec<Vec<Vec2>> = CYL_X
        .iter()
        .map(|&x| circle(4.4, Vec2::new(x, 0.0), 64))
        .collect();
    for &x in &MAIN_X {
        for z in [-2.6, 2.6] {
            holes.push(circle(0.6, Vec2::new(x, z), 12));
        }
    }
    let b = PartBuilder::new(
        "head_gasket",
        "Head gasket",
        "A thin layered-steel seal between block and head. It keeps the combustion pressure in \
         the cylinders and stops oil and coolant leaking between their passages.",
        &GASKET,
    )
    .with(ex_y(
        &rrect(39.6, 15.2, 1.0, Vec2::ZERO),
        &holes,
        DECK_Y,
        HEAD_Y,
    ));
    cut(b.explode([0.0, 1.0, 0.0], 2, 0.22))
}

fn cylinder_head() -> PartSpec {
    let mut b = PartBuilder::new(
        "head",
        "Cylinder head",
        "The aluminium lid on the cylinders. Each cylinder's combustion chamber is shaped into \
         its underside, with two intake and two exhaust valves and a spark plug in the middle. \
         Ports lead the air in on one side and the exhaust out on the other, and the two \
         camshafts run in bearings along the top.",
        &CAST_ALUMINIUM,
    );
    let bolts: Vec<Vec<Vec2>> = MAIN_X
        .iter()
        .flat_map(|&x| [-2.6, 2.6].map(|z| circle(0.6, Vec2::new(x, z), 12)))
        .collect();
    // Deck slab with the combustion chambers.
    let mut deck_holes: Vec<Vec<Vec2>> = CYL_X
        .iter()
        .map(|&x| circle(4.2, Vec2::new(x, 0.0), 64))
        .collect();
    deck_holes.extend(bolts.iter().cloned());
    b = b.with(ex_y(
        &rrect(39.6, 15.2, 1.0, Vec2::ZERO),
        &deck_holes,
        HEAD_Y,
        CHAMBER_TOP,
    ));
    // Port section with the spark plug wells.
    let mut body_holes: Vec<Vec<Vec2>> = CYL_X
        .iter()
        .map(|&x| circle(1.0, Vec2::new(x, 0.0), 24))
        .collect();
    body_holes.extend(bolts.iter().cloned());
    b = b.with(ex_y(
        &rrect(39.6, 2.0 * HEAD_HALF_Z, 1.2, Vec2::ZERO),
        &body_holes,
        CHAMBER_TOP,
        TAPPET_DECK_Y,
    ));
    // Open cam box: perimeter wall up to the cam centreline.
    let cam_y = cam_centre(1.0).y;
    b = b.with(ex_y(
        &rrect(39.6, 2.0 * HEAD_HALF_Z, 1.2, Vec2::ZERO),
        &[rrect(37.8, 13.8, 0.6, Vec2::ZERO)],
        TAPPET_DECK_Y,
        cam_y,
    ));
    // Cam bearing towers with half-round saddles.
    for side in [1.0f32, -1.0] {
        let cz = cam_centre(side).z;
        let mut tower = vec![
            Vec2::new(cz - 2.2, TAPPET_DECK_Y),
            Vec2::new(cz + 2.2, TAPPET_DECK_Y),
            Vec2::new(cz + 2.2, cam_y),
        ];
        tower.extend(arc(Vec2::new(cz, cam_y), 1.35, 0.0, -180.0, 16));
        tower.push(Vec2::new(cz - 2.2, cam_y));
        for &x in &CAM_J {
            b = b.with(ex_x(&tower, &[], x - 0.8, x + 0.8));
        }
    }
    // Tappet bores around each bucket, and sleeves around the spark plug wells.
    for c in 0..4 {
        for side in [1.0f32, -1.0] {
            let d = valve_dir(side);
            for k in [-1.0f32, 1.0] {
                let p = seat(c, side) + Vec3::X * k * VALVE_DX + d * 8.4;
                b = b.with(at(
                    lathe(&ring(1.55, 1.95, 0.0, 2.7), 32),
                    p.to_array(),
                    [side * VALVE_TILT, 0.0, 0.0],
                ));
            }
        }
        b = b.with(lathe_y(
            &ring(1.0, 1.45, 0.0, cam_y - TAPPET_DECK_Y - 0.4),
            Vec3::new(CYL_X[c], TAPPET_DECK_Y, 0.0),
        ));
    }
    // Head bolts in the cam box.
    for &x in &MAIN_X {
        for z in [-2.6, 2.6] {
            b = b.with_all(bolt(Vec3::new(x, TAPPET_DECK_Y, z), UP, 0.7));
        }
    }
    // Port bosses on both sides, a cam position sensor at the back, lifting eyes.
    for c in 0..4 {
        b = b
            .with(at(
                rbox([7.0, 4.6, 0.6], 0.5),
                [CYL_X[c], INTAKE_PORT_Y, HEAD_HALF_Z - 0.2],
                NO_ROT,
            ))
            .with(at(
                rbox([6.4, 4.0, 0.6], 0.5),
                [CYL_X[c], EXHAUST_PORT_Y, -HEAD_HALF_Z + 0.2],
                NO_ROT,
            ));
    }
    b = b
        .with(painted(
            rbox([1.6, 2.2, 1.8], 0.3),
            [BLOCK_X + 0.7, cam_y - 1.6, cam_centre(-1.0).z],
            NO_ROT,
            BLACK,
        ))
        .with(at(
            extrude(
                ring_zy(&[
                    Vec2::new(-1.6, 0.0),
                    Vec2::new(1.6, 0.0),
                    Vec2::new(0.8, 2.4),
                    Vec2::new(-0.8, 2.4),
                ]),
                vec![ring_zy(&circle(0.55, Vec2::new(0.0, 1.4), 16))],
                0.6,
            ),
            [-BLOCK_X - 0.3, TAPPET_DECK_Y, -6.0],
            ALONG_X,
        ));
    cut(b.explode([0.0, 1.0, 0.0], 2, 0.45))
}

fn valves(c: usize, side: f32) -> PartSpec {
    let n = c + 1;
    let (kind, head_r) = if side > 0.0 {
        ("intake", 1.6)
    } else {
        ("exhaust", 1.35)
    };
    let d = valve_dir(side);
    let profile = [
        [0.0, 0.0],
        [head_r, 0.0],
        [head_r, 0.12],
        [head_r - 0.3, 0.32],
        [0.75, 0.95],
        [0.33, 1.9],
        [0.29, 2.4],
        [0.29, 9.55],
        [0.23, 9.65],
        [0.23, 9.9],
        [0.29, 10.0],
        [0.29, VALVE_LEN],
        [0.0, VALVE_LEN],
    ];
    let bucket = [
        [0.0, BUCKET_TOP - 0.3],
        [1.3, BUCKET_TOP - 0.3],
        [1.3, BUCKET_TOP - 2.2],
        [1.5, BUCKET_TOP - 2.2],
        [1.5, BUCKET_TOP],
        [0.0, BUCKET_TOP],
    ];
    let what = if side > 0.0 {
        "let the fresh air and fuel into the cylinder during the intake stroke"
    } else {
        "let the burnt gas out of the cylinder during the exhaust stroke"
    };
    let mut b = PartBuilder::new(
        format!("{kind}_valves_{n}"),
        format!("Cylinder {n} {kind} valves"),
        &format!(
            "Two mushroom-shaped poppet valves that {what}. A cam lobe presses down on the \
             bucket tappet on top of each stem to open it; the spring closes it again. They \
             stay shut tight during compression and power."
        ),
        &POLISHED_STEEL,
    )
    .placed(seat(c, side).to_array(), [side * VALVE_TILT, 0.0, 0.0]);
    for k in [-1.0f32, 1.0] {
        let x = k * VALVE_DX;
        b = b
            .with(at(lathe(&profile, 32), [x, 0.0, 0.0], NO_ROT))
            .with(painted(
                lathe(&ring(0.3, 1.05, 9.45, 9.75), 32),
                [x, 0.0, 0.0],
                NO_ROT,
                [0.5, 0.51, 0.53],
            ))
            .with(at(lathe(&bucket, 32), [x, 0.0, 0.0], NO_ROT));
    }
    with_motion(
        b.explode(d.to_array(), 2, 0.82),
        Motion::Valve {
            dir: (-d).to_array(),
            lift: LIFT,
            peak_deg: peak_deg(c, side),
            duration_deg: VALVE_DURATION,
        },
    )
}

fn valve_springs(c: usize, side: f32) -> PartSpec {
    let n = c + 1;
    let kind = if side > 0.0 { "intake" } else { "exhaust" };
    let d = valve_dir(side);
    let mut b = PartBuilder::new(
        format!("{kind}_springs_{n}"),
        format!("Cylinder {n} {kind} valve springs"),
        "Coil springs that snap the valves shut once the cam lobe has passed, and keep the \
         tappets pressed against the cams. They squash as the valves open.",
        &SPRING_STEEL,
    )
    .placed(seat(c, side).to_array(), [side * VALVE_TILT, 0.0, 0.0]);
    for k in [-1.0f32, 1.0] {
        let path: Vec<Vec3> = helix(1.05, SPRING_BASE, SPRING_LEN, 6.5)
            .into_iter()
            .map(|p| p + Vec3::X * k * VALVE_DX)
            .collect();
        b = b.with(tube_at(&path, 0.17, 8)).with(painted(
            lathe(&ring(0.35, 1.3, SPRING_BASE - 0.15, SPRING_BASE), 32),
            [k * VALVE_DX, 0.0, 0.0],
            NO_ROT,
            [0.5, 0.51, 0.53],
        ));
    }
    with_motion(
        b.explode(d.to_array(), 2, 0.82),
        Motion::Spring {
            dir: (-d).to_array(),
            base: (seat(c, side) + d * SPRING_BASE).to_array(),
            length: SPRING_LEN,
            lift: LIFT,
            peak_deg: peak_deg(c, side),
            duration_deg: VALVE_DURATION,
        },
    )
}

fn camshaft(side: f32) -> PartSpec {
    let centre = cam_centre(side);
    let (id, name, what) = if side > 0.0 {
        ("intake_cam", "Intake camshaft", "intake")
    } else {
        ("exhaust_cam", "Exhaust camshaft", "exhaust")
    };
    let mut b = PartBuilder::new(
        id,
        name,
        &format!(
            "A shaft with an egg-shaped lobe for every {what} valve. As it turns, each lobe's \
             nose pushes its valve open and lets it close. The chain drives it at exactly half \
             the crankshaft's speed, so every valve opens once per four-stroke cycle."
        ),
        &DARK_STEEL,
    )
    .with(rod_x(
        1.1,
        TIMING_X - 0.5,
        BLOCK_X - 0.6,
        centre.y,
        centre.z,
    ));
    for &x in &CAM_J {
        b = b.with(painted(
            cyl(1.3, 1.6),
            [x, centre.y, centre.z],
            ALONG_X,
            POLISHED,
        ));
    }
    let cz = Vec2::new(centre.z, centre.y);
    for c in 0..4 {
        let u = lobe_dir(c, side);
        let nose = cz + Vec2::new(u.z, u.y) * (CAM_BASE_R + LIFT - 0.8);
        let mut pts = circle(CAM_BASE_R, cz, 40);
        pts.extend(circle(0.8, nose, 24));
        let lobe = convex_hull(&pts);
        for k in [-1.0f32, 1.0] {
            let x = CYL_X[c] + k * VALVE_DX;
            b = b.with(painted(
                Shape::Extrude {
                    outline: ring_zy(&lobe),
                    holes: vec![],
                    height: 1.6,
                },
                [x, 0.0, 0.0],
                ALONG_X,
                POLISHED,
            ));
        }
    }
    // Sprocket with its bolt.
    b = b
        .with(painted(
            Shape::Gear {
                teeth: 42,
                root_radius: 4.35,
                tip_radius: 4.7,
                thickness: 0.9,
                bore_radius: 0.0,
            },
            [TIMING_X, centre.y, centre.z],
            ALONG_X,
            [0.42, 0.43, 0.45],
        ))
        .with(lathe_x(
            &[[0.0, 0.0], [2.0, 0.0], [2.0, 0.5], [0.0, 0.5]],
            Vec3::new(TIMING_X - 0.95, centre.y, centre.z),
        ))
        .with(painted(
            hex(0.7, 0.6),
            [TIMING_X - 1.0, centre.y, centre.z],
            TO_MINUS_X,
            BOLT_TINT,
        ));
    // Holes lightening the sprocket.
    for k in 0..4 {
        let a = (k as f32 * 90.0 + 45.0).to_radians();
        b = b.with(painted(
            cyl(0.75, 0.95),
            [TIMING_X, centre.y + a.cos() * 2.9, centre.z + a.sin() * 2.9],
            ALONG_X,
            [0.2, 0.2, 0.22],
        ));
    }
    with_motion(
        b.explode([0.0, 1.0, 0.35 * side], 1, 0.97),
        spin(centre, 0.5),
    )
}

fn cam_caps(side: f32) -> PartSpec {
    let centre = cam_centre(side);
    let (cz, cy) = (centre.z, centre.y);
    let (id, name) = if side > 0.0 {
        ("intake_cam_caps", "Intake camshaft caps")
    } else {
        ("exhaust_cam_caps", "Exhaust camshaft caps")
    };
    let mut cap = vec![Vec2::new(cz - 2.2, cy)];
    cap.extend(arc(Vec2::new(cz, cy), 1.35, 180.0, 0.0, 16));
    cap.extend([
        Vec2::new(cz + 2.2, cy),
        Vec2::new(cz + 2.2, cy + 1.9),
        Vec2::new(cz - 2.2, cy + 1.9),
    ]);
    let mut b = PartBuilder::new(
        id,
        name,
        "Bearing caps that hold the camshaft down in its saddles in the head, each bolted down \
         with two bolts. The cam spins in them on a film of oil.",
        &MACHINED_ALUMINIUM,
    );
    for &x in &CAM_J {
        b = b.with(ex_x(&cap, &[], x - 0.8, x + 0.8));
        for dz in [-1.75, 1.75] {
            b = b.with_all(bolt(Vec3::new(x, cy + 1.9, cz + dz), UP, 0.42));
        }
    }
    b.explode([0.0, 1.0, 0.35 * side], 1, 1.1)
}

fn valve_cover() -> PartSpec {
    let y0 = cam_centre(1.0).y;
    let wall_top = y0 + 4.4;
    let top = wall_top + 0.9;
    let mut b = PartBuilder::new(
        "valve_cover",
        "Valve cover",
        "The crinkle-painted lid over the camshafts. It keeps the oil splashing around the \
         valvetrain inside and dirt out. The coil packs reach through its four holes down to \
         the spark plugs, and oil is topped up through the filler cap.",
        &RED_POWDERCOAT,
    )
    .with(ex_y(
        &rrect(40.6, 16.6, 1.6, Vec2::ZERO),
        &[rrect(38.2, 14.2, 0.8, Vec2::ZERO)],
        y0,
        y0 + 0.6,
    ))
    .with(ex_y(
        &rrect(39.6, 15.6, 1.4, Vec2::ZERO),
        &[rrect(38.2, 14.2, 0.8, Vec2::ZERO)],
        y0 + 0.6,
        wall_top,
    ))
    .with(ex_y(
        &rrect(39.6, 15.6, 1.4, Vec2::ZERO),
        &CYL_X
            .iter()
            .map(|&x| circle(1.3, Vec2::new(x, 0.0), 32))
            .collect::<Vec<_>>(),
        wall_top,
        top,
    ));
    for z in [-3.6, 3.6] {
        b = b.with(at(rbox([35.0, 0.5, 0.7], 0.2), [0.0, top + 0.2, z], NO_ROT));
    }
    for &x in &MAIN_X[1..4] {
        b = b.with(at(
            rbox([0.6, 0.4, 5.6], 0.15),
            [x, top + 0.15, 0.0],
            NO_ROT,
        ));
    }
    for &x in &CYL_X {
        b = b.with(lathe_y(&ring(1.3, 1.8, 0.0, 0.45), Vec3::new(x, top, 0.0)));
    }
    // Perimeter bolts on the flange.
    for &x in &MAIN_X {
        for z in [-8.0, 8.0] {
            b = b.with_all(bolt(Vec3::new(x, y0 + 0.6, z), UP, 0.42));
        }
    }
    for x in [-20.0, 20.0] {
        b = b.with_all(bolt(Vec3::new(x, y0 + 0.6, 0.0), UP, 0.42));
    }
    // Oil filler cap and PCV valve.
    b = b
        .with(painted(
            lathe(
                &[
                    [0.0, 0.0],
                    [1.45, 0.0],
                    [1.45, 0.9],
                    [1.2, 1.15],
                    [0.0, 1.15],
                ],
                40,
            ),
            [-PITCH, top, -5.6],
            NO_ROT,
            BLACK,
        ))
        .with(painted(
            rbox([0.35, 0.5, 2.0], 0.1),
            [-PITCH, top + 1.3, -5.6],
            NO_ROT,
            BLACK,
        ))
        .with(painted(
            lathe(&[[0.0, 0.0], [0.7, 0.0], [0.7, 0.7], [0.0, 0.7]], 20),
            [14.0, top, -5.6],
            NO_ROT,
            BLACK,
        ));
    cut(b.explode([0.0, 1.0, 0.0], 0, 1.16))
}

fn spark_plug(c: usize) -> PartSpec {
    let n = c + 1;
    let x = CYL_X[c];
    let b = PartBuilder::new(
        format!("spark_plug_{n}"),
        format!("Spark plug {n}"),
        "Screwed into the middle of the combustion chamber. At the right moment the coil sends \
         it tens of thousands of volts, and a spark jumps the gap at its tip to light the \
         compressed fuel and air.",
        &CERAMIC,
    )
    .placed([x, SEAT_Y + 0.05, 0.0], NO_ROT)
    .with(painted(cyl(0.12, 0.4), [0.0, 0.15, 0.0], NO_ROT, POLISHED))
    .with(painted(
        rbox([0.25, 0.2, 0.6], 0.05),
        [0.0, 0.0, 0.2],
        NO_ROT,
        POLISHED,
    ))
    .with(painted(
        lathe(&ring(0.25, 0.62, 0.3, 2.0), 24),
        [0.0, 0.0, 0.0],
        NO_ROT,
        [0.55, 0.56, 0.58],
    ))
    .with(painted(hex(0.95, 0.85), [0.0, 2.0, 0.0], NO_ROT, ZINC))
    .with(lathe_y(
        &[
            [0.0, 0.0],
            [0.6, 0.0],
            [0.58, 1.0],
            [0.5, 1.2],
            [0.56, 1.5],
            [0.5, 1.8],
            [0.56, 2.1],
            [0.5, 2.4],
            [0.45, 3.9],
            [0.0, 3.9],
        ],
        Vec3::new(0.0, 2.85, 0.0),
    ))
    .with(painted(cyl(0.28, 0.6), [0.0, 7.0, 0.0], NO_ROT, POLISHED));
    b.explode([0.0, 1.0, 0.0], 1, 1.8)
}

fn ignition_coil(c: usize) -> PartSpec {
    let n = c + 1;
    let x = CYL_X[c];
    let top = cam_centre(1.0).y + 5.3;
    let b = PartBuilder::new(
        format!("coil_{n}"),
        format!("Ignition coil {n}"),
        "A coil-on-plug: a small transformer that turns the car's 12 volts into the high \
         voltage the spark plug needs. Its rubber boot reaches down through the valve cover \
         onto the plug; the engine computer fires it at the right crank angle.",
        &BLACK_PLASTIC,
    )
    .placed([x, 0.0, 0.0], NO_ROT)
    .with(painted(
        lathe(&[[0.0, 0.0], [0.95, 0.0], [0.95, 11.2], [0.0, 11.2]], 24),
        [0.0, SEAT_Y + 6.5, 0.0],
        NO_ROT,
        RUBBER_C,
    ))
    .with(at(
        rbox([3.0, 2.2, 5.2], 0.4),
        [0.0, top + 1.1, 0.0],
        NO_ROT,
    ))
    .with(painted(
        rbox([1.6, 1.3, 1.6], 0.2),
        [0.0, top + 1.2, -3.3],
        NO_ROT,
        [0.2, 0.2, 0.22],
    ))
    .with(at(
        rbox([1.4, 0.3, 1.6], 0.1),
        [1.7, top + 0.2, 1.6],
        NO_ROT,
    ))
    .with_all(bolt(Vec3::new(1.7, top + 0.35, 1.9), UP, 0.35));
    b.explode([0.0, 1.0, 0.0], 0, 1.96)
}

fn combustion(c: usize) -> PartSpec {
    let n = c + 1;
    let b = PartBuilder::new(
        format!("combustion_{n}"),
        format!("Combustion in cylinder {n}"),
        "The burning fuel and air, shown only while the engine runs. It flares just after the \
         spark at the top of the compression stroke and fades as the expanding gas drives the \
         piston down.",
        &FLAME,
    )
    .with(lathe_y(
        &[
            [0.0, DECK_Y + 0.02],
            [4.15, DECK_Y + 0.02],
            [3.9, 22.4],
            [2.6, 23.0],
            [0.0, FLAME_TOP],
        ],
        Vec3::new(CYL_X[c], 0.0, 0.0),
    ));
    with_motion(
        b.explode([0.0, 1.0, 0.0], 2, 0.45),
        Motion::Glow {
            start_deg: FIRE_DEG[c] - 4.0,
            duration_deg: 75.0,
            fill: Some(GlowFill {
                crank: crank(c),
                top: [CYL_X[c], FLAME_TOP, 0.0],
                height: FLAME_TOP - DECK_Y,
            }),
        },
    )
}

// ---- front end ---------------------------------------------------------------------------------

/// Pitch circles of the crank and cam sprockets in (z, y).
fn chain_circles() -> [(Vec2, f32); 3] {
    let (i, e) = (cam_centre(1.0), cam_centre(-1.0));
    [
        (Vec2::ZERO, 2.35),
        (Vec2::new(i.z, i.y), 4.52),
        (Vec2::new(e.z, e.y), 4.52),
    ]
}

fn timing_chain() -> PartSpec {
    let mut b = PartBuilder::new(
        "timing_chain",
        "Timing chain",
        "A roller chain that links the crankshaft sprocket to both cam sprockets, keeping the \
         valves in step with the pistons. The cam sprockets have twice the teeth, so the cams \
         turn once for every two crank turns. Plastic guides and a sprung tensioner keep it \
         tight.",
        &DARK_STEEL,
    );
    let hull = hull_of(&chain_circles());
    // Walk the hull at a fixed link pitch.
    let mut lens = vec![0.0f32];
    for i in 0..hull.len() {
        let d = hull[(i + 1) % hull.len()].distance(hull[i]);
        lens.push(lens[i] + d);
    }
    let total = *lens.last().unwrap();
    let pitch = 0.95;
    let links = (total / pitch).round() as usize;
    for k in 0..links {
        let s = k as f32 * total / links as f32;
        let i = lens.partition_point(|&l| l <= s).saturating_sub(1);
        let (a, bb) = (hull[i], hull[(i + 1) % hull.len()]);
        let seg = (bb - a).length().max(1e-6);
        let p = a + (bb - a) * ((s - lens[i]) / seg);
        let t = (bb - a) / seg;
        let ang = (-t.y).atan2(t.x).to_degrees();
        let colour = if k % 2 == 0 {
            [0.55, 0.56, 0.58]
        } else {
            [0.3, 0.3, 0.32]
        };
        b = b.with(painted(
            bx([0.95, 0.38, 0.9]),
            [TIMING_X, p.y, p.x],
            [ang, 0.0, 0.0],
            colour,
        ));
    }
    // Guide on the exhaust-side run and a tensioner arm on the intake side.
    let [(c0, r0), (ci, ri), (ce, re)] = chain_circles();
    for (from, to, r_a, r_b, s) in [(c0, ce, r0, re, -1.0f32), (c0, ci, r0, ri, 1.0)] {
        let a = from + Vec2::new(s * (r_a + 0.75), 3.0);
        let bpt = to + Vec2::new(s * (r_b + 0.75), -5.0);
        b = b.with(painted(
            tube(
                &[
                    Vec3::new(TIMING_X, a.y, a.x),
                    Vec3::new(TIMING_X, bpt.y, bpt.x),
                ],
                0.45,
                8,
            ),
            [0.0; 3],
            NO_ROT,
            [0.12, 0.12, 0.13],
        ));
    }
    b = b.with(painted(
        rbox([1.6, 2.2, 1.6], 0.3),
        [TIMING_X + 0.4, 14.0, 6.2],
        NO_ROT,
        [0.55, 0.56, 0.58],
    ));
    b.explode([-1.0, 0.0, 0.0], 1, 0.5)
}

fn timing_cover() -> PartSpec {
    let [(c0, r0), (ci, ri), (ce, re)] = chain_circles();
    let outline = hull_of(&[
        (c0, r0 + 1.9),
        (ci, ri + 1.7),
        (ce, re + 1.7),
        (PUMP, PUMP_R + 0.2),
    ]);
    let inner = hull_of(&[
        (c0, r0 + 1.3),
        (ci, ri + 1.1),
        (ce, re + 1.1),
        (PUMP, PUMP_R - 0.4),
    ]);
    let mut b = PartBuilder::new(
        "timing_cover",
        "Timing cover",
        "A moulded cover over the timing chain and sprockets at the front of the engine. It \
         keeps oil in and dirt out; the crankshaft and water pump reach through it to their \
         pulleys.",
        &BLACK_PLASTIC,
    )
    .with(ex_x(
        &outline,
        &[circle(2.1, c0, 32), circle(1.1, PUMP, 24)],
        -23.0,
        -22.2,
    ))
    .with(ex_x(
        &outline,
        std::slice::from_ref(&inner),
        -22.2,
        -BLOCK_X,
    ));
    // Raised ribs across the face.
    for (y, half) in [(9.0f32, 3.0f32), (19.0, 4.6), (29.0, 7.5)] {
        b = b.with(ex_x(
            &rrect(half * 2.0, 0.5, 0.2, Vec2::new(0.0, y)),
            &[],
            -23.3,
            -23.0,
        ));
    }
    // Bolts around the rim.
    let step = (outline.len() / 14).max(1);
    for p in outline.iter().step_by(step) {
        let q = *p * 0.94 + Vec2::new(0.0, 0.0);
        let q = q + (Vec2::new(0.0, 17.0) - q).normalize_or_zero() * 0.6;
        b = b.with_all(bolt(Vec3::new(-23.0, q.y, q.x), TO_MINUS_X, 0.4));
    }
    cut(b.explode([-1.0, 0.0, 0.0], 0, 0.8))
}

/// A multi-V-groove pulley profile along +Y (centred), outer radius `r`.
fn grooved(r: f32, width: f32, grooves: u32) -> Vec<[f32; 2]> {
    let h = width * 0.5;
    let mut p = vec![[0.0, -h], [r - 0.15, -h], [r, -h + 0.15]];
    let step = (width - 0.3) / grooves as f32;
    for g in 0..grooves {
        let y0 = -h + 0.15 + step * g as f32;
        p.push([r - 0.28, y0 + step * 0.5]);
        p.push([r, y0 + step]);
    }
    p.extend([[r - 0.15, h], [0.0, h]]);
    p
}

fn crank_pulley() -> PartSpec {
    let b = PartBuilder::new(
        "crank_pulley",
        "Crankshaft pulley",
        "Bolted to the front of the crankshaft, it drives the accessory belt. Its rubber-mounted \
         outer ring damps the twisting vibrations of the crankshaft.",
        &CAST_IRON,
    )
    .with(at(
        lathe(&grooved(CRANK_PULLEY_R, 2.0, 6), 64),
        [ACC_X, 0.0, 0.0],
        ALONG_X,
    ))
    .with(painted(
        lathe(&ring(2.6, 2.9, -1.05, 1.05), 48),
        [ACC_X, 0.0, 0.0],
        ALONG_X,
        RUBBER_C,
    ))
    .with(lathe_x(
        &[[0.0, 0.0], [2.2, 0.0], [2.2, 3.3], [0.0, 3.3]],
        Vec3::new(ACC_X - 1.6, 0.0, 0.0),
    ))
    .with(painted(
        hex(1.0, 0.7),
        [ACC_X - 1.6, 0.0, 0.0],
        TO_MINUS_X,
        BOLT_TINT,
    ))
    .with(painted(
        bx([0.1, 0.8, 0.25]),
        [ACC_X - 1.02, CRANK_PULLEY_R - 0.5, 0.0],
        NO_ROT,
        [0.95, 0.95, 0.9],
    ));
    with_motion(b.explode([-1.0, 0.0, 0.0], 0, 1.05), spin(Vec3::ZERO, 1.0))
}

fn belt_circles() -> [(Vec2, f32); 3] {
    [(Vec2::ZERO, CRANK_PULLEY_R), (ALT, ALT_R), (PUMP, PUMP_R)]
}

fn accessory_belt() -> PartSpec {
    let inner = hull_of(&belt_circles());
    let outer = hull_of(&belt_circles().map(|(c, r)| (c, r + 0.45)));
    PartBuilder::new(
        "accessory_belt",
        "Accessory belt",
        "A ribbed rubber belt driven by the crankshaft pulley. It turns the alternator and the \
         water pump.",
        &RUBBER,
    )
    .with(ex_x(&outer, &[inner], ACC_X - 0.95, ACC_X + 0.95))
    .explode([-1.0, 0.0, 0.0], 0, 1.25)
}

fn water_pump() -> PartSpec {
    let c = Vec3::new(0.0, PUMP.y, PUMP.x);
    PartBuilder::new(
        "water_pump",
        "Water pump",
        "Pushes coolant around the water jacket in the block and head and on to the radiator. \
         The belt spins an impeller inside this housing.",
        &CAST_ALUMINIUM,
    )
    // Housing: narrow bearing nose behind the pulley, widening to the flange on the cover.
    .with(lathe_x(
        &[
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 0.4],
            [1.6, 0.6],
            [2.4, 0.8],
            [2.4, 1.0],
            [0.0, 1.0],
        ],
        Vec3::new(-24.0, c.y, c.z),
    ))
    .with(painted(
        Shape::Tube {
            path: vec![
                [-22.4, PUMP.y - 2.0, PUMP.x + 1.0],
                [-22.4, PUMP.y - 4.0, PUMP.x + 3.0],
            ],
            radius: 0.9,
            sides: 14,
            closed: false,
        },
        [0.0; 3],
        NO_ROT,
        [0.66, 0.67, 0.69],
    ))
    .explode([-1.0, 0.0, 0.0], 0, 1.0)
}

fn water_pump_pulley() -> PartSpec {
    let c = Vec3::new(0.0, PUMP.y, PUMP.x);
    let mut b = PartBuilder::new(
        "water_pump_pulley",
        "Water pump pulley",
        "The belt-driven pulley that spins the water pump's impeller.",
        &DARK_STEEL,
    )
    .with(at(
        lathe(&grooved(PUMP_R, 1.9, 6), 56),
        [ACC_X, c.y, c.z],
        ALONG_X,
    ))
    .with(lathe_x(
        &[[0.0, 0.0], [1.4, 0.0], [1.4, 1.2], [0.0, 1.2]],
        Vec3::new(ACC_X - 0.2, c.y, c.z),
    ));
    for k in 0..4 {
        let a = (k as f32 * 90.0).to_radians();
        b = b.with(painted(
            hex(0.35, 0.3),
            [ACC_X - 1.25, c.y + a.cos() * 1.0, c.z + a.sin() * 1.0],
            TO_MINUS_X,
            BOLT_TINT,
        ));
    }
    with_motion(
        b.explode([-1.0, 0.0, 0.0], 0, 1.05),
        spin(c, CRANK_PULLEY_R / PUMP_R),
    )
}

fn alternator() -> PartSpec {
    let (y, z) = (ALT.y, ALT.x);
    let mut b = PartBuilder::new(
        "alternator",
        "Alternator",
        "A belt-driven generator that charges the battery and powers the car's electrics \
         while the engine runs.",
        &CAST_ALUMINIUM,
    )
    .with(lathe_x(
        &[
            [0.0, 0.0],
            [3.4, 0.0],
            [4.4, 0.6],
            [4.4, 3.4],
            [4.1, 3.8],
            [4.1, 6.4],
            [3.4, 7.2],
            [0.0, 7.2],
        ],
        Vec3::new(-23.6, y, z),
    ));
    // Cooling vents in the front housing.
    for k in 0..10 {
        let a = (k as f32 * 36.0).to_radians();
        b = b.with(painted(
            bx([1.8, 0.35, 0.9]),
            [-21.3, y + a.cos() * 4.42, z + a.sin() * 4.42],
            [-(k as f32 * 36.0), 0.0, 0.0],
            [0.08, 0.08, 0.09],
        ));
    }
    b = b
        .with(at(
            rbox([2.0, 2.0, 4.2], 0.4),
            [-17.4, y - 1.0, -7.8],
            NO_ROT,
        ))
        .with(painted(
            hex(0.5, 0.8),
            [-16.4, y + 1.5, z],
            TO_PLUS_X,
            [0.6, 0.45, 0.2],
        ))
        .with(painted(
            rbox([0.8, 1.4, 1.4], 0.2),
            [-16.1, y - 1.2, z + 1.8],
            NO_ROT,
            BLACK,
        ));
    b.explode([-0.4, 0.0, -1.0], 0, 0.85)
}

fn alternator_pulley() -> PartSpec {
    let c = Vec3::new(0.0, ALT.y, ALT.x);
    let b = PartBuilder::new(
        "alternator_pulley",
        "Alternator pulley",
        "The small belt-driven pulley on the alternator. Being smaller than the crankshaft \
         pulley, it spins faster than the engine.",
        &DARK_STEEL,
    )
    .with(at(
        lathe(&grooved(ALT_R, 1.9, 6), 48),
        [ACC_X, c.y, c.z],
        ALONG_X,
    ))
    .with(lathe_x(
        &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.4], [0.0, 1.4]],
        Vec3::new(ACC_X - 0.4, c.y, c.z),
    ))
    .with(painted(
        hex(0.6, 0.5),
        [ACC_X - 1.4, c.y, c.z],
        TO_MINUS_X,
        BOLT_TINT,
    ));
    with_motion(
        b.explode([-0.4, 0.0, -1.0], 0, 0.85),
        spin(c, CRANK_PULLEY_R / ALT_R),
    )
}

// ---- rear ------------------------------------------------------------------------------------

fn flywheel() -> PartSpec {
    let mut b = PartBuilder::new(
        "flywheel",
        "Flywheel",
        "A heavy steel disc on the back of the crankshaft. Its momentum carries the engine \
         smoothly between power strokes, the clutch presses against its face, and the starter \
         motor turns the engine over through the toothed ring around its edge.",
        &DARK_STEEL,
    )
    .with(lathe_x(
        &[
            [0.0, 0.0],
            [12.9, 0.0],
            [12.9, 2.2],
            [5.0, 2.2],
            [4.6, 1.6],
            [0.0, 1.6],
        ],
        Vec3::new(FLYWHEEL_X, 0.0, 0.0),
    ))
    .with(painted(
        Shape::Gear {
            teeth: 120,
            root_radius: 12.95,
            tip_radius: RING_GEAR_R,
            thickness: 1.3,
            bore_radius: 11.0,
        },
        [FLYWHEEL_X + 1.45, 0.0, 0.0],
        ALONG_X,
        [0.42, 0.43, 0.45],
    ))
    .with(painted(
        lathe(&ring(7.0, 11.5, 2.2, 2.25), 64),
        [FLYWHEEL_X, 0.0, 0.0],
        ALONG_X,
        POLISHED,
    ));
    for k in 0..6 {
        let a = (k as f32 * 60.0).to_radians();
        b = b.with(painted(
            hex(0.5, 0.45),
            [FLYWHEEL_X + 2.2, a.cos() * 3.0, a.sin() * 3.0],
            TO_PLUS_X,
            BOLT_TINT,
        ));
        let a2 = (k as f32 * 60.0 + 30.0).to_radians();
        b = b.with(painted(
            cyl(0.7, 0.06),
            [FLYWHEEL_X + 2.23, a2.cos() * 9.0, a2.sin() * 9.0],
            ALONG_X,
            [0.12, 0.12, 0.13],
        ));
    }
    with_motion(b.explode([1.0, 0.0, 0.0], 0, 0.75), spin(Vec3::ZERO, 1.0))
}

fn starter() -> PartSpec {
    let (y, z) = (-5.4, -13.8);
    PartBuilder::new(
        "starter",
        "Starter motor",
        "An electric motor that cranks the engine to get it going. When you turn the key its \
         small gear slides out and meshes with the flywheel's ring gear.",
        &BLACK_SATIN,
    )
    .with(rod_x(3.2, 8.5, 18.5, y, z))
    .with(lathe_x(
        &[[0.0, 0.0], [3.0, 0.0], [2.4, 2.6], [0.0, 2.6]],
        Vec3::new(18.5, y, z),
    ))
    .with(painted(
        Shape::Gear {
            teeth: 10,
            root_radius: 1.0,
            tip_radius: 1.3,
            thickness: 1.2,
            bore_radius: 0.0,
        },
        [22.2, y, z],
        ALONG_X,
        [0.5, 0.51, 0.53],
    ))
    .with(painted(
        cyl(1.55, 6.5),
        [13.6, y + 4.1, z],
        ALONG_X,
        [0.62, 0.63, 0.65],
    ))
    .with(painted(
        hex(0.45, 0.6),
        [10.2, y + 4.1, z - 1.6],
        TO_MINUS_Z,
        [0.6, 0.45, 0.2],
    ))
    .with(at(
        rbox([2.0, 1.4, 3.2], 0.3),
        [18.0, y + 1.0, -11.0],
        NO_ROT,
    ))
    .explode([0.4, -0.3, -1.0], 0, 0.95)
}

// ---- intake and fuel ---------------------------------------------------------------------------

fn intake_manifold() -> PartSpec {
    let mut b = PartBuilder::new(
        "intake",
        "Intake manifold",
        "Shares the incoming air between the cylinders. Air from the throttle body fills the \
         plenum (the long chamber), then each curved runner leads it to one cylinder's intake \
         ports. Runner length is tuned so pressure waves help push air in.",
        &CAST_ALUMINIUM,
    );
    let ports: Vec<Vec<Vec2>> = CYL_X
        .iter()
        .map(|&x| rrect(3.4, 3.6, 1.2, Vec2::new(x, INTAKE_PORT_Y)))
        .collect();
    b = b.with(ex_z(
        &rrect(38.0, 4.8, 0.8, Vec2::new(0.0, INTAKE_PORT_Y)),
        &ports,
        HEAD_HALF_Z,
        HEAD_HALF_Z + 0.9,
    ));
    for &x in &CYL_X {
        let path = bezier(
            Vec3::new(x, INTAKE_PORT_Y, HEAD_HALF_Z + 0.4),
            Vec3::new(x, INTAKE_PORT_Y, 13.0),
            Vec3::new(x, 24.5, PLENUM.x),
            Vec3::new(x, PLENUM.y - 2.5, PLENUM.x),
            24,
        );
        b = b.with(tube_at(&path, 1.65, 24));
    }
    b = b.with(lathe_x(
        &[
            [0.0, 0.0],
            [3.0, 0.0],
            [3.9, 0.6],
            [PLENUM_R, 1.6],
            [PLENUM_R, 32.4],
            [3.9, 33.4],
            [3.0, 34.0],
            [0.0, 34.0],
        ],
        Vec3::new(-17.2, PLENUM.y, PLENUM.x),
    ));
    for x in [-12.0, -3.0, 6.0, 14.0] {
        b = b.with(lathe_x(
            &ring(PLENUM_R - 0.1, PLENUM_R + 0.25, 0.0, 0.4),
            Vec3::new(x, PLENUM.y, PLENUM.x),
        ));
    }
    for &x in &MAIN_X {
        for y in [INTAKE_PORT_Y - 1.95, INTAKE_PORT_Y + 1.95] {
            b = b.with_all(bolt(Vec3::new(x, y, HEAD_HALF_Z + 0.9), TO_PLUS_Z, 0.4));
        }
    }
    // MAP sensor on the plenum.
    b = b.with(painted(
        rbox([2.0, 1.4, 1.6], 0.3),
        [8.0, PLENUM.y + PLENUM_R + 0.4, PLENUM.x],
        NO_ROT,
        BLACK,
    ));
    cut(b.explode([0.0, 0.0, 1.0], 0, 0.9))
}

fn throttle_body() -> PartSpec {
    let c = Vec3::new(0.0, PLENUM.y, PLENUM.x);
    let b = PartBuilder::new(
        "throttle_body",
        "Throttle body",
        "The engine's air valve. A round butterfly plate inside turns open as you press the \
         accelerator, letting in more air; the engine computer adds fuel to match. A rubber \
         duct brings filtered air to it.",
        &MACHINED_ALUMINIUM,
    )
    .with(lathe_x(&ring(2.5, 3.0, 0.0, 5.2), c + Vec3::X * -22.4))
    .with(lathe_x(&ring(2.5, 3.7, 0.0, 0.5), c + Vec3::X * -17.7))
    .with(painted(
        cyl(2.45, 0.15),
        [-19.8, c.y, c.z],
        [0.0, 0.0, -72.0],
        [0.6, 0.61, 0.63],
    ))
    .with(painted(
        cyl(0.18, 6.4),
        [-19.8, c.y, c.z],
        TO_PLUS_Z,
        POLISHED,
    ))
    .with(painted(
        rbox([2.2, 2.6, 1.2], 0.3),
        [-19.8, c.y, c.z + 3.5],
        NO_ROT,
        BLACK,
    ))
    .with(painted(
        lathe(&ring(2.9, 3.3, 0.0, 5.0), 48),
        (c + Vec3::X * -27.4).to_array(),
        ALONG_X,
        RUBBER_C,
    ))
    .with(painted(
        Shape::Torus {
            major_radius: 3.35,
            minor_radius: 0.18,
        },
        [-23.2, c.y, c.z],
        [0.0, 0.0, 90.0],
        ZINC,
    ));
    cut(b.explode([-0.6, 0.0, 1.0], 0, 1.05))
}

fn fuel_rail() -> PartSpec {
    let (y, z) = (31.0, 10.6);
    let mut b = PartBuilder::new(
        "fuel_rail",
        "Fuel rail and injectors",
        "The rail holds petrol under pressure. Each injector is an electrically opened nozzle \
         that sprays a fine mist of fuel into its runner just before the intake valves, timed \
         by the engine computer.",
        &POLISHED_STEEL,
    )
    .with(rod_x(0.75, -17.0, 16.5, y, z))
    .with(painted(
        tube(
            &bezier(
                Vec3::new(16.5, y, z),
                Vec3::new(19.0, y, z),
                Vec3::new(20.0, y - 1.0, z + 2.0),
                Vec3::new(21.0, y - 3.0, z + 3.5),
                10,
            ),
            0.45,
            10,
        ),
        [0.0; 3],
        NO_ROT,
        RUBBER_C,
    ));
    let tilt = (-0.48f32).atan2(-0.87).to_degrees();
    for &x in &CYL_X {
        b = b
            .with(painted(
                lathe(
                    &[
                        [0.0, 0.0],
                        [0.3, 0.0],
                        [0.45, 0.5],
                        [0.55, 0.6],
                        [0.55, 2.4],
                        [0.4, 2.6],
                        [0.4, 2.9],
                        [0.0, 2.9],
                    ],
                    24,
                ),
                [x, y - 0.1, z - 0.15],
                [tilt, 0.0, 0.0],
                [0.15, 0.15, 0.17],
            ))
            .with(painted(
                rbox([0.9, 0.7, 1.0], 0.15),
                [x + 0.9, y - 0.9, z - 0.3],
                NO_ROT,
                [0.3, 0.3, 0.32],
            ));
    }
    for x in [-12.0, 6.0] {
        b = b.with(at(
            rbox([1.2, 2.6, 0.5], 0.2),
            [x, y - 1.6, z - 1.0],
            NO_ROT,
        ));
    }
    cut(b.explode([0.0, 0.6, 1.0], 0, 0.5))
}

// ---- exhaust ---------------------------------------------------------------------------------

fn exhaust_header() -> PartSpec {
    let mut b = PartBuilder::new(
        "exhaust",
        "Exhaust header",
        "Four steel pipes carry the hot exhaust from each cylinder and merge into one collector. \
         Equal-length pipes let each pulse of exhaust help pull the next one out. The oxygen \
         sensor in the collector tells the engine computer how well the fuel burnt.",
        &HEAT_TINTED_STEEL,
    );
    let ports: Vec<Vec<Vec2>> = CYL_X
        .iter()
        .map(|&x| circle(1.5, Vec2::new(x, EXHAUST_PORT_Y), 24))
        .collect();
    b = b.with(ex_z(
        &rrect(38.0, 4.4, 0.8, Vec2::new(0.0, EXHAUST_PORT_Y)),
        &ports,
        -HEAD_HALF_Z - 0.9,
        -HEAD_HALF_Z,
    ));
    let collector = Vec3::new(2.0, 5.0, -15.5);
    let cluster = [(-1.3, 1.3), (1.3, 1.3), (-1.3, -1.3), (1.3, -1.3)];
    for (c, &x) in CYL_X.iter().enumerate() {
        let (dx, dz) = cluster[c];
        let end = collector + Vec3::new(dx, 0.4, dz);
        let path = bezier(
            Vec3::new(x, EXHAUST_PORT_Y, -HEAD_HALF_Z - 0.4),
            Vec3::new(x, EXHAUST_PORT_Y, -14.0),
            Vec3::new(end.x, 16.0, end.z - 0.5),
            end,
            28,
        );
        b = b.with(tube_at(&path, 1.55, 20));
    }
    b = b
        .with(lathe_y(
            &[
                [0.0, -6.5],
                [1.9, -6.5],
                [1.9, -0.8],
                [3.5, 4.8],
                [3.5, 5.6],
                [0.0, 5.6],
            ],
            Vec3::new(collector.x, 0.0, collector.z),
        ))
        .with(lathe_y(
            &ring(1.9, 3.0, -7.2, -6.5),
            Vec3::new(collector.x, 0.0, collector.z),
        ))
        .with(painted(
            lathe(
                &[[0.0, 0.0], [0.6, 0.0], [0.6, 1.4], [0.4, 3.0], [0.0, 3.0]],
                24,
            ),
            [collector.x, 1.0, collector.z - 2.4],
            TO_MINUS_Z,
            [0.25, 0.25, 0.27],
        ));
    for &x in &CYL_X {
        for dx in [-2.3, 2.3] {
            b = b.with_all(bolt(
                Vec3::new(x + dx, EXHAUST_PORT_Y, -HEAD_HALF_Z - 0.9),
                TO_MINUS_Z,
                0.4,
            ));
        }
    }
    b.explode([0.0, 0.0, -1.0], 0, 0.85)
}

// ---- lubrication -------------------------------------------------------------------------------

fn oil_pan() -> PartSpec {
    let sump_c = Vec2::new(5.0, 0.0);
    let mut b = PartBuilder::new(
        "oil_pan",
        "Oil pan",
        "The engine's oil reservoir, bolted under the block. Oil drains back into it from \
         everywhere; the deeper sump keeps the pickup covered when the car brakes or corners.",
        &BLACK_SATIN,
    )
    .with(ex_y(
        &rrect(40.8, 22.8, 1.4, Vec2::ZERO),
        &[rrect(38.2, 19.6, 1.0, Vec2::ZERO)],
        PAN_RAIL_Y - 0.7,
        PAN_RAIL_Y,
    ))
    .with(ex_y(
        &rrect(39.6, 21.0, 1.6, Vec2::ZERO),
        &[rrect(38.4, 19.8, 1.0, Vec2::ZERO)],
        -11.0,
        PAN_RAIL_Y - 0.7,
    ))
    .with(ex_y(
        &rrect(39.6, 21.0, 1.6, Vec2::ZERO),
        &[rrect(24.4, 15.0, 1.0, sump_c)],
        -11.6,
        -11.0,
    ))
    .with(ex_y(
        &rrect(25.6, 16.2, 1.4, sump_c),
        &[rrect(24.4, 15.0, 1.0, sump_c)],
        -16.4,
        -11.6,
    ))
    .with(ex_y(&rrect(25.6, 16.2, 1.4, sump_c), &[], -17.0, -16.4))
    .with(painted(hex(0.8, 0.6), [14.0, -17.0, 3.0], DOWN, BOLT_TINT));
    for x in [-3.0, 3.0, 9.0, 15.0] {
        for z in [-8.1, 8.1] {
            b = b.with(at(rbox([0.5, 4.6, 0.5], 0.15), [x, -13.9, z], NO_ROT));
        }
    }
    for x in [-17.5, -10.5, -3.5, 3.5, 10.5, 17.5] {
        for z in [-10.8, 10.8] {
            b = b.with_all(bolt(Vec3::new(x, PAN_RAIL_Y - 0.7, z), DOWN, 0.38));
        }
    }
    cut(b.explode([0.0, -1.0, 0.0], 0, 1.0))
}

fn oil_pickup() -> PartSpec {
    let path = bezier(
        Vec3::new(-17.2, -7.0, -5.0),
        Vec3::new(-15.0, -12.0, -4.0),
        Vec3::new(-6.0, -14.6, 0.0),
        Vec3::new(2.0, -14.8, 0.0),
        16,
    );
    PartBuilder::new(
        "oil_pickup",
        "Oil pickup",
        "A tube with a mesh strainer that dips into the sump. The oil pump draws oil up \
         through it and sends it under pressure to the bearings, cams and pistons.",
        &DARK_STEEL,
    )
    .with(tube_at(&path, 0.7, 12))
    .with(lathe_y(
        &[[0.0, 0.0], [2.6, 0.0], [2.6, 0.4], [1.2, 0.9], [0.0, 0.9]],
        Vec3::new(3.0, -15.7, 0.0),
    ))
    .with(painted(
        lathe(&ring(1.0, 2.5, -0.01, 0.0), 40),
        [3.0, -15.7, 0.0],
        NO_ROT,
        [0.2, 0.2, 0.22],
    ))
    .explode([0.0, -1.0, 0.0], 1, 0.88)
}

fn oil_filter() -> PartSpec {
    let mut b = PartBuilder::new(
        "oil_filter",
        "Oil filter",
        "A screw-on paper filter that cleans the oil before it reaches the bearings, trapping \
         metal particles and soot.",
        &BLUE_PAINT,
    )
    .with(at(
        lathe(
            &[
                [0.0, 0.0],
                [3.3, 0.0],
                [3.4, 0.3],
                [3.4, 7.9],
                [3.0, 8.4],
                [0.0, 8.4],
            ],
            48,
        ),
        [4.0, -2.5, 11.0],
        ALONG_Z,
    ))
    .with(painted(
        lathe(&ring(1.0, 3.2, -0.3, 0.0), 40),
        [4.0, -2.5, 11.0],
        ALONG_Z,
        [0.2, 0.2, 0.22],
    ));
    for k in 0..24 {
        let a = (k as f32 * 15.0).to_radians();
        b = b.with(at(
            bx([0.25, 0.25, 1.6]),
            [4.0 + a.cos() * 3.42, -2.5 + a.sin() * 3.42, 18.4],
            NO_ROT,
        ));
    }
    cut(b.explode([0.0, 0.0, 1.0], 0, 1.0))
}

fn dipstick() -> PartSpec {
    let x = -18.5;
    let path = bezier(
        Vec3::new(x, -1.0, 10.6),
        Vec3::new(x, 7.0, 11.0),
        Vec3::new(x, 16.0, 12.0),
        Vec3::new(x, 23.0, 12.0),
        14,
    );
    let b = PartBuilder::new(
        "dipstick",
        "Oil dipstick",
        "A long steel blade in a tube reaching down into the sump. Pull it out to check the \
         oil level against the marks at its tip.",
        &POLISHED_STEEL,
    )
    .with(tube_at(&path, 0.42, 10))
    .with(painted(
        Shape::Torus {
            major_radius: 1.0,
            minor_radius: 0.25,
        },
        [x, 24.1, 12.0],
        [90.0, 0.0, 90.0],
        [0.95, 0.75, 0.05],
    ))
    .with(painted(
        cyl(0.55, 0.6),
        [x, 23.1, 12.0],
        NO_ROT,
        [0.95, 0.75, 0.05],
    ));
    cut(b.explode([0.0, 0.5, 1.0], 0, 0.75))
}

fn coolant_outlet() -> PartSpec {
    let (y, z) = (30.5, 3.5);
    PartBuilder::new(
        "coolant_outlet",
        "Thermostat housing",
        "Where hot coolant leaves the head for the radiator. The thermostat inside stays shut \
         until the engine is warm, so it heats up quickly, then opens to keep it at the right \
         temperature.",
        &CAST_ALUMINIUM,
    )
    .with(lathe_x(
        &[
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.4, 1.6],
            [1.25, 2.4],
            [1.4, 2.6],
            [1.25, 2.8],
            [0.0, 2.8],
        ],
        Vec3::new(BLOCK_X, y, z),
    ))
    .with(painted(
        tube(
            &bezier(
                Vec3::new(BLOCK_X + 2.6, y, z),
                Vec3::new(BLOCK_X + 4.5, y, z),
                Vec3::new(BLOCK_X + 5.0, y + 2.5, z),
                Vec3::new(BLOCK_X + 5.0, y + 5.0, z),
                10,
            ),
            1.4,
            16,
        ),
        [0.0; 3],
        NO_ROT,
        RUBBER_C,
    ))
    .with(painted(
        hex(0.45, 1.0),
        [BLOCK_X + 1.0, y + 2.0, z],
        UP,
        [0.6, 0.45, 0.2],
    ))
    .explode([1.0, 0.4, 0.0], 0, 0.7)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Pose, Scene};

    fn index(scene: &Scene, id: &str) -> usize {
        scene
            .parts
            .iter()
            .position(|p| p.id == id)
            .unwrap_or_else(|| panic!("no part {id}"))
    }

    #[test]
    fn engine_is_valid_and_detailed() {
        let spec = engine_demo();
        spec.validate().unwrap();
        let scene = Scene::from_spec(&spec);
        assert!(scene.parts.len() >= 60, "only {} parts", scene.parts.len());
        assert!(scene
            .parts
            .iter()
            .all(|p| p.mesh.is_valid() && p.mesh.triangle_count() > 0));
        assert!(
            scene.triangle_count() > 60_000,
            "{} triangles",
            scene.triangle_count()
        );
        assert!(scene.can_run() && scene.has_cutaway());
        let m = spec.mechanism.as_ref().unwrap();
        assert!((m.displacement_cc() - 1998.0).abs() < 5.0);
    }

    #[test]
    fn engine_spec_round_trips_through_json() {
        let spec = engine_demo();
        let json = serde_json::to_string(&spec).unwrap();
        assert_eq!(AssemblySpec::from_json(&json).unwrap(), spec);
    }

    /// At every crank angle each rod's big end sits on its crank pin (which turns with the
    /// crankshaft) and its small end on its piston's wrist pin.
    #[test]
    fn rods_stay_on_crank_pins_and_wrist_pins() {
        let scene = Scene::from_spec(&engine_demo());
        let crank_i = index(&scene, "crankshaft");
        for c in 0..4 {
            let rod = index(&scene, &format!("rod_{}", c + 1));
            let piston = index(&scene, &format!("piston_{}", c + 1));
            let pin0 = Vec3::new(CYL_X[c], pin_zy(c).y, pin_zy(c).x);
            for deg in (0..720).step_by(15).map(|d| d as f32) {
                let pose = Pose::new(0.0, 0.0, deg);
                let pin =
                    scene.part_matrix_at(crank_i, &pose) * scene.parts[crank_i].rest.inverse();
                let pin = pin.transform_point3(pin0);
                let m = scene.part_matrix_at(rod, &pose);
                assert!(m.transform_point3(Vec3::ZERO).distance(pin) < 1e-3);
                let wrist = scene
                    .part_matrix_at(piston, &pose)
                    .transform_point3(Vec3::ZERO);
                let small = m.transform_point3(Vec3::new(0.0, ROD_L, 0.0));
                assert!(small.distance(wrist) < 1e-3, "cyl {} at {deg}", c + 1);
                // The crown never rises above the deck.
                assert!(wrist.y + COMP_H < DECK_Y + 0.06);
            }
        }
    }

    /// Firing order 1-3-4-2: each piston is at the top when its cylinder fires, the intake
    /// valves open on the intake stroke, the exhaust valves on the exhaust stroke, and both
    /// stay shut through compression and the start of power.
    #[test]
    fn valve_timing_follows_the_four_strokes() {
        let scene = Scene::from_spec(&engine_demo());
        let lift = |id: &str, deg: f32| {
            let i = index(&scene, id);
            let m = scene.motion_matrix(i, deg);
            m.transform_point3(Vec3::ZERO).length()
        };
        for c in 0..4 {
            let n = c + 1;
            let fire = FIRE_DEG[c];
            let p = index(&scene, &format!("piston_{n}"));
            let crown = |deg: f32| {
                scene
                    .part_matrix_at(p, &Pose::new(0.0, 0.0, deg))
                    .transform_point3(Vec3::ZERO)
                    .y
                    + COMP_H
            };
            assert!((crown(fire) - DECK_Y).abs() < 1e-3, "cyl {n} not at TDC");
            assert!(crown(fire + 180.0) < DECK_Y - 8.5);
            let (iv, ev) = (format!("intake_valves_{n}"), format!("exhaust_valves_{n}"));
            assert!((lift(&iv, fire + INTAKE_PEAK) - LIFT).abs() < 1e-4);
            assert!((lift(&ev, fire + EXHAUST_PEAK) - LIFT).abs() < 1e-4);
            for a in [0.0, 60.0, 620.0, 690.0] {
                assert!(lift(&iv, fire + a) < 1e-4, "cyl {n} intake open at {a}");
                assert!(lift(&ev, fire + a) < 1e-4, "cyl {n} exhaust open at {a}");
            }
            assert!(lift(&ev, fire + INTAKE_PEAK) < 1e-4);
            assert!(lift(&iv, fire + EXHAUST_PEAK) < 1e-4);
        }
    }

    /// Each cam lobe's nose points straight at its bucket when its valve is fully open.
    #[test]
    fn cam_lobes_point_at_the_buckets_at_full_lift() {
        for c in 0..4 {
            for side in [1.0f32, -1.0] {
                let turned = Mat3::from_rotation_x((0.5 * peak_deg(c, side)).to_radians())
                    * lobe_dir(c, side);
                assert!(turned.distance(-valve_dir(side)) < 1e-4);
            }
        }
    }

    /// Clicking through the cut-open block picks the piston inside; without the cut, the
    /// block is in the way.
    #[test]
    fn picking_sees_through_the_cutaway() {
        use crate::pick::Ray;
        let scene = Scene::from_spec(&engine_demo());
        let ray = Ray {
            origin: Vec3::new(CYL_X[0], wrist_y(0) + 1.0, 60.0),
            dir: -Vec3::Z,
        };
        let whole = Pose::new(0.0, 0.0, 0.0);
        let cut = Pose {
            cut: Some((Vec3::Z, 0.0)),
            ..whole
        };
        let hit = |pose: &Pose| {
            scene.parts[scene.pick_at(&ray, pose).unwrap().index]
                .id
                .clone()
        };
        assert_eq!(hit(&cut), "piston_1");
        assert_ne!(hit(&whole), "piston_1");
    }

    /// While it burns, each combustion glow fills its cylinder from the chamber roof down
    /// to the falling piston crown.
    #[test]
    fn combustion_fills_the_cylinder_above_the_piston() {
        let scene = Scene::from_spec(&engine_demo());
        for c in 0..4 {
            let n = c + 1;
            let flame = index(&scene, &format!("combustion_{n}"));
            let piston = index(&scene, &format!("piston_{n}"));
            for a in [0.0, 20.0, 45.0, 65.0] {
                let deg = FIRE_DEG[c] + a;
                assert!(scene.visible(flame, deg), "cyl {n} glow hidden at {a}");
                let pose = Pose::new(0.0, 0.0, deg);
                let crown = scene
                    .part_matrix_at(piston, &pose)
                    .transform_point3(Vec3::ZERO)
                    .y
                    + COMP_H;
                let bottom = scene
                    .part_matrix_at(flame, &pose)
                    .transform_point3(Vec3::new(CYL_X[c], DECK_Y, 0.0))
                    .y;
                assert!(
                    (bottom - crown).abs() < 0.05,
                    "cyl {n} at {a}: {bottom} vs {crown}"
                );
            }
            assert!(!scene.visible(flame, FIRE_DEG[c] + 200.0));
        }
    }

    /// Valve heads never reach a piston crown, and counterweights never reach a skirt.
    #[test]
    fn moving_parts_clear_each_other() {
        let scene = Scene::from_spec(&engine_demo());
        let drop = (VALVE_TILT.to_radians().cos(), VALVE_TILT.to_radians().sin());
        for c in 0..4 {
            let n = c + 1;
            let p = index(&scene, &format!("piston_{n}"));
            for deg in (0..720).step_by(2).map(|d| d as f32) {
                let crown = scene
                    .part_matrix_at(p, &Pose::new(0.0, 0.0, deg))
                    .transform_point3(Vec3::ZERO)
                    .y
                    + COMP_H
                    + 0.05;
                for kind in ["intake", "exhaust"] {
                    let v = index(&scene, &format!("{kind}_valves_{n}"));
                    let l = scene
                        .motion_matrix(v, deg)
                        .transform_point3(Vec3::ZERO)
                        .length();
                    let lowest = SEAT_Y - l * drop.0 - 1.6 * drop.1;
                    assert!(lowest > crown + 0.3, "cyl {n} {kind} valve hits at {deg}");
                }
            }
        }
    }

    /// Fully exploded, the parts that stack up the top end and down the bottom end are
    /// separated in the order they come apart.
    #[test]
    fn exploded_parts_are_separated() {
        let scene = Scene::from_spec(&engine_demo());
        let d = scene.default_explode_distance();
        let world = |id: &str| {
            let i = index(&scene, id);
            scene.parts[i]
                .mesh
                .aabb()
                .transformed(scene.part_matrix(i, 1.0, d))
        };
        let above = |upper: &str, lower: &str| {
            assert!(
                world(upper).min.y > world(lower).max.y,
                "{upper} overlaps {lower} when exploded"
            );
        };
        above("head_gasket", "block");
        above("head", "head_gasket");
        above("head", "piston_1");
        for c in 1..=4 {
            above(&format!("intake_valves_{c}"), "head");
            above(&format!("exhaust_valves_{c}"), "head");
            above("intake_cam", &format!("intake_valves_{c}"));
            above("exhaust_cam", &format!("exhaust_valves_{c}"));
            above(&format!("piston_{c}"), "block");
            above(&format!("spark_plug_{c}"), "valve_cover");
            above(&format!("coil_{c}"), &format!("spark_plug_{c}"));
        }
        above("intake_cam_caps", "intake_cam");
        above("exhaust_cam_caps", "exhaust_cam");
        above("valve_cover", "intake_cam_caps");
        above("valve_cover", "exhaust_cam_caps");
        above("block", "crankshaft");
        above("crankshaft", "main_caps");
        above("main_caps", "oil_pan");
        // Sideways: the manifolds clear the head, the front-end parts clear each other.
        assert!(world("intake").min.z > world("head").max.z);
        assert!(world("intake").min.z > world("fuel_rail").max.z);
        assert!(world("exhaust").max.z < world("head").min.z);
        assert!(world("timing_cover").max.x < world("timing_chain").min.x);
        assert!(world("crank_pulley").max.x < world("timing_cover").min.x);
        assert!(world("accessory_belt").max.x < world("crank_pulley").min.x);
        assert!(world("flywheel").min.x > world("block").max.x);
    }
}
