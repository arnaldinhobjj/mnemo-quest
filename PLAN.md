# Mnemo — Project Plan

A native macOS AI tutor, written in Rust. It teaches any concept at a depth you choose, using the model(s) you choose, through a memory-palace method. It keeps a living map of what you know ("the Brain") and updates it automatically as you learn and forget.

Name: **Mnemo**, pronounced "me-ne-mo" (also the voice wake word).

---

## 1. Product summary

| Pillar | What it means |
|---|---|
| **Chat-first** | The app is a chatbot at heart. Type a question or "teach me X" and get a streamed answer. |
| **Conversation mode** | Hands-free voice mode: you speak, it replies in speech, you can interrupt it. Visuals still appear on screen. |
| **Depth control** | Per lesson, the user picks a depth: Glance, Overview, Working, Deep, or Mastery. |
| **Multi-model** | Connect many providers at once (cloud and local). Pick a model per lesson, or assign models to roles. |
| **Memory palace teaching** | Every lesson is delivered as a journey through rooms and loci, with a vivid mnemonic image at each stop. |
| **The Brain** | Persistent knowledge graph of concepts and mastery. Auto-updates on learning and forgetting. |
| **Voice activation** | Say "Mnemo" (pronounced "me-ne-mo") to wake it, or leave always-on mode running. It keeps listening, in a lightweight state, until the user says "stop listening", "Mnemo shutdown" or "Mnemo end". It keeps only the last 5 seconds of audio and turns on only when it recognizes the user's voice speaking to it. |
| **Rich visuals + video** | Diagrams, generated images, animated scenes, and short explainer videos. |
| **3D explorer** | The AI builds interactive 3D models (e.g. an engine). Scroll to pull it apart, click a part to open an isolated side chat about it. Optional camera-based hand control. |
| **Built on crates** | Third-party Rust dependencies do the heavy lifting (rendering, STT, FSRS, CSG, etc.). See §2.2. |

Decisions made: pure-Rust UI, direct download (no App Store), offline mode is a nice-to-have (user supplies their own local AI), and "mods" means third-party Rust dependencies, not an in-app plug-in system.

---

## 2. Key decisions

### 2.1 UI stack (decided: pure Rust)

| Option | Pros | Cons |
|---|---|---|
| **A. Pure Rust: `iced` or `Slint` + custom `wgpu` palace view** (recommended) | Single language, best performance and memory use, native feel, GPU-rendered palace scene | Markdown, math and rich-text rendering is more work. Smaller widget ecosystem. |
| B. Tauri 2: Rust core + web UI | Markdown, KaTeX, Mermaid and `<video>` come free. Fastest to a polished UI. | Frontend is TypeScript. Heavier. Weaker fit for "in Rust". |
| C. `egui`/`eframe` | Fastest pure-Rust prototyping | Looks non-native. Poor accessibility and text editing. |

Decision: **A, pure Rust.** `iced` is the lead candidate because its custom `shader` widget lets us draw our own `wgpu` content (palace scene and 3D explorer) inside the normal UI. Slint is the fallback. Milestone 0 confirms the choice. Core crates stay UI-agnostic.

### 2.2 Other fixed choices

- **Platform**: macOS 13+, Apple Silicon first, universal binary later.
- **Async runtime**: `tokio`. HTTP: `reqwest` with SSE streaming.
- **Storage**: SQLite (`rusqlite`) as the single local source of truth. Vectors via `sqlite-vec`. Local-first, no account, no server.
- **Secrets**: API keys in macOS Keychain (`security-framework`), never in the DB or config files.
- **Spaced repetition**: FSRS (`fsrs` crate) for forgetting curves.
- **Distribution**: direct download, signed and notarized `.dmg`, Sparkle-style auto-update. No App Store sandbox, so we can bundle `ffmpeg` and talk to local AI servers freely.
- **Extensibility**: no runtime plug-in system. Everything ships compiled in.

**Dependencies we plan to use** (this is what "mods" means here; versions pinned, audited with `cargo deny`):

| Area | Crates |
|---|---|
| UI / GPU | `iced`, `wgpu`, `winit`, `cosmic-text`, `pulldown-cmark`, `resvg`, `tiny-skia`, `lyon` |
| 3D | `rmcp` (MCP client for Blender and other tool servers), `glam`, `gltf`, `csgrs` (CSG), `parry3d` (picking/BVH), `meshopt`, `schemars` |
| AI / network | `tokio`, `reqwest`, `serde`, `eventsource-stream`, optional `llama-cpp-2` / `mistralrs` for embedded local models |
| Camera / hands | `objc2-av-foundation`, `objc2-vision` (or `nokhwa`), `ort` fallback, `one-euro-filter` style smoothing (own implementation) |
| Voice | `cpal`, `ringbuf` (5 s rolling buffer), `whisper-rs`, `ort` (Silero VAD, speaker-embedding model), `rustpotter` or openWakeWord model for the wake word, AVFoundation + `SMAppService` bindings (`objc2`) |
| Brain | `rusqlite`, `sqlite-vec`, `fsrs`, `petgraph` |
| macOS | `security-framework` (Keychain), `objc2`, `cargo-packager` |
| Quality | `proptest`, `wiremock`, `insta`, `cargo-deny` |

---

## 3. Architecture

```
┌──────────────────────────── mnemo-app (UI shell) ────────────────────────────┐
│  Chat view │ Conversation view │ Palace view │ Brain view │ Settings         │
└──────────────┬───────────────────────────────────────────────────────────────┘
               │ commands / event stream (channels)
┌──────────────▼───────────────────────────────────────────────────────────────┐
│ mnemo-core  (orchestrator: sessions, lesson engine, event bus)                │
└─┬──────────┬───────────┬───────────┬────────────┬─────────────┬──────────────┘
  │          │           │           │            │             │
llm-hub    tutor      palace       brain       media         voice          3d
(providers (lessons,  (journey,    (graph,     (diagrams,    (VAD, STT,     (assembly specs,
 + router)  quizzes)   loci)        SRS, diff)  images,       TTS, barge-in)  glTF, explode,
                                                video)                       picking, part chat)
```

### Workspace layout

```
mnemo/
  Cargo.toml                (workspace)
  crates/
    mnemo-core/             orchestrator, session state, event bus, config
    mnemo-llm/              Provider trait, adapters, router, streaming, retries
    mnemo-tutor/            Lesson Spec, depth levels, planner, quiz + feedback
    mnemo-palace/           palace model, locus assignment, mnemonic generation
    mnemo-brain/            concept graph, mastery, FSRS, change detection
    mnemo-media/            diagram renderer, image gen, video pipeline
    mnemo-voice/            audio I/O, VAD, STT, TTS, turn-taking
    mnemo-3d/               assembly spec, mesh builders, wgpu viewer, picking, part chat
    mnemo-store/            SQLite schema, migrations, vector index
    mnemo-app/              UI shell (macOS binary)
  assets/                   bundled part templates, sample models, fonts, icons
  docs/
```

---

## 4. Multi-model layer (`mnemo-llm`)

```rust
trait Provider {
    fn id(&self) -> ProviderId;
    fn models(&self) -> Vec<ModelInfo>;               // capabilities: vision, tools, json, ctx, price
    async fn stream(&self, req: ChatRequest) -> Result<TokenStream>;
    async fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>>; // optional
}
```

- **Adapters (built-in)**: Anthropic, OpenAI, Google Gemini, any OpenAI-compatible endpoint (covers OpenRouter, Groq, LM Studio, vLLM), and Ollama / `llama.cpp` for fully local use.
- **Capability metadata** per model: context window, vision, structured output, tool use, cost per token. The UI only offers models that can do the job.
- **Role routing**: the user can assign a model per role, or use one model for everything.
  - `Tutor` (explains, converses)
  - `Planner` (builds lesson and palace plans, structured JSON)
  - `Examiner` (writes and grades quizzes)
  - `Extractor` (turns a conversation into Brain updates)
  - `Illustrator` (writes image and video prompts)
- **Per-lesson override**: a model picker next to the depth picker in the composer.
- **Optional "council" mode** (later): a second model critiques the first model's lesson for errors before delivery.
- **Reliability**: retries with backoff, fallback chain, per-provider rate limiting, token and cost accounting shown to the user.
- **Structured outputs** are validated with `serde` + JSON Schema. Invalid output triggers one automatic repair attempt.

---

## 5. Teaching engine (`mnemo-tutor`)

### 5.1 Depth levels

| Level | Goal | Typical output |
|---|---|---|
| 1. Glance | "What is it?" | ~2 loci, 1 diagram, ~1 min |
| 2. Overview | Core idea and why it matters | ~4–6 loci, analogy, mini-quiz |
| 3. Working | Can apply it | ~8–12 loci, worked examples, exercises |
| 4. Deep | Understand internals and edge cases | Multi-room palace, prerequisites pulled in, proofs/derivations |
| 5. Mastery | Can teach it and connect it to other fields | Multi-session curriculum, spaced reviews, cross-links |

The depth level sets: number of loci, prerequisite expansion, token budget, quiz difficulty and the mastery bar required before the Brain marks the concept "learned".

### 5.2 Lesson pipeline

1. **Intake**: parse the request, check the Brain for existing knowledge and prerequisites.
2. **Plan**: Planner model produces a `LessonSpec` (JSON): objectives, ordered atoms (small units of knowledge), prerequisites, examples, pitfalls.
3. **Palace mapping**: `mnemo-palace` assigns each atom to a locus (§6).
4. **Delivery**: a guided walk through the palace, one locus at a time, streamed in chat or voice.
5. **Active recall**: quiz at the end of each room and at the end of the lesson. Retrieval, not exposure, is what counts as learning.
6. **Brain update**: Extractor + quiz results produce a Brain diff (§7).

The tutor adapts mid-lesson. If the user fails a check, it re-explains with a different mnemonic or analogy.

**Built (adaptive teaching):** teaching isn't done until the learner understands. Claude
judges every learner message (lost, partly, understood) and, when they are lost, explains
the same idea with a different *kind* of approach: analogy, picture (animation, 3D model or
text diagram), steps, worked examples, story, an original song (verses and a chorus that
holds the key fact, to a beat or a public-domain tune), the abstract rule or pattern,
hands-on, guiding questions, contrast with what it's often confused with, or back to the
basics it rests on. It never repeats an approach that failed on that concept, and after two
misses checks prerequisites or lets the learner choose. Each reply ends with a hidden
```` ```teaching ```` block (concept, approach, learner signal); the app derives each
approach's outcome from the next reply's signal, keeps a tally per approach across chats
(`~/Mnemo/Learner/learner.json`) and sends both back in the request context, so the next
lesson starts with what works for this learner. Under the latest reply the learner can say
**I get it** or pick **Explain it another way** (untried approaches, best-suited first).

**Built (quick checks):** most lessons end with a one-click check (a ```` ```quiz ````
block): a question that asks to predict, apply or explain why, 3 or 4 options whose wrong
ones are real misconceptions, and one sentence per option. A pick is marked at once and
sent as "My answer: “…”"; the context tells Claude whether it was right and which
misconception it shows, so the next reply fixes exactly that, the adaptive way. Open
"explain it back" questions alternate with them, since producing an idea teaches more than
recognising it.

**Built (attempt after watching):** an animation or video with no check after it offers
**Try a question on it**; storyboards leave out decoration and point at the part that
matters.

**Built (content first):** the way of explaining is chosen by what the idea is (process,
structure, concept, procedure); what has landed for this learner only breaks ties, and the
You tab shows it as **What has worked so far**, a record rather than a style.

**Built (checking the checks):** a new quick check is answered again by Claude without
its key before reviews ask it; a disagreement, or the learner's **Report a mistake**, takes
it out of reviews and says so in Activity.

**Built (lesson shape):** longer lessons come in small steps that each end with a "why"
or "what next" question, and procedures fade from a worked example to **Complete the
solution** (a ```` ```complete ```` block: the steps with one left out) to a whole problem.

**Built (spaced quick checks):** every quick check answered in a lesson is kept with its
lesson and asked again on the palace's review ladder (a miss comes back at the end of the same review until it
is right once and then the next day, or an hour later when the review is closed first; a
right answer after 1, 3, 7, 14… days). A multiple-choice check can carry up to two other
versions written with the lesson; once the question has gone right the review asks one of
those, so the answer shows the idea and not a remembered question. The empty chat invites a short review of what is
due; options are shuffled so position can't be remembered, and a miss offers to ask
Mnemo about it or reopen the lesson. Reviews cost nothing: the card keeps its answer and
every option's why. Mid-conversation, the Chats button counts the checks due and Past
chats offers the same review; the review reminder counts them with the palace's objects,
and a review left part-way is logged in Activity with how far it got. Checks and
reviews can be answered from the keyboard: digits (letters when nothing has focus) pick,
Enter moves on, Esc closes a review. Typing "/" in the message box lists **slash
commands** for everything under a reply and on the empty chat (`/hint`, `/teach`, `/quiz`,
`/wrap`, `/review`, `/song`…), so a learner who knows what they want never has to find
its button; ones that can't run now say why.

**Built (teach it back):** the Feynman technique. Under a reply, **Teach it back** asks the
learner to explain the idea in their own words, as if to a friend. Producing an explanation
shows gaps that recognising the right option hides. Claude replies with feedback (what they
got right, what is missing, what is mixed up, and a level: solid, getting there, not yet),
judging the idea rather than the wording, then fixes only the most important gap with an
approach that hasn't failed yet. The level feeds the same learner profile as every other
reply. When an idea has just landed (a right answer, "I get it"), a card under the reply
offers it straight away, since that is when explaining it back does the most good; it
stays away once the idea has been taught back in that chat or solidly before, and × hides it.

**Built (what you know):** a record of each concept across chats, built only from
evidence (how each explanation was taken, quick checks, reviews, teach-backs), with a
status: learning, shaky, landed, solid or mastered.
The learner sees it in the sidebar's **You** tab next to which ways of explaining work for
them, and Claude gets the recent concepts by status in each request, so lessons build on
what is solid and check what is shaky, fading or not yet proven before relying on it.

**Built (proof of learning):** understanding in the lesson is not counted as learning.
An idea that goes right in its lesson has *landed*; it becomes *solid* only when it is
answered right, without a hint or a guess, a day or more after it was last in front of
the learner (a spaced review, mixed practice, or a refresher answered from memory), and
*mastered* after three such days in a row plus a solid teach-back. The app tracks when an
idea was last on screen, so an answer under its own explanation never counts. People
misjudge their own learning, and a delayed test taken without help is the only proof the
evidence review found ([`docs/research`](docs/research/science-of-effective-teaching-and-learning.md)).

**Built (pick up where you left off):** the empty chat offers up to three ideas to go
back to: shaky first, then landed ones ready to be proven (**Lock in**), then fading,
then unfinished, never one seen in the last 12 hours.
A refresher starts with a recall question, not an explanation, because retrieving an idea
strengthens it more than reading it again; Claude then fills only the gaps.

**Built (hints):** a ladder for the question a reply ends with: a nudge, a narrower nudge,
then the worked answer with a similar question to try. Hints never give the answer, so
the learner still does the last step; struggling a little first makes it stick, and the
ladder keeps that struggle from turning into giving up. **Show me** first asks for the
learner's best try, however rough, and shows the steps against it straight after (with
**I can't start** as the way out): making an attempt before seeing the answer helps when
the answer follows promptly, and open access to answers left students 17% behind once it
was taken away.

**Built (confidence):** before picking an answer in a quick check the learner can say
**Sure** or **Guessing**. Saying it makes them notice what they actually know. A confident
wrong answer is the most useful mistake to correct (the hypercorrection effect: confident
errors that are corrected are remembered best), so Claude names that misconception
directly; a right guess counts for nothing towards "solid" and is checked again soon.

**Built (rule one out):** a stuck learner can strike a wrong option off an open quick
check and read why it is wrong, then still choose. The hint teaches by elimination rather
than giving the answer away, and a right answer after it counts for less, like a guess.

**Built (hints on recall checks):** a fill-in-the-blank can show its first letter and
length, and an ordering check can place its first step. Both keep the learner producing
the rest (a cue, not the answer), so a stuck learner still gets a retrieval try instead
of giving up. A right answer after a hint is half evidence: it does not move the idea
towards solid, and in reviews the check keeps its gap instead of stepping up, so it comes
back to be done without help.

**Built (I don't know yet):** every quick check can be answered "I don't know yet". An
honest gap tells Claude more than a guess: the idea is taught again as new, a different
way, instead of correcting a misconception the learner never held, and a lucky guess no
longer passes for knowledge. The check comes back soon, like a miss.

**Built (mixed reviews):** a review of due checks takes the most overdue ones, then mixes
their ideas so two checks on the same idea are never back to back while another is left.
Answering one right after a check on the same idea is recall from what was just seen;
interleaving makes each answer come from memory and trains telling similar ideas apart.

**Built (an idea's history):** each idea in the You tab opens a short timeline of what
happened with it: which explanations landed, every check and how it went, teach-backs and
wrap-ups. Seeing progress over time (a shaky start, a hinted answer, then unaided ones)
shows the learner that struggle turns into knowing, and shows which way of explaining
finally worked for them.

**Built (ideas by subject):** Claude names the subject of each idea it teaches, and once a
learner has studied more than one, the You tab groups what they know by subject, each
with how much of it is solid and a bar of its ideas' statuses. Seeing "Biology: 1 of 4
solid" next to "Engineering: 5 of 6" shows where to spend the next study session, and
lets a growing list of ideas stay readable.

**Built (coming back):** the You tab opens with the last week, one square per day,
filled on days the learner reviewed from memory, and a line aiming for three days a week.
Coming back is what limits learning with a tutor: students used one in only 17% of the
sessions where they made a mistake, and tutoring works best at three or more sessions a
week. It counts days with a review, not lessons read, because practice from memory is
what makes ideas last.

**Built (calibration):** reviews ask how sure the learner is too, and the You tab shows
how often they are right when sure and when guessing, with one piece of advice. Knowing
what you don't know is a skill of its own: a learner who is often confidently wrong is
told to justify answers before picking, and one whose guesses are usually right is told
they know more than they think. Claude gets the same summary.

**Built (prerequisites):** Claude names the ideas a new one builds on, and Mnemo keeps the
links. When the learner is stuck, the cause is often an earlier idea that never settled,
so Claude is told which foundations are weak and checks the weakest first; the pick-up
card offers a shaky foundation before the ideas resting on it.

**Built (wrap up):** before stopping, the learner can ask to be tested on every idea the
chat covered. They write what they remember of each without looking back (free recall,
one of the strongest ways to make learning last), and Claude grades each idea on a card
and fixes the biggest gap; the grades count as evidence of what they know.

**Built (fill in the blank):** once an idea's multiple-choice check has gone right, the next
check asks the learner to type the missing word from memory. Recalling an answer builds a
stronger memory than recognising it among options. The app grades the answer kindly but
honestly (small typos and other ways of writing a number count), and "I don't know yet" is
an honest answer that gets the idea taught as new rather than corrected as a mistake.
**Built (what worked on each idea):** besides which ways of explaining work for the
learner in general, Mnemo remembers which way made each idea land and which didn't. When
the learner comes back to an idea, in a refresher or a later chat, Claude is told to use
the kind of way that worked for that idea and to avoid the ones that didn't. The You tab
shows "Landed as a song" under the idea, and **Explain it another way** lists that way first, marked "worked before", with the ways that didn't land on it last.

**Built (put in order):** for a process or a chain of cause and effect, a quick check can
ask the learner to tap shuffled steps into order. It tests how the parts of an idea
connect, which single facts can't. Each step is marked in or out of place, and Claude is
told which two were swapped so it can explain why the earlier one must come first.
Ordering checks come back in the reviews, freshly shuffled.

Blanks come back in the spaced reviews like the multiple-choice checks, typed again each
time, so a review asks for recall, not just recognition.

**Built (mixed practice):** the empty chat offers a short practice mixing ideas from
different earlier lessons, one quick check at a time, without saying which idea each
question is about. Mixing topics (interleaving) makes the learner work out which idea
applies, which is what real problems ask of them and makes learning last longer than
practising one topic at a time. It helps most when the ideas are easy to confuse, so the
practice picks ideas from the same subject, or linked by what they build on, when there
are some, and then asks questions whose wrong options are the other ideas.

**Built (diagnose before teaching):** when a chat opens with a lesson at Working depth or
deeper on a subject the learner has no ideas recorded for, Mnemo first asks one or two
one-click questions on a **Before we start** card (each with **I don't know yet**, and a
**Skip**). The answers are marked at once and the lesson is pitched to them: from the
basics with full guidance, only the gaps (a wrong belief is named and corrected), or
straight to the harder parts with less guidance. What a learner already knows decides
which way of teaching works, and a question shows it where a self-rating does not; when
the level is unknown, Mnemo explains first, because too much help costs a beginner less
than too little. These answers are not evidence of learning and never enter the reviews.

---

## 6. Memory palace (`mnemo-palace`)

**Model**: `Palace → Wing (domain) → Room (lesson/topic) → Locus (one atom)`.

- Each locus has: a fixed spatial anchor, the concept atom, a **vivid mnemonic image** (bizarre, multisensory, emotional, because those stick) and a short caption.
- Loci are ordered along a **journey** so recall can be walked in sequence.
- **Palace styles**: generated fictional spaces (default), a user-described real place ("my childhood house"), or themed (library, city, spaceship).
- **Linking to the Brain**: each Brain domain maps to a wing. Concepts added later get new loci in the right wing. The palace grows with the user's knowledge.
- **Recall mode**: "Walk the palace." The user is dropped at the entrance and asked what is at the next locus. Misses feed back to the Brain.
- **Rendering**: a 2.5D top-down map plus a first-person "locus card" (image, caption, key fact). A full 3D walkthrough is a stretch goal (wgpu scene).
- **Built (first version, 3D):** the **Memory palace** tab in the workspace (or the chat's
  Palace button) shows one odd house per topic (candy cottage, mushroom house, teapot house,
  wizard tower, cycling for new topics) as an open-fronted doll's house. Every idea is one
  object made of three picks from a fixed catalogue: furniture (bed, sofa, piano, fridge…),
  what covers it (chocolate, honey, snow, slime, gold…) and what sits on top (radio, rubber
  duck, trumpet, rocket…), e.g. "a bed covered in chocolate with a radio on top" for *radio
  waves*. Hovering an object shows its title; clicking opens its lesson (Markdown) with
  "Quiz me on this" and Remove. A house holds four objects per room and four rooms per
  floor, then gains a floor; scrolling lifts the roofs and upper floors off. Claude adds
  items by writing a ```` ```palace ```` JSON block after its Memory palace section (topic,
  title, image, the three picks, the lesson); the chat shows it as a card linking to each
  lesson. Stored in `~/Mnemo/Palace/palace.json`.
- **Built (recall mode, first version):** **Walk & recall** on a house lifts its roof and
  visits its objects in order. At each stop the camera frames the object from the open
  side and outlines it, and a card asks "What does this object stand for?" with the image
  in words as the cue. The learner types an answer (or just thinks it), reveals the title
  and lesson, and marks it remembered or missed. The walk ends with the score and the
  missed objects (each opens its lesson) and offers to walk only the missed ones. Every
  answer is saved on the item (tries, remembered, last time, last result), the house card
  shows "x/y recalled" per object, and the walk is logged in Activity.
- **Built (Claude marks answers):** when the learner typed an answer and Claude is
  connected, revealing it sends one small request (Haiku, low effort, 300 tokens: the
  title, the object in words, the lesson cut to 4,000 characters and the answer, in tags,
  with the answer treated as data). Claude replies `GRADE:` remembered / half / missed and
  one kind `WHY:` sentence; the card shows it under "You said", and the suggested grade is
  the highlighted button. The learner still presses a grade, so a wrong mark costs nothing,
  and a failed request only shows a grey line. Nothing is sent for an empty answer.
- **Built (spaced repetition):** every answer moves the object along a Leitner-style ladder
  (next review after 1, 3, 7, 14, 30, 60, then every 120 days in a row remembered; a miss
  puts it back to the start and makes it due at once; a half answer keeps its step and
  comes back after the same wait again). **Review N due** walks only what is
  due, across houses, in walking order, capped at 20 stops (new and missed objects, then the
  longest overdue, are kept first). The house card shows when each object is next due and
  the palace's bottom bar how many are due.
- **Built (editing):** an object's card edits its title, picture in words, object pieces,
  lesson and house (another topic moves it, review history and all); a house card renames
  the house and picks its style.
- **Built (moving between stops):** the camera glides from stop to stop (about 1.3 s; 1.9 s
  into another house or floor, starting from its overview), easing in and out and rising
  and stepping back mid-way so it reads as walking over. Each object is framed through its
  room's open front on a diagonal that passes between the side objects; back rooms are
  seen from above.
- **Built (due badge):** the chat's Palace button and the Memory palace tab carry a small
  accent badge with the number of objects due (tooltip: "N objects due for review"),
  refreshed every minute while objects are waiting to come due.
- **Built (review reminders):** while Mnemo is open but not the window in front, a system
  notification says how many objects and quick checks are due, at most about once a day (the time it went
  out is saved, so restarts don't repeat it). It uses the system's own tool (`osascript` on
  macOS, `notify-send` on Linux), is logged in Activity, and a bell in the palace controls
  turns it off. Next: reminders while the app is closed, a chosen time of day, a true
  first-person path, and misses fed to the Brain.

Quality risks: weak mnemonics are the main failure. Mitigation: a mnemonic-quality rubric in the Planner prompt, a "regenerate this image" control, and letting the user rewrite any locus.

---

## 7. The Brain (`mnemo-brain`)

### 7.1 Data model

- **Concept**: id, title, summary, domain, embedding, source lessons, created/updated.
- **Edge**: `prerequisite_of`, `part_of`, `related_to`, `contradicts`, `example_of`.
- **Mastery state** per concept: `Unseen → Introduced → Learning → Known → Fading → Forgotten`.
- **Memory stats**: FSRS stability, difficulty, last review, retrievability (computed live).
- **Evidence log**: every quiz answer, recall attempt and teach-back with timestamp, kept so state is explainable.
- **Event-sourced**: state changes are appended as events, so history is auditable and undo works.

### 7.2 Automatic updates

**When a concept is learned**
1. After a lesson, the Extractor reads the transcript and the quiz results and proposes a diff: new concepts, new edges, merged duplicates (embedding similarity + LLM adjudication).
2. A concept moves to `Known` only after passing retrieval checks at the depth the user chose. Merely being taught it only gives `Introduced`.
3. The palace gets new loci for new concepts.

**When a concept is forgotten**
1. FSRS retrievability decays continuously. A background job recomputes it on launch and periodically.
2. Below a threshold the concept becomes `Fading`, and below a lower threshold `Forgotten`.
3. Forgetting can also be detected from conversation ("wait, what's X again?") and from failed recall, with the Extractor flagging it.
4. The app surfaces a daily review queue ("Walk these 5 loci") and sends an optional macOS notification.

**Trust and control**: every automatic change appears in a **Brain changelog** with a one-line reason. Users can undo, edit, pin ("never decay") or delete any concept. Nothing is silently rewritten.

### 7.3 Brain view

Interactive graph (nodes colored by mastery, size by importance), search, per-concept page with its loci, evidence, and next review date. Export to Markdown and Anki; import notes as seed knowledge.

---

## 8. 3D explorer (`mnemo-3d`)

For complex concepts (how an engine works, a cell, a circuit, a molecule, the heart), the AI builds an interactive 3D model. The user rotates it, **scrolls to pull it apart**, **selects any part**, and a **side chat** explains that part without touching the main chat.

### 8.1 How the AI creates the model

LLMs cannot reliably emit good raw meshes, so generation is tiered, most reliable first:

1. **Assembly Spec (core path)**. The model writes a constrained JSON/DSL (validated with `serde` + JSON Schema):
   - `parts`: id, name, parent, primitive or builder (box, cylinder, sphere, torus, extrude/revolve/loft of 2D profiles, CSG union/difference), transform, material, color.
   - `explode`: per part an explode direction and stage, so parts separate in assembly order.
   - `joints` and `motions`: revolute, prismatic, gear-ratio, slider-crank, so it can animate (crankshaft turns, pistons follow).
   - `labels`: short name, one-line role, long description, and links to Brain concepts.
   Rust builds the meshes (`csgrs`, `lyon`), so output is deterministic, small and works offline.
2. **Template library**. Hand-built, high-quality parametric templates (4-stroke engine, gearbox, atom/molecule, cell, heart, solar system, basic circuits). The model picks one and parameterizes it. Used whenever a template fits.
3. **Validate and repair**. Checks for NaNs, floating or interpenetrating parts, absurd scale, missing labels. One automatic repair round with the errors fed back to the model. Optional vision-model critique of an offscreen render ("does this look like an engine?").
4. **Import**. Load glTF/GLB (`gltf` crate) and let the AI annotate parts from node names. License info is kept with the asset.
5. **Blender bridge** (see 8.1b below) for high-quality, detailed models built by the AI inside real Blender.
6. **Experimental: text/image-to-3D services** (Meshy, Tripo, Rodin-style, or local TRELLIS/Hunyuan3D). Results are usually one fused mesh, so we split by connected components and have a vision model name the pieces. Off by default, needs the user's own API key.

Export to GLB, and USDZ for macOS Quick Look.

### 8.1b Blender bridge (optional, high-quality path)

For models the assembly spec cannot reach (organic shapes, detailed machinery), Mnemo can drive a real Blender through an existing open-source project instead of us writing one.

**Chosen project: [`ahujasid/blender-mcp`](https://github.com/ahujasid/blender-mcp)** (PyPI package `mcp-for-blender`, GPL-3.0). It has two pieces: a Blender add-on that opens a local TCP socket (default `localhost:9876`) inside Blender, and an MCP server that translates tool calls into JSON commands for that socket. It supports creating, editing and deleting objects, materials, running Blender Python, screenshots from several angles so the AI can check its own work, and asset sources (Poly Haven, Sketchfab, and text-to-3D services such as Meshy, Tripo, Hyper3D Rodin and Hunyuan3D).

How Mnemo uses it:

1. **Mnemo is an MCP client.** Add a Rust MCP client (`rmcp` crate) in `mnemo-llm`/`mnemo-3d`. Mnemo spawns `uvx mcp-for-blender` as a child process and exposes its tools to the Planner/Illustrator model. This also lets users plug in other MCP servers later. Alternative: talk the add-on's JSON-over-TCP protocol directly, which avoids needing Python and `uv` on the user's machine for the server half.
2. **Loop.** The model builds the model in Blender in small steps, looks at the rendered views, fixes mistakes, then Mnemo asks Blender to **export GLB** with one named node per real part.
3. **Import and annotate.** Mnemo loads the GLB into the viewer (§8.2). A second pass labels each node, writes the descriptions, and assigns explode directions and motions. From there it behaves like any other model (scroll to explode, part chat).
4. **Mnemo does not need Blender running for viewing.** Blender is only for creation. Finished models are cached as GLB with their annotations.
5. **Bundled with the base install.** The `.dmg` ships a pinned copy of the Blender add-on (a single file, `addon.py`) together with its GPL-3.0 license text and a source link. Mnemo talks to the add-on's local JSON socket directly, so no Python or `uv` is needed on the user's machine. The separate MCP server stays an optional path for other MCP-based tools.

#### First-run Blender check and install flow

1. On first launch (and whenever the user opens a 3D feature that needs Blender), Mnemo looks for Blender: `/Applications/Blender*.app`, `~/Applications`, and a Spotlight lookup for bundle id `org.blenderfoundation.blender`. It reads the version from the app's `Info.plist`. Versions older than the add-on's minimum (3.0) are treated as unsupported.
2. **Blender not found:** show a modal.
   - Title: "Blender is needed for advanced 3D models".
   - Body: a short explanation that Blender is free and that Mnemo's built-in 3D models still work without it.
   - Buttons: **Download Blender** (opens `https://www.blender.org/download/` in the browser), **I've installed it, check again** (re-runs detection), **Not now** (dismiss; the app falls back to built-in 3D and shows a small reminder in Settings → Blender).
   - The modal never blocks chat or the rest of the app. It reappears only when the user requests a Blender-powered model, not on every launch.
3. **Blender found, add-on missing or older:** Mnemo asks once ("Install the Mnemo bridge add-on into Blender 4.x?"), copies the bundled add-on into Blender's user add-ons folder (`~/Library/Application Support/Blender/<version>/scripts/addons/`), and enables it, either by running Blender headless with a short enable script or by showing a one-line instruction if that fails. It never overwrites a newer or user-modified copy without asking.
4. **Connection check:** Mnemo launches Blender (if not running) and pings `localhost:9876`. Status (Not installed / Installed / Connected) is shown in Settings → Blender and as a small indicator in the 3D panel.
5. **Updates:** the bundled add-on version ships with each app release. Mnemo offers to update the installed copy when it is older.

Constraints we must respect:
- **License.** The project is GPL-3.0. Bundling the add-on file inside our `.dmg` is distribution of GPL code, so we must ship it unmodified (or with modifications published), include the GPL text and a source link, and keep it clearly separate from Mnemo's own code, which only talks to it over a socket and is not linked to it. Get a legal review before the first public release, and decide Mnemo's own license with this in mind. Attribute the author and don't use the project's name or logo as ours.
- **Security.** The tool can run arbitrary Python inside Blender. Mnemo keeps the socket on localhost only, shows an "AI is editing Blender" indicator, asks before first use, and recommends saving work. Remote (LAN) mode in the add-on has no authentication and stays off.
- **Telemetry.** The project reports usage by default. Before bundling, audit the add-on's code for telemetry and network calls and disable or patch them (publishing the patch under GPL), and say so in the privacy notes. If the optional MCP server path is used, set its documented `DISABLE_TELEMETRY=true`.
- **Offline.** Works with a local model, but quality drops. Text-to-3D and asset downloads need the network and are disabled offline.
- **Blender itself is not bundled.** It is a separate, free download (it is also GPL, and large), so the first-run modal sends the user to blender.org.

Fallback if the project changes or goes away: the same loop works with any Blender MCP server, and the built-in assembly-spec path stays available.

### 8.2 Viewer (`wgpu` inside `iced`)

- **Gestures**: drag to orbit, pinch to zoom, **two-finger scroll scrubs the explosion** from 0 to 1 (eased, with per-part stagger by assembly stage). Option+scroll pans. A timeline slider and double-click-to-reset are always available as alternatives.
- **Picking**: hover outlines a part, click selects it. Implemented with an ID-buffer pass (exact, fast) with a `parry3d` BVH ray-cast as fallback.
- **Rendering**: lit PBR-lite materials, soft shadow, MSAA, edge-detect outline for hover/selection, other parts dim when one is selected. Target: 60 fps on an M1 with 500 parts.
- **Inspection tools**: isolate part, hide part, x-ray, section/cutaway plane, assembly-order stepping ("Next step"), parts tree with search.
- **Animation**: "Run" plays the mechanism (e.g. the four strokes of an engine cycle) with stage captions and highlighted parts. Built for the engine: parts carry a `motion` driven by one crank angle (rotate at a ratio, slider-crank piston and rod, cam-timed valve lift, spring squash, combustion glow), the assembly carries a `mechanism` (cycle, firing angles, bore, stroke, idle and redline), and the explorer shows Run/Pause, engine speed, throttle, slow motion, a cutaway plane with hatched section faces, per-cylinder strokes and approximate torque and power. Captions follow one chosen cylinder through each stroke and valve event (timed from the model's valve motion) and outline the part involved; a synthesised engine note follows the firing frequency, or pops in step with the slow-motion animation.
- **Camera flight**: selecting a part from the tree, a chat link or voice flies the camera to it.

### 8.3 Part side chat (isolated from the main chat)

Selecting a part opens a docked side panel with its own conversation.

- **Own thread per part.** Threads persist and are listed under that part. The side chat sees: the part's spec and label, a short summary of the assembly, the neighbouring/connected parts, and the user's chosen depth. It does **not** read the main chat transcript, and nothing from it is written to the main chat.
- **Crossing the boundary is explicit.** "Pin to main chat" and "Add to notes" are the only ways content moves over.
- **Multi-select** two or more parts and ask how they interact.
- **Own model setting.** Defaults to a fast, cheap model since these are short questions. The assembly summary is cached in the prompt so replies start quickly.
- **Brain effect (configurable).** By default, part chats only record "Introduced" evidence for the linked concepts. They never change the main conversation. This can be switched off.
- **Voice.** In conversation mode, "tell me about the piston" selects the part and answers in the side panel context.

### 8.4 The main chat can drive the viewer

The tutor can issue scene commands (`highlight(part)`, `explode(t)`, `play(motion)`, `focus(part)`, `show_step(n)`) so a lesson can say "watch what happens to the connecting rod" and the model moves accordingly. These are validated, deterministic commands, not free-form code.

### 8.4b Engine editor and parts library

An **Engine editor**, opened with the "Open editor" button under the 3D view (its tab stays hidden until then and can be closed again, keeping the design), builds assemblies from reusable parts. The library holds one of every part family in the engine template (37 parts in six categories: block and crankcase, rotating assembly, head and valvetrain, ignition, timing and accessories, intake/fuel/exhaust) plus parts the user saved ("My parts", stored as `~/Mnemo/Parts/*.part.json` and shared by all projects). Adding a part puts it where it sits in the engine, so an engine can be rebuilt piece by piece, or the whole demo engine can be loaded and changed. Each copy can be moved, turned, resized, re-skinned with a material preset or colour, duplicated, repeated along an axis, deleted, put back in place, or saved to the library. Parts that run once per cylinder keep every cylinder's timing, so four pistons added from the library fill cylinders 1-4 and run with the 1-3-4-2 firing order; Repeat gives copies the next cylinders' timing. A design is saved as an `*.assembly.json` (in the project's `models/` folder when a project is open) and "Explore" shows it in the explorer, where it can be exploded and run. Later: the AI assembles designs from the library with the same commands, and new templates add their parts to the library.

### 8.5 Link to the memory palace

Parts can be loci. A "mechanical palace" lays an exploded model out as the journey, so recalling the engine means mentally walking through it. Palace stops can embed a 3D view at the relevant part.

### 8.6 Hand control (camera)

The user can switch on the camera and manipulate the 3D model with their hands. It is off by default and fully optional. Mouse, trackpad and keyboard always keep working.

**Pipeline (all on-device):** `camera (AVFoundation) → hand pose detector → landmark smoothing → gesture state machine → viewer commands`

- **Camera capture:** AVFoundation through `objc2` bindings (or `nokhwa`), 30 fps at 640x480 is enough.
- **Hand tracking:** Apple's Vision framework hand pose request (21 landmarks per hand, up to two hands) is the primary detector, since it is native, fast and efficient on Apple Silicon. A MediaPipe-style hand model run through `ort` (ONNX Runtime) is the fallback and gives identical behavior if we ever leave Vision.
- **Smoothing:** One Euro filter on landmarks to remove jitter without adding noticeable lag. Hysteresis on every gesture threshold so gestures do not flicker on and off.
- **Latency target:** under 60 ms from hand movement to on-screen response.

**Gestures (initial set, configurable):**

| Gesture | Action |
|---|---|
| Open palm held for ~0.5 s | **Engage** hand control (clutch). Nothing else triggers until engaged. |
| Index finger pointing | Moves a cursor ray. The part under it is highlighted (hover). |
| Pinch (thumb + index) on a part, quick | Select the part and open its side chat. |
| Pinch and hold, then move | Grab and rotate the model (orbit) |
| Two hands pinching, moving apart or together | Zoom |
| Two open palms moving apart (or one palm pulling away from the model) | Explode the assembly. Bringing them back together reassembles it. |
| Swipe left or right | Previous or next assembly step |
| Closed fist held ~1 s | Disengage and release control |
| Open palm flat, held, then wave down | Reset view |

- **Gorilla-arm protection:** gestures are designed to work with small movements near the keyboard, with a rest-pose hint after long sessions.
- **Calibration:** a 10-second first-use tutorial teaches the gestures with live feedback, estimates comfortable reach, and detects dominant hand.
- **Feedback:** a small mirrored camera preview with a skeleton overlay (can be hidden), a cursor in the 3D scene, and an "engaged / not engaged" badge. Haptic-style audio ticks on select and release.
- **Voice combo:** "what is this?" while pointing at a part selects it and starts the part chat.
- **Accessibility:** every gesture has a keyboard/trackpad equivalent. Gesture thresholds and speed are adjustable, and single-hand-only mode is available.

**Privacy and permissions:**
- Needs the macOS camera permission (`NSCameraUsageDescription`) and the camera entitlement in the hardened-runtime, notarized build.
- Video frames are processed locally in memory. They are **never** sent to any AI provider or network and are **never** saved. Only derived hand landmarks and gesture events are used, and landmarks are not stored either.
- The macOS camera indicator is always visible, and Mnemo shows its own "camera on" badge. Camera turns off when the 3D view closes, the app is backgrounded for a while, or the user toggles it.
- Works with offline mode, since nothing needs the network.

#### Real-time display of gesture effects

Every gesture changes the screen continuously while the hand is moving, not after the gesture finishes.

- **Direct manipulation.** Gestures map 1:1 to continuous values. Rotating with a pinch-drag turns the model by the amount the hand moved, frame by frame. Pulling the palms apart sets the explosion amount (0–100%) live. Parts slide out as the hands move and slide back as they return. Zoom follows the distance between the two hands.
- **Live feedback on screen:**
  - the 3D cursor ray and hover outline follow the pointing finger with no visible delay;
  - a pinch shows a "grab" indicator the instant it is detected, and the selected part glows;
  - a small HUD shows the live value being changed (angle, explode %, zoom level) and the current gesture name;
  - the parts tree, step indicator and side-chat panel update as soon as the selection or step changes (the side-chat opens with a quick slide-in, and its header shows the part immediately, even before the first AI reply streams in);
  - the camera preview skeleton updates every frame, and turns a different color when a gesture is about to trigger (e.g. the pinch is almost closed).
- **Architecture for low latency.**
  - Camera capture and hand detection run on their own thread. The newest hand state is published through a lock-free "latest value" slot (a triple buffer), so the renderer never waits for the tracker and never processes stale frames in a queue.
  - The renderer reads the latest state at every display refresh (up to 120 Hz on ProMotion screens) and **interpolates** between tracker updates, with light **prediction** (a few ms ahead) to hide the camera's 30 fps cadence.
  - Gesture recognition is a cheap state machine run on the latest landmarks, with no AI call in the path. AI work (explanations, replies) is always asynchronous and never blocks the 3D view.
  - Expensive work (mesh building, GLB import, AI generation) happens off the render thread. The scene shows a lightweight placeholder or progress while it finishes.
- **Targets:** hand-to-pixel latency under 60 ms, a steady display refresh rate (60 fps minimum) while hand tracking is on, and no dropped frames during explode and rotate on a 500-part model on an M1.
- **Adaptive quality.** If frame time grows, the viewer automatically lowers shadow quality, outline cost and anti-aliasing first, and keeps interaction smooth. Hand tracking drops to a lower camera resolution before the render rate is touched.
- **Debug overlay (developer setting).** Shows camera fps, tracker time, gesture-to-frame latency and render frame time so regressions are visible.
- **Tests.** An automated latency test timestamps each synthetic landmark frame and checks the frame where its effect first appears on screen, with a budget enforced in CI. Frame-time benchmarks run on a recorded gesture session.

**Testing:** recorded landmark sequences replayed through the gesture state machine in CI (no camera required), plus a gesture recognition test set covering different hand sizes, left/right hands and lighting conditions.

---

## 9. Media: visual cues and video (`mnemo-media`)

### 9.1 Visual cues in every lesson

- **Diagrams**: the Illustrator model emits a small diagram DSL. We render it ourselves to SVG/bitmaps (`resvg`, `tiny-skia`) so it is fast and offline.
- **Mnemonic images** per locus: generated through an image provider adapter. Cached on disk, keyed by prompt hash.
- **Typography as signal**: color-coded concept types, highlighted key terms, progressive reveal, animated transitions between loci.
- **Math and code**: LaTeX layout and syntax-highlighted code blocks.
- **Sound**: optional subtle cues for "new locus", "correct", "review due".

### 9.2 Video generation

Two-tier pipeline so video always works, even without paid APIs:

1. **Script and storyboard**: Illustrator model turns a lesson into scenes (narration, on-screen visuals, duration).
2. **Tier 1, local explainer render (default)**: scenes are drawn from our own diagrams, mnemonic images and text animations, using a GPU renderer (`wgpu`). Narration comes from TTS. Frames are encoded with a bundled `ffmpeg` sidecar or AVFoundation. Deterministic, free, offline.
3. **Tier 2, generative video (optional, built-in adapters using the user's own API keys)**: send scene prompts to Veo/Runway/Luma/Kling-style APIs for cinematic clips and composite them in the same timeline.
4. **Output**: in-app player, saved to the lesson, exportable as MP4. Jobs run in the background with progress and cost estimate shown before starting.

**Built (generative explainer videos):** lessons in school subjects (every subject except
English Language and English Literature; list in `mnemo_core::video::SUBJECTS`) at Overview
depth or deeper end with a ```` ```video ```` storyboard of up to three scenes. Each scene
becomes one 8-second clip from Gemini Omni 1.2 Flash (Google's Interactions API; Veo's old
endpoint and OpenAI's Sora API were retired in autumn 2026), in one fixed flat-vector
"science explainer" look described in words, so no studio, character or logo is copied. The
narration is spoken in the clip (the model makes audio). Jobs run in the background and
save MP4s under `~/Mnemo/Videos`; the chat card shows each scene's state and plays finished
clips in the default player. Once every scene is there they are joined, in order, into one
MP4 with ffmpeg (streams copied; re-encoded only if needed), which **Play video** plays inside the card (ffmpeg decodes frames and sound; cpal plays the
sound); scenes and video files in a project play the same way. The card shows an estimate ("about $1.68 for 24 s of video") before anything is paid for;
the first video needs **Make video**, which records the agreed price per second, and after
that videos start on their own (the learner can turn that off in the card's **Video AI**
settings, which also show the month's estimated spend). A higher price asks again.
**Cancel** stops a video while its clips are being made (Gemini is asked to stop each one).
Busy or failing requests (429, 5xx, no connection) are retried with growing waits, shown on
the scene's line; a clip is never started twice when the first attempt might have begun.
An optional monthly limit (by the estimate) stops videos that would pass it, automatic ones
included. Narration can be turned off: the clips then have music only and their own files.
To keep one look, each storyboard names its recurring character and colours (`cast`), repeated
in every prompt, and with ffmpeg the first scene is made first and a still from it is sent
with the others as a reference image (falling back to words alone if that is refused).
Next: a bundled ffmpeg (or AVFoundation) so joining and playing need no install, checking the API and price against Google's own docs with a real key, and the local Tier 1
renderer for learners without a video key.

---

## 10. Conversation mode (`mnemo-voice`)

Pipeline: `mic (cpal) → VAD → STT → LLM stream → sentence chunker → TTS → speaker`.

- **VAD**: Silero, through sherpa-onnx (which bundles ONNX Runtime); built 2026-12-11.
- **STT**: local `whisper-rs` (Metal-accelerated) by default, cloud STT through optional adapters.
- **TTS**: a free local voice by default (Supertonic 3: 31 languages, ten speakers, run through sherpa-onnx after a one-time download; no GPL parts), the Mac's own voice (`say`) as the no-download choice; cloud voices could come later as optional adapters.
- **Barge-in**: if the user speaks while the tutor is talking, TTS is ducked and then stopped on the fast-stop path (§10.2), well under 100 ms for the "Quiet" commands, and the new turn begins.
- **Latency target**: first audio within ~1.2 s of the user finishing a sentence (streamed LLM + sentence-level TTS).
- **Visuals in sync**: the palace view advances to the locus being spoken about and the loci cards display while it talks.
- **Echo handling**: use macOS voice-processing I/O for echo cancellation so the tutor does not hear itself.
- **Privacy**: mic indicator always visible, push-to-talk option, local-only audio processing mode.

### 10.1 Voice activation and always-listening mode

The user chooses how voice starts, in Settings → Voice:

| Mode | Behavior |
|---|---|
| **Off** | Mic is never opened outside conversation mode. |
| **Push-to-talk** | Hold a key to speak. |
| **Wake word** | Say **"Mnemo"** (pronounced "me-ne-mo") and the AI activates and listens. |
| **Always on (conversation awareness)** | Like AirPods conversation awareness: the app runs continuously in the background, stays quiet, and responds only when it recognizes the user speaking to it. No wake word is needed. |

The wake word is **"Mnemo"**, pronounced **"me-ne-mo"** (three syllables). It is a distinctive word, which keeps accidental activations low. The keyword model is trained on the "me-ne-mo" pronunciation, with the common variant "nee-mo" accepted. **The app can only be woken by its name.** There is no other wake phrase, and no other word or sound starts it.

**Listening stays on until the user says otherwise.** Once voice activation is on, Mnemo keeps listening, with no timeout and no need to re-enable it, until the user speaks a stop command:

- **"Stop listening"**
- **"Mnemo shutdown"**
- **"Mnemo end"**

Rules for stop commands:
- All three do the same thing: close any active conversation, stop recording and transcribing, empty the rolling buffer, and drop to **Standby**. In Standby the app does not listen to anything the user says, and nothing is transcribed or kept. The only thing still running is the on-device keyword detector, which does nothing except wait for the name **"Mnemo"**. The menu bar icon changes to Standby, with a short chime and a brief spoken "Listening stopped" (can be turned off).
- **"Stop listening" asks two questions first.** Unlike the other two commands, "stop listening" starts a short spoken and on-screen exchange (the user can answer by voice or by clicking a button):
  1. **"Would you prefer I be on standby?"** *Yes* puts the app in Standby (mic open, only waiting for the name "Mnemo"). *No* turns the mic fully off (Mic off), which only a click or hotkey reverses.
  2. **"Would you like to make this the default setting?"** *Yes* saves the answer from question 1 as the default for future stop commands, and "stop listening" no longer asks. *No* keeps the current default and the questions are asked again next time.
  - Standby is the built-in default until the user changes it. The saved default can be changed any time in Settings → Voice, where "Ask me when I say 'stop listening'" can be switched back on.
  - "Mnemo shutdown" and "Mnemo end" never ask. They apply the current default straight away.
  - If the user does not answer within about 10 seconds, the app goes to Standby and asks again next time. Answers are recognized by an on-device yes/no keyword model, in the enrolled user's voice, so a TV or another person cannot answer for the user.
- **"Be quiet." and "Quiet." stop the AI talking immediately.** While the AI is speaking, the keyword detector listens for these two phrases (standalone, in the user's voice). On a match the speech output stops in **under 90 ms** (target median about 60 ms; see the fast-stop path in §10.2): audio playback is cut and the queued speech is flushed, text-to-speech generation is cancelled, and the rest of the reply is not spoken. The reply text stays on screen, and the user can tap "Continue speaking" to hear the rest. This is **not** a stop command. The app keeps listening and the conversation stays open, so the user can ask something else straight away. It also silences narration of a lesson or video, and pauses it where it was.
- They are recognized by a small on-device keyword model that runs ahead of the full transcription, so they work quickly and also while the AI is speaking (the AI stops talking at once).
- To avoid stopping by accident, a stop command only counts when it is a **standalone utterance** said in the enrolled user's voice. The phrase appearing inside a longer sentence ("...you can stop listening to that...") is ignored.
- **Waking from Standby:** the user says **"Mnemo"** and the app returns to active listening (the conversation opens, and the usual 5-second pre-roll, voice check and transcription take over). Only the name works. Other phrases, including the stop commands themselves, do nothing in Standby. As with all wake-ups, the wake word must be said in the enrolled user's voice (this check can be turned off in settings for users who want anyone to be able to wake it).
- **Standby is not "mic off".** While in Standby the microphone is still open so that the name can be heard, and the macOS orange mic indicator stays on. The audio is only held in the same 5-second RAM-only buffer, and a keyword detector looks at it; nothing else. Users who want the mic fully closed choose **Mic off** from the menu bar or a hotkey, and then only a click or hotkey brings it back. The on/off state is **remembered across app restarts and reboots**, so Standby or Active resumes on its own at login, and Mic off stays off.

#### How it listens without being "on" all the time

The AI model is not running while idle. Only a tiny, cheap audio stage runs 24/7, and each later stage wakes only when the previous one says so.

```
mic ──► 5 s rolling buffer (RAM only) ──► energy gate ──► VAD ──► speaker check ──► [wake word | addressed-to-AI check]
                                                                          │ match
                                                                          ▼
                                       pre-roll (the buffered ≤5 s) + live audio ──► streaming STT ──► transcript ──► tutor
```

1. **Rolling 5-second buffer.** Audio is captured continuously into a fixed-size in-memory ring buffer holding the **latest 5 seconds only**. Older audio is overwritten and gone. It is never written to disk and never sent anywhere while idle.
2. **Gate and VAD.** An energy gate and a small voice activity detector (Silero via `ort`) decide whether anyone is speaking at all. When there is silence or noise, nothing else runs.
3. **Voice identification (speaker verification).** When speech is detected, a small speaker-embedding model compares the voice with the user's enrolled voiceprint. If it is not the user, the audio simply ages out of the 5-second buffer and is deleted. Nothing is transcribed and nothing is kept.
4. **Capture until they stop.** When the user's voice is identified, Mnemo promotes the buffered up-to-5 seconds (the **pre-roll**, so the first words are never cut off) into an utterance recording and **keeps recording until the user stops speaking**. Stopping is decided by end-of-speech detection (about 1 second of silence, adaptive) plus a check that the sentence is not obviously unfinished, so the question comes through fully.
5. **Transcribe.** The captured utterance is transcribed with local Whisper (`whisper-rs`), streaming partial results while the user is still speaking so the reply can start with minimal delay after they finish.
6. **Is it for the AI?** In wake-word mode the utterance must contain the wake phrase (matched on the rolling buffer by a keyword-spotting model and confirmed in the transcript). In always-on mode a lightweight "addressed to the assistant" check decides, using the question/command form of the speech, whether the user just spoke to the AI. Once the user has woken Mnemo, the conversation stays open: the user can keep talking without repeating "Mnemo" until they say a stop command (see above). While the conversation is open, utterances that are plainly not for the AI (said to someone else, or on a call) are still ignored by the addressed-to-AI check. If the utterance is not for the AI (for example a phone call or talking to someone in the room), the transcript and audio are discarded immediately.
7. **After the reply,** the buffer returns to idle, and any audio that was not part of an accepted utterance is gone within 5 seconds.

#### What is stored

- **Kept:** the transcript of utterances accepted as addressed to the AI (these become normal chat messages), and the user's voiceprint (an embedding, not a recording).
- **Not kept:** the rolling buffer, other people's voices, rejected utterances, and by default the audio of accepted utterances too (an optional setting can keep audio for debugging).
- A "What did Mnemo keep?" view lists every accepted utterance and lets the user delete it.

#### Running 24/7

- Runs as a small login item / menu bar agent (`SMAppService`), so it keeps listening when the main window is closed. It can be paused with one click, a hotkey, or on a schedule.
- **Cost when idle:** target under 2% of one core on an M-series Mac, with the heavy models loaded only on demand and unloaded again after a period of inactivity. Whisper runs only on identified speech.
- **Automatic pause** (optional, on by default): when another app is using the microphone for a call, or when the Mac is locked.
- **Self-hearing:** uses macOS voice-processing audio for echo cancellation, and speaker verification means the AI's own voice and videos playing in the background do not trigger it.
- **Menu bar states:** Idle (listening), Hearing speech, Recording your question, Transcribing, Standby or Mic off. The macOS orange microphone indicator is always visible while the mic is open.

#### Voiceprint enrollment

- First-time setup: about 30 seconds of speaking a few prompted sentences in the user's normal environment. Optionally add a quieter-room and a noisier-room sample to improve robustness.
- The voiceprint is stored locally, encrypted with a Keychain-held key, can be re-enrolled, and is deleted with one click. It never leaves the device.
- Multi-user: more than one voiceprint can be enrolled, and the app can respond only to the signed-in user's profile.
- Because a voiceprint is biometric data, the app explains it clearly, asks for explicit consent, and keeps it off any cloud service. Legal review before release (some regions regulate biometric data).

#### Offline and permissions

- Wake word, VAD, speaker verification and transcription all run on the device, so always-listening works fully offline. Cloud transcription is optional and, if chosen, only the accepted utterance is sent.
- Needs the microphone permission (`NSMicrophoneUsageDescription`) and the audio-input entitlement in the notarized build.

#### Testing and targets

- **Buffer test:** automated check that no more than 5 seconds of idle audio ever exists in memory and that no audio file is written while idle.
- **Speaker verification:** measure false-accept and false-reject rates on a mixed-voice test set and tune the threshold. Target: other speakers are rejected nearly always, and the enrolled user is accepted at least 97% of the time in a quiet room.
- **Wake word:** measure false activations per hour on long recordings of TV, music and conversation. Target: fewer than 1 false activation per 10 hours.
- **Completeness:** question-capture test confirms the first and last words of an utterance are present in the transcript, including after a long pause mid-sentence.
- **Latency:** time from end of speech to the first reply audio is measured in CI on recorded fixtures.

### 10.2 Fast-stop path for "Be quiet." / "Quiet." (target: under 90 ms)

**What is measured.** Latency is the time from the keyword detector's decision to silence at the Mac's audio output (software-measured with CoreAudio host timestamps). The target is **p95 under 90 ms, median about 60 ms**, instead of the earlier 150 ms. Hardware, Bluetooth and AirPlay delay after the Mac's output is not in our control (see limits below).

**Latency budget (typical Apple silicon, built-in speakers):**

| Step | Budget |
|---|---|
| Mic input buffer (128 frames at 48 kHz) | about 3 ms |
| Keyword model, streaming, 10 ms hop, small lookahead after the word ends | about 20-30 ms |
| Decision and kill signal to the audio thread (lock-free atomic flag) | under 1 ms |
| Output buffer (128 frames) plus 8 ms fade-out so there is no click | about 10-12 ms |
| Output device latency (built-in speakers) | about 10-15 ms |
| **Total** | **about 45-65 ms** |

**How it gets there:**
1. **Dedicated real-time path.** A separate real-time-priority audio thread runs the keyword model on every 10 ms frame. It never goes through the async runtime, the LLM, speech-to-text, or the UI thread. Nothing in this path allocates memory or takes a lock.
2. **Tiny keyword model.** A small streaming convolutional model (under 1 MB, well under 1 ms per frame on one core) trained only for "Quiet" and "Be quiet", including audio recorded over the AI's own voice. It is not part of the general wake-word model, so it can be tuned for speed and for speech over playback.
3. **Echo-aware input.** Voice-processing audio (echo cancellation) removes the AI's own voice from the mic signal, so the model hears the user, not itself. The speaker check runs in parallel and does not delay the stop; if the voice check disagrees afterwards, playback is resumed (rare).
4. **Short speech chunks.** Text-to-speech audio is queued in chunks of 20 ms or less, with only about 40-60 ms of audio buffered ahead of the output. Stopping drops the queue instead of waiting for a long buffer to play out.
5. **Predictive duck, then hard stop.** As soon as the model is moderately confident the user has started "Quiet" (usually on the first syllable, before the word is finished), the AI's volume drops by about 20 dB in a few milliseconds. When confidence passes the stop threshold, speech is cut with a short fade. If it turns out to be a false alarm, the volume is restored smoothly. A duck is harmless if wrong, so it can fire early without annoying the user, and this makes the AI feel silenced from about the moment the user starts the word.
6. **Cancel upstream work in the background.** After the audio is silent, the app cancels the TTS request and the streaming reply in a non-critical thread. These are not on the timing path.
7. **UI follows after.** The "stopped" state on screen updates on the next frame, and does not hold up the audio.

**Limits we will state in the app:**
- **Bluetooth headphones (including AirPods) and AirPlay** add their own delay after the Mac sends audio, often 100-250 ms, so the sound can keep playing briefly even though Mnemo has already stopped it. Mnemo reduces this by keeping chunks short and by ducking early, but cannot remove it. When a Bluetooth output is in use, the settings page shows a note, and the user can choose wired or built-in speakers for the fastest stops.
- A very noisy room or loud music can lower recognition accuracy. A one-tap button and the keyboard (Escape) also stop speech instantly and do not depend on recognition.

**Tests and CI gates:**
- **Injected-audio latency test:** known recordings of "Quiet" and "Be quiet." (various voices, accents, volumes) are fed into the input callback while the TTS plays. Measured from the injection timestamp of the end of the word to the output callback going silent. CI fails if p95 is 90 ms or more, or the median is 70 ms or more.
- **False-stop test:** hours of conversation, TV and music, plus sentences that contain "quiet" ("it's very quiet in here"), must produce very few stops. A stop is only accepted for the standalone phrase, and ducks that are not followed by a stop are counted and kept under a threshold.
- **Real-hardware check (manual, per release):** an external audio interface records both the user's voice and the speaker output to measure the acoustic delay on built-in speakers, wired headphones and Bluetooth.

---

## 11. Chat experience

- Streaming markdown chat with inline lesson cards, diagrams, images, quiz widgets and video.
- Composer controls: **depth slider**, **model picker**, **palace on/off**, mic toggle.
- **Teaching animations** inline in replies (built): a reply asks for one with a fenced
  block (```` ```animation ```` followed by a name such as `four-stroke`, `slider-crank`,
  `cam-valve`, `firing-order` or `timing-chain`). Each is a looping 2D vector diagram drawn
  with iced's `canvas` (`animations.rs`), with a caption that says what is happening at that
  moment and Pause/Play and Restart controls. A block still streaming in stays hidden until
  it closes. Claude's system prompt lists the names (`prompt_catalog()`) so it can choose one
  for the topic.
- **Claude connected (built):** replies stream from Anthropic's Messages API
  (`mnemo-llm::anthropic`). The system prompt (`tutor.rs`) says how to teach: at the chosen
  depth, analogy first, then the mechanism step by step, the 3D model's part names, a check
  question at the end of a lesson, and a short **memory palace** (3–7 stops in a familiar
  place, one vivid image per idea) whenever there is something to remember, or on request.
  The current context (depth, 3D model and parts, the selected part's description, the open
  project) goes in a second system block after the cached one. The depth also sets the
  effort. The key is pasted into **Connect Claude** and kept in the macOS Keychain.
- Slash commands: `/teach`, `/quiz`, `/review`, `/walk`, `/brain`, `/video`, `/3d`.
- Conversations are saved (built: one JSON file per chat in `~/Mnemo/Chats`, listed under the
  **Chats** button, searched by title and message text, reopened, renamed or deleted from
  there) and every lesson is linked to the Brain
  concepts it produced (not built yet).
- **Editing a message (built):** hover one of your messages and press Edit; sending the
  edited text replaces it, drops the replies after it and asks again, as on claude.ai.
- **Layout (built):** the app opens on the chat, filling the window at reading width, next
  to the Activity panel. The **3D** button in the chat header opens the 3D workspace
  (viewer, run panel, editor, file tabs) and narrows the chat to a column beside it.

### 11.1 Projects and the Files sidebar

A **project** is one topic the user is learning ("How engines work"), stored as a plain folder so the user can also use it in Finder.

- **Creating one:** the user names it in the sidebar (or from the main chat: "start a project on engines"). Mnemo creates `~/Mnemo/Projects/<name>/` with `notes/`, `models/`, `media/` and `sources/`, a `mnemo-project.json` metadata file and a starter `notes/README.md`. Names are sanitised and an existing project is never overwritten (`<name> 2`, `<name> 3`…).
- **What goes in it:** lesson notes (Markdown), 3D models (`*.assembly.json` and `.glb`), generated images and videos, Blender files, and anything the user drops in.
- **Look:** the app's style follows Garcy Studio's site, picked at random from the Awwwards Sites of the Day: warm paper off-white, black ink and outlines, hard unblurred offset shadows that sink in when pressed, fully rounded pill buttons, one acid-yellow highlight (`#F9FC50`, only ever a fill, with black on it) and a heavy display face (Inter Display ExtraBold) for big headings. (It replaced an earlier light theme like claude.ai's.) The 3D viewer sits in a matching light studio with a soft floor shadow. A dark theme that follows the macOS setting is on the to-do list.
- **Files sidebar (right side, styled like claude.ai's file browser):** a "Filter files…" box and a collapse-all button on top, then a tree whose top-level folders are all projects in `~/Mnemo/Projects`. The open project expands to its files (folders first); clicking another project opens it. Rows use chevrons for folders, coloured file-type icons (3D, notes, code, data, image, video, audio, PDF), indent guide lines and a rounded highlight on the file that is showing. Filtering keeps the matching files and the folders that hold them. "+ New project" at the bottom opens the name field. The list refreshes every 2 seconds (moving to file-system events, see the to-do list).
- **Opening a file** opens it in its own tab above the main area, next to the 3D tab; tabs can be closed and an open file is never opened twice. Under the tabs, a path bar shows "Project / folder / file". 3D models load into the explorer; text, Markdown and code show with line numbers and syntax highlighting (first 3,000 lines); images show as images; videos play in the tab with the in-app player; audio and PDF get a card with "Open in default app" until in-app players exist (§9). Switching project closes the file tabs.
- **Safety:** only files inside the project folder can be opened from the sidebar (paths are resolved first, so `..` and symlinks cannot escape). Symlinked folders are not followed, and listing stops after 5,000 entries.
- **The AI uses it too:** when the AI saves notes, builds a model or renders a video, the file appears in the sidebar and the step appears in the Activity panel.

### 11.2 Activity panel

A second sidebar tab that shows every step Mnemo takes, so the user can see what the AI is doing and why something is slow or failed. Its layout follows claude.ai's session panel, in three sections:

- **Project:** the open project (with a button that opens its folder in Finder) and the model on screen with its part count.
- **Steps:** "N steps" with how many are running and failed, a bar split by step kind, and a legend with each kind's colour, count and share (unused kinds greyed). Below it, collapsible groups (Running, Failed, All steps; All steps open by default) list the steps newest first, and a footnote says when the last step happened ("Last step 2 minutes ago").
- **Outputs:** files Mnemo wrote in this project during the session (for example the saved model); click one to open it.
- **Each step shows** a status (running, done, failed), its kind (Thinking, Tool, File, 3D, Brain, Voice), a title and how long it took.
- **Click a step** to expand it: the detail lines (which context a side chat used, which file was written, which Blender command ran) and, for failures, the error.
- The tab label shows how many steps are running ("Activity (2)").
- **Sources of steps:** model calls and streaming replies, tool and MCP calls (Blender, web, video rendering), file writes, model loads, Brain updates, voice events (wake word, transcription).
- Kept in memory, capped at 500 steps per session. Saving it to the project, and a filter per kind, are on the to-do list.
- The sidebar has three tabs: **Files**, **Activity** and **Part** (the isolated part chat from §8.3, shown while a part is selected). It can be hidden.

---

## 12. Data and privacy

- Everything local by default (`~/Library/Application Support/Mnemo`). No telemetry unless the user opts in.
- Always-listening audio: only the latest 5 seconds exist in memory, nothing is written to disk or sent anywhere unless the user's own voice is identified and addressing the AI. Voiceprints stay local and are deletable.
- Camera frames for hand control are processed on-device only. They are never sent anywhere or stored.
- Only the content needed for a request is sent to the chosen provider. The UI shows which provider sees what.
- Keys in Keychain. Side chats and 3D parts never leak into the main chat context.
- One-click export of the whole Brain and palace (JSON + Markdown + media).
- **Offline mode (nice-to-have)**: with a user-supplied local AI (Ollama, LM Studio or `llama.cpp` server, or an embedded model), local Whisper and system TTS, the whole teaching loop works with no network. Features that need cloud services (generative video, image generation, text-to-3D) degrade to the local renderers and template library, and the UI says so up front.

---

## 13. Milestones

| # | Milestone | Outcome |
|---|---|---|
| **0** | Spikes (1–2 wks) | Confirm `iced`: streamed markdown plus a `wgpu` 3D viewer inside it (load a glTF, scroll to explode, click to pick a part). Prove whisper-rs + AVSpeech round trip. |
| **1** | Chat core | Workspace, SQLite store, Keychain, provider trait with Anthropic + OpenAI + Ollama, streaming chat UI, model picker, projects with the Files sidebar and Activity panel (§11.1–11.2). |
| **2** | Teaching + depth | LessonSpec, depth levels, quizzes, rich text/diagram rendering. |
| **3** | Brain v1 | Concept graph, extractor, FSRS, mastery states, changelog, Brain view, review queue. |
| **4** | Memory palace | Palace model, loci + mnemonic images, palace view, walk/recall mode, Brain↔palace linking. |
| **5** | Conversation mode | Full voice loop with barge-in and synced visuals. |
| **5b** | Always-listening voice | Rolling 5 s buffer, VAD, voiceprint enrollment + speaker check, wake word "Mnemo", end-of-speech capture, "addressed to AI" gate, menu bar agent, privacy view, buffer/false-activation tests. |
| **6** | Video | Script/storyboard, local explainer renderer, TTS narration, MP4 export, player. |
| **7** | 3D explorer | Assembly spec + builders, template library, explode/pick/animate, isolated part chat, AI scene commands, glTF import/export. |
| **7b** | Blender bridge | Bundled add-on, Blender detection + first-run modal, auto-install/enable, socket client (MCP client optional), Blender settings tab, build-in-Blender loop with screenshot feedback, GLB export, auto-annotation of parts. |
| **7c** | Hand control | Camera capture, Vision hand tracking, smoothing, gesture state machine, calibration tutorial, preview overlay, replay tests. |
| **8** | Polish and ship | Onboarding, accessibility, notarization, auto-update (Sparkle), crash reporting (opt-in), beta. |

Rough scale: an MVP that covers milestones 1–4 is the point where the product's core idea can be judged by real users.

---

## 14. Testing and quality

- **Unit**: Brain state machine, FSRS scheduling, diff merging, Lesson Spec validation.
- **Property tests** (`proptest`) on Brain event replay and undo.
- **Provider contract tests** with recorded fixtures (`wiremock`) so tests run without keys.
- **Golden tests** for diagram, video frame and 3D scene rendering (`insta` snapshots of offscreen frames).
- **Assembly-spec fuzzing**: random and malformed specs must never panic, hang or produce NaN meshes.
- **LLM eval suite**: fixed set of topics × depth levels scored by rubric (accuracy, palace quality, quiz validity) so prompt changes are measurable.
- **Voice latency benchmarks** in CI on Apple Silicon runners.
- CI: `cargo fmt`, `clippy -D warnings`, `cargo deny`, macOS builds.

---

## 15. Risks and mitigations

| Risk | Mitigation |
|---|---|
| Rich-text/markdown rendering is hard in pure-Rust UI | Spike in M0. Build on `cosmic-text` + `pulldown-cmark`; fall back to Slint if `iced` falls short. |
| LLM teaches something wrong | Optional council cross-check, source-grounding when a search tool is connected, "report error" button that corrects the Brain. |
| Brain auto-updates feel wrong or invasive | Evidence-based transitions, visible changelog, undo, pinning. |
| Video generation is slow and costly | Local renderer as default, cost estimate before any paid call, background jobs. |
| Weak or silly mnemonics | Quality rubric, regenerate and edit controls, user-supplied palaces. |
| Voice latency and echo | Streaming everywhere, sentence-level TTS, voice-processing I/O. |
| LLM-made 3D models look wrong or are anatomically incorrect | Constrained assembly spec, validator (overlaps, floating parts, scale), hand-built template library for common subjects, optional vision-model critique loop, "report error" button. |
| Blender MCP project changes, breaks, or has licensing/security problems | Run it as a separate process only, pin a known-good version, keep localhost-only, keep assembly-spec path as the default, abstract behind an MCP client so other servers work. |
| Wake word could fire by mistake, or a stop command could fire mid-sentence | "Mnemo" (me-ne-mo) is a distinctive three-syllable word. Speaker check on top of the wake word, two-stage confirmation (keyword model then transcript), adjustable sensitivity, stop commands only count as standalone utterances, false-activation metric in CI. |
| "Quiet" stop feels slow or stops by mistake | Dedicated real-time keyword path (§10.2), predictive duck then hard stop, short TTS chunks, p95 under 90 ms CI gate, standalone-phrase rule, Escape/button fallback, Bluetooth delay disclosed. |
| Always-listening feels invasive or drains battery | Rolling 5 s RAM-only buffer, staged wake-up, visible menu bar and macOS mic indicators, "what did Mnemo keep?" log, one-click pause, auto-pause during calls, idle CPU budget. |
| Voiceprint is biometric data | Local-only, encrypted, explicit consent, one-click delete, legal review. |
| Gesture display feels laggy | Separate tracker thread, lock-free latest-state handoff, render-side interpolation and prediction, adaptive quality, CI latency budget. |
| Hand tracking is jittery, tiring or triggers by accident | Engage/disengage clutch, One Euro smoothing, hysteresis, small-motion gestures, always-available mouse/trackpad controls, adjustable thresholds. |
| Part side chat contaminates main chat | Separate thread store and context builder with a hard boundary; only an explicit "Pin to main chat" crosses it. |
| Provider API churn | Narrow adapter trait, fixture-based contract tests, OpenAI-compatible adapter covers the long tail. |

---

## 16. Decisions and remaining questions

**Decided**
1. Pure-Rust UI (`iced` leading, confirmed in M0).
2. "Mods" means using third-party crates; no in-app plug-in system.
3. Offline mode is nice-to-have, using the user's own local AI.
4. Direct download distribution.
5. 3D explorer with scroll-to-explode, part selection and isolated side chat is in scope (§8).
6. Blender bridge bundled with the install, with a modal that sends users to blender.org if Blender is missing (§8.1b).
7. Camera hand control with live on-screen feedback (§8.6).
8. Voice activation by wake word "Mnemo" (me-ne-mo) or always-on conversation awareness, with a 5-second RAM-only buffer and voice identification. Listening stays on until the user says "stop listening", "Mnemo shutdown" or "Mnemo end", after which the app waits in Standby (the default) and can be woken again only by saying "Mnemo". "Stop listening" first asks "would you prefer I be on standby?" and "would you like to make this the default setting?". Saying "Be quiet." or "Quiet." makes the AI stop talking in under 90 ms (target median about 60 ms) without ending the conversation (§10.1, §10.2).

**Still open (assumed defaults in brackets)**
1. Pricing: bring-your-own API keys only [assumed], or a hosted option later?
2. Should the first 3D template set be engine, cell, atom/molecule and circuit [assumed], or other subjects?
3. Should part side chats feed the Brain by default [assumed: "Introduced" evidence only]?
4. Should always-on mode be allowed to answer when the user is in a call or meeting [assumed: auto-pause]?

---

## 17. Revision log

| Date | Change |
|---|---|
| 2026-12-03 | Initial plan. |
| 2026-12-03 | Decisions: pure-Rust UI (`iced`), direct download, optional offline mode, "mods" = third-party crates. |
| 2026-12-03 | Added 3D explorer (§8): assembly spec, scroll-to-explode, part picking, isolated side chat. |
| 2026-12-03 | Added Blender bridge (§8.1b), bundled add-on, first-run Blender modal. |
| 2026-12-03 | Added camera hand control with real-time on-screen feedback (§8.6). |
| 2026-12-03 | Added voice activation: wake word "Mnemo" (me-ne-mo), always-on mode, 5 s RAM-only buffer, voice identification (§10.1). |
| 2026-12-03 | Added stop commands, Standby default, two-question flow for "stop listening", "Be quiet."/"Quiet." (§10.1). |
| 2026-12-03 | Fast-stop path with under-90 ms target for "Quiet" (§10.2). |
| 2026-12-03 | Added projects with a Files sidebar and an Activity panel (§11.1, §11.2). |
| 2026-12-03 | Light theme like claude.ai across the app, the code view and the 3D studio background (§11.1). |
| 2026-12-03 | Restyled the Files sidebar and Activity panel after claude.ai: filter, project roots, file tabs with path bar and highlighted text; Activity sections with a kind bar, groups and Outputs. |
| 2026-12-09 | Restyled the whole app after Garcy Studio (Awwwards Site of the Day): paper, black outlines, hard shadows, acid yellow, display headings (§11.1). |
