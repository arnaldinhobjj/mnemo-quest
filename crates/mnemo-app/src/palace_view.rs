//! The memory palace in the 3D workspace: one odd house per topic, one strange object per
//! idea. Hovering an object shows its title next to the pointer; clicking it opens the
//! lesson it stands for. Lessons arrive from chat replies (a ```` ```palace ```` block) and
//! are kept in `~/Mnemo/Palace/palace.json`.
//!
//! **Walk and recall**: a walk goes through one house stop by stop, in room order, with the
//! roof off and the titles hidden. At each object the learner says (or types) what it stands
//! for, reveals the answer and the lesson, and marks whether they remembered it. Results are
//! kept per item; the missed ones can be walked again straight away.
//!
//! **Spaced repetition**: each answer sets when the object is next due (see
//! `mnemo_core::palace`). "Review due" walks only the due objects, across every house, in
//! walking order, moving from house to house as it goes.
//!
//! **Moving between stops**: the camera glides from one stop to the next ([`Glide`]) rather
//! than cutting, easing out and in, and rising and stepping back a little mid-way so the
//! move reads as walking over to the next object. Entering another house or floor glides in
//! from an overview of it. The house card shows when each
//! object is due, and the bottom bar how many are due now.
//!
//! **Explore on foot**: the learner walks through the palace in first person
//! ([`Explore`], `mnemo_3d::explore`): W A S D or the arrow keys to walk, drag to look,
//! Page Up / Page Down for the stairs. Titles stay hidden; walking up to an object and
//! pressing E (or clicking it) asks what it stands for, exactly as a stop on a walk does,
//! and the answer is recorded and scheduled the same way.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::font::Weight;
use iced::time::Instant;
use iced::widget::{
    button, column, container, markdown, mouse_area, pick_list, row, scrollable, shader, slider,
    text, text_editor, text_input, tooltip, Space, Stack,
};
use iced::{Alignment, Element, Font, Length, Padding, Point};
use mnemo_3d::explore::{Stride, Walker};
use mnemo_3d::templates::{self, PalaceHouse, PalaceObject, PalacePick, PalacePlan};
use mnemo_3d::{Pose, Scene};
use mnemo_app::marking::{self, Marking};
use mnemo_app::viewer::{next_scene_key, CameraMove, Viewer, ViewerMessage};
use mnemo_core::chat_store::now_secs;
use mnemo_core::palace::{Grade, Item, ItemEdit, Object, Palace, Placed, REVIEW_LIMIT};

use crate::ui::{self, icon, FAINT, MUTED, TEXT};
use crate::{App, Message};

#[derive(Debug, Clone)]
pub enum PalaceMsg {
    Viewer(ViewerMessage),
    SetExplode(f32),
    ResetView,
    /// Open the lesson of item `item` in house `house`.
    OpenItem(usize, usize),
    Close,
    /// First press asks for confirmation; the second removes the open item.
    Remove,
    /// Put the example item (radio waves) in an empty palace.
    AddExample,
    /// Show every house again after looking at one.
    ShowAll,
    /// The pointer went over the lesson card or left it (hides the tooltip).
    OverCard(bool),
    /// Walk through house `h` and recall what each object stands for.
    StartWalk(usize),
    /// Walk through the objects due for review: in house `h`, or in every house.
    StartReview(Option<usize>),
    /// Walk again through the stops missed in the walk just finished.
    WalkMissed,
    WalkInput(String),
    /// Show the answer at the current stop.
    WalkReveal,
    /// How well the learner recalled the current stop; go on.
    WalkGrade(Grade),
    /// Stop walking (from the card's close button or Done).
    EndWalk,
    /// End the walk and open one item's lesson.
    WalkOpen(usize, usize),
    /// Edit the open item.
    EditItem,
    /// Rename house `h` or change its style.
    EditHouse(usize),
    /// A field of the form changed.
    EditText(Field, String),
    EditLesson(text_editor::Action),
    /// The house's style (an index into the catalogue's styles).
    EditStyle(usize),
    /// Write the picture in words from the chosen pieces.
    EditDescribe,
    EditSave,
    EditCancel,
    /// Walk through the palace on foot.
    Explore,
    /// Back to the view from outside.
    LeaveExplore,
    /// A walking key went down or came up.
    Move(Dir, bool),
    /// Ask about the object the walker is facing.
    Interact,
    /// Take the stairs up (1) or down (-1).
    Stairs(i32),
}

/// The ways to move on foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Ahead,
    Back,
    Left,
    Right,
    TurnLeft,
    TurnRight,
}

/// Walking through the palace on foot.
pub struct Explore {
    plan: PalacePlan,
    walker: Walker,
    /// The walking keys held down, indexed as [`Dir`].
    held: [bool; 6],
    /// When the walker last moved (for the length of the next step).
    last: Option<Instant>,
    /// Objects asked about on this visit.
    done: Vec<Stop>,
    /// The frame rate while walking: the time and number of frames since it was last
    /// read, and the last reading in frames a second.
    paced: (f32, u32),
    fps: Option<f32>,
    /// How much of the full resolution the view is drawn at while moving. It steps down
    /// when frames come slower than [`TARGET_FPS`], and a still view is always sharp.
    scale: f32,
    /// Readings in a row on target (positive) or short of it (negative).
    run: i32,
    /// The view is still drawn for moving: set by a step, and cleared a moment after the
    /// last one (a held key can repeat as release and press), when one sharp frame follows.
    moving: bool,
}

/// How long after the last step the view counts as moving.
const SETTLE: Duration = Duration::from_millis(150);
/// The frame rate walking should hold: below it the view is drawn with fewer pixels.
const TARGET_FPS: f32 = 60.0;
/// Frames between two readings of the frame rate, and the longest that many may take
/// (so a very slow start is put right within a second).
const PACE_FRAMES: u32 = 20;
const PACE_TIME: f32 = 1.0;
/// The least of the full resolution the moving view is ever drawn at.
const MIN_SCALE: f32 = 0.5;
/// Readings on target in a row before a lowered resolution is tried higher again.
const STEADY: i32 = 15;

impl Explore {
    /// Counts a frame that took `dt` seconds while walking, and every [`PACE_FRAMES`] (or
    /// [`PACE_TIME`]) reads the frame rate and lowers the resolution if it fell short.
    fn pace(&mut self, dt: f32) {
        self.paced.0 += dt;
        self.paced.1 += 1;
        if self.paced.1 < PACE_FRAMES && self.paced.0 < PACE_TIME {
            return;
        }
        let fps = self.paced.1 as f32 / self.paced.0.max(1e-6);
        self.paced = (0.0, 0);
        self.fps = Some(fps);
        (self.scale, self.run) = next_scale(self.scale, self.run, fps);
    }

    /// The resolution to draw at now: full when standing still.
    fn render_scale(&self) -> f32 {
        if self.moving {
            self.scale
        } else {
            1.0
        }
    }

    fn stride(&self) -> Stride {
        let axis = |plus: Dir, minus: Dir| {
            f32::from(u8::from(self.held[plus as usize]))
                - f32::from(u8::from(self.held[minus as usize]))
        };
        Stride {
            ahead: axis(Dir::Ahead, Dir::Back),
            right: axis(Dir::Right, Dir::Left),
            turn: axis(Dir::TurnLeft, Dir::TurnRight),
        }
    }

    /// The object in front of the walker, within reach.
    fn facing(&self) -> Option<Stop> {
        self.walker.facing(&self.plan).map(|s| (s.house, s.item))
    }
}

/// The resolution to draw at after a reading of `fps` at `scale`, and the new count of
/// readings in a row on target (`run` > 0) or short of it (`run` < 0). One slow reading
/// changes nothing (a single hitch is not a slow machine); a second lowers the resolution
/// in proportion to the shortfall: pixels are what a slow graphics card runs out of, and
/// their number goes with the square of the scale. After [`STEADY`] readings on target a
/// lowered resolution is tried a step higher again.
fn next_scale(scale: f32, run: i32, fps: f32) -> (f32, i32) {
    // A little slack for an uneven frame.
    if fps >= TARGET_FPS * 0.95 {
        let run = run.max(0) + 1;
        if run >= STEADY && scale < 1.0 {
            return ((scale * 1.1).min(1.0), 0);
        }
        return (scale, run);
    }
    if run >= 0 {
        return (scale, -1);
    }
    let lower = scale * (fps / TARGET_FPS).sqrt().clamp(0.7, 0.95);
    (lower.max(MIN_SCALE), -1)
}

/// The message for a key pressed or released while exploring on foot, if it is one of the
/// walking keys.
pub fn explore_key(key: &iced::keyboard::Key, pressed: bool) -> Option<PalaceMsg> {
    use iced::keyboard::key::Named;
    use iced::keyboard::Key;
    let dir = match key {
        Key::Named(Named::ArrowUp) => Some(Dir::Ahead),
        Key::Named(Named::ArrowDown) => Some(Dir::Back),
        Key::Named(Named::ArrowLeft) => Some(Dir::TurnLeft),
        Key::Named(Named::ArrowRight) => Some(Dir::TurnRight),
        Key::Character(c) => match c.to_lowercase().as_str() {
            "w" => Some(Dir::Ahead),
            "s" => Some(Dir::Back),
            "a" => Some(Dir::Left),
            "d" => Some(Dir::Right),
            _ => None,
        },
        _ => None,
    };
    if let Some(dir) = dir {
        return Some(PalaceMsg::Move(dir, pressed));
    }
    if !pressed {
        return None;
    }
    match key {
        Key::Named(Named::Enter | Named::Space) => Some(PalaceMsg::Interact),
        Key::Named(Named::PageUp) => Some(PalaceMsg::Stairs(1)),
        Key::Named(Named::PageDown) => Some(PalaceMsg::Stairs(-1)),
        Key::Named(Named::Escape) => Some(PalaceMsg::LeaveExplore),
        Key::Character(c) if c.eq_ignore_ascii_case("e") => Some(PalaceMsg::Interact),
        _ => None,
    }
}

/// The one-line fields of the edit forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Image,
    /// The house the item is in (typing another topic moves it).
    Topic,
    Base,
    Covering,
    OnTop,
    /// A house's topic.
    HouseTopic,
}

/// How the covering and topper pickers say "none".
const NOTHING: &str = "nothing";

/// The form open in the side card.
pub enum Editing {
    Item {
        at: (usize, usize),
        edit: Box<ItemEdit>,
        /// The object as it was when the form opened (to offer new words once it changes).
        was: Object,
        lesson: text_editor::Content,
        error: Option<String>,
    },
    House {
        house: usize,
        topic: String,
        style: usize,
        error: Option<String>,
    },
}

/// Widget id of the answer box on a walk, so each stop can focus it.
pub const WALK_INPUT: &str = "palace-walk-answer";

/// A stop on a walk: (house, item).
pub type Stop = (usize, usize);

/// A walk through the palace, one object at a time.
pub struct Walk {
    /// "Walking the Physics house", "Reviewing what's due"…
    title: String,
    /// Stops in walking order.
    order: Vec<Stop>,
    step: usize,
    answer: String,
    /// The lesson, once the answer is shown at this stop.
    revealed: Option<Box<markdown::Content>>,
    /// How each stop answered so far went.
    results: Vec<(Stop, Grade)>,
    /// Claude's mark for the typed answer at this stop, if it was asked.
    mark: Option<Marking>,
}

impl Walk {
    fn current(&self) -> Option<Stop> {
        self.order.get(self.step).copied()
    }

    fn finished(&self) -> bool {
        self.step >= self.order.len()
    }

    fn missed(&self) -> Vec<Stop> {
        self.results
            .iter()
            .filter(|(_, g)| *g == Grade::Missed)
            .map(|(i, _)| *i)
            .collect()
    }

    /// How many stops so far went `grade`.
    fn count(&self, grade: Grade) -> usize {
        self.results.iter().filter(|(_, g)| *g == grade).count()
    }
}

/// The camera's angle and zoom.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    yaw: f32,
    pitch: f32,
    zoom: f32,
}

/// Time to glide to the next stop in the same room or floor, and into another house or
/// floor (a longer way to go).
const GLIDE_NEAR: Duration = Duration::from_millis(1300);
const GLIDE_FAR: Duration = Duration::from_millis(1900);
/// How far the camera rises (radians of pitch) and steps back (distance times 1 + this)
/// at the middle of a glide.
const GLIDE_LIFT: f32 = 0.3;
const GLIDE_STEP_BACK: f32 = 0.45;

/// A camera move between two stops of a walk.
struct Glide {
    /// What the camera framed when the move began: a part of the current scene, or the
    /// whole scene (after the scene was rebuilt for another house or floor).
    from_part: Option<usize>,
    from: View,
    to: View,
    start: Instant,
    length: Duration,
    /// Eased progress, 0 → 1, as of the last frame.
    e: f32,
}

impl Glide {
    /// Eased progress at `now` (smootherstep: starts and stops gently).
    fn progress(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32()
            / self.length.as_secs_f32().max(1e-3))
        .clamp(0.0, 1.0);
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    /// What the viewer needs to draw the move as of the last frame.
    fn camera_move(&self) -> CameraMove {
        let arc = (std::f32::consts::PI * self.e).sin();
        CameraMove {
            from_part: self.from_part,
            from: (self.from.yaw, self.from.pitch, self.from.zoom),
            to: (self.to.yaw, self.to.pitch, self.to.zoom),
            w: 1.0 - self.e,
            step_back: 1.0 + GLIDE_STEP_BACK * arc,
        }
    }

    /// The camera angles at eased progress `e` (the zoom is only used once it ends).
    fn view_at(&self, e: f32) -> View {
        let arc = (std::f32::consts::PI * e).sin();
        // Turn the short way round.
        let mut dyaw = (self.to.yaw - self.from.yaw) % std::f32::consts::TAU;
        if dyaw > std::f32::consts::PI {
            dyaw -= std::f32::consts::TAU;
        } else if dyaw < -std::f32::consts::PI {
            dyaw += std::f32::consts::TAU;
        }
        View {
            yaw: self.from.yaw + dyaw * e,
            pitch: (self.from.pitch + (self.to.pitch - self.from.pitch) * e + GLIDE_LIFT * arc)
                .min(1.35),
            zoom: self.from.zoom + (self.to.zoom - self.from.zoom) * e,
        }
    }
}

/// How a finished walk went, for the Activity panel.
pub struct WalkReport {
    /// "Walked the Physics house", "Reviewed 5 due objects"…
    pub title: String,
    pub remembered: usize,
    /// Half remembered (not in `remembered`).
    pub half: usize,
    pub total: usize,
    pub missed: Vec<String>,
}

/// What the card beside the view shows.
pub enum Open {
    Item {
        house: usize,
        item: usize,
        content: Box<markdown::Content>,
    },
    House(usize),
}

pub struct PalaceView {
    pub dir: PathBuf,
    pub palace: Palace,
    pub scene: Arc<Scene>,
    picks: Vec<PalacePick>,
    key: u64,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    explode: f32,
    distance: f32,
    /// Part under the pointer, and where the pointer is in the view.
    hovered: Option<usize>,
    pointer: Point,
    pub open: Option<Open>,
    /// An item or house being edited (shown in place of the card).
    pub editing: Option<Editing>,
    confirm_remove: bool,
    over_card: bool,
    /// Showing only this house, close up (after clicking it).
    focus: Option<usize>,
    pub walk: Option<Walk>,
    /// The house and floor the walk's scene was built for (floors above are left off).
    walk_floor: Option<(usize, usize)>,
    /// The camera moving to the walk's current stop.
    glide: Option<Glide>,
    /// The part the walk camera frames, and the scene (key) it belongs to.
    framed: Option<(u64, usize)>,
    /// Walking through the palace on foot.
    pub explore: Option<Explore>,
    pub error: Option<String>,
}

const YAW: f32 = 0.62;
const PITCH: f32 = 0.3;

/// What the 3D builder needs from the stored palace.
pub fn houses(palace: &Palace) -> Vec<PalaceHouse> {
    palace
        .houses
        .iter()
        .map(|h| PalaceHouse {
            topic: h.topic.clone(),
            style: h.style,
            objects: h
                .items
                .iter()
                .map(|i| PalaceObject {
                    title: i.title.clone(),
                    base: i.object.base.clone(),
                    covering: i.object.covering.clone(),
                    on_top: i.object.on_top.clone(),
                })
                .collect(),
        })
        .collect()
}

/// The user's own example: radio waves as a bed covered in chocolate with a radio on top.
pub fn example_item() -> (String, Item) {
    (
        "Physics".into(),
        Item {
            title: "Radio waves".into(),
            image: "A bed covered in chocolate with a radio on top of it".into(),
            object: Object {
                base: "bed".into(),
                covering: Some("chocolate".into()),
                on_top: Some("radio".into()),
            },
            content: "Radio waves are one of the kinds of **electromagnetic radiation**, like \
light, but with much longer wavelengths: from about a millimetre to many kilometres. They \
travel at the speed of light and pass through walls, clouds and the night sky.\n\n\
- A transmitter makes electrons rush back and forth in an aerial; the moving charges send \
out waves.\n\
- A receiver's aerial feels the waves push its own electrons, a tiny current the radio \
amplifies.\n\
- Sound or data rides on the wave by changing its strength (**AM**) or its frequency \
(**FM**).\n\n\
The radio on the bed sings the news; the chocolate melting under it is the long, slow \
wave: long wavelengths, low energy."
                .into(),
            created: 0,
            chat: None,
            first_title: String::new(),
            recall: Default::default(),
        },
    )
}

impl PalaceView {
    /// What is typed at the walk's current stop, while its answer is still hidden.
    pub fn walk_answer(&self) -> Option<&str> {
        self.walk
            .as_ref()
            .filter(|w| w.revealed.is_none())
            .map(|w| w.answer.as_str())
    }

    /// Replaces the walk's typed answer (what the learner said, by voice).
    pub fn set_walk_answer(&mut self, answer: String) {
        if let Some(w) = &mut self.walk {
            w.answer = answer;
        }
    }

    pub fn new(dir: PathBuf) -> Self {
        let (palace, error) = match Palace::load(&dir) {
            Ok(p) => (p, None),
            Err(e) => (
                Palace::default(),
                Some(format!("Couldn't read the palace: {e}")),
            ),
        };
        let mut v = Self {
            dir,
            palace,
            scene: Arc::new(Scene::from_spec_detailed(&templates::palace(&[]).0)),
            picks: vec![],
            key: 0,
            yaw: YAW,
            pitch: PITCH,
            zoom: 1.0,
            explode: 0.0,
            distance: 1.0,
            hovered: None,
            pointer: Point::ORIGIN,
            open: None,
            editing: None,
            confirm_remove: false,
            over_card: false,
            focus: None,
            walk: None,
            walk_floor: None,
            glide: None,
            framed: None,
            explore: None,
            error,
        };
        v.rebuild();
        v
    }

    /// Rebuilds the 3D palace after the stored one changed.
    fn rebuild(&mut self) {
        let mut all = houses(&self.palace);
        self.focus = self.focus.filter(|&h| h < all.len());
        self.walk_floor = None;
        let (spec, picks) = match self.focus {
            Some(h) => {
                // On a walk the roof and the floors above the stop come off, so its room
                // can be seen into.
                if let Some((sh, si)) = self.walk.as_ref().and_then(Walk::current) {
                    if sh == h {
                        let floor = templates::item_floor(si);
                        all[h]
                            .objects
                            .truncate(templates::items_through_floor(floor));
                        self.walk_floor = Some((h, floor));
                    }
                }
                let (spec, picks) = templates::palace_with_roofs(&all[h..=h], self.walk.is_none());
                // Picks name house 0 of the one-house scene; point them at house h.
                let picks = picks
                    .into_iter()
                    .map(|p| match p {
                        PalacePick::Item { item, .. } => PalacePick::Item { house: h, item },
                        PalacePick::House(_) => PalacePick::House(h),
                    })
                    .collect();
                (spec, picks)
            }
            None => templates::palace(&all),
        };
        let scene = Scene::from_spec_detailed(&spec);
        self.distance = scene.default_explode_distance();
        self.scene = Arc::new(scene);
        self.picks = picks;
        self.key = next_scene_key();
        self.hovered = None;
        // The houses may have grown under the walker's feet.
        if let Some(e) = &mut self.explore {
            e.plan = templates::palace_plan(&houses(&self.palace));
        }
    }

    /// Whether the learner is walking through the palace on foot.
    pub fn exploring(&self) -> bool {
        self.explore.is_some()
    }

    /// Puts the learner on the path in front of the house in view (or the first one), with
    /// every house standing and the roofs on.
    fn start_explore(&mut self) {
        if self.palace.houses.is_empty() {
            return;
        }
        let house = self.focus.unwrap_or(0);
        self.end_walk();
        self.open = None;
        self.editing = None;
        self.over_card = false;
        self.explode = 0.0;
        self.focus = None;
        let plan = templates::palace_plan(&houses(&self.palace));
        self.explore = Some(Explore {
            walker: Walker::at_door(&plan, house),
            plan,
            held: [false; 6],
            last: None,
            done: Vec::new(),
            paced: (0.0, 0),
            fps: None,
            scale: 1.0,
            run: 0,
            moving: false,
        });
        self.rebuild();
    }

    fn leave_explore(&mut self) {
        if self.explore.take().is_some() {
            self.walk = None;
            self.yaw = YAW;
            self.pitch = PITCH;
            self.zoom = 1.0;
        }
    }

    /// Asks what the object at `stop` stands for, where the walker stands: a walk of one
    /// stop, without moving the camera.
    fn ask_on_foot(&mut self, stop: Stop) {
        let Some(house) = self.palace.houses.get(stop.0) else {
            return;
        };
        if stop.1 >= house.items.len() {
            return;
        }
        if let Some(e) = &mut self.explore {
            e.held = [false; 6];
            e.last = None;
        }
        self.walk = Some(Walk {
            title: format!("On foot · {} house", house.topic),
            order: vec![stop],
            step: 0,
            answer: String::new(),
            revealed: None,
            results: Vec::new(),
            mark: None,
        });
    }

    fn save(&mut self) {
        self.error = self
            .palace
            .save(&self.dir)
            .err()
            .map(|e| format!("Couldn't save the palace: {e}"));
    }

    /// Stores items from a reply (or the example) and rebuilds the view. Returns where
    /// each one went.
    pub fn add(&mut self, topic: &str, items: Vec<Item>) -> Vec<Placed> {
        let placed = items
            .into_iter()
            .map(|i| self.palace.add(topic, i))
            .collect();
        self.save();
        self.rebuild();
        self.open = None;
        placed
    }

    fn part_of(&self, house: usize, item: usize) -> Option<usize> {
        self.picks
            .iter()
            .position(|p| *p == PalacePick::Item { house, item })
    }

    /// Shows only house `h` (or every house), keeping the camera's angle.
    fn set_focus(&mut self, focus: Option<usize>) {
        if self.focus != focus {
            self.focus = focus;
            self.zoom = 1.0;
            self.rebuild();
        }
    }

    /// The walk's current stop while its answer isn't shown yet, with what Claude needs to
    /// mark a typed answer: (stop, title, picture in words, lesson, answer). `None` when
    /// nothing was typed.
    pub fn answer_to_mark(&self) -> Option<(Stop, String, String, String, String)> {
        let w = self.walk.as_ref()?;
        if w.revealed.is_some() || w.answer.trim().is_empty() {
            return None;
        }
        let stop = w.current()?;
        let it = self.palace.houses.get(stop.0)?.items.get(stop.1)?;
        Some((
            stop,
            it.title.clone(),
            it.image.clone(),
            it.content.clone(),
            w.answer.clone(),
        ))
    }

    /// Records Claude's mark for `stop`, if the walk is still there.
    pub fn set_mark(&mut self, stop: Stop, mark: Marking) {
        if let Some(w) = self.walk.as_mut().filter(|w| w.current() == Some(stop)) {
            w.mark = Some(mark);
        }
    }

    pub fn open_item(&mut self, house: usize, item: usize) {
        self.leave_explore();
        if self
            .palace
            .houses
            .get(house)
            .is_none_or(|h| item >= h.items.len())
        {
            return;
        }
        if self.focus.is_some() || self.palace.houses.len() > 1 {
            self.set_focus(Some(house));
        }
        let i = &self.palace.houses[house].items[item];
        let body = if i.content.trim().is_empty() {
            "*No lesson was stored with this object.*".to_string()
        } else {
            i.content.clone()
        };
        self.open = Some(Open::Item {
            house,
            item,
            content: Box::new(markdown::Content::parse(&body)),
        });
        self.confirm_remove = false;
        self.editing = None;
    }

    /// Saves the open form: the item's words, object and house, or the house's name and
    /// style. On a problem the form stays open and says what it is.
    fn save_edit(&mut self) {
        let result = match self.editing.as_mut() {
            None => return,
            Some(Editing::Item {
                at, edit, lesson, ..
            }) => {
                let mut e = (**edit).clone();
                e.content = lesson.text();
                self.palace.edit_item(*at, e).map(Some)
            }
            Some(Editing::House {
                house,
                topic,
                style,
                ..
            }) => {
                let (h, s) = (*house, *style);
                self.palace
                    .rename_house(h, topic)
                    .map(|()| {
                        self.palace.set_style(h, s);
                    })
                    .map(|()| None)
            }
        };
        match result {
            Err(e) => match self.editing.as_mut() {
                Some(Editing::Item { error, .. } | Editing::House { error, .. }) => {
                    *error = Some(e)
                }
                None => {}
            },
            Ok(moved) => {
                self.editing = None;
                self.save();
                // A move can empty a house, so the indices of those after it shift.
                self.focus = self.focus.filter(|&f| f < self.palace.houses.len());
                self.rebuild();
                if let Some((h, i)) = moved {
                    self.open_item(h, i);
                }
            }
        }
    }

    /// Starts a walk over `order`'s stops.
    fn start_walk(&mut self, title: String, order: Vec<Stop>) {
        let order: Vec<Stop> = order
            .into_iter()
            .filter(|&(h, i)| self.palace.houses.get(h).is_some_and(|h| i < h.items.len()))
            .collect();
        let Some(&(first, _)) = order.first() else {
            return;
        };
        self.open = None;
        self.editing = None;
        self.over_card = false;
        self.explode = 0.0;
        self.walk = Some(Walk {
            title,
            order,
            step: 0,
            answer: String::new(),
            revealed: None,
            results: Vec::new(),
            mark: None,
        });
        // Rebuild even if this house was already shown: the roof comes off.
        self.focus = Some(first);
        self.rebuild();
        self.aim();
    }

    /// Points the camera at the current stop, from a side the rooms are open on, moving to
    /// its house first when the walk crosses into another one.
    fn aim(&mut self) {
        let Some((house, item)) = self.walk.as_ref().and_then(Walk::current) else {
            return;
        };
        if self.focus != Some(house)
            || self.walk_floor != Some((house, templates::item_floor(item)))
        {
            self.focus = Some(house);
            self.rebuild();
        }
        // Start from where the camera is now: the previous stop if it is still in this
        // scene, otherwise an overview of the (new) scene.
        let from_part = self
            .framed
            .filter(|&(key, _)| key == self.key)
            .map(|(_, part)| part);
        let from = View {
            yaw: self.yaw,
            pitch: self.pitch,
            zoom: self.zoom,
        };
        let (yaw, pitch) = templates::item_view(item);
        let to = View {
            yaw,
            pitch,
            zoom: 2.4,
        };
        self.framed = self.part_of(house, item).map(|p| (self.key, p));
        self.glide = Some(Glide {
            from_part,
            from,
            to,
            start: Instant::now(),
            length: if from_part.is_some() {
                GLIDE_NEAR
            } else {
                GLIDE_FAR
            },
            e: 0.0,
        });
    }

    /// Moves a glide on to `now`; called every frame while one is under way.
    pub fn frame(&mut self, now: Instant) {
        if let Some(e) = &mut self.explore {
            let since = e.last.map(|t| now.saturating_duration_since(t));
            let dt = since.map_or(0.0, |d| d.as_secs_f32());
            if !e.stride().is_still() {
                e.moving = true;
            } else if since.is_none_or(|d| d > SETTLE) {
                e.moving = false;
            }
            if !e.stride().is_still() || !e.moving {
                e.last = Some(now);
            }
            let stride = e.stride();
            e.walker.step(&e.plan, stride, dt);
            // A first frame after standing still, or a hitch, says nothing about the pace.
            if !stride.is_still() && dt > 0.0 && dt < 1.0 {
                e.pace(dt);
            } else if !e.moving {
                e.paced = (0.0, 0);
            }
        }
        let Some(g) = &mut self.glide else {
            return;
        };
        g.e = g.progress(now);
        let v = g.view_at(g.e);
        if g.e >= 1.0 {
            self.glide = None;
        }
        (self.yaw, self.pitch, self.zoom) = (v.yaw, v.pitch, v.zoom);
    }

    /// Jumps to the end of a glide (when the learner takes the camera mid-way).
    fn finish_glide(&mut self) {
        if let Some(g) = self.glide.take() {
            (self.yaw, self.pitch, self.zoom) = (g.to.yaw, g.to.pitch, g.to.zoom);
        }
    }

    /// A camera move is under way (the app then asks for a frame every refresh).
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
            || self
                .explore
                .as_ref()
                .is_some_and(|e| e.moving || (self.walk.is_none() && !e.stride().is_still()))
    }

    fn end_walk(&mut self) {
        self.glide = None;
        self.framed = None;
        if self.explore.is_some() {
            // On foot the question closes and the walker stays where they are.
            self.walk = None;
            return;
        }
        if let Some(w) = self.walk.take() {
            // A review across houses ends with every house in view again.
            if w.order.iter().any(|&(h, _)| h != w.order[0].0) {
                self.focus = None;
            }
            self.yaw = YAW;
            self.pitch = PITCH;
            self.zoom = 1.0;
            // Put the roof back.
            self.rebuild();
        }
    }

    /// The part the walk is stopped at.
    fn walk_part(&self) -> Option<usize> {
        let (house, item) = self.walk.as_ref()?.current()?;
        self.part_of(house, item)
    }

    /// How many objects are due for review now, in every house (the badge on the Palace
    /// button and tab).
    pub fn due_now(&self) -> usize {
        self.palace.due(now_secs(), None, usize::MAX).len()
    }

    /// Whether an object will come due later (so the badge needs refreshing as time
    /// passes).
    pub fn due_later(&self) -> bool {
        self.palace.next_due(now_secs()).is_some()
    }

    /// Objects due for review now, in house `h` or in all of them.
    fn due(&self, house: Option<usize>) -> Vec<Stop> {
        self.palace.due(now_secs(), house, REVIEW_LIMIT)
    }

    pub fn update(&mut self, msg: PalaceMsg) -> Option<WalkReport> {
        if self.walk.is_some() {
            match &msg {
                // On a walk the objects keep their titles to themselves and the house stays
                // together; turning and zooming still work.
                PalaceMsg::Viewer(ViewerMessage::Select(_))
                | PalaceMsg::Viewer(ViewerMessage::ExplodeBy(_))
                | PalaceMsg::SetExplode(_) => return None,
                PalaceMsg::Viewer(ViewerMessage::Hover(_) | ViewerMessage::HoverAt(..)) => {
                    self.hovered = None;
                    return None;
                }
                _ => {}
            }
        }
        if let Some(e) = &mut self.explore {
            match &msg {
                // On foot a drag looks around, and a click asks about an object in reach.
                PalaceMsg::Viewer(ViewerMessage::Orbit(d)) => {
                    e.walker.look(d.x * 0.005, d.y * 0.005);
                    return None;
                }
                PalaceMsg::Viewer(ViewerMessage::Select(s)) => {
                    let stand = match s.and_then(|i| self.picks.get(i)) {
                        Some(&PalacePick::Item { house, item }) => e
                            .plan
                            .houses
                            .get(house)
                            .into_iter()
                            .flat_map(|h| h.floors.iter())
                            .flat_map(|f| f.stands.iter())
                            .find(|st| st.item == item)
                            .filter(|st| e.walker.reaches(st))
                            .map(|st| (st.house, st.item)),
                        _ => None,
                    };
                    if let Some(stop) = stand {
                        self.ask_on_foot(stop);
                    }
                    return None;
                }
                PalaceMsg::Viewer(_) | PalaceMsg::SetExplode(_) | PalaceMsg::ResetView => {
                    self.hovered = None;
                    return None;
                }
                _ => {}
            }
        }
        match msg {
            PalaceMsg::Explore => self.start_explore(),
            PalaceMsg::LeaveExplore => self.leave_explore(),
            PalaceMsg::Move(dir, down) => {
                if let Some(e) = &mut self.explore {
                    // Starting from rest, the step counts from this moment. (A held key
                    // repeats as release and press, so `last` must survive those.)
                    if down && e.stride().is_still() && self.walk.is_none() {
                        e.last = Some(Instant::now());
                    }
                    e.held[dir as usize] = down && self.walk.is_none();
                }
            }
            PalaceMsg::Interact => {
                if self.walk.is_none() {
                    if let Some(stop) = self.explore.as_ref().and_then(Explore::facing) {
                        self.ask_on_foot(stop);
                    }
                }
            }
            PalaceMsg::Stairs(by) => {
                if let Some(e) = self.explore.as_mut().filter(|_| self.walk.is_none()) {
                    e.walker.climb(&e.plan, by);
                }
            }
            PalaceMsg::Viewer(ViewerMessage::Orbit(_) | ViewerMessage::ZoomBy(_))
                if self.glide.is_some() =>
            {
                // Taking the camera mid-glide: arrive first, then turn from there.
                self.finish_glide();
                return self.update(msg);
            }
            PalaceMsg::Viewer(m) => match m {
                ViewerMessage::Orbit(d) => {
                    self.yaw -= d.x * 0.008;
                    self.pitch = (self.pitch + d.y * 0.008).clamp(-0.2, 1.4);
                }
                ViewerMessage::ExplodeBy(d) => {
                    self.explode = (self.explode + d).clamp(0.0, 1.0);
                }
                ViewerMessage::ZoomBy(f) => self.zoom = (self.zoom * f).clamp(0.1, 3.0),
                ViewerMessage::Hover(h) => self.hovered = h,
                ViewerMessage::HoverAt(h, at) => {
                    self.hovered = h;
                    self.pointer = at;
                }
                ViewerMessage::Select(s) => match s.and_then(|i| self.picks.get(i)) {
                    Some(PalacePick::Item { house, item }) => self.open_item(*house, *item),
                    Some(PalacePick::House(h)) if *h < self.palace.houses.len() => {
                        let h = *h;
                        if self.focus.is_none() && self.palace.houses.len() > 1 {
                            // First click goes closer; the next one lists its ideas.
                            self.open = None;
                            self.set_focus(Some(h));
                        } else {
                            self.open = Some(Open::House(h));
                        }
                    }
                    _ => self.open = None,
                },
            },
            PalaceMsg::SetExplode(v) => self.explode = v.clamp(0.0, 1.0),
            PalaceMsg::ResetView => {
                self.yaw = YAW;
                self.pitch = PITCH;
                self.zoom = 1.0;
                self.explode = 0.0;
            }
            PalaceMsg::OpenItem(h, i) => self.open_item(h, i),
            PalaceMsg::Close => {
                self.open = None;
                self.editing = None;
                self.over_card = false;
                self.confirm_remove = false;
            }
            PalaceMsg::Remove => {
                if let Some(Open::Item { house, item, .. }) = self.open {
                    if self.confirm_remove {
                        let houses = self.palace.houses.len();
                        self.palace.remove(house, item);
                        if self.palace.houses.len() < houses {
                            // The house went with its last object.
                            self.focus = None;
                        }
                        self.save();
                        self.rebuild();
                        self.open = None;
                        self.confirm_remove = false;
                    } else {
                        self.confirm_remove = true;
                    }
                }
            }
            PalaceMsg::OverCard(over) => self.over_card = over,
            PalaceMsg::ShowAll => {
                self.open = None;
                self.set_focus(None);
            }
            PalaceMsg::AddExample => {
                let (topic, item) = example_item();
                self.add(&topic, vec![item]);
            }
            PalaceMsg::StartWalk(h) => {
                if let Some(house) = self.palace.houses.get(h) {
                    let title = format!("Walking the {} house", house.topic);
                    let order = (0..house.items.len()).map(|i| (h, i)).collect();
                    self.start_walk(title, order);
                }
            }
            PalaceMsg::StartReview(h) => {
                let title = match h.and_then(|h| self.palace.houses.get(h)) {
                    Some(house) => format!("Reviewing the {} house", house.topic),
                    None => "Reviewing what's due".to_string(),
                };
                let order = self.due(h);
                self.start_walk(title, order);
            }
            PalaceMsg::WalkMissed => {
                if let Some(w) = self.walk.take() {
                    let missed = w.missed();
                    self.start_walk(format!("{} · missed ones", w.title), missed);
                }
            }
            PalaceMsg::WalkInput(t) => {
                if let Some(w) = &mut self.walk {
                    w.answer = t;
                }
            }
            PalaceMsg::WalkReveal => {
                let (h, i) = self.walk.as_ref()?.current()?;
                let i = self.palace.houses.get(h)?.items.get(i)?;
                let body = if i.content.trim().is_empty() {
                    "*No lesson was stored with this object.*".to_string()
                } else {
                    i.content.clone()
                };
                if let Some(w) = &mut self.walk {
                    w.revealed = Some(Box::new(markdown::Content::parse(&body)));
                }
            }
            PalaceMsg::WalkGrade(grade) => {
                let w = self.walk.as_mut()?;
                let stop = w.current()?;
                w.revealed.as_ref()?;
                w.results.push((stop, grade));
                w.step += 1;
                w.answer.clear();
                w.revealed = None;
                w.mark = None;
                let finished = w.finished();
                self.palace.record_recall(stop.0, stop.1, grade);
                self.save();
                if self.explore.is_some() {
                    // On foot each object is its own short walk: report it and walk on.
                    let report = self.report();
                    if let Some(e) = &mut self.explore {
                        if !e.done.contains(&stop) {
                            e.done.push(stop);
                        }
                    }
                    self.walk = None;
                    return report;
                }
                if finished {
                    return self.report();
                }
                self.aim();
            }
            PalaceMsg::EndWalk => self.end_walk(),
            PalaceMsg::EditItem => {
                if let Some(Open::Item { house, item, .. }) = self.open {
                    let h = self.palace.houses.get(house)?;
                    let it = h.items.get(item)?;
                    self.editing = Some(Editing::Item {
                        at: (house, item),
                        edit: Box::new(ItemEdit::of(it, &h.topic)),
                        was: it.object.clone(),
                        lesson: text_editor::Content::with_text(&it.content),
                        error: None,
                    });
                    self.confirm_remove = false;
                }
            }
            PalaceMsg::EditHouse(h) => {
                let house = self.palace.houses.get(h)?;
                self.editing = Some(Editing::House {
                    house: h,
                    topic: house.topic.clone(),
                    style: house.style % templates::STYLES.len(),
                    error: None,
                });
            }
            PalaceMsg::EditText(field, value) => match self.editing.as_mut()? {
                Editing::Item { edit, error, .. } => {
                    let piece = (value != NOTHING).then(|| value.clone());
                    match field {
                        Field::Title => edit.title = value,
                        Field::Image => edit.image = value,
                        Field::Topic => edit.topic = value,
                        Field::Base => edit.object.base = value,
                        Field::Covering => edit.object.covering = piece,
                        Field::OnTop => edit.object.on_top = piece,
                        Field::HouseTopic => {}
                    }
                    *error = None;
                }
                Editing::House { topic, error, .. } => {
                    if field == Field::HouseTopic {
                        *topic = value;
                        *error = None;
                    }
                }
            },
            PalaceMsg::EditLesson(action) => {
                if let Some(Editing::Item { lesson, .. }) = self.editing.as_mut() {
                    lesson.perform(action);
                }
            }
            PalaceMsg::EditStyle(s) => {
                if let Some(Editing::House { style, .. }) = self.editing.as_mut() {
                    *style = s;
                }
            }
            PalaceMsg::EditDescribe => {
                if let Some(Editing::Item { edit, .. }) = self.editing.as_mut() {
                    edit.image = edit.object.describe();
                }
            }
            PalaceMsg::EditSave => self.save_edit(),
            PalaceMsg::EditCancel => self.editing = None,
            PalaceMsg::WalkOpen(h, i) => {
                self.end_walk();
                self.open_item(h, i);
            }
        }
        None
    }

    fn report(&self) -> Option<WalkReport> {
        let w = self.walk.as_ref()?;
        let on_foot = w
            .results
            .first()
            .filter(|_| self.explore.is_some())
            .and_then(|&((h, i), _)| self.palace.houses.get(h)?.items.get(i));
        let title = match (on_foot, w.title.strip_prefix("Walking")) {
            (Some(item), _) => format!("Walked up to “{}”", item.title),
            (None, Some(rest)) => format!("Walked{rest}"),
            (None, None) => format!(
                "Reviewed {} object{}",
                w.results.len(),
                if w.results.len() == 1 { "" } else { "s" }
            ),
        };
        Some(WalkReport {
            title,
            remembered: w.count(Grade::Remembered),
            half: w.count(Grade::Half),
            total: w.results.len(),
            missed: w
                .missed()
                .into_iter()
                .filter_map(|(h, i)| self.palace.houses.get(h)?.items.get(i))
                .map(|i| i.title.clone())
                .collect(),
        })
    }

    /// On foot: what to do about the object in front, at the bottom of the view. The
    /// object's title stays hidden: saying what it stands for is the game.
    fn prompt(&self) -> Option<Element<'_, Message>> {
        let e = self.explore.as_ref().filter(|_| self.walk.is_none())?;
        let (line, sub): (String, String) = match e.facing() {
            Some(stop) => {
                let item = self.palace.houses.get(stop.0)?.items.get(stop.1)?;
                let sub = if e.done.contains(&stop) {
                    "You answered this one on this visit.".to_string()
                } else if item.recall.is_new() {
                    "New: you haven't recalled it yet.".to_string()
                } else if item.recall.due <= now_secs() {
                    "Due for review.".to_string()
                } else {
                    format!("Next review {}.", when(item.recall.due, now_secs()))
                };
                ("Press E: what does this stand for?".to_string(), sub)
            }
            None if e.done.is_empty() && e.walker.inside.is_none() => (
                "Walk in: W A S D or the arrow keys".to_string(),
                "Drag to look around. Walk up to an object to recall it.".to_string(),
            ),
            None => return None,
        };
        let card = container(
            column![
                text(line).size(14).font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                }),
                text(sub).size(12).color(MUTED),
            ]
            .spacing(2)
            .align_x(Alignment::Center),
        )
        .padding([8, 14])
        .style(ui::editor_panel);
        Some(
            container(card)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::End)
                .padding(16)
                .into(),
        )
    }

    /// The bar under the view while on foot: where the walker is, the stairs and the way
    /// out.
    fn explore_bar(&self, e: &Explore) -> (String, Element<'_, Message>) {
        let total = self.palace.item_count();
        let place = match e.walker.inside.and_then(|(h, f)| {
            let house = self.palace.houses.get(h)?;
            let floors = e.plan.houses.get(h)?.floors.len();
            Some((house, f, floors))
        }) {
            Some((house, _, 1)) => format!("{} house", house.topic),
            Some((house, f, floors)) => {
                format!("{} house, floor {} of {floors}", house.topic, f + 1)
            }
            None => "Outside".to_string(),
        };
        let status = format!(
            "On foot · {place} · {} of {total} recalled · W A S D walk • drag looks • E recalls",
            e.done.len()
        );
        // The frame rate of the last stretch walked, and the resolution it was drawn at
        // when that had to come down to hold the pace.
        let pace = e.fps.map_or(String::new(), |fps| {
            if e.scale < 0.995 {
                format!("{fps:.0} fps at {:.0}% detail", e.scale * 100.0)
            } else {
                format!("{fps:.0} fps")
            }
        });
        let stairs = |label: &'static str, by: i32| {
            button(text(label).size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press_maybe(
                    (self.walk.is_none() && e.walker.can_climb(&e.plan, by))
                        .then_some(Message::Palace(PalaceMsg::Stairs(by))),
                )
        };
        let mut controls = row![].spacing(8).align_y(Alignment::Center);
        if e.walker.floors_here(&e.plan) > 1 {
            controls = controls
                .push(stairs("Upstairs (PgUp)", 1))
                .push(stairs("Downstairs (PgDn)", -1));
        }
        let controls = controls
            .push(Space::new().width(Length::Fill))
            .push(text(pace).size(12).color(MUTED))
            .push(
                button(text("Leave (Esc)").size(13))
                    .padding([5, 12])
                    .style(ui::chip)
                    .on_press(Message::Palace(PalaceMsg::LeaveExplore)),
            );
        (status, controls.into())
    }

    fn tooltip(&self) -> Option<Element<'_, Message>> {
        if self.explore.is_some() {
            return None;
        }
        if self.walk.is_some() || (self.over_card && self.open.is_some()) {
            return None;
        }
        let pick = self.picks.get(self.hovered?)?;
        let (title, sub) = match *pick {
            PalacePick::Item { house, item } => {
                let i = self.palace.houses.get(house)?.items.get(item)?;
                (i.title.clone(), "Click to open the lesson".to_string())
            }
            PalacePick::House(h) => {
                let house = self.palace.houses.get(h)?;
                let n = house.items.len();
                (
                    format!("{} house", house.topic),
                    format!(
                        "{n} idea{}{}",
                        if n == 1 { "" } else { "s" },
                        if self.focus.is_none() && self.palace.houses.len() > 1 {
                            " · click to go closer"
                        } else {
                            " · click for the list"
                        }
                    ),
                )
            }
        };
        let card = container(
            column![
                text(title).size(14).font(Font {
                    weight: Weight::Semibold,
                    ..Font::DEFAULT
                }),
                text(sub).size(12).color(MUTED),
            ]
            .spacing(2),
        )
        .padding([6, 10])
        .style(ui::editor_panel);
        Some(
            container(card)
                .padding(Padding {
                    top: self.pointer.y + 18.0,
                    left: self.pointer.x + 14.0,
                    right: 0.0,
                    bottom: 0.0,
                })
                .into(),
        )
    }

    /// The card over the palace. `mic` and `voice` (the line under the answer while
    /// listening) go beside a walk's answer box.
    fn card<'a>(
        &'a self,
        mic: Element<'a, Message>,
        voice: Option<Element<'a, Message>>,
    ) -> Option<Element<'a, Message>> {
        let semibold = Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        };
        let close = button(icon(&ui::CLOSE, 14.0, MUTED))
            .padding(4)
            .style(ui::icon_button)
            .on_press(Message::Palace(PalaceMsg::Close));
        if let Some(w) = &self.walk {
            return self.walk_card(w, mic, voice);
        }
        if let Some(e) = &self.editing {
            return Some(side_card(edit_form(e, &self.palace)));
        }
        let body: Element<'_, Message> = match self.open.as_ref()? {
            Open::Item {
                house,
                item,
                content,
            } => {
                let h = self.palace.houses.get(*house)?;
                let i = h.items.get(*item)?;
                let mut col = column![row![
                    text(&i.title).size(16).font(semibold).width(Length::Fill),
                    close
                ]
                .align_y(Alignment::Center),]
                .spacing(8);
                if !i.image.is_empty() {
                    col = col.push(text(&i.image).size(13).color(MUTED).font(Font {
                        style: iced::font::Style::Italic,
                        ..Font::DEFAULT
                    }));
                }
                col = col
                    .push(
                        text(format!("{} house · room {}", h.topic, item / 4 + 1))
                            .size(12)
                            .color(FAINT),
                    )
                    .push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER))
                    .push(
                        scrollable(
                            container(
                                markdown::view(content.items(), crate::chat::markdown_settings())
                                    .map(Message::LinkClicked),
                            )
                            .padding(Padding {
                                right: 12.0,
                                ..Padding::ZERO
                            }),
                        )
                        .height(Length::Shrink),
                    )
                    .push(
                        row![
                            button(text("Quiz me on this").size(12))
                                .padding([4, 10])
                                .style(ui::chip)
                                .on_press(Message::ChatSuggest(format!(
                                    "Quiz me on {} (from my memory palace: {}).",
                                    i.title,
                                    if i.image.is_empty() {
                                        &i.title
                                    } else {
                                        &i.image
                                    }
                                ))),
                            button(text("Edit").size(12))
                                .padding([4, 10])
                                .style(ui::chip)
                                .on_press(Message::Palace(PalaceMsg::EditItem)),
                            Space::new().width(Length::Fill),
                            button(
                                text(if self.confirm_remove {
                                    "Remove it?"
                                } else {
                                    "Remove"
                                })
                                .size(12)
                                .color(if self.confirm_remove { ui::BAD } else { MUTED }),
                            )
                            .padding([4, 10])
                            .style(ui::chip)
                            .on_press(Message::Palace(PalaceMsg::Remove)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    );
                col.into()
            }
            Open::House(h) => {
                let house = self.palace.houses.get(*h)?;
                let style = templates::STYLES[house.style % templates::STYLES.len()];
                let now = now_secs();
                let mut list = column![].spacing(2);
                for (i, item) in house.items.iter().enumerate() {
                    let r = item.recall;
                    let title =
                        row![text(&item.title).size(13).color(TEXT).width(Length::Fill)].spacing(6);
                    let mut sub = row![text(&item.image).size(12).color(MUTED).width(Length::Fill)]
                        .spacing(6);
                    if !r.is_new() {
                        sub = sub.push(
                            text(if r.half > 0 {
                                format!("{}/{} recalled · {} half", r.remembered, r.tries, r.half)
                            } else {
                                format!("{}/{} recalled", r.remembered, r.tries)
                            })
                            .size(11)
                            .color(if r.last_ok {
                                ui::OK
                            } else if r.last_half {
                                ui::BUSY
                            } else {
                                ui::BAD
                            }),
                        );
                    }
                    let title = title.push(
                        text(due_label(r.due, r.is_new(), now))
                            .size(11)
                            .color(if r.is_due(now) { ui::ACCENT_INK } else { FAINT }),
                    );
                    list = list.push(
                        button(column![title, sub].spacing(1))
                            .width(Length::Fill)
                            .padding([5, 8])
                            .style(ui::row_button(false))
                            .on_press(Message::Palace(PalaceMsg::OpenItem(*h, i))),
                    );
                }
                column![
                    row![
                        text(format!("{} house", house.topic))
                            .size(16)
                            .font(semibold)
                            .width(Length::Fill),
                        tooltip(
                            button(icon(&ui::PENCIL, 14.0, MUTED))
                                .padding(4)
                                .style(ui::icon_button)
                                .on_press(Message::Palace(PalaceMsg::EditHouse(*h))),
                            container(text("Rename or restyle").size(12)).padding([4, 8]),
                            tooltip::Position::Bottom,
                        )
                        .style(ui::tooltip_box),
                        close
                    ]
                    .align_y(Alignment::Center),
                    text(format!(
                        "A {style} · {} idea{} in {} room{}",
                        house.items.len(),
                        if house.items.len() == 1 { "" } else { "s" },
                        templates::rooms_for(house.items.len()),
                        if templates::rooms_for(house.items.len()) == 1 {
                            ""
                        } else {
                            "s"
                        },
                    ))
                    .size(12)
                    .color(FAINT),
                    house_walk_buttons(*h, self.due(Some(*h)).len()),
                    ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER),
                    scrollable(container(list).padding(Padding {
                        right: 12.0,
                        ..Padding::ZERO
                    }))
                    .height(Length::Shrink),
                ]
                .spacing(8)
                .into()
            }
        };
        Some(side_card(body))
    }

    /// The walk's card: the question at a stop, the answer once shown, and the result at
    /// the end.
    fn walk_card<'a>(
        &'a self,
        w: &'a Walk,
        mic: Element<'a, Message>,
        voice: Option<Element<'a, Message>>,
    ) -> Option<Element<'a, Message>> {
        let semibold = Font {
            weight: Weight::Semibold,
            ..Font::DEFAULT
        };
        let close = button(icon(&ui::CLOSE, 14.0, MUTED))
            .padding(4)
            .style(ui::icon_button)
            .on_press(Message::Palace(PalaceMsg::EndWalk));
        let header = row![
            text(&w.title).size(13).color(MUTED).width(Length::Fill),
            close
        ]
        .align_y(Alignment::Center);
        let primary = |label: &'a str, msg: PalaceMsg| {
            button(text(label).size(14).color(ui::ON_ACCENT))
                .padding([7, 16])
                .style(ui::round(ui::ACCENT, true))
                .on_press(Message::Palace(msg))
        };
        let secondary = |label: &'a str, msg: PalaceMsg| {
            button(text(label).size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(Message::Palace(msg))
        };

        let Some(item) = w.current() else {
            // Finished.
            let missed = w.missed();
            let mut col = column![
                header,
                text("Walk finished").size(16).font(semibold),
                text(walk_score(
                    w.count(Grade::Remembered),
                    w.count(Grade::Half),
                    w.results.len()
                ))
                .size(14),
            ]
            .spacing(8);
            col = col.push(text(self.next_review_text()).size(13).color(MUTED));
            if !missed.is_empty() {
                col = col.push(text("Missed:").size(13).color(MUTED));
                let mut list = column![].spacing(2);
                for &(h, i) in &missed {
                    let Some(it) = self.palace.houses.get(h).and_then(|h| h.items.get(i)) else {
                        continue;
                    };
                    list = list.push(
                        button(
                            column![
                                text(&it.title).size(13).color(TEXT),
                                text(&it.image).size(12).color(MUTED)
                            ]
                            .spacing(1),
                        )
                        .width(Length::Fill)
                        .padding([5, 8])
                        .style(ui::row_button(false))
                        .on_press(Message::Palace(PalaceMsg::WalkOpen(h, i))),
                    );
                }
                col = col.push(
                    scrollable(container(list).padding(Padding {
                        right: 12.0,
                        ..Padding::ZERO
                    }))
                    .height(Length::Shrink),
                );
            }
            let mut buttons = row![].spacing(8).align_y(Alignment::Center);
            if !missed.is_empty() {
                buttons = buttons.push(primary("Walk the missed ones", PalaceMsg::WalkMissed));
            }
            buttons = buttons.push(secondary("Done", PalaceMsg::EndWalk));
            return Some(side_card(col.push(buttons).into()));
        };

        let (h, item) = item;
        let house = self.palace.houses.get(h)?;
        let it = house.items.get(item)?;
        // A review crosses houses, so say which one this stop is in.
        let many_houses = w.order.iter().any(|&(x, _)| x != h);
        let progress = text(format!(
            "Stop {} of {} · {}room {}",
            w.step + 1,
            w.order.len(),
            if many_houses {
                format!("{} house, ", house.topic)
            } else {
                String::new()
            },
            item / 4 + 1
        ))
        .size(12)
        .color(FAINT);
        let mut col = column![header, progress].spacing(8);
        match &w.revealed {
            None => {
                col = col.push(
                    text("What does this object stand for?")
                        .size(16)
                        .font(semibold),
                );
                if !it.image.is_empty() {
                    col = col.push(text(&it.image).size(13).color(MUTED).font(Font {
                        style: iced::font::Style::Italic,
                        ..Font::DEFAULT
                    }));
                }
                col = col.push(
                    row![
                        text_input("Type or say your answer", &w.answer)
                            .id(WALK_INPUT)
                            .on_input(|t| Message::Palace(PalaceMsg::WalkInput(t)))
                            .on_submit(Message::Palace(PalaceMsg::WalkReveal))
                            .padding([7, 10])
                            .size(14)
                            .style(ui::filter_input),
                        mic,
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
                if let Some(voice) = voice {
                    col = col.push(voice);
                }
                col = col.push(primary("Show the answer", PalaceMsg::WalkReveal));
            }
            Some(content) => {
                col = col.push(text(&it.title).size(18).font(semibold));
                if !w.answer.trim().is_empty() {
                    col = col.push(
                        text(format!("You said: {}", w.answer.trim()))
                            .size(13)
                            .color(MUTED),
                    );
                }
                match &w.mark {
                    None => {}
                    Some(Marking::Asking) => {
                        col =
                            col.push(text("Claude is marking your answer…").size(13).color(FAINT));
                    }
                    Some(Marking::Ready(m)) => {
                        let colour = match m.grade {
                            Grade::Remembered => ui::OK,
                            Grade::Half => ui::BUSY,
                            Grade::Missed => ui::BAD,
                        };
                        col = col.push(
                            column![
                                text(format!("Claude: {}", marking::grade_word(m.grade)))
                                    .size(13)
                                    .font(semibold)
                                    .color(colour),
                                text(&m.why).size(13).color(TEXT),
                            ]
                            .spacing(2),
                        );
                    }
                    Some(Marking::Failed(e)) => {
                        col = col.push(
                            text(format!("Claude couldn't mark it: {e}"))
                                .size(12)
                                .color(FAINT),
                        );
                    }
                }
                col = col
                    .push(ui::line(Length::Fill, Length::Fixed(1.0), ui::BORDER))
                    .push(
                        scrollable(
                            container(
                                markdown::view(content.items(), crate::chat::markdown_settings())
                                    .map(Message::LinkClicked),
                            )
                            .padding(Padding {
                                right: 12.0,
                                ..Padding::ZERO
                            }),
                        )
                        .height(Length::Shrink),
                    )
                    .push({
                        // Claude's suggestion, once it has one, is the highlighted button.
                        let suggested = match &w.mark {
                            Some(Marking::Ready(m)) => m.grade,
                            _ => Grade::Remembered,
                        };
                        let grades = [
                            ("I remembered it", Grade::Remembered),
                            ("Half", Grade::Half),
                            ("I missed it", Grade::Missed),
                        ];
                        let mut buttons = row![].spacing(8).align_y(Alignment::Center);
                        for (label, g) in grades {
                            buttons = buttons.push(if g == suggested {
                                primary(label, PalaceMsg::WalkGrade(g))
                            } else {
                                secondary(label, PalaceMsg::WalkGrade(g))
                            });
                        }
                        buttons
                    });
            }
        }
        Some(side_card(col.into()))
    }

    /// What comes next on the review schedule, after a walk.
    fn next_review_text(&self) -> String {
        let now = now_secs();
        let due = self.palace.due(now, None, usize::MAX).len();
        if due > 0 {
            return format!(
                "{due} object{} still due: missed ones come back until you remember them.",
                if due == 1 { " is" } else { "s are" }
            );
        }
        match self.palace.next_due(now) {
            Some(t) => format!(
                "Nothing else is due. The next review is {}; each one you remember comes \
                 back later than the last.",
                when(t, now)
            ),
            None => "Nothing else is due.".to_string(),
        }
    }

    fn empty_state(&self) -> Element<'_, Message> {
        container(
            container(
                column![
                    text("Your memory palace is empty")
                        .size(22)
                        .font(ui::DISPLAY),
                    text(
                        "Ask Claude to teach you something. Each lesson adds strange, \
                         memorable objects to a house for its topic, and the houses grow \
                         as you learn. Hover an object for its title; click it for the lesson."
                    )
                    .size(13)
                    .color(MUTED),
                    button(text("Add an example").size(14).color(ui::ON_ACCENT))
                        .padding([7, 16])
                        .style(ui::round(ui::ACCENT, true))
                        .on_press(Message::Palace(PalaceMsg::AddExample)),
                ]
                .spacing(10)
                .align_x(Alignment::Center),
            )
            .max_width(380)
            .padding(18)
            .style(ui::editor_panel),
        )
        .center(Length::Fill)
        .into()
    }
}

/// The bell that turns review reminders on and off, with a tooltip saying what it does.
fn reminder_button<'a>(on: bool) -> Element<'a, Message> {
    let b = button(icon(
        if on { &ui::BELL } else { &ui::BELL_OFF },
        16.0,
        if on { TEXT } else { FAINT },
    ))
    .padding([5, 8])
    .style(ui::chip)
    .on_press(Message::ToggleReminders);
    tooltip(
        b,
        container(
            text(if on {
                "Reminders on: a notification when objects are due (about once a day). \
                 Click to turn off."
            } else {
                "Reminders off. Click to get a notification when objects are due."
            })
            .size(12),
        )
        .max_width(260)
        .padding([4, 8])
        .style(ui::tooltip_box),
        tooltip::Position::Top,
    )
    .gap(4)
    .into()
}

/// A walk button: the accent one when `primary`, a chip otherwise.
fn walk_button<'a>(label: String, msg: PalaceMsg, primary: bool) -> Element<'a, Message> {
    let fg = if primary { ui::ON_ACCENT } else { TEXT };
    let b = button(
        row![icon(&ui::HOUSE, 14.0, fg), text(label).size(13).color(fg)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .padding([6, 12])
    .on_press(Message::Palace(msg));
    if primary {
        b.style(ui::round(ui::ACCENT, true)).into()
    } else {
        b.style(ui::chip).into()
    }
}

/// "Review N due" (when any are) and "Walk & recall" for house `h`.
fn house_walk_buttons<'a>(h: usize, due: usize) -> Element<'a, Message> {
    let mut r = row![].spacing(8).align_y(Alignment::Center);
    if due > 0 {
        r = r.push(walk_button(
            format!("Review {due} due"),
            PalaceMsg::StartReview(Some(h)),
            true,
        ));
    }
    r.push(walk_button(
        "Walk & recall".into(),
        PalaceMsg::StartWalk(h),
        due == 0,
    ))
    .into()
}

/// "in 3 days", "tomorrow", "now"… for a time `t` relative to `now`.
fn when(t: u64, now: u64) -> String {
    const HOUR: u64 = 60 * 60;
    const DAY: u64 = 24 * HOUR;
    let d = t.saturating_sub(now);
    match d {
        0 => "now".into(),
        _ if d < HOUR => "within the hour".into(),
        _ if d < DAY => format!(
            "in {} hour{}",
            d / HOUR,
            if d / HOUR == 1 { "" } else { "s" }
        ),
        _ if d < 2 * DAY => "tomorrow".into(),
        _ if d < 14 * DAY => format!("in {} days", d / DAY),
        _ if d < 60 * DAY => format!("in {} weeks", d / (7 * DAY)),
        _ => format!("in {} months", d / (30 * DAY)),
    }
}

/// When an object is next due, for its row in the house card.
pub fn due_label(due: u64, new: bool, now: u64) -> String {
    if new {
        "new · due".into()
    } else if due <= now {
        "due now".into()
    } else {
        format!("due {}", when(due, now))
    }
}

/// The edit form for an item (its words, object, house and lesson) or a house (its name and
/// style), shown in the side card.
fn edit_form<'a>(e: &'a Editing, palace: &'a Palace) -> Element<'a, Message> {
    let semibold = Font {
        weight: Weight::Semibold,
        ..Font::DEFAULT
    };
    fn msg(m: PalaceMsg) -> Message {
        Message::Palace(m)
    }
    let label = |s: &'a str| text(s).size(12).color(MUTED);
    let line = |placeholder: &'a str, value: &'a str, field: Field| {
        text_input(placeholder, value)
            .on_input(move |v| msg(PalaceMsg::EditText(field, v)))
            .on_submit(msg(PalaceMsg::EditSave))
            .size(13)
            .padding([6, 8])
            .style(ui::filter_input)
    };
    let pick = |options: Vec<String>, value: String, field: Field| {
        pick_list(options, Some(value), move |v| {
            msg(PalaceMsg::EditText(field, v))
        })
        .text_size(13)
        .padding([4, 8])
        .width(Length::Fill)
        .style(ui::quiet_pick)
        .menu_style(ui::quiet_menu)
    };
    let labelled = |name: &'a str, field: Element<'a, Message>| {
        row![label(name).width(Length::Fixed(78.0)), field]
            .spacing(6)
            .align_y(Alignment::Center)
    };
    let (heading, body, error): (&str, Element<'a, Message>, &Option<String>) = match e {
        Editing::Item {
            edit,
            was,
            lesson,
            error,
            ..
        } => {
            let names = |list: &[&str], none: bool| {
                none.then(|| NOTHING.to_string())
                    .into_iter()
                    .chain(list.iter().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            };
            let moving = palace
                .houses
                .iter()
                .all(|h| !h.topic.eq_ignore_ascii_case(edit.topic.trim()));
            let mut body = column![
                label("Title"),
                line("What it stands for", &edit.title, Field::Title),
                label("The picture, in words"),
                line(
                    "A bed covered in snow with a magnet on top",
                    &edit.image,
                    Field::Image
                ),
                label("The object"),
                labelled(
                    "Furniture",
                    pick(
                        names(templates::BASES, false),
                        edit.object.base.clone(),
                        Field::Base
                    )
                    .into()
                ),
                labelled(
                    "Covered in",
                    pick(
                        names(templates::COVERINGS, true),
                        edit.object.covering.clone().unwrap_or(NOTHING.into()),
                        Field::Covering
                    )
                    .into()
                ),
                labelled(
                    "On top",
                    pick(
                        names(templates::TOPPERS, true),
                        edit.object.on_top.clone().unwrap_or(NOTHING.into()),
                        Field::OnTop
                    )
                    .into()
                ),
            ]
            .spacing(5);
            // The pieces changed: offer to rewrite the words to match.
            let words = edit.object.describe();
            if edit.object != *was && edit.image != words {
                body = body.push(
                    button(text(format!("Describe it as “{words}”")).size(12))
                        .padding([4, 10])
                        .style(ui::chip)
                        .on_press(msg(PalaceMsg::EditDescribe)),
                );
            }
            let body = body.extend([
                label("House (topic)").into(),
                line("Physics", &edit.topic, Field::Topic).into(),
                text(if moving && !edit.topic.trim().is_empty() {
                    "A new house will be built for this topic."
                } else {
                    "Type another topic to move it to that house."
                })
                .size(11)
                .color(FAINT)
                .into(),
                label("Lesson (Markdown)").into(),
                text_editor(lesson)
                    .on_action(|a| msg(PalaceMsg::EditLesson(a)))
                    .size(13)
                    .height(Length::Fixed(150.0))
                    .padding(8)
                    .into(),
            ]);
            ("Edit object", body.into(), error)
        }
        Editing::House {
            topic,
            style,
            error,
            ..
        } => {
            let styles: Vec<&'static str> = templates::STYLES.to_vec();
            let body = column![
                label("Topic"),
                line("Physics", topic, Field::HouseTopic),
                label("Style"),
                pick_list(styles, templates::STYLES.get(*style).copied(), |s| {
                    let i = templates::STYLES.iter().position(|x| *x == s).unwrap_or(0);
                    msg(PalaceMsg::EditStyle(i))
                })
                .text_size(13)
                .padding([4, 8])
                .width(Length::Fill)
                .style(ui::quiet_pick)
                .menu_style(ui::quiet_menu),
            ]
            .spacing(5);
            ("Edit house", body.into(), error)
        }
    };
    let close = button(icon(&ui::CLOSE, 14.0, MUTED))
        .padding(4)
        .style(ui::icon_button)
        .on_press(msg(PalaceMsg::EditCancel));
    let mut col = column![
        row![
            text(heading).size(16).font(semibold).width(Length::Fill),
            close
        ]
        .align_y(Alignment::Center),
        scrollable(container(body).padding(Padding {
            right: 12.0,
            ..Padding::ZERO
        }))
        .height(Length::Shrink),
    ]
    .spacing(8);
    if let Some(e) = error {
        col = col.push(text(e).size(12).color(ui::BAD));
    }
    col.push(
        row![
            button(text("Save").size(14).color(ui::ON_ACCENT))
                .padding([6, 16])
                .style(ui::round(ui::ACCENT, true))
                .on_press(msg(PalaceMsg::EditSave)),
            button(text("Cancel").size(13))
                .padding([6, 12])
                .style(ui::chip)
                .on_press(msg(PalaceMsg::EditCancel)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .into()
}

/// A card on the right of the 3D view. Clicks on it stay on it instead of reaching the
/// palace below, and the tooltip hides while the pointer is on it.
fn side_card(body: Element<'_, Message>) -> Element<'_, Message> {
    container(
        mouse_area(
            container(body)
                .width(340)
                .max_height(560)
                .padding(14)
                .style(ui::editor_panel),
        )
        .on_press(Message::Palace(PalaceMsg::OverCard(true)))
        .on_enter(Message::Palace(PalaceMsg::OverCard(true)))
        .on_exit(Message::Palace(PalaceMsg::OverCard(false))),
    )
    .padding(12)
    .width(Length::Fill)
    .align_right(Length::Fill)
    .into()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let p = &app.palace;
    let walk_part = p.walk_part();
    let selected = match &p.open {
        _ if p.walk.is_some() => walk_part,
        Some(Open::Item { house, item, .. }) => p.part_of(*house, *item),
        _ => None,
    };
    // Only objects get the hover outline; walls and roofs just show the tooltip.
    let hovered = match &p.explore {
        // On foot the object in reach is outlined instead.
        Some(e) => e
            .facing()
            .filter(|_| p.walk.is_none())
            .and_then(|(h, i)| p.part_of(h, i)),
        None => p
            .hovered
            .filter(|&i| matches!(p.picks.get(i), Some(PalacePick::Item { .. }))),
    };
    let viewer = shader(Viewer {
        scene: p.scene.clone(),
        scene_key: p.key,
        yaw: p.yaw,
        pitch: p.pitch,
        zoom: p.zoom,
        pose: Pose {
            explode: p.explode,
            distance: p.distance,
            crank_deg: 0.0,
            running: false,
            cut: None,
        },
        cutaway: false,
        hovered,
        selected,
        tints: vec![],
        track_pointer: true,
        frame_part: walk_part.filter(|_| p.explore.is_none()),
        camera_move: p.glide.as_ref().map(Glide::camera_move),
        eye: p.explore.as_ref().map(|e| e.walker.camera(&e.plan)),
        scale: p.explore.as_ref().map_or(1.0, Explore::render_scale),
    })
    .width(Length::Fill)
    .height(Length::Fill);

    let mut stack = Stack::new()
        .push(Element::from(viewer).map(|m| Message::Palace(PalaceMsg::Viewer(m))))
        .width(Length::Fill)
        .height(Length::Fill);
    if p.palace.houses.is_empty() {
        stack = stack.push(p.empty_state());
    }
    if let Some(card) = p.card(
        crate::voice_ui::mic_button(app, mnemo_app::voice::Target::Walk),
        crate::voice_ui::banner(app, mnemo_app::voice::Target::Walk),
    ) {
        stack = stack.push(card);
    }
    if let Some(tip) = p.tooltip() {
        stack = stack.push(tip);
    }
    if let Some(prompt) = p.prompt() {
        stack = stack.push(prompt);
    }
    if let Some(e) = &p.explore {
        let (status, controls) = p.explore_bar(e);
        return column![
            container(stack).width(Length::Fill).height(Length::Fill),
            text(status).size(13).color(MUTED),
            controls
        ]
        .spacing(8)
        .into();
    }

    let n_items = p.palace.item_count();
    if let Some(w) = &p.walk {
        // On a walk: where you are, and the way out.
        let status = text(format!(
            "{} · {} of {} answered · drag to look around • Cmd/Ctrl+scroll to zoom",
            w.title,
            w.results.len(),
            w.order.len()
        ))
        .size(13)
        .color(MUTED);
        let controls = row![
            Space::new().width(Length::Fill),
            button(text("End walk").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::Palace(PalaceMsg::EndWalk)),
        ]
        .align_y(Alignment::Center);
        return column![
            container(stack).width(Length::Fill).height(Length::Fill),
            status,
            controls
        ]
        .spacing(8)
        .into();
    }
    let due_all = p.due(None);
    let due_text = |n: usize| {
        if n == 0 {
            String::new()
        } else {
            format!(" · {n} due")
        }
    };
    let summary = if let (None, Some(h)) = (&p.error, p.focus.and_then(|h| p.palace.houses.get(h)))
    {
        text(format!(
            "{} house · {} idea{}{} · drag to turn • scroll lifts the roof • \
             Cmd/Ctrl+scroll zooms",
            h.topic,
            h.items.len(),
            if h.items.len() == 1 { "" } else { "s" },
            due_text(p.due(p.focus).len()),
        ))
        .size(13)
        .color(MUTED)
    } else if let Some(e) = &p.error {
        text(e.clone()).size(13).color(ui::BAD)
    } else {
        text(format!(
            "{} house{} · {} idea{}{} · drag to turn • scroll lifts the roofs • \
             Cmd/Ctrl+scroll zooms",
            p.palace.houses.len(),
            if p.palace.houses.len() == 1 { "" } else { "s" },
            n_items,
            if n_items == 1 { "" } else { "s" },
            due_text(due_all.len()),
        ))
        .size(13)
        .color(MUTED)
    };
    let mut controls = row![
        text("Lift roofs").size(13).width(70),
        slider(0.0..=1.0, p.explode, |v| Message::Palace(
            PalaceMsg::SetExplode(v)
        ))
        .step(0.001f32)
        .style(ui::slider),
        button(text("Reset view").size(13))
            .padding([5, 12])
            .style(ui::chip)
            .on_press(Message::Palace(PalaceMsg::ResetView)),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    // One house on screen: offer the walk here too.
    let single = p
        .focus
        .or((p.palace.houses.len() == 1).then_some(0))
        .filter(|_| p.walk.is_none());
    if let Some(h) = single {
        controls = controls.push(house_walk_buttons(h, p.due(Some(h)).len()));
    } else if !due_all.is_empty() {
        // Every house on screen: review what is due across all of them.
        controls = controls.push(walk_button(
            format!("Review {} due", due_all.len()),
            PalaceMsg::StartReview(None),
            true,
        ));
    }
    if !p.palace.houses.is_empty() {
        controls = controls.push(
            button(
                text("Explore on foot")
                    .size(13)
                    .wrapping(text::Wrapping::None),
            )
            .padding([5, 12])
            .style(ui::chip)
            .on_press(Message::Palace(PalaceMsg::Explore)),
        );
    }
    controls = controls.push(reminder_button(app.reminders_on()));
    if p.focus.is_some() && p.walk.is_none() {
        controls = controls.push(
            button(text("All houses").size(13))
                .padding([5, 12])
                .style(ui::chip)
                .on_press(Message::Palace(PalaceMsg::ShowAll)),
        );
    }
    column![
        container(stack).width(Length::Fill).height(Length::Fill),
        summary,
        controls
    ]
    .spacing(8)
    .into()
}

/// The score line at the end of a walk: "You remembered 3 of 5 objects, and half
/// remembered 1."
pub fn walk_score(remembered: usize, half: usize, total: usize) -> String {
    let objects = if total == 1 { "object" } else { "objects" };
    match half {
        0 => format!("You remembered {remembered} of {total} {objects}."),
        _ => {
            format!("You remembered {remembered} of {total} {objects}, and half remembered {half}.")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_frame_rate_lowers_the_resolution_but_never_below_half() {
        // On target (or a frame short of it) nothing changes.
        assert_eq!(next_scale(1.0, 0, 60.0), (1.0, 1));
        assert_eq!(next_scale(1.0, 3, 120.0), (1.0, 4));
        assert_eq!(next_scale(0.8, 0, 58.0), (0.8, 1));
        // One slow reading alone changes nothing either: it may be a single hitch.
        assert_eq!(next_scale(1.0, 5, 30.0), (1.0, -1));
        // A second in a row gives the view fewer pixels, more of them the further short.
        let (a, b) = (next_scale(1.0, -1, 50.0).0, next_scale(1.0, -1, 30.0).0);
        assert!(b < a && a < 1.0, "{a} {b}");
        // However slow, it stops at half.
        let (mut scale, mut run) = (1.0, 0);
        for _ in 0..20 {
            (scale, run) = next_scale(scale, run, 5.0);
        }
        assert_eq!(scale, MIN_SCALE);
        // Back on target for a while, it is tried a step sharper, up to full.
        for _ in 0..STEADY {
            (scale, run) = next_scale(scale, run, 60.0);
        }
        assert!(scale > MIN_SCALE && scale < 1.0, "{scale}");
        for _ in 0..STEADY * 10 {
            (scale, run) = next_scale(scale, run, 60.0);
        }
        assert_eq!(scale, 1.0);
    }

    #[test]
    fn walk_scores_count_half_answers_apart() {
        assert_eq!(walk_score(1, 0, 1), "You remembered 1 of 1 object.");
        assert_eq!(
            walk_score(3, 1, 5),
            "You remembered 3 of 5 objects, and half remembered 1."
        );
    }

    #[test]
    fn due_times_read_naturally() {
        let (h, d) = (3600, 86400);
        assert_eq!(when(100, 100), "now");
        assert_eq!(when(100 + 5 * h, 100), "in 5 hours");
        assert_eq!(when(100 + d + h, 100), "tomorrow");
        assert_eq!(when(100 + 3 * d + h, 100), "in 3 days");
        assert_eq!(when(100 + 30 * d, 100), "in 4 weeks");
        assert_eq!(when(100 + 120 * d, 100), "in 4 months");
        assert_eq!(due_label(0, true, 100), "new · due");
        assert_eq!(due_label(50, false, 100), "due now");
    }
}
