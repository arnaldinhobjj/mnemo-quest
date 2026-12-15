# Mnemo Quest — instructions for Claude

Native macOS AI tutor in Rust. Product design: `PLAN.md`. Open work: `TODO.md` (update it
when you finish or discover work). `AGENTS.md` is the same guide for every AI assistant
(tools and functions to run, skills index); keep the two in step when either changes.
Evidence for how to teach: `docs/research/` (a review of the learning-science research;
read its two tables before adding or changing a way Mnemo teaches).

## Workspace

- `crates/mnemo-3d`: assembly spec, mesh builders, scene, picking, camera, glTF import,
  templates (engine; memory palace houses and objects), reusable parts library (`library.rs`).
- `crates/mnemo-app`: iced 0.14 app, wgpu renderer, sidebar (Files / Activity / You / Part),
  engine run panel, captions, sound, the engine editor (`editor.rs`), the memory palace view
  (`palace_view.rs`) and the chat's teaching animations (`animations.rs`).
- `crates/mnemo-core`: projects, chats, the activity log, the stored memory palace and its
  review reminders, explainer video storyboards (`video.rs`) and adaptive teaching
  (`teaching.rs`: approaches, the reply's `teaching` block, the learner profile; `quiz.rs`
  and `checks.rs`: quick checks and their reviews; `flash.rs`: memory cards, kept in the
  same review deck (the Cards panel and the card's faces are `mnemo-app`'s `cards.rs`);
  `diagnosis.rs`: the questions asked before a lesson; `feedback.rs`: teaching it back;
  `mastery.rs`: what the learner knows).
  `paper.rs`: research papers (Research first: a research agent writes a cited paper, a
  separate reviewer marks it, and only a passing one reaches the tutor; the requests are in
  `mnemo-app`'s `research.rs`). Test it only against the mock: real runs search the web on
  the user's key.
  `mnemo-llm`: Claude (Messages API over SSE), a local AI (`local.rs`: any OpenAI-compatible
  server such as Ollama or LM Studio; `Backend` is either one), Gemini's video model
  (Interactions API), and the per-provider API key store. `mnemo-brain`: stub.
  The AI team: `mnemo_core::team` (the specialists, reading the orchestrator's `route` and
  `check` answers, the note kept on a reply, `ai.json`), `mnemo_app::team` (the
  orchestrator's prompt, each specialist's brief, the background run) and `ai_ui.rs` (the
  **AI team** card). A reply goes back at most `MAX_REDOS` times: never add a path that
  checks or rewrites outside that loop. Test it only against the mock.
- The game layer (this repository is Mnemo Quest, a gamified copy of Mnemo): `mnemo_core::game`
  (XP, levels, streak, quests, badges, skill tree) and `mnemo-app`'s `quest_ui.rs` (the
  sidebar's **Quest** tab). XP is paid only for marked answers, cards and palace walks:
  never for reading, time spent or "I get it", and no leaderboards.
- Walking the memory palace on foot: `mnemo_3d::explore` (the walker and its camera) over
  `templates::palace_plan` (walls, doorways, stands), shown by `palace_view::Explore`. A
  question on foot is a one-stop walk. Keep the plan in step with `room_shapes`. Walking
  has to hold 60 frames a second: `Explore::pace` reads the frame rate and lowers
  `Viewer::scale` when it falls short, and the renderer redraws the shadow map and the
  part uniforms only when a part or the light moves. Time a walk with the `walk_bench`
  example before and after any change to the renderer or the palace's geometry.
- Palace furniture and toppers are Blender models: `scripts/blender/build_palace_items.py`
  (run with `pip install bpy`) reads the design sheet `palace_items.json` and writes one
  GLB a piece, at three levels of detail, plus `manifest.json` into
  `crates/mnemo-3d/assets/palace/`; `mnemo_3d::assets` builds them into the app and
  `Shape::Asset` places one. After changing a piece run the script again and commit its
  output. `Scene::from_spec_detailed` gives every part simpler versions, and the renderer
  picks one by the part's size on screen. Coverings and houses stay code-built: use the
  palace's own `sphere`, `torus`, `cyl` and `lathe` there, which spend segments by size.
- `crates/mnemo-voice`: local speech-to-text (Whisper through `whisper-rs`; needs cmake and a
  C++ compiler to build): the model list, the one-time model download, audio conversion and
  `transcribe`. Talking with Mnemo: `speech.rs` (speaking voices: Supertonic through
  sherpa-onnx, or the Mac's `say`), `listen.rs` (Silero voice activity detection, talking
  over the voice) and `sentences.rs` (a streaming reply as sentences to say). The microphone
  and the background work are `mnemo_app::voice`, the conversation is `mnemo_app::talk`; the
  composer's microphone and wave button and the **Voice input** card are `voice_ui.rs`.
  Never download a real model in a check: point `MNEMO_WHISPER_URL` and `MNEMO_VOICES_URL`
  at local servers and set `MNEMO_VOICE_MOCK` (see the `headless-app-verification` skill).
  Its build downloads sherpa-onnx's shared libraries from GitHub; where a proxy breaks that,
  curl the archive into a folder and set `SHERPA_ONNX_ARCHIVE_DIR`.
- Explainer videos: `video_jobs.rs` (background clips) and the video card in `chat.rs`.
  Test them only against `scripts/mock_claude.py` (see the `headless-app-verification`
  skill); real clips cost the user money, and nothing paid may start before the learner agrees to
  the price shown on the card. Describe the art style in words, never by a
  studio's name.
- Before finishing: `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings),
  `cargo test --workspace`.

## Skills: check them on every request

Project skills live in `.claude/skills/<name>/SKILL.md`. At the start of **every** request,
list `.claude/skills/` and read the `description` of each skill. If a request could fall
under a skill, even partly, read that whole `SKILL.md` and follow it before planning or
writing any code. A skill's rules are mandatory. When unsure whether one applies, read it.

Current skills:

- `3d-model-quality`: required for creating or changing any 3D model on any subject, its
  library parts or glTF assets, and for any change to the renderer, its shaders, the parts
  library or the assembly editor. Step-by-step process, with the engine as a worked example.
- `mechanism-simulation`: making any model move from one driver value (engine, gearbox,
  clock, pump, heart…), and the controls, captions, phase colours and sound that explain it.
- `chat-teaching-animations`: looping "how it works" animations in chat replies, on any
  subject.
- `adaptive-teaching`: adding or changing ways of explaining (song, story, abstract rule…),
  how confusion is spotted and the next approach chosen, the learner profile, the
  one-click quick checks and their spaced reviews, memory cards (front and back, with a
  hint from the memory palace), teaching it back (`feedback` blocks),
  what the learner knows (the You tab, grouped by subject), proof of learning (landed,
  then solid only on a later right answer from memory), hints, Rule one out, Sure / Guessing confidence
  and calibration, prerequisites (`builds_on`), fill-in-the-blank and put-in-order checks, Wrap up (free recall), Mixed practice
  (interleaving), Coming back (days with a review in the You tab), the "I get it" / "Teach it back" / "Explain it another way" controls,
  the Teach it back offer when an idea lands, the questions asked before a lesson (the
  Before we start card), and the composer's slash commands.
- `mnemo-ui-conventions`: palette, style helpers, layout rules and iced 0.14 pitfalls for
  any screen, panel, card or button.
- `headless-app-verification`: running and screenshotting the app headless before saying a
  visible change works (`scripts/headless.sh`).

The skills are generic; the demo engine appears in them only as a worked example.

When you work out a repeatable method for a new kind of task, offer to save it as a new
skill in that folder.

## Rendering snapshots

Render command (software Vulkan works headless):

```bash
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -q -p mnemo-app --example snapshot -- <out_dir>
```

Add `palace` (sample memory palace) or `object` (every palace object on a grid) after
`<out_dir>` to render those instead of the engine.

Chat animations, without a window or GPU:

```bash
cargo run -q -p mnemo-app --example animation_frames -- <out_dir> [frames] [name…]
```

## Running the app headless (Linux containers)

`source scripts/headless.sh`, then `mnemo_start`, `mnemo_ask`, `mnemo_shot`, `mnemo_frames`
(see the `headless-app-verification` skill). Underneath: run it under Xvfb with
`WINIT_UNIX_BACKEND=x11` and the same `VK_ICD_FILENAMES`. Give the window focus with
`xdotool windowfocus --sync <id>` before typing. Scrolling up (button 4) explodes the model;
scrolling down (button 5) pulls it back together.

## Git

- The remote `arnaldinhobjj/mnemo` uses SHA-256 objects, so clone it rather than adding
  it as a remote to a SHA-1 repository.
- Push only when asked.
