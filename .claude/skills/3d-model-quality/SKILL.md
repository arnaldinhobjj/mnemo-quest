---
name: 3d-model-quality
description: Required method, step-by-step process and quality bar for creating or changing any 3D model in Mnemo, whatever the subject (a machine, a building, an organ, a plant, a molecule, a vehicle, a tool), and for its templates, reusable library parts, glTF assets, the wgpu renderer and shaders, the parts library and the assembly editor. Use whenever a request asks to build, add detail to, fix, restyle, animate, explode or make reusable a 3D model, or touches templates, library.rs, editor.rs, renderer.rs, shader.wgsl, ao.wgsl or composite.wgsl.
---

# Building high-quality 3D models in Mnemo

How to take any request like "make a 3D model of X" to the quality of the best model in the
app. It works for any subject: a machine, a building, a human heart, a flower, a bridge, a
molecule, a camera. The demo engine (`crates/mnemo-3d/src/templates/engine.rs`, with shared
builders and materials in `templates.rs`) was built this way and is used below as a **worked
example only**: replace its specifics with the real structure of your subject.

## Mandatory rules

1. **Research the real subject first.** List its real parts, how they connect, their real
   proportions and how it works, before writing code.
2. **Fix units and axes** in the template's module comment, and derive positions from named
   constants rather than repeated literals.
3. **Build in layers:** primary forms → secondary forms → functional sub-parts as separate
   selectable parts → small details → surface finish. No large plain surface without
   features.
4. **Never ship plain boxes, spheres and cylinders as final shapes.** Use rounded boxes,
   lathe profiles, extrusions with holes, tubes along curves, tori, gears and blended shapes.
5. **Every part** gets a real name, a plain-language educational description, a material
   preset with a `Finish`, and an explode direction, stage and scale that follow how it
   really comes apart (or how a teacher would take it apart to explain it).
6. **Use contrast:** several distinct materials, at least one accent colour, and colour to
   group parts by system (for example arteries red and veins blue; structure grey and
   wiring coloured). No all-grey models.
7. **Keep parts from intersecting:** write down the space each neighbour occupies before
   placing a new part.
8. **Verify visually after every layer** with the snapshot renders and look at every image;
   then run the app and hover and click the new parts. Never claim quality you have not
   seen in a render.
9. **Renderer changes must keep** PBR shading, shadows, SSAO, procedural finishes, MSAA,
   tone mapping, outlines, auto-framing, the cutaway plane and emissive glow, and stay within
   two bind groups per pipeline (iced's limit).
10. **Write template tests** (validation, JSON round-trip, a detail floor of part and
    triangle counts, fit between connected parts) and raise the floor as the model grows.
11. **Keep parts reusable:** one part per real component, ids `<family>_<n>` for repeated
    parts (per cylinder, per wheel, per blade, per vertebra, per petal…), each copy modelled
    in its own pose, so the parts library and the editor can reuse them (§8).
12. **If it moves in reality, make it move** with the `mechanism-simulation` skill.

The core lesson: **a model looks low quality for two separate reasons, and both must be
fixed.** One is *geometry*: too few parts, big plain surfaces and no small features. The
other is *shading*: flat lighting with no occlusion and perfectly smooth surfaces. Rich
geometry under flat lighting still looks like a toy, and good lighting on a few boxes still
looks like boxes.

---

## 0. The step-by-step process

Follow these steps in order for any new model. Each ends with a check; don't start the next
step until it passes. Expect several passes: renders reveal problems (overlaps, a clumped
explode, parts that move wrongly) that reading the code misses.

### Step 1: Research the real subject (no code yet)

1. Pick one real reference (a specific model, species, building or textbook figure) and use
   its published dimensions and proportions.
2. Collect reference images from at least three angles, plus sections or cutaways of the
   inside where the inside matters.
3. Write the parts list **grouped by system**, with how each part connects to its
   neighbours.
4. Write how it works, in plain words, in the module comment. Part descriptions, captions
   and chat answers come from it.

*Check:* every part on the list has a size, a material and a neighbour it touches.

*Engine example:* a Honda K20-class 2.0 L inline-four (86 mm bore and stroke, 139 mm rods,
firing order 1-3-4-2); systems: block, rotating assembly, head and valvetrain, timing drive,
accessories, intake, exhaust, ignition, lubrication, cooling, sensors, mounts. *A heart
would be:* chambers, valves, great vessels, coronary vessels, conduction system.

### Step 2: Fix units, axes and key dimensions

1. State units and axes at the top of the template (for example centimetres, Y up, X along
   the main axis of the subject).
2. Turn the reference numbers into named constants and derive everything else from them.
3. Add compile-time asserts for clearances that must hold
   (`const _: () = assert!(A - B > C + 0.5);`).
4. Write small geometry helpers in terms of the constants, so every part asks the same
   function where something is.

*Check:* the module comment lists where each system sits (x, y, z ranges).

*Engine example:* `BORE_R`, `CRANK_R`, `ROD_L`, `DECK_Y = CRANK_R + ROD_L + COMP_H`,
`CYL_X`; helpers `seat(cyl, side)`, `crank(cyl)`, `wrist_y(cyl)`.

### Step 3: Clearance map

Before placing anything outside the core, write down the space each neighbour takes (centre,
radius, extent along each axis). Keep it in the module comment and update it as parts are
added.

*Check:* no two entries overlap.

### Step 4: Primary forms

Build the big masses first, each as its own `PartSpec` from shaped primitives. Use
`PartBuilder::new(id, name, description, &MATERIAL)` from `templates.rs`, then `.with(...)`
sub-shapes and `.explode(dir, stage, scale)`.

*Check:* render the snapshots (§6); the silhouette reads as the real subject from the front,
side and back.

### Step 5: Secondary forms

Add what makes it read as real rather than schematic: lips, flanges, ribs, bosses, bulges,
fillets, grooves, seams, folds, ridges. Break every hard edge (rounded boxes, chamfered or
smoothed lathe profiles).

*Check:* no face larger than about 15% of the model is plain.

### Step 6: Functional sub-parts as separate parts

Every component the real subject has is its own selectable part with a real name and an
educational description. Place each in free space from the clearance map.

*Check:* the back and close-up snapshots show no part poking through another.

### Step 7: Small details

Small, numerous features that sell realism: fasteners, sensors, connectors and clamps on a
machine; vessels and nerves on an organ; veins on a leaf; windows and railings on a building.
Use `painted(...)` sub-shapes so details have their own colour without becoming parts.

*Check:* the close-up snapshot shows crisp, repeated detail.

### Step 8: Materials, colour and finish

Assign a material preset to every part (§3). Use colour to group systems and to draw the eye
to the parts that matter for teaching.

*Check:* the assembled snapshot has clear contrast and no all-grey areas.

### Step 9: Explode layout

Give each part a direction, stage and scale that follow the real teardown or dissection
order (§5): outer layers first, then the structures under them, then the inner parts out of
their housings. Test that stacked parts separate.

*Check:* the exploded snapshot shows every part apart and the framing isn't shrunk.

### Step 10: Motion (if it moves)

Follow the `mechanism-simulation` skill: one driver, a `Motion` per moving part, each part
modelled in its own pose at driver 0, housings marked `cutaway`, kinematics tests.

*Check:* the running and cutaway snapshots, then the app.

### Step 11: Make the parts reusable

Check the parts work in the editor (§8): every family appears once in the library; repeated
families carry each copy's own pose and timing. Add new families to `FAMILIES` in
`library.rs`.

*Check:* the library tests pass, and in the app you can rebuild a sub-assembly from library
parts.

### Step 12: Tests, docs, commit

Raise the detail floor in the template test, run `cargo fmt`, `cargo clippy --workspace
--all-targets` (zero warnings) and `cargo test --workspace`, update `TODO.md`, `README.md`
and `PLAN.md`, and commit with a message saying what changed and what was verified.

---

## 1. Plan before you build

1. **Research the real subject**, list its parts and how they connect, with real sizes.
2. **Fix units and axes first** and state them in the module comment; every later
   coordinate depends on this.
3. **Name the key dimensions as constants** and derive positions from them. Use the real
   physics or geometry where it matters (a joint's range, a lever's length, a gear's pitch,
   a slider-crank's rod angle): errors there are what users notice.
4. **Build a clearance map** before adding outer parts. Overlapping parts are the most common
   visual bug.
5. **Plan motion from the start** if the subject moves (see `mechanism-simulation`).

## 2. Add detail in layers

| Layer | What it adds | Examples |
|---|---|---|
| **1. Primary forms** | Silhouette and main masses from shaped primitives. | Engine block with bores; heart chambers; a building's massing; a leaf blade. |
| **2. Secondary forms** | Shapes that make it read as real: lips, flanges, ribs, bulges, fillets, folds. | Bolt bosses and ribs; valve annuli; cornices and plinths; leaf midrib. |
| **3. Functional sub-parts** | Every real component as its own selectable part. | Alternator, belts; coronary arteries; doors and stairs; stamens and petals. |
| **4. Small details** | Small, numerous, cheap to add. | Bolts, sensors, clamps; small vessels; window frames, railings; leaf veins. |
| **5. Surface finish** | Grain, streaks or texture per material (§3). | Cast grain, crinkle paint; moist tissue sheen; brick, concrete; waxy cuticle. |

Rules of thumb:

- **No large plain surface.** If a face is bigger than about 15% of the model and has nothing
  on it, add features that the real subject has there.
- **Repetition with purpose.** Real things repeat features (bolts, fins, ribs, windows,
  scales, segments). Generate them in loops from the named constants.
- **Break hard edges.** Prefer `RoundedBox` over `Box` and add chamfers or smoothing points to
  lathe profiles (0.15–0.3 units in). Sharp CG edges catch no highlight and look fake.
- **Real cross-sections.** Use stepped `lathe` profiles, extrusions with holes and tubes
  along curves rather than plain cylinders.
- **Contrast in colour and material**, with colour that teaches (systems grouped by colour).
- **Per-subshape colour** (`painted(...)`) keeps small details distinct inside one part.

## 3. Materials and finishes

Every part has `metallic`, `roughness` and a `finish` (`spec::Finish`). Use the material
presets in `templates.rs` and add new ones rather than writing numbers inline.

| Real surface | metallic | roughness | finish |
|---|---|---|---|
| Cast metal (aluminium, iron) | 0.55–1.0 | 0.42–0.6 | `Cast` |
| Machined or turned metal | 0.95 | 0.35–0.4 | `Brushed` |
| Polished metal | 1.0 | 0.2 | `Smooth` |
| Wrinkle or powder-coat paint | 0.1 | 0.35 | `Wrinkle` |
| Moulded plastic, rubber | 0.0 | 0.5–0.85 | `Moulded` |
| Gloss paint, ceramic, glass-like | 0.0–0.2 | 0.25–0.35 | `Smooth` |
| Moist tissue, wax, leaves | 0.0 | 0.3–0.5 | `Smooth` |
| Wood, stone, concrete, bone | 0.0 | 0.6–0.9 | `Cast` (grain) |

- Colours are authored in sRGB. Keep bare metals in the 0.5–0.75 range: near-white metal
  looks like plastic and near-black metal disappears.
- Avoid pure black (use about 0.04–0.07) so shapes still read in shadow.
- If a new surface needs a finish that doesn't exist, add a `Finish` variant and its shader
  code rather than faking it with colour.

## 4. The renderer's job

The renderer (`crates/mnemo-app/src/renderer.rs`, `shader.wgsl`, `ao.wgsl`,
`composite.wgsl`) must keep all of these. Removing any one makes models look flat again.

- **Physically based shading** (GGX, metal/roughness) with a procedural studio environment
  for reflections. Metals need something to reflect: a dark environment makes metals black.
- **Key, fill and rim lights**, with a soft shadow map (5×5 PCF) and a ground plane that
  catches the shadow.
- **Screen-space ambient occlusion**, blurred with a depth-aware filter. This is what makes
  creases, joints and contact points read.
- **Procedural surface finishes** computed from the part's *local* position, so the texture
  stays attached while parts explode or move.
- **4× MSAA, HDR and ACES tone mapping**, plus selection and hover outlines.
- **The app's paper-and-ink look:** a paper background with a fine grain and an ink
  graph-paper floor whose HDR value meets the background after tone mapping (change both
  together); a selected part gets a yellow highlighter wash and a black outline, a
  hovered one an olive outline.
- **A camera that keeps the model framed** at every explode amount (`fitted_camera` fits
  every part's box projected for the view's aspect ratio).
- **Cutaway, glow and visibility:** the cut plane discards fragments in the scene and shadow
  passes and paints back faces as hatched section faces; emissive parts glow; hidden parts
  are skipped. Picking must agree with what is drawn.
- **At most two bind groups per pipeline.** iced creates its device with that limit; the
  snapshot example requests the same limit so a violation fails there, not only in the app.

## 5. Explode behaviour

- Each part's explode direction follows how it is really taken apart, or how a teacher
  would dissect it: outer layers outward first (stage 0), then inner structures.
- `scale` sets how far a part travels. Large outer parts that fly too far shrink the framing
  of the whole model, so keep scales roughly between 0.3 and 1.2 and check the exploded
  snapshot.
- The fixed anchor (the main body) uses `scale: 0`.

## 6. Check every step with renders

Never judge quality from the code. After each layer:

```bash
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json \
  cargo run -q -p mnemo-app --example snapshot -- <out_dir> [model.glb | palace | object]
```

`palace` renders the sample memory palace and `object` every palace object on a grid.

It renders the demo template (or a `.glb` you pass) assembled, half and fully exploded, close
up, from the back, in cutaway and running. To render a new template, point the example at it
(or export it to `.glb`). Look at every image and check:

1. **Silhouette:** recognisable from several sides, not a box.
2. **Plain areas:** no large featureless faces (§2).
3. **Overlaps:** no parts poking through each other (check the back and the close-up).
4. **Close-up:** finishes look like material, not noise; details are crisp.
5. **Exploded:** every part separated and understandable; framing not shrunk by one part.
6. **Lighting:** creases darken; metals are neither black nor white.
7. **Cutaway and running** (if it moves): section faces are hatched and the moving parts are
   where the mechanism says.

Then run the real app (`headless-app-verification` skill), hover and click new parts, and
check picking and outlines. Finally run the tests and clippy.

## 7. Tests that protect quality

- The spec validates, round-trips through JSON, and stays above a detail floor of part and
  triangle counts (raise it as the model grows; the engine test requires at least 60 parts
  and more than 60,000 triangles).
- Fit: connected parts meet, and if it moves, they still meet at every driver position.
- The exploded layout separates stacked parts, and nothing clips through the floor or its
  neighbours.

## 8. Making parts reusable (library and editor)

The editor (`crates/mnemo-app/src/editor.rs`) builds assemblies from the parts library
(`crates/mnemo-3d/src/library.rs`). A template's parts become library parts if they follow
these rules:

- **One real component per part**, with a real name and description.
- **Ids `<family>_<n>`** for repeated parts (`piston_3`, `wheel_2`, `vertebra_7`); plain ids
  for single parts. `library::family()` strips the number, and the library keeps one entry
  per family, listed in `FAMILIES` with its category and name.
- **Each copy modelled in its own pose at driver 0.** The library stores every copy's home
  and motion (`Timing { home, motion }`), so an editor copy can take any copy's place and
  timing.
- **Motions in world space** (pivots, centres, bases). `Motion::translated` moves them with
  the part, so a moved copy still runs. Turning or resizing a moving part removes its motion.
- **Geometry may be authored in world coordinates.** `library::recentred` moves each part's
  local origin to the middle of its geometry without moving it, so the editor can turn and
  resize it about its centre. Its old position is kept as `home`.
- **Uniform `scale`** on `PartSpec` (default 1) is the only resizing, applied before the
  rotation and kept between 0.05 and 20.
- User parts go to `~/Mnemo/Parts/<key>.part.json`; designs to the open project's `models/`
  folder, or `~/Mnemo/Designs`, as `*.assembly.json`.

Tests to keep: every family has a library entry, recentring keeps every part in place (also
turned and resized), a copy at home behaves exactly like the original, and repeated parts
rebuilt from the library match the originals at every driver position.

## 9. A second worked example: catalogue objects (the memory palace)

`templates/palace.rs` builds scenes from *combinations* rather than one fixed model: each
object is furniture + a covering + a thing on top, chosen by name. The method:

- The furniture and the things on top are **Blender models**: the design sheet
  `scripts/blender/palace_items.json` lists each piece's sub-shapes, and
  `scripts/blender/build_palace_items.py` builds them in Blender at three levels of detail
  (segments by size, bevels dropped and small details left out further away) into
  `crates/mnemo-3d/assets/palace/`. Change the sheet or the script (or the piece by hand in
  `palace_items.blend`, exporting it with the node names `lod0`, `lod1`, `lod2`), run the
  script, commit its output, and look at the `object` snapshot. Keep a piece under 6,000
  triangles up close and 600 far away (the asset tests check both). Coverings stay in
  code, since they have to fit each piece's top.
- **Spend triangles by size on screen.** A scene with many small objects needs levels of
  detail (`Scene::from_spec_detailed`) and round shapes with segments chosen by their size
  (the palace's `around`): a pea and a dome must not get the same 32 segments. Check
  `walk_bench`'s triangle counts before and after.
- Build every catalogue piece at its natural size in its own frame (origin on the floor at
  the footprint centre, front +Z) and return its sub-shapes plus the facts the next layer
  needs (the furniture's top surface and footprint).
- Fit pieces together by scaling sub-shapes (`transform`/`scale_shape` scale positions and
  shape parameters uniformly; a `PartSpec` scale would apply to the whole part), then scale
  the whole object down to its slot only if it is too big.
- Vary repeated detail (drips, spots, blobs) with a stable hash of the item's title, never a
  random generator, so the same palace looks the same every run.
- Test every combination: it validates, fits its slot and stays above the floor. Look at the
  `object` snapshot (every piece on a grid) and the `palace` snapshot after each change.
- Leave open the sides the camera looks through (a doll's house), keep props that would
  block the view (signs, lollipops) behind or beside the rooms, and check from the app's
  default angle, not only the snapshot's.

## 10. Mistakes made before (avoid them)

- Judging the model from the code or from one angle: overlaps only showed in the back view.
- Fixing geometry but not shading, or the other way round (see the core lesson above).
- A dark studio environment made every metal look black; brighten it before lowering
  metalness.
- Over-strong noise: grain at full strength looked like sandpaper. Keep the bump subtle and
  the albedo variation within about ±7%.
- Rotations: `ALONG_X = [0, 0, -90]` maps local +Y to world +X; `ALONG_Z = [90, 0, 0]` maps
  local +Y to world +Z. Lathes, cylinders and extrusions are built along local Y. Cylinders
  and extrusions are centred on the origin; a lathe runs from its first profile point's
  height to its last. Write outlines for extrusions along X in (z, y) using `zy()`.
- Adding a render target or bind group without checking iced's device limits.
- Framing one part inside an enclosed model (a room of the palace, a part deep in a
  machine) from a fixed angle: parts in front, and floors or covers above, hid it. Leave
  off what is above the part, choose the camera angle from where the part sits (the
  palace's `item_view`), and check a part at the back and one on an upper level. Look in
  through an open side on a line that passes between neighbours: straight-on and side
  views each put another object in the way. Check every slot, not one.
- Re-fitting the camera to a part at every in-between angle of a camera move made it swoop
  in mid-way (a flat part looks smaller from above). Fit both ends once and blend.
- The first exploded view was a clump: inner parts never left their housing and the camera
  fitted a sphere. Explode inner parts out of their housings, test the separation, and fit
  the camera to the projected boxes.
- A static model of something that moves disappoints: plan motion from the start, with real
  proportions, so the kinematics work without fudging.
- Repeated parts copied in the editor all kept the first copy's timing and pose; each copy
  must carry its own (the library's `Timing`).
