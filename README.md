# Mnemo Quest

A gamified copy of [Mnemo](https://github.com/arnaldinhobjj/mnemo), the native macOS AI
tutor in Rust. Full design: [PLAN.md](PLAN.md).

## The game layer

The sidebar's **Quest** tab turns the learning Mnemo already tracks into a game. It rewards
remembering, never time spent or clicks:

- **XP and levels.** Points come only from marked answers: 10 for a quick check right in
  its lesson, 20 from memory, 30 a day or more later without help (the same bar as proof of
  learning), a little for trying from memory and missing, and nothing for reading or
  pressing **I get it**. Explaining an idea back, recalling it at a wrap-up, reviewing
  memory cards and walking the palace earn XP too. An idea landing (+15), turning solid
  (+50) or mastered (+150) pays once. Levels take 100, 300, 600, 1000… XP.
- **Streak with freeze days.** Any day with practice counts. Every 7 days in a row banks a
  freeze day (at most 2) that covers a missed day. Days end at your local midnight.
- **Three quests a day** (+20 XP each): answer 3 questions from memory, explain an idea in
  your own words, and make an idea solid (or land a new one when none is ready).
- **Skill tree.** Each subject's ideas in tiers, on top of the ideas they build on; an
  idea not landed yet whose foundation hasn't landed either shows a lock.
- **Badges** for learning milestones (first right answer, first solid idea, three solid
  teach-backs, a week's streak…), and **Recent XP** with the reason for each award.

- **Explore the memory palace on foot.** Press **Explore on foot** under the palace to
  walk through your houses in first person: W A S D or the arrow keys walk, dragging
  looks around, Page Up and Page Down take the stairs, Esc leaves. Walls stop you,
  doorways let you through. Titles stay hidden: walk up to an object and press **E** (or
  click it) to be asked what it stands for, then see the lesson and mark yourself, just
  as on a guided walk. Each object recalled is scheduled for its next review, earns XP
  and counts towards the "from memory" quest. The frame rate of the last stretch walked
  shows next to **Leave**; if it falls under 60 the moving view is drawn with less
  detail until it holds, and it is sharp again whenever you stand still.
- **Palace objects made in Blender.** The furniture and the things on top of it are
  Blender models (`scripts/blender/palace_items.blend`, built by
  `scripts/blender/build_palace_items.py`), each exported at three levels of detail: the
  full one up close, simpler ones across a room or a garden.

There is no leaderboard and nothing to buy: the research review in `docs/research` found
that points as the main driver and comparison with others can lower interest. The ledger
is `~/Mnemo/Learner/game.json`; on first run it is worked out from the learning already
stored. Rules: `mnemo_core::game`; the tab: `mnemo-app`'s `quest_ui.rs`.

## Status: Milestone 0 spike (3D explorer)

| Crate | State |
|---|---|
| `mnemo-3d` | Assembly spec + validation, shape builders (lathe, extrude, tubes, gears…), staged explode, ray picking, orbit camera, glTF/GLB import, motion (crank-driven parts: slider-crank pistons and rods, cam-timed valves, gear ratios, combustion glow) and a detailed 65-part DOHC inline-four engine template built from real dimensions, the memory palace builder (houses per topic, objects from a furniture × covering × topper catalogue), and the reusable parts library the editor uses. 51 unit tests. |
| `mnemo-app` | `iced` window in a paper-and-ink theme after Garcy Studio's site (an Awwwards Site of the Day): off-white paper, black outlines with hard shadows, one acid-yellow highlight and a heavy display face for headings. It opens on the **chat**, filling the window next to the **Activity** panel; every conversation is saved, and the **Chats** button lists past ones to search, reopen, rename or delete. Hover any of your messages and press **Edit** to change it and ask again from there. The **3D** button opens the 3D workspace beside the chat. The chat has streamed Markdown replies with inline **teaching animations** such as the four-stroke cycle, a cam opening a valve and the firing order, depth and model pickers, stop, new chat. Replies come from **Claude** once you press **Connect Claude** under the message box and paste an Anthropic API key (kept in the macOS Keychain); they teach at the chosen depth, use the 3D model and the selected part as context, show animations where they help, and end lessons with a **memory palace** and a check question. Teaching **adapts**: when you're lost, Mnemo explains the same idea a different way (an analogy, a picture, steps, examples, a story, an original **song**, the abstract rule, something hands-on, guiding questions, a contrast, or back to basics), never repeating a way that didn't work, and remembers which ways work for you across chats (`~/Mnemo/Learner`), and for each idea which way finally made it click, so going back over it starts from what worked (the You tab shows it: "Landed as a song", and **Explain it another way** offers it first, marked "worked before"). Each reply shows how it explained ("Explained as a song"), and under the latest one **I get it** and **Explain it another way** let you steer. Lessons end with a **quick check** you answer with one click: you see straight away whether you were right and why, and a wrong pick tells Mnemo exactly which misunderstanding to fix next. Before answering you can say whether you're **Sure** or **Guessing**: a confident mistake gets the misunderstanding named head-on, and a lucky guess isn't counted as knowing it. Stuck? **Rule one out** strikes off a wrong option and tells you why it's wrong, so you can still work out the answer yourself. Reviews ask how sure you are too, and the You tab shows **how well you judge** what you know: how often you're right when sure and when guessing, with a tip once there's a pattern. Mnemo also keeps track of which ideas **build on** which: when you're stuck, it checks the earlier idea that hasn't settled yet, and **pick up where you left off** offers those foundations first. When you've covered a few ideas, **Wrap up** tests you on all of them from memory before you stop, and shows what you recalled solidly and what to look at again. Once you get a quick check right, the next one may be **fill in the blank**: you type the missing word from memory, with small typos forgiven, and it comes back in your reviews to be typed again. For a process, **Put in order** has you tap the shuffled steps into order; each step is marked, and Mnemo explains the two you swapped. On a new chat, **Mixed practice** mixes quick checks on ideas from earlier lessons without saying which idea each is about, so you learn to tell them apart; it picks ideas that are easy to mix up (the same subject, or one building on another) when there are some. Those checks **come back** a day, then 3, 7, 14… days later (a missed one is asked again at the end of the same review until it is right once, then comes back the next day; in an hour if the review is closed first): the empty chat shows how many are due and reviews them one by one (a worked solution with one step left out, **Complete the solution**, comes back the same way). Each new check is answered again by Claude without its key, and one it answers differently is kept out of reviews, as is any the learner marks with **Report a mistake** (a question already answered right comes back as a new question on the same idea, when the lesson wrote one), with the options shuffled (blanks typed again) and, after a miss, **Ask Mnemo about it** or **Open the lesson** (kept in `~/Mnemo/Learner/checks.json`; reviews need no AI). **Before we start**: when a chat opens with a lesson at Working depth or deeper on a subject that is new to you, Mnemo first asks one or two one-click questions (with **I don't know yet** and **Skip**), marks them at once and pitches the lesson to your answers: from the basics, only the gaps, or straight to the harder parts. **Teach it back** under a reply asks you to explain the idea in your own words, as if to a friend: Mnemo answers with a card showing what you got right, what's missing and what's mixed up, then fixes the most important gap. The sidebar's **You** tab opens with **Coming back**: the last 7 days, filled on each day you reviewed from memory (not lessons read), aiming for 3 days a week, the rhythm that makes ideas last. Below it, it shows **what you know**: every idea Mnemo has taught you, as *learning*, *shaky*, *landed*, *solid* or *mastered*, judged by your quick checks and explanations. An idea that makes sense in its lesson has only **landed**, because feeling that you understand is not yet proof that you learnt it: it becomes *solid* when you get it right without help a day or more later (in a review, in mixed practice, or by answering a refresher from memory), and *mastered* after three such days plus explaining it back (a solid one you haven't seen in three weeks is marked as due a refresher), and **how you learn best**: which ways of explaining have worked for you. Mnemo uses both to build on what you know and to check shaky ideas before relying on them. The empty chat offers to **pick up where you left off**: up to three ideas that are shaky, landed and ready to **lock in**, fading or unfinished, each a click away from a refresher that starts by asking you to recall it before anything is explained again. Turn on **Research first** by the depth picker (or type `/research`) before the first question of a chat, and Mnemo researches before it teaches: a research agent searches the web and writes a short paper with numbered sources, a separate reviewer marks it for accuracy, sources and clarity and sends it back with notes until it passes (at most two rewrites), and the lesson is then taught from that paper, with the source numbers in the text; the app itself refuses any source the search did not return. The paper sits above the lesson (**Read**) and is kept in `~/Mnemo/Papers`; one that never passes is not taught from. It uses web searches and several long requests on your Claude key. Type **/** in the message box for **slash commands**: `/hint`, `/another`, `/teach`, `/quiz`, `/blank`, `/order`, `/wrap`, `/review`, `/practice`, `/research`, `/new`, or a way of explaining by name (`/song`, `/story`, `/picture`…); arrows pick, Enter runs, and one that can't run yet says why. Stuck on a question? **Hint** gives a small nudge rather than the answer, **Another hint** a narrower one, and **Show me** first asks for your best try, however rough (or **I can't start**), then the worked answer step by step against it, followed by a similar question to try yourself. Lessons in school subjects (Maths, the sciences, History, Geography and the rest; not English) also get a short **explainer video** in a flat, colourful vector style: press **Connect** in the video card and paste a Gemini API key (the clips are made by Gemini Omni 1.2 Flash); the clips are made in the background, saved in `~/Mnemo/Videos`, joined into one video (needs `ffmpeg`, e.g. `brew install ffmpeg`) and play right in the card with **Play video** (pause, seek, full window, keyboard: Space, ← →, F, Esc, or open in your own player; **Cancel** stops a video while it is being made; if Gemini is busy, Mnemo waits and tries again by itself; **Video AI** can set a monthly limit, and videos that would pass it aren't made, and can turn the spoken narration off for music-only clips; every scene shares one recurring character and palette, and with ffmpeg the first scene is made first and shown to Gemini as a reference for the rest). Video files in a project play in their tab too. Each clip costs money on your Gemini account (up to 3 × 8 s per lesson, about $0.07 a second by news reports in December 2026): the card shows the estimate, nothing is made until you press **Make video** the first time, and **Video AI** shows this month's estimated total. Without a key, replies are placeholders. The **Palace** button (or the **Memory palace** tab) shows your **3D memory palace**: one crazy house per topic (candy cottage, mushroom, teapot, wizard tower) with one strange object per idea Claude taught you, such as *a bed covered in chocolate with a radio on top* for radio waves. Hover an object for its title; click it for the lesson, and **Edit** there to change its words, object, lesson or house (the pencil on a house card renames it or picks its style). Houses grow a room per four ideas and a floor per four rooms; scroll to lift the roofs off; click a house to go closer. Press **Walk & recall** on a house to be quizzed object by object: the camera glides from object to object, asks what it stands for, shows the answer and lesson (if you typed an answer and Claude is connected, Claude marks it: *Remembered*, *Half* or *Missed* with one sentence on what you got, and that grade becomes the highlighted button; one small, cheap Haiku request per typed answer, and you still choose the grade), and keeps your score per object (with **Walk the missed ones** at the end). Reviews are **spaced**: each object you remember comes back later (1, 3, 7, 14… days), one you only half remember comes back after the same wait again, each one you miss comes back at once, and **Review N due** walks just the due ones across every house. A badge on the **Palace** button and the **Memory palace** tab shows how many are due, and while Mnemo is in the background a notification reminds you (about once a day; the bell in the palace turns it off). Ideas arrive from Claude's replies and are kept in `~/Mnemo/Palace`. In the 3D workspace, a `wgpu` viewer (PBR, shadows, MSAA, outlines): drag = orbit, scroll = explode, Cmd/Ctrl+scroll = zoom, click a part for its own side chat (no AI attached yet). Under it, **run the engine**: Run/Pause, engine speed, throttle, slow motion, a cutaway that slices the block and head open, pistons coloured by stroke, combustion glow, approximate torque and power, **captions** that follow a chosen cylinder through each stroke and outline the part involved, and a synthesised **engine sound** (real pitch, or one pop per firing in slow motion). The **Open editor** button under the view opens an **Engine editor** tab (hidden until then, closable) that builds engines from a reusable **parts library** (every part of the demo engine plus your own saved parts): add parts in place, move, turn, resize, re-colour, repeat them per cylinder, save designs, and open them in the explorer to explode and run. Right sidebar with **Files** (all projects as a filterable tree; click a file to open it in a tab, with syntax highlighting for text) and **Activity** (project, a breakdown of steps by kind, expandable step lists and the files Mnemo wrote). |
| `mnemo-core` | Projects (folder per topic, file tree, path containment), saved chats, the activity log, the stored memory palace (with recall results and the spaced-repetition schedule), review reminders, video storyboards (subjects, style, settings) and adaptive teaching (approaches, the learner profile, quick checks and their reviews, memory cards with palace hints, teach-back feedback). |
| `mnemo-llm` | Claude through Anthropic's Messages API (streamed over SSE), Gemini's video model (Omni Flash, through the Interactions API), and where each provider's API key is kept (macOS Keychain). |
| `mnemo-brain` | Stub with the first real types only. |
| `mnemo-voice` | Voice input on this computer: Whisper (whisper.cpp) speech-to-text, its one-time model download, audio conversion. |

## Run

```bash
cargo run -p mnemo-app                 # demo engine
cargo run -p mnemo-app -- model.glb    # your own glTF/GLB (one node per part works best)
cargo run -p mnemo-app -- --project ~/Mnemo/Projects/"How engines work"
cargo run -p mnemo-app -- --projects-dir /some/folder   # where new projects go (default ~/Mnemo/Projects)
cargo test --workspace
```

**Real answers:** press **Connect Claude** under the message box and paste an Anthropic API
key (create one at console.anthropic.com, under API keys). Or set `ANTHROPIC_API_KEY` before
starting the app. Pick Opus, Sonnet or Haiku 5.5 in the composer; the depth picker also sets
how hard Claude thinks. Each reply uses your API account.

On Linux, building needs the ALSA headers for audio (`sudo apt-get install libasound2-dev`).
To hear the engine sound without the app: `cargo run -p mnemo-app --example engine_sound -- engine.wav`.

Headless render check (writes PNGs, works with software Vulkan such as Mesa lavapipe):

```bash
cargo run -p mnemo-app --example snapshot -- out/
cargo run -p mnemo-app --example snapshot -- out/ palace   # the sample memory palace
cargo run -p mnemo-app --example snapshot -- out/ object   # every palace object on a grid
```

## For AI coding assistants

Start with [AGENTS.md](AGENTS.md): the written methods in `.claude/skills/` (3D models of any subject, making them move, chat animations, UI conventions, checking the app headless), the tools that render and screenshot results without a screen, and the checks to run before finishing.

## Not built yet

See [TODO.md](TODO.md). In short: more LLM providers (Claude and local models through Ollama or LM Studio are connected; OpenAI is next), the Brain, palace editing, first-person walks and review reminders, voice, video, Blender bridge, hand tracking.
Not yet run on macOS/Metal; everything so far was verified on Linux with software Vulkan.
