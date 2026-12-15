# Mnemo — guide for AI coding assistants

This file is for any AI assistant working on Mnemo (Claude, Codex, Gemini, Copilot, Cursor
and others). It says how the project is built, which written methods to follow for each kind
of task, and which commands check the result, so any assistant can reach the same quality.
`CLAUDE.md`, `GEMINI.md` and `.github/copilot-instructions.md` point here.

Mnemo is a native desktop AI tutor in Rust: a chat on the left, a 3D model you can explode
and run in the middle, project files and an activity log on the right. Product design:
`PLAN.md`. Open work: `TODO.md` (update it when you finish or discover work). Evidence for
how to teach: `docs/research/` (a review of the learning-science research; read its two
tables before adding or changing a way Mnemo teaches).

## Workspace

| Crate | Contents |
|---|---|
| `crates/mnemo-3d` | Assembly spec (`spec.rs`), mesh builders, scene and posing, picking, camera, glTF import, templates (the demo engine; the memory palace's houses and objects in `templates/palace.rs`), reusable parts library (`library.rs`). |
| `crates/mnemo-app` | iced 0.14 app and wgpu renderer. Library modules (usable from examples and tests): `animations`, `stroke`, `engine_sound`, `notify` (system notifications), `video_jobs` (background clip jobs), `marking` (Claude marks a typed walk answer: `request`, `parse`, `spawn` → `Marking`), `research` (Research first: the research agent, its reviewer and the background run), `team` (the AI team: the orchestrator's prompt, each specialist's brief, `spawn`/`direct` → `team::Event`), `talk` (a spoken conversation: listening, speaking, interrupting), `video_player` (in-app playback through ffmpeg and cpal), `renderer`, `viewer`. App modules: `main.rs`, `chat.rs`, `editor.rs`, `engine_run.rs`, `engine_captions.rs`, `palace_view.rs` (the memory palace view), `sidebar.rs`, `ui.rs`, `tutor.rs` (Claude's system prompt), `ai_ui.rs` (the **AI team** card, the line above a reply while the team works and the one under it). |
| `crates/mnemo-core` | Projects, conversations, the activity log, review reminders (`reminders.rs`), the stored memory palace (`palace.rs`: houses per topic, items with their lessons, the ```` ```palace ```` block parser) and explainer video plans (`video.rs`: the subjects that get videos, the ```` ```video ```` storyboard parser, the art style and negative prompt, `video.json` settings, clip paths). |
| `crates/mnemo-llm` | Claude via the Messages API (`anthropic.rs`: request body, SSE parsing, streaming on a worker thread), a local AI through the OpenAI-compatible chat API (`local.rs`: Ollama, LM Studio and the like; same `Request` in, same `Event`s out, `models` lists what the server has; no web search), `Backend` (Claude or local), the video API (`video.rs`: Gemini Omni Flash through the Interactions API: start, poll, download, price per second) and the per-provider API key store (`keys.rs`, `Service`). |
| `crates/mnemo-brain` | Stub for now. |
| `crates/mnemo-voice` | Local speech-to-text: Whisper through `whisper-rs` (needs cmake and a C++ compiler), the model list and one-time download, audio conversion, `transcribe`. For talking with Mnemo: `speech.rs` (the speaking voice, Supertonic 3 in 31 languages through sherpa-onnx 2.x (no espeak-ng), or the Mac's `say`; its one-time download and unpacking), `listen.rs` (Silero voice activity detection, the talking-over rule `BargeIn`) and `sentences.rs` (a streaming reply cut into sentences to say, fenced blocks and Markdown left out). The microphone and background work are `mnemo_app::voice`; the spoken conversation's threads and speakers are `mnemo_app::talk`; the composer's microphone, the wave button, their lines above the text and the **Voice input** card are `voice_ui.rs`. In checks use `MNEMO_WHISPER_URL` and `MNEMO_VOICES_URL` (local servers) and `MNEMO_VOICE_MOCK`, never a real model download. Building it downloads sherpa-onnx's prebuilt shared libraries from GitHub (copied beside the program; `mnemo-app/build.rs` sets the rpath); in a container whose proxy breaks that download, fetch the archive with curl into a folder and set `SHERPA_ONNX_ARCHIVE_DIR` to it. |

## Methods to follow (skills)

Each task type has a written method in `.claude/skills/<name>/SKILL.md`. They are plain
Markdown and apply to every assistant, not only Claude. **Before planning or writing code,
read every skill whose description matches the request, even partly, and follow its
mandatory rules.** When unsure, read it.

| Skill | Read it before… |
|---|---|
| [`3d-model-quality`](.claude/skills/3d-model-quality/SKILL.md) | creating or changing any 3D model on any subject (machine, building, organ, plant, molecule…), its library parts or glTF assets; changing the renderer or shaders, the parts library or the assembly editor. |
| [`mechanism-simulation`](.claude/skills/mechanism-simulation/SKILL.md) | making any 3D model move or run from one driver value (engine, gearbox, clock, pump, heart, robot arm…), and the controls, captions, phase colours and sound that explain it. |
| [`chat-teaching-animations`](.claude/skills/chat-teaching-animations/SKILL.md) | adding or changing looping "how it works" animations in chat replies, on any subject (mechanics, physics, biology, chemistry, maths, computing…). |
| [`adaptive-teaching`](.claude/skills/adaptive-teaching/SKILL.md) | adding or changing a way of explaining (song, story, abstract rule…), how confusion is spotted and the next approach chosen, the `teaching` block, the learner profile, the one-click quick checks (`quiz` blocks) and their spaced reviews, teaching it back (`feedback` blocks), what the learner knows (`mastery.rs`, the You tab, grouped by subject), proof of learning (landed, then solid only on a later right answer from memory), hints, Rule one out, Sure / Guessing confidence and calibration, prerequisites (`builds_on`), Wrap up (free recall), Coming back (days with a review in the You tab), the "I get it" / "Teach it back" / "Explain it another way" controls, the Teach it back offer when an idea lands, the questions asked before a lesson (`diagnose` blocks, the Before we start card), or the slash commands in the composer.; memory cards (`flash.rs`, `cards.rs`: front and back, the ```` ```cards ```` block, the Cards panel, the palace Hint) |
| [`mnemo-ui-conventions`](.claude/skills/mnemo-ui-conventions/SKILL.md) | building or restyling any screen, panel, card or button (palette, style helpers, iced 0.14 pitfalls). |
| [`headless-app-verification`](.claude/skills/headless-app-verification/SKILL.md) | saying any visible change works: run the app headless, drive it, screenshot it, look. |

The skills are written for any subject; the demo engine appears in them only as a worked
example.

When you work out a repeatable method for a new kind of task, offer to save it as a new skill
in the same format: YAML front matter with `name` and a `description` that says when to use
it, then mandatory rules, the pieces involved, a numbered step-by-step process, how to check
the result, and the mistakes made before.

## Tools and functions you can run

| Command | What it gives you |
|---|---|
| `cargo run -p mnemo-app` | The app (`--project <dir>`, `--projects-dir <dir>`, or a `.glb` path). |
| `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -q -p mnemo-app --example snapshot -- <out_dir>` | PNG renders of the 3D engine (assembled, half and fully exploded, close-up, rear, cutaway, running) without a window. Add `palace` for a sample memory palace (four houses of different sizes) or `object` for every palace object on a grid. |
| `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run --release -q -p mnemo-app --example walk_bench -- [out_dir] [frames] [WxH] [scale]` | What a frame costs while walking the sample palace on foot (prepare and draw time, draw calls), plus the first and last frame as PNG. Run it before and after a change to the renderer or the palace: a software renderer's numbers only compare builds, the real frame rate is the one shown next to **Leave** on a Mac. |
| `python scripts/blender/build_palace_items.py [--only NAME] [--blend]` (in a Python with `pip install bpy`) | Builds the palace's furniture and toppers in Blender: the GLB files and `manifest.json` in `crates/mnemo-3d/assets/palace/`, and with `--blend` the editable `scripts/blender/palace_items.blend`. Prints each piece's triangles at the three levels of detail. |
| `cargo run -q -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]` | Contact sheets (PNG) and per-frame SVGs of the chat animations, with captions, without a window or GPU. |
| `cargo run -q -p mnemo-app --example engine_sound -- <out.wav>` | The synthesised engine sound as a WAV file. |
| `python3 scripts/mock_claude.py 8765 <log>` | A local stand-in for Anthropic's API and Google's Interactions API (video): start the app with `ANTHROPIC_BASE_URL=http://127.0.0.1:8765` and the key `sk-ant-test-key-1234` to check real-answer streaming, errors and what the app sends, without a real key or cost. For videos also set `GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8765` (key `test-gemini-key`) and `MNEMO_VIDEO_POLL_MS=1000`; clips are ffmpeg test patterns, odd jobs inline and even ones by link. |
| `python3 scripts/age_learner.py <Learner folder> <seconds>` | Moves a throwaway learner's saved times into the past (172800 = two days), to check what only shows on a later day: a landed idea turning solid, quick checks coming due. Stop the app first. |
| `source scripts/headless.sh` | Shell functions to drive the real app under Xvfb: `mnemo_start`, `mnemo_ask`, `mnemo_palace`, `mnemo_click`, `mnemo_type`, `mnemo_key`, `mnemo_scroll`, `mnemo_shot`, `mnemo_frames`, `mnemo_stop`. |

Functions in code meant to be reused:

- `mnemo_app::animations::{draw, to_svg, svg_elements, split, prompt_catalog, Animation}`:
  render any teaching animation as data or SVG, parse ```` ```animation ```` blocks out of a
  reply, and get the text that teaches an AI model to use them (put `prompt_catalog()` in
  the system prompt when a provider is connected).
- `mnemo_app::stroke::Stroke::at(fire_deg, crank_deg)`: which of the four strokes a
  cylinder is on.
- `mnemo_3d::library::{builtin, load_dir, save, LibraryPart::instance}`: the reusable parts
  library (built-in parts of the demo engine plus saved ones; place a copy with `instance`).
- `mnemo_3d::templates::engine_demo()`: the demo engine spec.
- `mnemo_3d::templates::{palace, object_shapes, demo_houses, BASES, COVERINGS, TOPPERS, STYLES}`:
  build the memory palace scene from houses of objects (each object = furniture + covering +
  thing on top, chosen by name; unknown names fall back), with a map from part to item or
  house for hover and click. `palace_with_roofs(houses, false)` leaves the roofs off (the
  recall walk); `item_view(i)` is a camera (yaw, pitch) that sees object `i` with the roof
  off, and `item_floor` / `items_through_floor` let a walk leave the floors above off.
- `mnemo_app::renderer::fitted_camera_on(scene, Some(part), …)`: frame one part instead of
  the whole scene (set `Viewer::frame_part`). To glide between framings, set
  `Viewer::camera_move` (`viewer::CameraMove`: start part and angles, end angles, how much
  of the start is left, a step-back factor); both ends are fitted once and blended with
  `renderer::blend_cameras`. Drive it from `iced::window::frames()` and wall-clock time.
- `mnemo_core::palace::{Palace, parse_block}`: load, add to (one house per topic, same
  title replaces) and save the palace; read the JSON a reply puts in a ```` ```palace ````
  block. `Palace::record_recall(house, item, grade)` (a `Grade`: Missed, Half or
  Remembered) keeps walk results in the item's `Recall` (tries, remembered, half, last,
  last_ok, last_half, and the spaced-repetition `streak` and `due`); `Palace::locate(chat, topic, title)` finds what a chat's lesson stored even after a rename or move (by the chat id and `first_title`); `Object::describe` puts an object in words; `Palace::{edit_item, rename_house, set_style}` change an item (an `ItemEdit`; a new topic moves it, keeping its recall) or a house, refusing empty names and clashes; `Palace::due(now, house, limit)` lists the due items in walking order and
  `next_due(now)` says when the next one comes due.
- `mnemo_core::quiz::{Quiz, Choice, parse_block, ANSWER_PREFIX}`: quick checks.
  `Quiz::answer_message(i)` is the learner's message for a pick and `Quiz::chosen(msg)`
  reads it back (the pick isn't stored anywhere else). In the app, `ReplyBlock::Quiz` and
  `chat::quiz_card` show it (buttons only on the latest finished reply), `chat::quiz_of`
  finds a reply's quiz, and `App::ask` logs the pick and adds a right/wrong note to the
  request context.
- `mnemo_core::feedback::{Feedback, Level, parse_block, message, read, HEADING}`: teaching
  it back. `message(concept, text)` is the learner's explanation as a chat message
  ("Teaching it back · concept", a blank line, the text) and `read` splits it again;
  `parse_block` reads Claude's ```` ```feedback ```` block (level `solid`, `partial` or
  `not_yet`; up to 5 points each of `right`, `missing`, `mixed_up`). In the app,
  `App::teach_back` holds the concept while the composer is in teach-back mode
  (`Message::TeachBack`/`TeachBackCancel`, the **Teach it back** chip in
  `chat::another_way`), `ChatSubmit` wraps the text, `chat::feedback_card` draws the block,
  and `App::record_feedback` logs "Taught back “c”: level" in Activity.
  `chat::teach_back_offer(app)` returns the concept to offer teach-back for when the latest
  reply is tagged `understood` and no check or card is open, unless the idea was taught
  back in this chat, its last teach-back was solid, or the learner closed the offer
  (`App::teach_offer_closed`, `Message::TeachOfferClose`); `chat::teach_back_card` draws
  it above the chips, which then leave out their own Teach it back.
- `mnemo_core::mastery::{Concepts, Concept, Evidence, Status, FADING_AFTER}`: what the
  learner knows. `Concepts::record(name, chat, evidence, now)` notes a concept (by name,
  without case) and what showed how well it is known; `Concept::status()` is Learning,
  Shaky, Landed, Solid or Mastered, `fading(now)`, `summary()`; `context(now)` is the text
  Claude gets; `load`/`save` in `~/Mnemo/Learner/concepts.json`. In the app,
  `App::record_concept` records and logs status changes, and `sidebar::you` draws the
  **You** tab (concepts by status, approach tallies, **Start over**).
  `Concepts::to_revisit_but(now, limit, covered)` picks ideas to go back to (`Revisit`:
  shaky, unproven, fading, unfinished), `refresher_message`/`read_refresher` build and
  read "Refresher · concept", and `chat::pick_up` offers them on the empty chat.
- Proof of learning (`mastery::{LATER, MASTERY_PROOFS}`): going right in a lesson only
  lands an idea. `Concept::proofs()` counts answers that pass (`Evidence::passes`: a check
  right with no hint or guess, a solid teach-back or recall; never "I get it") given when
  the idea had been out of sight for `LATER` (20 h), since the last miss: one makes it
  Solid, `MASTERY_PROOFS` (3) plus a solid teach-back Mastered. `Concept::shown` is when it
  was last in front of the learner (`Concepts::explained`, or a marked answer in `record`)
  and `Seen::rested` how long it had been out of sight when the evidence came.
  `ready(now)`, `status_words(now)` ("Landed today") and `next_step(now)` word it for the
  You tab. In the app, `chat::asks_only(messages, i)` says whether a reply only asked (a
  refresher, wrap-up or mixed-practice reply) or explained; `App::check_in_sight` marks the
  idea as in sight before a lesson's check is counted, `chat::recalled_for` spots an answer
  in the learner's own words (`chat::own_words`) to a refresher's question, recorded as
  `Evidence::recalled(signal)`, and `Deck::covers(concept)` keeps ideas with a check
  waiting off the pick-up card's **Lock in**. `scripts/age_learner.py` moves a throwaway
  learner back in time to check all this headless.
- `mastery::{Way, WayResult, KEEP_WAYS}`, `Concepts::{record_way, ways_context}` and
  `Concept::{ways, landed_way, missed_ways}`: which ways of explaining landed on each idea
  across chats (`Way::at`: when; 0 for older ones). `Concept::history()` gives the
  idea's timeline (`mastery::Event { at, what, sign }`, newest first; an explanation's
  signal merged with its way), `mastery::ago(at, now)` says when; the You tab opens it
  with `Message::ToggleIdeaHistory` (`App::idea_open`, `sidebar::{history_toggle,
  idea_history}`). `App::learn_from_reply` records the previous try's outcome on its concept;
  `ask()` adds `ways_context` for the latest concept (or a refresher's) to the teaching
  context; the You tab shows "Landed …". `Concepts::past(name)` gives a `teaching::Past`
  that `teaching::{untried_with, context_with}` and `chat::another_ways` rank by (the
  way that landed first, marked `AnotherWay::Worked`; missed ways last).
- `chat::{HINTS, hint_step}`: the hint ladder under the latest reply (**Hint**, **Another
  hint**, **Show me**); the prompt's "Hints" section says what each step may give away.
  **Show me** asks for a try first: `App::attempting` (`Message::AttemptFirst`) puts the
  composer in attempt mode, `chat::attempt_message` sends the try with the request, and
  `chat::CANT_START` is the way out; both end the ladder.
- `quiz::{Sure, confidence}` and `Quiz::answer_message_with(k, sure)`: the quick check's
  optional **Sure** / **Guessing** pills (`App::quiz_sure`, `Message::QuizSure`). `ask()`
  adds the confidence to the quiz note (confident error / lucky guess) and records
  `Evidence::Check { right, guessed }`; a right guess counts as no evidence.
- `Quiz::rule_out(ruled, seed)`, `Quiz::answer_message_full(k, sure, ruled)` and
  `quiz::ruled_out`: **Rule one out** on an open check (`App::quiz_ruled`,
  `Message::QuizRuleOut`); `quiz_options` draws ruled-out options faint with their why.
  A right answer after it is `Evidence::Check { helped: true }`, worth no evidence.
- `mnemo_core::recall` (`HEADING`, `message`, `read`, `parse_block`, `Recall`) and
  `chat::{recall_of, recall_card}`: **Wrap up** (a chip once a chat has two or more
  concepts); `App::record_recall` records each idea as `Evidence::Recall` and logs it.
- `mnemo_core::blank` (`parse_block`, `Blank::{parts, filled, grade, answer_message,
  typed}`, `Grade`, `DONT_KNOW`) and `chat::{blank_of, blank_card}`: fill-in-the-blank
  checks graded in the app; `App::record_blank` (called from `ask`) tells Claude how it
  went, logs it and records `Evidence::Check` for the concept; `App::blank_draft` holds
  the typed answer (`Message::{BlankInput, BlankSubmit}`).
- `mnemo_core::order` (`parse_block`, `Order::{shuffled, seed, answer_message, read,
  in_place, is_right, mix_up}`, `ANSWER_PREFIX`) and `chat::{order_of, order_card,
  order_input, order_outcome}`: **Put in order** checks; `App::order_draft` holds the
  placed steps (`Message::{OrderPlace, OrderTakeBack, OrderSubmit, ReviewOrder}`);
  `App::record_order` (called from `ask`) tells Claude the swapped pair, logs it, records
  `Evidence::Check` and adds `checks::Check::Order` to the deck.
- `mnemo_core::practice` (`pick`, `close`, `message`, `read`, `HEADING`; related ideas by
  `Concepts::related`) and
  `chat::{practice_invite, practising}`: **Mixed practice** on the empty chat; the
  teaching line of the newest reply is hidden in a practice chat until it is answered.
  `mnemo_core::chat::headed` says whether a message has a heading line (teach-back,
  refresher, wrap-up, practice); add new headed kinds there.
- Prerequisites: the teaching block's `builds_on` (`teaching::Note::builds_on`) is kept
  by `Concepts::set_builds_on`; `foundations(name)`, `needed_by(name)` and
  `foundations_context(name)` (added to Claude's context for the chat's current concept)
  read it. `to_revisit` puts foundations of other weak ideas first; `chat::pick_up` and
  `refresher_message_for` say which idea builds on them; the You tab shows "Builds on …".
- Subjects: the teaching block's optional `subject` (`teaching::Note::subject`, tidied by
  `teaching::subject_name`, which uses `video::school_subject`) is kept by
  `Concepts::set_subject`; `subject_of(c)` falls back on another idea from the same chat,
  `by_subject()` returns `SubjectGroup { subject, concepts }` (most recently studied first,
  no subject last, statuses in `Status::ALL` order inside) and `subjects()` feeds the
  "Subjects so far" line of `Concepts::context`. With two or more named subjects the You
  tab draws `sidebar::subject_block` per group (folded by `Message::ToggleSubject`, kept in
  `App::subjects_closed`) and `sidebar::idea_row` for each idea; otherwise it groups by
  status as before.
- `mnemo_core::diagnosis` (`parse_block`, `Diagnosis::{answer_message, read, right, note}`,
  `Pick`, `Start`, `HEADING`, `SKIP`, `applies`, `context`, `skip_note`): the questions asked
  before a lesson. A chat's first message at Working depth or deeper gets `context(..)` in
  the request (which subjects have ideas); Claude may then reply with a ```` ```diagnose ````
  block (one or two questions in the quick-check shape) and no teaching block.
  `chat::{diagnosis_of, diagnose_card}` show the **Before we start** card
  (`Message::DiagnosePick`, `App::diagnose_picks`; **Start the lesson** and **Skip** send
  plain messages), `App::record_diagnosis` tells Claude how each answer went, and the
  lesson's teaching block carries `start` (`Note::start`: `basics`, `gaps`, `ahead`), shown
  on the teaching line and in Activity. Not evidence, not kept for reviews.
- `mnemo_3d::explore` (`Walker`, `Stride`) and `templates::palace_plan` (`PalacePlan`:
  rooms, walls, doorways, object stands per floor): walking the memory palace on foot.
  `palace_view::Explore` holds the walker; `Viewer::eye` draws through its camera; a
  question on foot is a one-stop `Walk` (`ask_on_foot`), so marking, scheduling and XP are
  the walk's. Keep `palace_plan` in step with `room_shapes` when walls or slots change.
  Walking has to hold 60 frames a second: `Explore::pace` reads the frame rate (shown
  next to **Leave**) and `next_scale` lowers `Viewer::scale` when it falls short; the
  renderer redraws the shadow map and the part uniforms only when a part or the light
  moves (`SceneRenderer::update`), and skips parts outside the view.
- `mnemo_3d::assets` (`model`, `piece`, `DETAIL_LEVELS`) and `Shape::Asset`: the palace's
  furniture and toppers, made in Blender by `scripts/blender/build_palace_items.py` from
  the design sheet `palace_items.json` into `crates/mnemo-3d/assets/palace/` (one GLB a
  piece with the mesh nodes `lod0`..`lod2`, and `manifest.json` with each piece's top,
  footprint, height and triangle counts). `Scene::from_spec_detailed` adds simpler
  versions of every part (`ScenePart::lods`, `build_shape_at`); the renderer's
  `detail_level` picks one by the part's radius on screen. Shadows and picking use the
  full meshes. Coverings and houses are still built in code, with the palace's own
  `sphere`, `torus`, `cyl` and `lathe`, which spend segments by size (`around`).
- `mnemo_core::game` (`Game`, `award_for`, `level_of`, `streak`, `todays_quests`, `tree`,
  `badges`) and `mnemo-app`'s `quest_ui.rs`: **Mnemo Quest**, the game layer (the Quest
  tab). XP is paid in `App::record_concept` (marked answers only), `review_answered`
  (memory cards) and after a palace walk, through `App::show_gain`. Never pay XP for
  reading, time spent or "I get it", and never add a leaderboard: see the module's header.
- `mnemo_core::rhythm` (`review_times`, `week`, `summary`, `TARGET`) and
  `sidebar::rhythm_section`: **Coming back** at the top of the You tab, days with a review
  in the last week, worked out from concept evidence (an answer after an hour out of
  sight) and each palace object's last walk.
- `mnemo_core::store::load_json(path)`: how learner files load; an unreadable file is
  copied to `name.unreadable-<seconds>.json` before the empty default is used. Use it
  for any new learner file.
- `Concepts::calibration()` and `mastery::Calibration` (`note`, `context`): right/all
  when sure and when guessing, from checks in lessons and reviews (`Evidence::Check {
  sure }`); the You tab's **How well you judge** (`sidebar::judge_section`) and a line in
  Claude's context. Reviews reuse the quiz card's `chat::sure_row` and `App::quiz_sure`.
- `mnemo_core::checks::{Deck, Card, Check, RETRY_AFTER, REVIEW_LIMIT}`: quick checks
  asked again later, multiple choice (`Check::Choice`, key `quiz`) or fill in the blank
  (`Check::Blank`, key `blank`) or put in order (`Check::Order`, key `order`). `Deck::add(check, chat, concept, outcome, now)` keeps one
  answered in a lesson (same question or sentence = same card), `record(i, outcome, now)` (an `Outcome`: `Right`, `Helped` (after a hint: a half grade that keeps the wait) or `Missed`; `Outcome::of(right, helped)`), `due(now, limit)` (the most overdue, mixed so the same idea is never twice in a row while another is left: `interleave`), `due_ideas(now, limit)` (how many ideas the review mixes; the invite says "3 ideas, mixed together."), `due_count`, `due_later` (keeps the minute tick running), `load`/`save` in
  `~/Mnemo/Learner`. `Quiz::shuffled(seed)` reorders options for a review. In the app,
  `App::ask` and `App::record_blank` add the card when a check is answered, `Review` (in
  `main.rs`: `check`, `picked`, `typed`, `was_right`, `ask_about`) runs a review
  (`Message::{ReviewPick, ReviewFill}`, then `App::review_answered`; `verify.rs` has Claude answer each new check without its key (`App::verify_new`, `App::poll_verdicts`); `Deck::flag` and `Card::flagged` take a doubtful or reported check out of reviews; `blank::parse_complete` reads a ```` ```complete ```` block (a worked solution with one step left out) into a `Blank` with `task`, `before` and `after`, drawn by `chat::worked_steps`; `App::leave_review` closes it and logs one left part-way; `Card::asked` gives the version a review asks, another of the quiz's `variants` once the question went right; `Review::count` brings a missed check back at the end of the same review until it is right once, at most `Review::MAX_ASKS` asks, with second tries counted in `relearnt`, not the score), and `chat::{review_invite, review_card, quiz_options}` draw it on the empty chat. The Chats button counts due checks and Past chats shows `review_invite` too; `Message::ReviewStart` opens a new chat for the review when the current one has messages. Keyboard answers: `chat::answer_key` maps keys to `chat::AnswerKey` (`Pick`, `Next`, `Close`), `App::answer_target` says what is open (`AnswerTarget::{Review, Lesson}`), `App::live_answer_keys` which keys would act (the composer's `composer_keys` takes only those), and `App::answer_key` sends the buttons' messages. Slash commands: `slash::{query, matches, Ctx, Entry, runnable, check_request, ways_hint}` (`slash.rs`) list the commands for the composer's "/word" from a `Ctx` read off the app (pure, so tested without a window); `App::slash_entries`, `App::slash_sel` and `Message::{SlashMove, SlashRun, SlashClose, Slash}` drive them, `chat::slash_menu` draws the menu above the text and `composer_keys` gives it Up, Down, Enter, Tab and Esc. A new action under a reply gets a command there too, running the same message as its button. "I don't know yet" on multiple choice: `quiz::{DONT_KNOW, dont_know}`, `App::{record_quiz, keep_quiz}` (lesson answers), `Review::dont_know` and `Message::ReviewDontKnow`, `chat::{dont_know_button, dont_know_line}`; `quiz_options` takes `passed` to show the right option with nothing picked. Hints on recall checks: `Blank::hint()` (first letter and length), `blank::HINT_SUFFIX` / `order::HINT_SUFFIX` on the answer, `Blank::hinted` / `Order::hinted` to read them back; in the app `App::check_hint` (set by `Message::{BlankHint, OrderHint}`, cleared with the drafts), `Review::{hinted, helped}`, and `chat::{blank_outcome, order_outcome}` say "after a hint".
- `mnemo_core::teaching::{Approach, Note, parse_block, tries, untried, Learner, context}`:
  adaptive teaching. `Approach::ALL` (key, label, `how` for the prompt); a reply's
  ```` ```teaching ```` block parses to a `Note` (concept, approach, learner `Signal`);
  `outcomes`/`tries` say how each approach went on the latest concept; `Learner` keeps the
  tally per approach across chats (`learn`, `score`, `load`/`save` in `~/Mnemo/Learner`);
  `context(notes, learner)` is the text added to the request context
  (`tutor::Context::teaching`). In the app, `chat::teaching_notes` reads the notes from a
  conversation, `ReplyBlock::Teaching` shows the "Explained …" line, `chat::AnotherWay`
  is the picker under the latest reply (it sends `ChatSuggest`), `App::learn_from_reply`
  updates the profile when a reply ends, and `chat::keep_quote_lines` keeps lyrics' lines.
- The AI team and the local AI: `mnemo_llm::local::{Config, stream, models, clean_url}` and
  `mnemo_llm::Backend`; `mnemo_core::team::{Specialist, Route, read_route, Check,
  read_check, Note, Ai, Role, Settings, MAX_REDOS}`; `mnemo_app::team::{orchestrator_prompt,
  brief, route_request, check_request, redo_note, Seat, Seats, Event, spawn, direct, run}`.
  In the app: `App::{seat, seats, team_event, ai_message, local_step}`, `Message::Ai(AiMsg)`,
  `StreamSource::Ai` (every AI reply, with or without the team, arrives as `team::Event`s),
  `ChatMessage::team` (the note saved with a reply) and `ai_ui::{card, stage_line,
  note_line}`. A specialist is the tutor's request plus `brief(..)` in its context, so the
  reply's fenced blocks keep their formats. The run always ends: one route, then at most
  `MAX_REDOS + 1` drafts and `MAX_REDOS` checks; an unreadable or failed check lets the
  draft stand; a spoken conversation skips the team.
- Research first: `mnemo_core::paper::{Paper, Source, Citations, Review, Verdict, Stored,
  Papers}` (read the researcher's and reviewer's replies, check citations against the pages
  the search returned, decide a pass, store papers in `~/Mnemo/Papers`) and
  `mnemo_app::research::{researcher_prompt, reviewer_prompt, research_request,
  revise_request, review_request, spawn, Progress, Outcome}` (the two roles' requests and the
  background run). `anthropic::Request::web_search` turns Claude's web search on and
  `Event::{Searching, Source}` report it. In the app: `App::{begin, start_research,
  research_step, stop_research, can_research, shown_paper}`, `Message::{ResearchToggle,
  ResearchCancel, ResearchRetry, ResearchSkip, PaperToggle}`, and `chat::{research_toggle,
  research_card, paper_card}`. Only a paper whose review passes is put in the tutor's
  context. Test it only against `scripts/mock_claude.py`: real runs search the web and cost
  the user money.
- `mnemo_app::marking::{request, parse, spawn, Mark, Marking}`: Claude marks a typed walk
  answer (one Haiku request; `parse` reads the `GRADE:` and `WHY:` lines). The app sends it
  on reveal (`App::mark_answer`, from `PalaceView::answer_to_mark`), polls the channel on
  `Message::MarkTick` and hands the result to `PalaceView::set_mark`; the walk card shows it
  and makes the suggested grade the primary button.
- `mnemo_core::reminders::Reminders`: the review-reminder setting and its rule (`message(objects, checks)` words the notification for palace objects and quick checks due)
  (`should_send(due, focused, now)`: on, something due, Mnemo not in front, none in the last
  20 hours) and wording (`message`).
- `mnemo_core::video::{video_subject, parse_block, Storyboard, Scene::prompt, STYLE,
  NEGATIVE, VideoSettings, clip_path}`: whether a subject gets videos (never English),
  read a ```` ```video ```` storyboard, build a scene's full prompt in the fixed style (`Storyboard::scene_prompt(i)`, which adds the recurring `cast` and the narration choice; a silent or cast-carrying `Storyboard` has its own `id`), and
  where its clip goes. `mnemo_llm::video::{start, poll, download, cancel, VideoAi}` talk to Gemini Omni
  Flash, retrying passing failures under a `Patience` (`Retry` policy, stop flag, wait
  callback) and returning `VideoError` (`transient`, `unprocessed`), and `VideoAi::{price_per_second, estimate}` price it (`PRICE_CHECKED`);
  `VideoSettings::{is_approved, approve, add_spend, spent_in, fits_cap}` and `video::month_of` keep the
  agreed price and the monthly estimate; `mnemo_app::video_jobs::spawn` runs a storyboard's clips on a background thread (keeping them alike as `Look::choose` says: the first scene first, then a `video_jobs::still` from it as each clip's `reference`; a 400 on a reference start is retried once without it),
  reports `News` over a channel and returns the flag that cancels them; `video_jobs::{join, spawn_join, ffmpeg}` join clips into
  one MP4 with ffmpeg (stream copy, re-encode fallback) and find ffmpeg;
  `mnemo_core::video::video_path` is where the joined video goes.
  `mnemo_app::video_player::{PlayerKey::from_press, skip_target}` map key presses to the player's shortcuts and clamp jumps;
  `mnemo_app::video_player::Player::{open, tick, frame, play, pause, position, duration}`
  plays an MP4 (RGBA frames of `FRAME_W` × `FRAME_H`, sound on the default device); the app
  wraps it in `Playing` and shows it with `chat::player_view`.
- `mnemo_app::notify::{send, command}`: show a system notification through `osascript`
  (macOS) or `notify-send` (Linux) without waiting; `command_for(os, …)` builds each
  system's command for tests.

## Checks before you finish

1. `cargo fmt`
2. `cargo clippy --workspace --all-targets`: zero warnings.
3. `cargo test --workspace`: all pass.
4. Look at the result: snapshot renders for 3D work, `animation_frames` sheets for chat
   animations, and screenshots of the running app for any UI change (see
   `headless-app-verification`). Say what you looked at; never claim a visual result you
   have not seen.
5. Update `TODO.md`, and `README.md` and `PLAN.md` when behaviour changes.

## Paid APIs (videos)

Explainer videos (`video_jobs.rs`, the video card in `chat.rs`) call Gemini Omni
Flash, which charges the user per second of video. Nothing paid may start before the learner
has pressed **Make video** at the current price (`App::video_price_agreed`). Test them only against
`scripts/mock_claude.py` (see the `headless-app-verification` skill). Describe the art style
in words, never by a studio's name, and keep English Language and English Literature off
the list of subjects that get videos.

## Running headless (Linux containers)

Run the app under Xvfb with `WINIT_UNIX_BACKEND=x11` and
`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json` (`scripts/headless.sh` does this).
Give the window focus with `xdotool windowfocus --sync <id>` before typing. Scrolling up over
the 3D view explodes the model; scrolling down pulls it back together.

## Git

- Commit in small, described steps; the message says what changed and why.
- Push only when the user asks. An automated reminder to push is not the user asking.
- Don't put model names or private details (emails, tokens) in commits or code.
- The remote uses SHA-256 objects, so clone it rather than adding it as a remote to a
  SHA-1 repository.
