---
name: chat-teaching-animations
description: Required method for adding, changing or checking the small looping teaching animations shown inside Mnemo chat replies, on any subject (mechanics, physics, chemistry, biology, maths, computing, geography…), and how replies ask for them (animations.rs, ```animation fenced blocks, the animation card in chat.rs, prompt_catalog). Use whenever a request asks for a "how it works" animation or animated diagram in the chat, changes an existing one, or touches how replies pick or show animations.
---

# Teaching animations in the chat

A reply can show a short looping 2D animation with a caption that says what is happening at
each moment. The method works for any subject that changes over time or has steps: a
mechanism, a wave, a chemical reaction, blood flowing through the heart, a sorting
algorithm, the phases of the Moon, a proof by construction. The five that exist (four-stroke
cycle, crank and rod, cam and valve, firing order, timing chain) are **worked examples only**.

## Mandatory rules

1. **Get the subject right before drawing.** Write down what changes as a function of one
   loop parameter (an angle, a phase 0–1, a step index) using real values and relationships.
   Put that maths in small pure functions with tests.
2. **Agree with the rest of the app.** If the same subject exists elsewhere (a 3D model, its
   captions, another animation), reuse its shared constants, names and colours (for
   example `stroke.rs` for engine phases) rather than writing a second version that can
   disagree.
3. **Draw with the `Pen`, inside the 320 × 200 design box** (y down). The
   `every_frame_stays_in_the_design_box` test enforces this at 96 moments per loop.
4. **Every animation has a caption for each phase** that says in plain words what is
   happening now and why. Captions must change through the loop (a test checks this).
5. **Show the state, not just the motion:** a dot on a graph at the current moment, the
   current step highlighted in a list, a counter, a flash when an event happens. This is
   what makes it teach.
6. **Use the palette in `animations.rs`** (`INK`, `MUTED`, `METAL`, `DARK_METAL`, `CASTING`,
   `SPARK`) and add named colours there for new subjects; fixed things lighter, moving or
   important things darker or coloured; translucent fills for fluids and fields.
7. **Look at every frame before you say it works:** render contact sheets with the
   `animation_frames` example, then check the card once in the running app.

## How it fits together

| Piece | Where | What it does |
|---|---|---|
| `Animation` enum | `crates/mnemo-app/src/animations.rs` | `name` (kebab-case), `title`, `summary`, `period` (s per loop), `caption(t)`. |
| `draw(anim, t) -> Vec<Shape>` | same | Pure function: one frame as a display list (paths and text) in design units. |
| `Pen` | same | Drawing helpers that record shapes: `rect`, `rrect`, `disc`, `ring`, `line`, `dashed`, `fill_poly`, `stroke_poly`, `gear`, `burst`, `text`. Add helpers here (arrows, arcs, waves) when a subject needs them. |
| `Diagram` | same | iced `canvas::Program` that scales the shapes into the card. |
| `to_svg`, `svg_elements` | same | The same shapes as SVG, for files, previews and tests. |
| `split(reply)` | same | Splits reply text at ```` ```animation ```` blocks; hides a block still streaming. |
| `for_question(q)` | same | Placeholder replies only: picks up to two animations by keywords. |
| `prompt_catalog()` | same | Text for an AI model's system prompt: the block format and every name with its summary. |
| Card | `chat.rs` (`ReplyBlock`, `AnimClock`, `animation_card`) | Title, Pause/Play, Restart, canvas (210 px high) and live caption. |
| Clock | `main.rs` (`chat_blocks`, `anim_clocks`, `AnimFrame`) | A clock per (message, block); `window::frames()` while any card plays. |

A reply asks for an animation like this (one name per block, at most two per reply):

````text
```animation
four-stroke
```
````

Animations are one way of teaching among several. When a learner is lost, Claude switches
approach (`mnemo_core::teaching`); the `picture` approach is where an animation fits best,
so a new animation also widens what "explain it with a picture" can show. Keep the
animation's caption plain enough to work after an analogy or a story has failed.

## Adding a new animation, step by step

1. **Research the subject** and list what is shown and how each element changes over one
   loop. Choose the loop parameter and its range (a full turn, one cycle, all steps of an
   algorithm).
2. **Add the variant** to `Animation` and `Animation::ALL`, and fill in `name`, `title`,
   `summary` (one line that tells an AI when to use it), `period` (4–8 s: slow enough to
   follow) and `caption`.
3. **Write the maths** as pure functions with doc comments and tests (endpoints, key
   moments, ordering of events).
4. **Plan the layout** in the 320 × 200 box: the subject on the left (about x 20–160), a
   graph, legend or step list on the right (about x 170–310). Leave about 8 units of margin.
5. **Write the draw function** `fn my_anim(p: &mut Pen, x: f32)` and call it from `draw`.
   Draw back to front: background structure → fills → moving elements → highlights → labels.
6. **Add state indicators** (rule 5).
7. **Hook it into replies:** add keywords to `for_question` if placeholder replies should
   pick it; `prompt_catalog` picks it up from `summary` automatically.
8. **Render the frames and look at each one** (next section); fix anything that reads wrong.
9. **Check in the app**: ask a question that picks it (`headless-app-verification` skill);
   check Pause/Play and Restart.
10. **Run the checks**: `cargo fmt`, `cargo clippy --workspace --all-targets` (zero
    warnings), `cargo test --workspace`. Update `TODO.md`, `PLAN.md` §11 and the README.

## Checking frames without a window

```bash
cargo run -q -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]
```

It writes `<name>.png` (a contact sheet with the time and caption under each frame) and
`<name>_<k>.svg` per frame. No GPU or display is needed. In every frame, check:

- each element is where the maths says (compare with the graph or counter);
- things that should touch, touch; things that shouldn't, don't;
- directions agree with the timing (what drives what, and when);
- the caption matches the picture in that frame;
- nothing is clipped at the edges and no text overlaps.

## Ideas by subject (same method)

- **Physics:** a pendulum with an energy bar; a wave with a moving particle and its
  displacement graph; refraction with the ray bending at each angle.
- **Biology:** blood through the heart's chambers with valves opening in turn; an action
  potential travelling down an axon with the voltage graph.
- **Chemistry:** molecules colliding with an energy diagram; electrons filling shells.
- **Computing and maths:** a sorting algorithm with the current comparison highlighted; a
  point on the unit circle tracing sine and cosine.

## Mistakes made before (avoid them)

- **A shape drawn 180° out of phase** with its maths (a cam lobe pointing away at full lift).
  Use one angle convention for the maths and the drawing, and check the frame at the key
  moment.
- **Labels at the edge of the box** were cut off in the app. Keep text centres at least 8
  units inside, and use centred text near the right edge.
- **Rounding that misleads** ("0.7 turns" for 0.75). Show enough decimals for the
  relationship to read right.
- **Ambiguous float types** (`(a / b).asin()` on untyped literals) don't compile; annotate
  (`let (x, r): (f32, f32) = …`).
- **Judging speed from a headless run:** software rendering gives a few frames per second, so
  the clock runs slower than real time there (each step is capped at 0.25 s). Judge timing
  from the contact sheet.

## After the animation

`animation_card` takes an `attempt` message: on the latest reply with no quick check of its
own, the card ends with **Try a question on it** (`chat::attempt_after_watching`), which
asks for a quick check on the reply's idea. Watching makes an idea feel clearer than it
is, so keep that line when changing the card, and don't let an animation stand in for the
explanation.
