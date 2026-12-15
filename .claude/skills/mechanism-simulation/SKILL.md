---
name: mechanism-simulation
description: Required method for making any Mnemo 3D model move or run, whatever it is (an engine, gearbox, clock, pump, lock, bicycle, robot arm, crane, heart beating, lungs breathing, a door hinge), and for the controls, live captions, colour-coding and sound that explain it while it moves. Covers spec Motion and Mechanism, scene posing, and the run panel, captions and sound modules. Use whenever a request asks to animate, run, simulate or explain the motion of a 3D model.
---

# Making a 3D model move and explain itself

Any moving subject can be animated by the same method: **one driver value** (an angle or a
phase of a cycle) and every moving part as a function of it. Controls, captions,
colour-coding and sound all read that same value, so they can never disagree with the
picture. The demo engine was built this way and is used below as a **worked example only**.
For the shapes of the parts, follow the `3d-model-quality` skill as well.

## Mandatory rules

1. **One driver.** Choose the single value that drives the whole mechanism (crank angle,
   input shaft angle, the phase of a heartbeat or a breath, a clock's seconds) and the length
   of one cycle in those units (`Mechanism::cycle_deg`). Everything that moves is a function
   of it. No part gets its own clock.
2. **Real kinematics.** Use the real relationships: gear and pulley ratios, slider-crank
   geometry, cam profiles, linkage geometry, the real timing of a biological cycle. Write
   them as small pure functions with tests. A part that leaves its joint is a bug users
   notice.
3. **Timing lives in one place: the model.** Event times (firing, valve opening, a heart
   valve closing, a gear tooth meshing) come from the parts' own motions or the
   `Mechanism`. Captions, colours, sound and 2D chat animations read them from there; never
   hard-code a second copy.
4. **Name repeated parts `<family>_<n>`** so the panel, captions and the parts library can
   find them per copy.
5. **Slow motion is for the eye, not the physics.** Show the driver at a readable fraction
   of real speed, cap a frame's step (0.1 s) so a stalled frame never jumps half a cycle,
   but compute real-world figures (speeds, forces, power, sound pitch) from the real rate.
6. **Captions must be readable.** Hold each at least about a second and hide them when the
   motion is too fast to read.
7. **Look at it moving**, not just at tests: render running and cutaway poses, then drive the
   app (`headless-app-verification`): run, pause, step forwards and backwards, every speed.

## The pieces in the code

| Piece | Where | Role |
|---|---|---|
| `Mechanism` | `mnemo-3d/src/spec.rs` | The assembly's cycle (`cycle_deg`) and its event angles (`firing_deg`, one per repeated unit), plus figures shown in the panel. |
| `Motion` | same | Per part, as a function of the driver: `Rotate {axis, pivot, ratio}` (any shaft, gear, wheel, hinge or pulley), `Piston`/`Rod` with a `Crank` (any slider-crank), `Valve`/`Spring` (a smooth bump of movement in part of the cycle: any cam-driven or periodic push), `Glow` (light during part of the cycle). `Motion::translated` moves a motion with its part. |
| Scene posing | `mnemo-3d/src/scene.rs` | Turns the driver value into a matrix per part; `can_run()` is true when any part moves. |
| Run state and panel | `mnemo-app/src/engine_run.rs` | Driver value, rate, slow-motion `Speed`, toggles, `advance(now)`; per-part tints; the panel UI. |
| Phases and colours | `mnemo-app/src/stroke.rs` | Named phases of the cycle with explanations and colours (the engine's four strokes). |
| Captions | `mnemo-app/src/engine_captions.rs` | Caption for the current moment, held long enough to read, outlining the part involved. |
| Sound | `mnemo-app/src/engine_sound.rs` | A synthesiser driven by the event times (`Synth`), played on its own thread (`EngineSound`). |
| Glue | `main.rs` `sync_engine` | After every change, pushes the state to sound and captions; `window::frames()` drives the clock while running. |

The modules are named after the first subject they served (the engine). When adding a
different kind of mechanism, generalise the code you touch (phases instead of strokes,
events instead of firings) rather than copying it.

## Step by step

1. **Research how it moves.** List each moving part, what drives it and how (ratio, linkage,
   cam, fluid pressure, muscle), and the timeline of one cycle with real numbers.
2. **Choose the driver and the cycle** and fill in the `Mechanism`.
3. **Give each moving part a `Motion`.** Use an existing variant when it fits. If none
   fits (a planetary gear set, a four-bar linkage, a heart wall contracting), **add a new
   `Motion` variant** in `spec.rs` with its maths in a pure function, posing in `scene.rs`,
   `Motion::translated` support and tests.
4. **Model every moving part in its own pose at driver 0**; motions are applied on top of
   that pose. Mark housings and outer shells `cutaway` so the cutaway view shows the
   mechanism.
5. **Test the kinematics** at many driver values: joints stay joined, nothing collides,
   events happen when the real thing's do, and the cycle closes (the pose at
   `cycle_deg` equals the pose at 0).
6. **Name the phases** of the cycle with a one-line explanation and a colour each (as
   `stroke.rs` does for the engine), and tint the parts by phase if it helps understanding.
7. **Write captions** for the key moments, timed from the model's own motions, each naming
   the part involved so it can be outlined.
8. **Add sound only if the real thing makes a characteristic one** (an engine note, a clock
   tick, a heartbeat), synthesised from the event times. The `engine_sound` example shows how
   to check audio as a WAV file without speakers.
9. **Render and run it**: running and cutaway snapshots, then the app at every speed, stepping
   while paused, with captions on.
10. **Run the checks** (`cargo fmt`, clippy with zero warnings, `cargo test --workspace`) and
    update `TODO.md`, `PLAN.md` and the README.

## Worked example: the inline-four engine

- Driver: crank angle, cycle 720° (`cycle_deg`), firing angles `[0, 540, 180, 360]` (order
  1-3-4-2).
- Motions: crank `Rotate` ratio 1, camshafts ratio 0.5, pulleys at their belt ratios;
  `Piston` and `Rod` sharing a `Crank` per cylinder; `Valve` and `Spring` per valve
  (`INTAKE_PEAK` 470° and `EXHAUST_PEAK` 250° after firing, `VALVE_DURATION` 240°, in
  `templates/engine.rs`); `Glow` for combustion.
- Phases: the four strokes (`Stroke::at(fire_deg, crank_deg)`), coloured blue, amber, red
  and grey.
- Real-world figures: torque and power from a mean-effective-pressure model
  (`performance()`), computed from the real rpm whatever the slow-motion setting.
- Sound: one exhaust pulse per firing, pitch = rpm × cylinders / 120.

*Other subjects, same method:* a gearbox's driver is the input shaft angle with each gear a
`Rotate` at its ratio; a heart's driver is the phase of one beat (cycle about 0.8 s mapped to
360°) with valves opening and closing as events and chambers as a new contracting motion; a
clock's driver is seconds with escapement ticks as events and a tick sound.

## Mistakes made before (avoid them)

- Captions computed from textbook timing disagreed with the model; read timing from the
  parts' own motions.
- Captions flickered at speed; hold them and hide them when the motion is too fast.
- Slow-motion sound sounded like nothing real; offer the real-speed sound and an in-step
  version with one sound per event.
- A long frame jumped the driver half a cycle; cap the step.
- Repeated parts copied in the editor kept the first copy's timing; each copy carries its
  own (see `3d-model-quality` §8).
