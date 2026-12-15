//! Walking through the memory palace on foot: a first-person walker that moves over a
//! [`PalacePlan`], stopped by walls and objects, with a camera at eye height.
//!
//! Units are the palace's (decimetres). The walker's `yaw` and `pitch` are the camera's:
//! at yaw 0 it looks towards -Z (into a house from its front), a positive yaw turns left,
//! and a positive pitch looks down.

use glam::{Vec2, Vec3};

use crate::camera::OrbitCamera;
use crate::templates::{Block, FloorPlan, PalacePlan, Stand, EYE_HEIGHT, STAND_RADIUS};

/// How wide the walker is (radius on the floor).
pub const BODY: f32 = 2.0;
/// Walking speed (decimetres a second: a brisk 2.2 m/s, since rooms are 4 m across).
pub const SPEED: f32 = 22.0;
/// Turning speed with the keys (radians a second).
pub const TURN: f32 = 1.9;
/// How close an object must be to act on it.
pub const REACH: f32 = 17.0;
/// How far to the side of straight ahead an object may be to act on it (radians).
const SIDE: f32 = 0.9;
/// Steepest look up or down.
const MAX_PITCH: f32 = 1.2;
/// How far ahead the camera's target sits: only sets the near and far planes
/// (see [`OrbitCamera::projection`]), 0.5 and 1000.
const LOOK_AHEAD: f32 = 50.0;

/// Someone walking through the palace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Walker {
    /// Where they stand (x, z).
    pub at: Vec2,
    /// The house and floor they are in; `None` out on the lawns.
    pub inside: Option<(usize, usize)>,
    pub yaw: f32,
    pub pitch: f32,
}

/// Which way to go for one step: each from -1 to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stride {
    /// Forward (+) or back (-).
    pub ahead: f32,
    /// To the right (+) or left (-).
    pub right: f32,
    /// Turn left (+) or right (-).
    pub turn: f32,
}

impl Stride {
    pub fn is_still(&self) -> bool {
        self.ahead == 0.0 && self.right == 0.0 && self.turn == 0.0
    }
}

fn inside(b: &Block, p: Vec2, margin: f32) -> bool {
    p.x > b.min[0] - margin
        && p.x < b.max[0] + margin
        && p.y > b.min[1] - margin
        && p.y < b.max[1] + margin
}

impl Walker {
    /// On the path in front of house `house`, facing its open front.
    pub fn at_door(plan: &PalacePlan, house: usize) -> Walker {
        let at = plan
            .houses
            .get(house)
            .map_or(Vec2::new(0.0, 19.0), |h| Vec2::from(h.door));
        Walker {
            at,
            inside: None,
            yaw: 0.0,
            pitch: 0.12,
        }
    }

    /// The floor the walker is on, if inside a house.
    fn floor<'a>(&self, plan: &'a PalacePlan) -> Option<&'a FloorPlan> {
        let (h, f) = self.inside?;
        plan.houses.get(h)?.floors.get(f)
    }

    /// Height of the floor under the walker.
    pub fn floor_y(&self, plan: &PalacePlan) -> f32 {
        match self.inside {
            Some((_, f)) if f > 0 => self.floor(plan).map_or(0.0, |f| f.y),
            // On the lawn and the ground floor the eye stays level, so stepping onto the
            // floor slab does not bob the view.
            _ => 0.0,
        }
    }

    /// The way the walker faces, on the floor.
    pub fn heading(&self) -> Vec2 {
        Vec2::new(-self.yaw.sin(), -self.yaw.cos())
    }

    /// Whether the walker may stand at `p` on the floor they are on.
    fn free(&self, plan: &PalacePlan, p: Vec2) -> bool {
        if !inside(&plan.ground, p, -BODY) {
            return false;
        }
        match self.inside {
            // Upstairs there is no lawn to step out onto: stay on the floor's rooms.
            Some((_, f)) if f > 0 => {
                let Some(floor) = self.floor(plan) else {
                    return false;
                };
                floor.rooms.iter().any(|r| inside(r, p, -BODY)) && clear(floor, p)
            }
            // On the ground every house's ground floor is in the way.
            _ => plan
                .houses
                .iter()
                .filter_map(|h| h.floors.first())
                .all(|floor| clear(floor, p)),
        }
    }

    /// Looks around: `dx`, `dy` in radians (a drag to the right turns right, down looks
    /// down).
    pub fn look(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + dy).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Walks for `dt` seconds. Movement along each axis is tried on its own, so the walker
    /// slides along a wall instead of sticking to it.
    pub fn step(&mut self, plan: &PalacePlan, stride: Stride, dt: f32) {
        // A slow frame still moves the walker, but never by a leap.
        let dt = dt.clamp(0.0, 0.25);
        self.look(-stride.turn.clamp(-1.0, 1.0) * TURN * dt, 0.0);
        let ahead = self.heading();
        let right = Vec2::new(-ahead.y, ahead.x);
        let mut go = ahead * stride.ahead + right * stride.right;
        if go.length_squared() > 1.0 {
            go = go.normalize();
        }
        let delta = go * SPEED * dt;
        // Small sub-steps, so a fast frame can't carry the walker through a thin wall.
        let n = (delta.length() / (BODY * 0.5)).ceil().max(1.0) as usize;
        let part = delta / n as f32;
        for _ in 0..n {
            let x = Vec2::new(self.at.x + part.x, self.at.y);
            if self.free(plan, x) {
                self.at = x;
            }
            let z = Vec2::new(self.at.x, self.at.y + part.y);
            if self.free(plan, z) {
                self.at = z;
            }
        }
        // On the ground, note which house (if any) the walker has stepped into.
        if !matches!(self.inside, Some((_, f)) if f > 0) {
            self.inside = plan
                .houses
                .iter()
                .position(|h| inside(&h.footprint, self.at, 0.0))
                .map(|h| (h, 0));
        }
    }

    /// Floors of the house the walker is in (0 on the lawns).
    pub fn floors_here(&self, plan: &PalacePlan) -> usize {
        self.inside
            .and_then(|(h, _)| plan.houses.get(h))
            .map_or(0, |h| h.floors.len())
    }

    /// Whether [`Walker::climb`] by `by` floors would go anywhere.
    pub fn can_climb(&self, plan: &PalacePlan, by: i32) -> bool {
        let Some((_, f)) = self.inside else {
            return false;
        };
        let to = f as i32 + by;
        to >= 0 && (to as usize) < self.floors_here(plan)
    }

    /// Takes the stairs up (`by` > 0) or down. The walker arrives above or below where
    /// they stood if that floor has a free spot there, else in the middle of its first
    /// room. Returns whether they moved.
    pub fn climb(&mut self, plan: &PalacePlan, by: i32) -> bool {
        if !self.can_climb(plan, by) {
            return false;
        }
        let Some((h, f)) = self.inside else {
            return false;
        };
        let to = (f as i32 + by) as usize;
        let was = *self;
        self.inside = Some((h, to));
        if self.free(plan, self.at) {
            return true;
        }
        let Some(room) = plan.houses[h].floors[to].rooms.first() else {
            *self = was;
            return false;
        };
        self.at = Vec2::new(
            (room.min[0] + room.max[0]) / 2.0,
            (room.min[1] + room.max[1]) / 2.0,
        );
        true
    }

    /// The object the walker is facing, within reach: the nearest one on their floor that
    /// is not far off to the side.
    pub fn facing(&self, plan: &PalacePlan) -> Option<Stand> {
        let ahead = self.heading();
        let floors: Vec<&FloorPlan> = match self.inside {
            Some((_, f)) if f > 0 => self.floor(plan).into_iter().collect(),
            _ => plan
                .houses
                .iter()
                .filter_map(|h| h.floors.first())
                .collect(),
        };
        floors
            .into_iter()
            .flat_map(|f| f.stands.iter())
            .filter_map(|s| {
                let to = Vec2::from(s.at) - self.at;
                let d = to.length();
                let ok = d <= REACH && (d < 1e-3 || ahead.angle_to(to).abs() <= SIDE);
                ok.then_some((d, *s))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s)| s)
    }

    /// Whether `stand` is close enough to act on (whichever way the walker faces).
    pub fn reaches(&self, stand: &Stand) -> bool {
        (Vec2::from(stand.at) - self.at).length() <= REACH * 1.6
    }

    /// Where the walker's eyes are.
    pub fn eye(&self, plan: &PalacePlan) -> Vec3 {
        Vec3::new(self.at.x, self.floor_y(plan) + EYE_HEIGHT, self.at.y)
    }

    /// The camera at the walker's eyes. An [`OrbitCamera`] looks at its target from a
    /// distance, so the target is put that far ahead of the eyes.
    pub fn camera(&self, plan: &PalacePlan) -> OrbitCamera {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let back = Vec3::new(sy * cp, sp, cy * cp);
        OrbitCamera {
            target: self.eye(plan) - back * LOOK_AHEAD,
            yaw: self.yaw,
            pitch: self.pitch,
            distance: LOOK_AHEAD,
            fov_y: 68f32.to_radians(),
        }
    }
}

/// Nothing on `floor` is in the way at `p`.
fn clear(floor: &FloorPlan, p: Vec2) -> bool {
    floor.blocks.iter().all(|b| !inside(b, p, BODY))
        && floor
            .stands
            .iter()
            .all(|s| (Vec2::from(s.at) - p).length() > STAND_RADIUS + BODY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates::{palace_plan, PalaceHouse, PalaceObject};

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

    fn walk(w: &mut Walker, plan: &PalacePlan, stride: Stride, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            w.step(plan, stride, 1.0 / 60.0);
        }
    }

    const AHEAD: Stride = Stride {
        ahead: 1.0,
        right: 0.0,
        turn: 0.0,
    };

    #[test]
    fn walks_in_through_the_front_and_stops_at_the_back_wall() {
        let plan = palace_plan(&[house(4)]);
        let mut w = Walker::at_door(&plan, 0);
        assert_eq!(w.inside, None);
        assert!(w.at.y > 0.0, "starts on the path in front");
        walk(&mut w, &plan, AHEAD, 5.0);
        assert_eq!(w.inside, Some((0, 0)));
        // The back wall's inner face is at z = -40 + 1.2; the walker stops a body short.
        assert!((w.at.y - (-40.0 + 1.2 + BODY)).abs() < 0.6, "{:?}", w.at);
        // The camera is at eye height, looking the way the walker faces.
        let cam = w.camera(&plan);
        assert!((cam.eye() - w.eye(&plan)).length() < 1e-3);
        assert!((cam.eye().y - EYE_HEIGHT).abs() < 1e-3);
        let look = (cam.target - cam.eye()).normalize();
        assert!(look.z < -0.9);
    }

    #[test]
    fn objects_are_walked_round_and_faced() {
        let plan = palace_plan(&[house(4)]);
        let mut w = Walker::at_door(&plan, 0);
        // Object 0 stands at (10.5, -30.5): walk straight at it from mid-room.
        w.at = Vec2::new(10.5, -21.0);
        walk(&mut w, &plan, AHEAD, 5.0);
        let stand = plan.houses[0].floors[0].stands[0];
        let gap = (Vec2::from(stand.at) - w.at).length();
        let touching = STAND_RADIUS + BODY;
        assert!((touching - 0.01..touching + 1.0).contains(&gap), "{gap}");
        assert_eq!(w.facing(&plan).map(|s| s.item), Some(0));
        // Turned round, it is the object by the side wall that is faced.
        w.look(std::f32::consts::PI, 0.0);
        assert_eq!(w.facing(&plan).map(|s| s.item), Some(2));
        // Facing the open side of the room, nothing is.
        w.at = Vec2::new(20.0, -20.0);
        w.yaw = std::f32::consts::PI;
        assert_eq!(w.facing(&plan), None);
    }

    #[test]
    fn a_doorway_leads_to_the_next_room_and_a_divider_does_not() {
        let plan = palace_plan(&[house(8)]);
        let mut w = Walker::at_door(&plan, 0);
        // In the left room, level with the doorway (z = -20), walking right (+X).
        w.at = Vec2::new(30.0, -20.0);
        w.yaw = -std::f32::consts::FRAC_PI_2;
        walk(&mut w, &plan, AHEAD, 1.0);
        assert!(w.at.x > 45.0, "through the doorway: {:?}", w.at);
        // Level with a divider (z = -3), the same walk stops at it.
        w.at = Vec2::new(30.0, -3.0);
        walk(&mut w, &plan, AHEAD, 1.0);
        assert!(w.at.x < 40.0, "stopped by the divider: {:?}", w.at);
    }

    #[test]
    fn stairs_go_up_and_down_and_upstairs_has_edges() {
        // 17 objects: a second floor with one room over the front-left room.
        let plan = palace_plan(&[house(17)]);
        let mut w = Walker::at_door(&plan, 0);
        assert!(!w.can_climb(&plan, 1), "not from the lawn");
        w.at = Vec2::new(60.0, -20.0);
        w.step(&plan, Stride::default(), 0.016);
        assert_eq!(w.inside, Some((0, 0)));
        assert!(w.can_climb(&plan, 1) && !w.can_climb(&plan, -1));
        assert!(w.climb(&plan, 1));
        // Nothing is above the right-hand room: the walker arrives in the upstairs room.
        assert_eq!(w.inside, Some((0, 1)));
        assert!(w.at.x < 40.0);
        assert!(w.eye(&plan).y > 28.0 + EYE_HEIGHT);
        // Walking towards the open front stops at the edge of the floor.
        w.yaw = std::f32::consts::PI;
        walk(&mut w, &plan, AHEAD, 4.0);
        assert!(w.at.y < 0.0 && w.at.y > -BODY - 0.6, "{:?}", w.at);
        assert_eq!(w.inside, Some((0, 1)));
        assert!(w.climb(&plan, -1));
        assert_eq!(w.inside, Some((0, 0)));
    }

    #[test]
    fn the_lawn_has_an_edge() {
        let plan = palace_plan(&[house(1)]);
        let mut w = Walker::at_door(&plan, 0);
        w.yaw = std::f32::consts::PI;
        walk(&mut w, &plan, AHEAD, 10.0);
        assert!(w.at.y <= plan.ground.max[1] - BODY + 0.01);
    }
}
