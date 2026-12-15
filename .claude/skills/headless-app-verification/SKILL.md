---
name: headless-app-verification
description: Required method for checking any visible change to the Mnemo app in a Linux container without a screen: start it under Xvfb with software Vulkan, drive it with xdotool, take screenshots and frame sequences, and look at them. Use whenever a change affects what the app shows (chat, viewer, engine panel, editor, sidebar, animations) and before saying a UI change works.
---

# Checking the running app headless

Tests prove the logic; only a screenshot proves what the user sees. Every UI change in Mnemo
was checked this way, and it caught real bugs (a cam drawn upside down, clipped labels, a
toolbar that wrapped, a scrollbar over list rows).

## Mandatory rules

1. **Look at a screenshot of every screen you changed** before saying it works, and say
   what you checked. Never claim a visual result you haven't seen.
2. **Use the helper functions** in `scripts/headless.sh` rather than retyping the setup.
3. **Give the window keyboard focus before typing** (`mnemo_type` does this). Typing into
   an unfocused window silently does nothing.
4. **Check movement with a frame sequence** (`mnemo_frames`), not a single shot.
5. **Use a throwaway projects folder** (`--projects-dir` in the scratch directory) so checks
   never touch the user's real `~/Mnemo`.

## Setup

Needs Xvfb, xdotool, ImageMagick (`import`, `montage`) and mesa's lavapipe Vulkan driver
(`/usr/share/vulkan/icd.d/lvp_icd.json`). The screen is 1440 × 860.

```bash
source scripts/headless.sh
mnemo_start --projects-dir /tmp/mnemo-check/Projects
```

## The functions

| Function | Does |
|---|---|
| `mnemo_start [app args]` | Builds, starts Xvfb `:99` if needed, starts the app, waits for its window. |
| `mnemo_stop` | Quits the app. |
| `mnemo_window` | The app's X window id. |
| `mnemo_click X Y [wait]` | Left click. |
| `mnemo_type "text"` / `mnemo_key Return` | Types into the focused widget / presses keys. |
| `mnemo_scroll up\|down [n] [x y]` | Scrolls over the 3D view: up explodes, down reassembles. |
| `mnemo_ask "question" [wait]` | Types into the chat composer, sends, waits for the streamed reply. |
| `mnemo_new_chat` | The + at the top of the chat. |
| `mnemo_chats` | Shows or hides the list of past chats (its search box takes focus, so `mnemo_type` searches). |
| `mnemo_3d` | Opens or closes the 3D workspace (closed at start). |
| `mnemo_palace` | Shows the memory palace (opens the workspace). |
| `mnemo_cards` | Shows or hides the memory cards panel. |
| `mnemo_shot file.png [WxH+X+Y]` | Screenshot, or a crop of it. |
| `mnemo_frames prefix n interval [crop]` | n shots `interval` s apart plus `prefix_sheet.png`. |

Useful places (1440 × 860). The app **starts in the chat layout**: the chat fills x 0–1110
(composer around 555, 772; Chats 759, 22; Cards 844, 22; Palace 929, 22; 3D 999, 22; new chat 1042, 22;
suggestions from y 411) next to the Files/Activity sidebar from x 1110, opened on Activity. After **3D**
(`mnemo_3d`), the **workspace layout**: the chat is a column x 0–430 (composer 200, 772;
Chats 115, 22; Cards 200, 22; Palace 286, 22; 3D 356, 22; new chat 399, 22); the 3D view is about x 443–1097, y 52–576;
"Open editor" and "Reset view" are under it; the engine panel is below them. The helper
functions track the layout in `MNEMO_LAYOUT`; take a full screenshot first if unsure.
In the chat layout's list of past chats the first row is at y ≈ 128, with its rename pencil
at x ≈ 871 and bin at x ≈ 903. Controls that appear on hover (such as a message's Edit
button) need `xdotool mousemove` onto the element first, then a short wait.

## Checking AI replies without a key

`scripts/mock_claude.py` stands in for Anthropic's API. Start it, then start the app pointed
at it, and connect with the test key:

```bash
python3 scripts/mock_claude.py 8765 /tmp/mnemo-check/requests.log &
export ANTHROPIC_BASE_URL=http://127.0.0.1:8765; unset ANTHROPIC_API_KEY
mnemo_start --projects-dir /tmp/mnemo-check/Projects
```

To check the busy path, start the mock with `MOCK_CLAUDE_BUSY=2` (the first two requests
answer 529 overloaded) and the app with `MNEMO_CLAUDE_RETRY_MS=3000` so the "Trying again"
line stays long enough to screenshot.

Click **Connect Claude** in the footer under the composer (chat layout: about 608, 844),
type `sk-ant-test-key-1234`, press Return, then `mnemo_ask`. Any other key gets a 401, which
checks the error path. Read the log to check the headers and body the app sent. Once
connected the footer takes two lines in the workspace layout and the composer moves up to
about y 757: click it there before typing. The mock reply ends with a ```` ```palace ````
block, so a finished reply also adds three objects to a "Cars" house: check the card in the
chat, the Brain step in Activity and `<projects-dir>/../Palace/palace.json`.

To check the palace with many houses without asking anything, write a `palace.json` into
`<projects-dir>/../Palace/` first (`{"houses":[{"topic","style","items":[{"title","image",
"object":{"base","covering","on_top"},"content"}]}]}`), then `mnemo_palace`. Hover an object
with two `xdotool mousemove` calls a few pixels apart (the tooltip follows the pointer),
then `xdotool click 1` to open its lesson.

Recall walk: click a house once (focus), then **Walk & recall** in the controls under the
view (about 930, 833 in the workspace). The answer box has focus: `mnemo_type`, then
`mnemo_key Return` reveals. "I remembered it" / **Half** / "I missed it" then sit in a row
under the lesson (their height follows its length: take a crop of the card, about
`345x420+745+60`, to find them); "End walk" at about (1055, 834). With Claude connected
to the mock, a typed answer is marked on reveal: "Claude is marking your answer…" for a
moment, then "Claude: Half" (an answer with "lobe"), "Claude: Missed" ("no idea") or
"Claude: Remembered" (anything else) with a sentence, and that grade is the filled button.
Adaptive teaching with the mock: a first question gets the lesson tagged as an analogy
(the "Explained with an analogy · …" line under it, then **I get it** and **Explain it
another way** at about (231, 712) and (375, 712) in the chat layout; wait about 13 s for the
reply first or the row isn't there). The picker's menu opens upward; "As a song" sits at
about (335, 550). A message with "don't get it" or "another way" gets a song (check that
the lyrics keep one line each), "get it now" gets a check question tagged `understood`.
Then check `Learner/learner.json` next to `Projects` (the approach before the "understood"
reply counts as landed), the Activity steps ("Explaining … another way", "… landed as a
song") and the "Teaching so far" text in the request log.

Quick checks with the mock: the first lesson ends with a **Quick check** card (crank turns
100 times: A 100, B 50, C 200; B is right) just above the "Explained …" line; its options
are about 40 px apart, A at about (400, 550) once the reply has scrolled to the bottom.
Clicking A sends "My answer: “100”": the card turns A red with its why and B green, and the
reply is a story aimed at that misconception; "50" gets a "Yes" reply tagged `understood`.
Check the "Quick check: not yet" step in Activity and "The learner just answered the quick
check" in the request log.

Teach-back with the mock: under the first lesson, **Teach it back** is the middle chip
(about 343, 712 with the chat filling the window). Clicking it focuses the composer and shows
"Teaching it back · concept" with an × above it (about 899, 742) and the placeholder
"Explain “…” in your own words". Type any text and press Return: the user bubble gets the
small "Teaching it back" label, and the reply opens with a feedback card ("Getting there",
two in You got, one Missing, one Mixed up) and ends tagged `picture`/`partly`. Check
"Taught back “…”: getting there" in Activity and, in the request log, that the last user
message starts "Teaching it back · " and the system prompt has the "Teaching it back:"
section.

The teach-back offer: answer a lesson's quick check right (the reply is tagged
`understood`) and a card "That landed. Now explain it back" appears above the chips, with
**Teach it back** at about (817, 653) and × at about (893, 653) once scrolled to the end;
the chip row then has no Teach it back of its own. It must not show while a check is open,
after × (the chip comes back), or once the idea has been taught back in the chat (press
**I get it** after a teach-back reply to check).

What you know: the sidebar's **You** tab is at about (1280, 25). Picking the right option
in the first lesson logs "“…” landed" and the tab shows "1 landed", a line on how landed
becomes solid, and the row "Landed today · 1 of 1 check right"; a teach-back containing
"crank drives the cam" gets a `solid` feedback block (still landed: nothing on the day of
the lesson makes an idea solid). Each concept row reopens its lesson (so click the small
clock on the row, not the row, to open its history; the row moves up when the line under
the tally goes); **Start over** under "What has worked so far" asks "Forget these?" (Forget at
about 1340, Keep to its right) and empties `Learner/learner.json`. To see every status at
once, stop the app and add concepts to `Learner/concepts.json` in the same shape. Check
"What the learner already knows" in the request log.

Proof of learning (what only shows on a later day): after the lesson and its right pick,
`mnemo_stop`, copy the run's folder, and run `python3 scripts/age_learner.py
<copy>/Learner 172800` to make it two days old. Started on the copy, the empty chat shows
"1 quick check is due" and the You tab row ends "· ready to lock in"; **Review 1** and
the right option (they are shuffled: screenshot first) log "“…” is now solid", and the
idea's history starts "To master it: get it right on 2 more days, without help, and
explain it back." For the other path delete `Learner/checks.json` from the aged copy: the
pick-up card then offers the idea with **Lock in** (about 695, 432). It sends "Refresher ·
…"; the mock asks how often a valve opens in 600 crank turns, and a typed answer with
"300" is tagged `understood` and logs "is now solid" (`"kind": "recall"` with a `rested`
of about 172800 in `concepts.json`); any other answer is tagged `partly` and leaves it
shaky.

After watching: ask "Show me it moving: the cam and valve"; the mock replies with only an
animation, whose card ends with **Try a question on it** (about 828, 491). It sends "Give
me a quick check on “…”." (the mock answers that with its usual lesson).

Checking the checks: start the mock with `MOCK_WRONG="crank turns 100"` in its
environment and it answers that check wrongly when the app re-asks it without the key:
after the lesson's right pick the card ends "Taken out of reviews: Claude, answering it
without the key, said “100”." and Activity has "A quick check may be wrong". Without it
the mock agrees and nothing is logged. **Report a mistake** sits at the card's bottom right
(about 738, 542 on an unanswered review card with three options).

Complete the solution: ask "Give me a solution to complete on valve openings"; the mock
replies with a three-step worked solution whose step 2 has the gap (the text box at about
495, 306). Type "300" and press Return: "You wrote “300”: right." Aged two days, the
review shows the same numbered steps under "Complete the solution".

Research first: with the mock connected, press **Research first** by the depth picker
(about 372, 807; it turns yellow) or type `/res` and Return, then ask "Why does the
camshaft turn at half speed?". The chat shows the question and a card with three lines
(Researcher, Reviewer, Tutor): about 2.5 s in "Searching the web… · 2 pages found", about
12 s in the reviewer is checking, about 17 s in "Revising from the reviewer's notes (1 of
2)" with the notes under it (the mock's first draft cites a page no search returned), and
after about 30 s the lesson streams under a **Research paper** card ("Passed review · 3
sources · 1 revision"); **Read** (about 876, 62 once scrolled down, 878, 85 at the top)
opens the paper in the card. Check the request log: researcher (8 searches), reviewer (one
turn, 4 searches), researcher again (three turns), reviewer, then the tutor with "Research
paper for this chat" in its context; and `Papers/papers.json` beside `Projects`, whose
`chat` is set. Reopen the chat after a restart: the card is still there. A question with
"perpetual" never passes (about 45 s): the card ends in red with **Try again** and **Teach
without a paper** (about 383, 349), the paper card says "Did not pass review", and the
tutor's request then has no paper. **Cancel** (about 872, 145 under a one-line question)
returns to the empty chat and no further request is logged.

Pick up where you left off: seed `Learner/concepts.json` with concepts whose `last` is
more than 12 hours ago (shaky, landed, fading at 30 days, learning) before starting. The
empty chat shows the card under the review invite with **Strengthen**/**Lock in**/**Refresh**/**Continue**
on the right (about x 681–692, rows about 45 px apart from y 359). A click sends
"Refresher · …", titled by that line; the mock answers with a recall question. A new chat
shows the card without that idea.

Confidence: an open quick check shows **How sure are you? Sure Guessing** above the
options. Press **Sure**, then a wrong option: the bubble reads "My answer: “100” · I'm
sure", the mock answers with a confident-error reply, and Activity shows "Quick check: not
yet (was sure)". **Guessing** then the right option gives a "since you were guessing"
reply and leaves the idea **Shaky** in the You tab ("1 of 1 check right (1 a guess)").

Wrap up: in one chat ask "What is the four-stroke cycle?", then the camshaft question,
and answer its quick check; **Wrap up** appears among the chips (two concepts, no open
check). It sends "Wrap up · 2 ideas" (shown with a label over the bubble), the mock asks
for both, and any typed answer gets the **What you recalled** card (1 of 2 solid),
"Wrapped up: 1 of 2 recalled solidly" in Activity and status changes for both ideas.
The chat may not scroll to the bottom by itself: scroll down (button 5) over it.

Fill in the blank: ask "fill in the blank…" and the mock replies with a blank card (text box
in the sentence, **Check** disabled until something is typed). Type "double" and Enter: red
"not quite" with the answer and why, and "Fill in the blank: not yet" in Activity. "hlaf"
counts as right (misspelt); **I don't know yet** shows the answer as new. The You tab counts
each as a check, and `checks.json` gains a card with a `blank` key (due in a day if right).
Put in order: ask "put the strokes in order" and the mock replies with a **Put in order**
card: four chips (Intake, Exhaust, Compression, Power at about y 284), **Check** disabled
until all are placed. Each tap adds a numbered row above the chips (rows are about 38 px
tall, so the chips move down), and tapping a row takes it back. Check sends "My order: …";
the mock says "Close…" unless the order is right, the card marks each step with "goes N",
and the request log holds "They put \"Power\" before \"Compression\"". The review card is
centred, so it moves up about 19 px per placed step: screenshot between taps.

I don't know yet on multiple choice: the lesson's quick check (after "how does the valve
timing work?", scroll down) has **I don't know yet** under the options (about (267, 633)
once scrolled to the bottom); pressing it marks B "50" green with why, sends "My answer:
I don't know yet", and the mock replies "Good call saying so. Fresh angle…". Activity:
"Quick check: didn't know yet"; the deck card is due in 60 minutes. In a review the chip
sits under the options (about (372, 524) on a three-option card); afterwards **Ask Mnemo
about it** sends "I didn't know a quick check in my review: …".

Hints on these: an open blank shows a faint **Hint** pill at the right of the Check row
(about (771, 469) on a review card); pressing it shows "Starts with “h”, 4 letters" under
the sentence and hides the pill. An ordering card shows **Hint** next to **Check** until
every step is placed; it fixes the first step as a row marked "Given as a hint" (no ×)
and keeps the learner's picks after it. The answers end "· with a hint" / "· first step
given"; the request log holds "They took a hint first" / "was given to them as a hint",
Activity "…: right, after a hint", and the deck card `last_half: true` with its wait
unchanged. A finished review with a hinted right says "(1 with a hint)".

The You tab (sidebar tab at about (1302, 25)): a row with any history has a small clock
left of its chevron (about (1383, 182) for the first idea); clicking it opens the
timeline under the row without opening the lesson. Ways kept before `Way::at` existed
have no time and are left off: answer a lesson's check right (the mock tags the reply
understood) to get "Explained with an analogy: landed · just now".

Subjects: the mock tags its engine lessons `Engineering` (the four-stroke one in lower
case, to check tidying) and answers a question with "photosynthesis" or "plants" with a
`biology` lesson. Ask both in new chats, wait for each reply to finish (the engine one
streams for about 15 s), then open the You tab: one block per subject, newest first,
with "N of M solid" and a status bar, and older ideas with no subject under "Other
ideas". Clicking a header (its name, at about x 1270) folds it; the fold is gone after a
restart, the groups are not. The request log's context has "Subjects so far (…):
Engineering; Biology." With one named subject the tab keeps its status lists.

Reviews mix ideas: with due cards on several concepts the invite says "3 ideas, mixed
together." and each card's "From “…”" line changes from one card to the next (seed
`recall.due` so one idea's cards are the most overdue to see it). Edit `checks.json` only
while the app is stopped.

In a review a blank card shows the sentence with a text box at about (576, 404) for the
first card, **Check** and **I don't know yet** under it; Enter submits. A seeded deck can
mix `{"blank": {prompt, answers, why}, …}` and `{"quiz": …}` cards (a card's `recall`
needs `tries`, `remembered`, `last` and `last_ok`).

Memory cards: the mock's lesson ends with a "3 memory cards for later" card (fronts
only) and Activity shows "Made 3 memory cards"; `Learner/checks.json` gains three
`"card"` entries due an hour later. **Cards** in the header (`mnemo_cards`; a due badge
on Cards or Palace moves the buttons left of it by about 26 px) opens the panel, on its **Created by me** tab (260, 220; **Generated** at 396, 220, where
rows offer **Keep as mine**; rows of your own cards offer **More like this**, which opens a
new chat that the mock answers with three cards for the same pack; **Open cards** on a
reply's card opens the Generated tab). The tabs move the form down by about 110 px from
the places given here: Front at about
(550, 194), Back (550, 236), the palace picker (640, 274; its menu lists "Cars house · …"
once the palace has objects), the **Pack** field (500, 355) with the existing packs as chips beside it, **Add card**
(250, 396); once a pack exists, pills under the form (**All**, each pack, **No pack**) show
one pack, pre-fill the form's pack and offer **Review N in this pack** at the right of the
list's heading (the mock's cards are in a "Cars" pack); a card's bin asks **Delete** /
**Keep**. A card added by hand is due at once: the invite at the top reads "1 memory card
is due" and the Cards button carries the count. To review the lesson's cards, stop the
app and set their `recall.due` to 0. The review card shows the front with **Show answer**
and **Hint** (about 477, 426 on a one-line front): the hint is a yellow note, "In your
Cars house" with the object's picture, or the card's own words with a bulb. Enter turns
the card; **I remembered it** / **Half** / **I missed it** follow (keys 1 to 3 once focus
is off the composer). The idea's "From …" line must show only after the turn.

Code and 3D style: "show me the code…" gets a Rust code block from the mock (it should be
a white outlined card in ink colours); open a `.rs` file with `--project <folder>` for the
file viewer. In 3D, a clicked part gets a yellow wash and a black outline, a hovered one an
olive outline; move the mouse off the model to see the selection alone.

Mixed practice: write `Learner/concepts.json` by hand (evidence flattened into each
`seen` entry) with solid ideas from two or more chats, last seen days ago. The empty chat
shows **Mixed practice** below the pick-up card; **Start** sends "Mixed practice · N ideas"
and the mock answers with the camshaft quick check. Check that no "Explained … · <idea>"
line shows under the open check, and that it appears once the check is answered.

Prerequisites: the mock's camshaft lessons say they build on "The four-stroke cycle",
and "I'm lost on the four-stroke cycle" teaches that one (confused). Ask that first, then
the camshaft question in a new chat and "I don't get it": the mock's log shows "“Why the
camshaft turns at half speed” builds on: The four-stroke cycle (learning)…" (written as
\u201c… in the JSON), and the You tab shows "Builds on The four-stroke cycle (learning)".
To see the pick-up card, stop the app and move both concepts' `last` (and `seen` times)
back a day or more: the four-stroke cycle comes first, "“Why the camshaft…” builds on it".

Calibration: a due review also shows the "How sure are you?" row. After answering with
**Sure**, the You tab's **How well you judge** counts it ("When you're sure 1 of 2
right"); the advice line appears after three sure (or three guessing) answers. To get
there quickly, stop the app and append `{"at": …, "kind": "check", "right": false,
"sure": true}` entries to a concept's `seen` in `Learner/concepts.json` (the evidence is
flattened into each entry; a malformed file loads as empty).

Rule one out: the same row ends with **Rule one out** while more than two options are
left. Pressing it strikes one wrong option ("Ruled out", with its why) and, with the mock's
three options, hides the button. Picking the right one then sends "My answer: “50” · 1
ruled out", and Activity shows "Quick check: right, after a hint".

Hints: a reply without a quick check (a refresher's recall question is easiest) shows
**Hint** between **I get it** and **Teach it back**. Each reply moves it to **Another
hint**, then **Show me**, then hides it; the mock answers each step. **Show me** puts the
composer in attempt mode (a banner with **I can't start**); type a try and press Return,
or press **I can't start**, and the mock answers with the worked steps. With the 3D
workspace open the chips wrap onto two lines.

Before a lesson (asking what the learner already knows): the depth picker is at the left
of the composer's bottom row (about 255, 807; **Working** is then at about 241, 726). On a
fresh projects folder at Working depth, `mnemo_ask "Teach me how valve timing works" 6`
gets one line and the **Before we start** card with two questions (options about 40 px
apart from y 295 and y 484, **I don't know yet** at about (266, 412) and (266, 601),
**Start the lesson** at about (271, 644), greyed until both have an answer, **Skip** at
about (376, 644)). A pick turns yellow and can be changed. **Start the lesson** sends
"Before we start:" with a numbered line each; the card then marks every question like a
quick check and says "1 of 2 known already" (scroll up, button 4, to see it). The mock
pitches the lesson by the picks: "Twice" and "Bumps on a turning shaft" (both right) get
the harder part (`start` `ahead`), one of them the gap only (`gaps`), anything else or
**Skip** the full lesson from the basics (`basics`); the line under the lesson ends
"· filling the gaps in what you know" and Activity has "Before the lesson: 1 of 2 known
already" and "Lesson on “…”: filling the gaps in what you know". The request log holds
"This message opens a new chat at Working depth (nothing is recorded for this learner
yet)" with the first message and "The learner answered the questions asked before the
lesson (1 of 2 right)" with the answers. Nothing from the card may reach
`Learner/checks.json` or `concepts.json`. A second lesson in a new chat (the mock tags its
lessons Engineering, now recorded) and any lesson at Overview depth start at once, with
no card. The key is not kept between projects folders: connect again after each fresh
start.

Check reviews: answering a quick check writes `Learner/checks.json` (a miss is due an hour
later). To review without waiting, stop the app, set a card's `recall.due` to 0 (or add a
card in the same shape), and start it again: the empty chat shows "N quick checks are due"
with **Review N** at about (685, 389). The review card is centred; options are shuffled,
so take a crop (`520x330+295+220`) before clicking one. After a pick: **Next**/**Finish**,
then **Ask Mnemo about it** (misses only) and **Open the lesson** (cards with a chat) in a
row under the options. A missed check says "It comes back at the end of
this review." and is asked again after the others as "Try again · 1 of 1" (no How sure
row; **Finish** only on the last card of the queue; at most three asks per check); the
finish card then adds "The one you missed came right on another try." The mock's quiz has one other version: after a right pick in the lesson, the review (on an
aged copy) asks "A camshaft has turned 30 times…" under "A new question on an idea you
got right last time." (right option: 60). Check the new `due`
in `checks.json` (an hour after a miss that was not put right, a day after one that was,
the next ladder step after a right first answer) and "Reviewed N quick checks" in Activity. With checks
due, the Chats button carries a count badge (Chats is then about 721, 22 in the wide
layout; hover it twice for "N quick checks due for review"), and Past chats opens with
the **Review N** invite at about (862, 131); starting it from a chat with messages opens
a new chat. Closing a review with × after answering some logs "Reviewed 1 of 3 quick
checks" with "Stopped part-way: 2 still due for next time" (click the step to see it).

Keyboard answers: after `mnemo_ask`, the composer still has focus, so `mnemo_key 2` picks
B on the reply's quick check (count "My answer" in the request log) while `mnemo_type a`
must only type. Click an empty spot (about 1050, 300) to drop focus, then `mnemo_key c`
picks C. In a review, a letter or digit picks, `mnemo_key Return` is Next / Finish / Done
and `mnemo_key Escape` closes it (focus must be off the composer for letters and Esc).
Move the pointer off the card first (`xdotool mousemove 1050 150`) or the option under it
shows hovered in the screenshot.

Slash commands: click the composer (555, 772) and `mnemo_type "/"`: the menu opens above
the text (on an empty chat only `/review`, `/cards` and `/new` can run; the rest are greyed with
why). After a lesson, `/s` lists steps, story and song; `mnemo_key Down` then
`mnemo_key Return` sends "I don't get it yet. Can you explain it as a story?" (check the
request log). `/tea` + Return enters teach-back mode, and typing must still land in the
composer (it keeps focus). `/qu` and the send button sends the quick-check request;
`mnemo_key Escape` closes the menu and clears the text; "/etc" + Return is sent as a
message. With a check open, `/hint` is greyed "Answer the open check first".

An empty answer sends nothing (count `<answer>` in the request log); with the mock stopped
the card shows a grey "Claude couldn't mark it" line and the walk goes on. Check the finished card, the
"Walked the … house" step in Activity and the `recall` fields in `palace.json`.

Editing: open an object (click it in the house card), press **Edit**, and crop the card
(`345x620+745+60`) to find the fields. Click a field, `xdotool key ctrl+a` (wait 0.2 s after
the click or it misses), then `mnemo_type`. Pickers open a menu below them; take a
screenshot to find the option. After **Save** check `palace.json`: a new topic adds a
house in the next style, and `recall` moves with the item. The house card's pencil opens
the topic and style form; a topic another house has shows a red "There is already a …
house." line. Changing a picker shows a "Describe it as “…”" chip under the pickers (not
before); pressing it rewrites the picture in words. To check the chat card after edits,
rename or move an object (or edit `palace.json` with the app closed, keeping its `chat` and
`first_title`) and reopen the lesson's chat: its row shows the new title and "Now in the …
house", a removed one reads "No longer in your palace", and clicking a row opens it.

Spaced repetition: seed `recall` on some items (`{"tries":1,"remembered":1,"last":<now>,
"last_ok":true,"streak":1,"due":<now + days>}`) so only part of the palace is due. With
every house shown, **Review N due** is the accent button at the right of the controls
(about 1028, 833); a focused house shows **Review N due** then **Walk & recall**. Check the
due labels in the house card, the stop line naming the house when a review crosses houses,
and the `due` / `streak` values afterwards.

The due badge sits on the chat's Palace button (it widens the button: Palace is then about
915, 22 in the chat layout) and on the Memory palace tab; hover the button with two
`xdotool mousemove` calls and wait ~2 s for its tooltip.

Explainer videos (the mock reply's storyboard is Design and Technology, three scenes): also
export `GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8765` and `MNEMO_VIDEO_POLL_MS=1000` before
`mnemo_start`, and put a fake `xdg-open` first on `PATH` that logs its arguments (Play opens
clips with it). With no video key the card ends in **Connect**; the key box then has focus:
`mnemo_type test-gemini-key`, `mnemo_key Return` saves it. Until the learner has made one
video at the current price, the card then shows the estimate ("Charged to your Gemini
account: about $1.68 for 24 s of video", plus the price and when it was checked) and
**Make video**; nothing is sent to `/v1beta/interactions` before that press (check the log
stays empty of it). After the first one, `Settings/video.json` has `approved` and `spent`,
and the next lesson's video starts on its own (restart the app first: the same storyboard
reuses this session's clips). A wrong key gives each scene a red "rejected the API key"
line and **Try again**. Each mock clip is ready after 3 polls, so take one screenshot ~2 s
later (Making…) and one ~8 s later (Ready + Play). Check `<projects-dir>/../Videos/<chat>/
*.mp4`, the "Make video" step in Activity (with its cost note) and the request body in the
log (`model`, `response_format`, the style text and "Avoid:" in `input`). Odd mock jobs
return the clip inline and even ones as a link, so a three-scene video uses both. To check
Try again's estimate, delete one scene's MP4 and the joined one, restart and reopen the
chat: the card prices only the missing scene. **Video AI** shows the price and this month's
estimate. A scene whose visual contains `BLOCKME` comes back as held by the safety filter.
To check **Cancel**, start the mock with `MOCK_VIDEO_POLLS=40` (clips then take ~40 s) and
seed `Settings/video.json` with `"approved":{"gemini-omni-1.2-flash":0.07}` so the video
starts on its own; while the scenes say Making… the card ends in **Cancel** (at the right
of the last card line). After pressing it (`mnemo_click x y 0.15` for the "Cancelling…"
frame), each scene reads Cancelled within about a second, the log has one
`POST /v1beta/interactions/<id>/cancel` per clip, no MP4 is saved, the Activity step is
finished (not failed) with the "Cancelled by the user" note, and **Try again** starts new
jobs. To check retrying, start the mock with `MOCK_VIDEO_FLAKY=3` (the first three starts
get 429 with `Retry-After: 3`, each clip's first poll gets 503): scene 1 reads "Gemini is
busy. Trying again in 3 s…" for about 9 s, the log shows six `POST /v1beta/interactions`
(three refused, three made) and the video still ends Ready. `MNEMO_VIDEO_RETRY_MS` sets
the first backoff wait (default 2000). To check the monthly limit, seed `video.json` with
`"spent":{"<YYYY-MM now, UTC>":4.2},"monthly_cap":5.0` (plus `approved`): the next lesson's
video isn't started (no `/v1beta` request in the log), the card shows the red limit line
with a greyed **Make video**, and Activity has a failed "Make video" step. Pick **$10** under
**Monthly limit** in **Video AI**, close the panel, and **Make video** works again.
Narration: press **Narration: on** in **Video AI** (it reads "off (music only)" and
`video.json` has `"narration":false`); the card's line gains "no narration", and after
**Make video** each logged `input` ends its audio part with "music only; no narrator" and the
clips get a different storyboard id from the spoken version (the mock lesson, with its
`cast`, is `b7e2d41b` spoken). Consistent look: the card shows "In every scene: A bright
orange camshaft…"; with clips slowed (`MOCK_VIDEO_POLLS=15`) scenes 2 and 3 read "Waits for
the first scene, to keep the same look" while scene 1 is Making…. In the log, the first
`POST /v1beta/interactions` has a string `input` and `text_to_video`; the next two come after
scene 1's last poll, with `input` as `[text, image]` items (a 1280×720 PNG, base64) and
`reference_to_video`. Start the mock with `MOCK_NO_REFERENCE=1` to refuse those with a 400:
each is then sent once more as `text_to_video` and the video still ends Ready. When the last scene lands the scenes are joined
into `<storyboard id>.mp4` and the card ends in **Play video** (check it with `ffprobe`: the
mock clips are 2 s each with H.264 + AAC, so three join to about 6 s). To check the no-ffmpeg
path, start the app with `MNEMO_FFMPEG=/nonexistent/ffmpeg` and press **Join into one
video** (shown when the clips exist but the joined file doesn't): the card shows how to
install ffmpeg, with **Try again**. Reopen the chat after a restart: finished clips
show Ready from disk.

In-app player: with a made video, press **Play video** (or a scene's **Play**) with no
wait (`mnemo_click x y 0`) and take `mnemo_frames prefix 6 0.6 <card crop>`: the first frame
says "Loading…", then the picture and the time move. The mock clips are ffmpeg test
patterns, so frames differ visibly. After the end the button reads **Replay**; click the
slider's middle to seek (about 0:03 of 0:06), **Pause** must hold the time. `pgrep -c
ffmpeg` is 1 while playing headless (the sound process needs an audio device, which the
container lacks) and 0 after closing the player or its tab. For a video file in Files, write
`mnemo-project.json` (`{"name":…,"created":0}`) in a folder under the projects dir, put an
MP4 in it and start with `--project <folder>`. Keys: call `_mnemo_env` first (it sets
`DISPLAY`), `xdotool windowfocus --sync $(mnemo_window)`, then `xdotool key space` (the
button turns to **Play**), `f` (the player fills the window on black, hint ends "Esc back
to the chat"), `Right` (the time jumps 5 s), `Left`, `Escape`. Then click the message box and
type: the text must appear there and the video must not move.

Review reminders: put a fake `notify-send` first on `PATH` that appends its arguments to a
log (`printf '%s|' "$@" >> log`), `export PATH=…` before `mnemo_start`, seed due objects
and delete `Palace/reminders.json`. Then start `xeyes` and `xdotool windowfocus --sync` it
so Mnemo loses focus, wait about 70 s (the check runs once a minute) and read the log
(with quick checks due too, the title is "Time for a quick review" and the body counts both),
`reminders.json` and the "Review reminder" step in Activity. `export DISPLAY=:99` before
calling `xdotool` yourself.

Camera glides between stops: click the grade button with no wait (`mnemo_click x y 0`), then
`mnemo_frames prefix 8 0.2 655x735+443+52` and read the sheet: the first frames still show
the old stop, the middle ones a step back, the last ones the new object. Then take a full
shot of each stop a few seconds after grading to check nothing hides the outlined object.

Local AI and the AI team: the mock also speaks the OpenAI chat API without a key. **AI
team** in the footer (about 688, 844 before anything is connected; the footer's text
changes with what is connected, so crop it first) opens the card above the composer. Its
address box is at about (420, 711), **Find models** at (854, 711); with nothing listening
on the default address a red line appears and the card grows, moving the box up about
38 px. Click the box, `xdotool key ctrl+a`, type `127.0.0.1:8765/v1`, Return: "2 models
found" with a list that opens upward (llama3.2 at about 795, 660). Picking one shows
"Local AI connected · llama3.2", writes `Settings/ai.json`, and with no Claude key sets
the model list to **Local AI**; the next question is a `POST /v1/chat/completions` in the
request log (model `llama3.2`, a `system` message first, no `x-api-key`) and Activity
says "Answered by llama3.2". **Team: off** (about 245, 627 once a local AI is connected)
turns the team on: five seat rows appear, each with a list of AIs, and the footer link
reads "AI team: on". Close the card and ask "Does higher octane petrol give more power?":
the line above the reply goes "Orchestrator: choosing who answers…", "Orchestrator →
Tutor: writing…" (the first draft, which says petrol "holds more energy", streams in),
"Orchestrator sent it back → Tutor: writing it again (1 of 2)…" (the draft is cleared),
and the finished reply ends with "Orchestrator → Tutor · sent back once, then passed"
(hover it for why). The log holds five requests: route, draft, check, the rewrite (its
last message starts "The orchestrator checked the draft reply above") and a second
check. A question with "stubborn" is sent back every time: three drafts, two checks, then
"sent back 2 times, the limit: this is the last version", about 15 s in all (take
`mnemo_frames` from about 4 s in to see the stages). "Give me a quick check on camshafts"
goes to the Quiz maker. For a mixed team, stop the app, write `Settings/anthropic.key`
(`sk-ant-test-key-1234`) and set `"orchestrator": "haiku", "examiner": "local"` in
`ai.json`: the log then shows the route and the check on `/v1/messages` with
`claude-haiku-5-5` and the draft on `/v1/chat/completions`. **Disconnect** leaves a seat
set to Local AI marked "Not connected: the chat's AI steps in". With the 3D workspace
open the card's seat rows drop their descriptions and still fit.

## Exploring the palace on foot

With a palace on screen (`mnemo_palace`), **Explore on foot** is in the controls under the
view (about 991, 833 in the workspace). Click the view once so no text box has the keys,
then hold a key with `xdotool keydown w; sleep 6; xdotool keyup w` (after
`xdotool windowfocus --sync "$(mnemo_window)"`). The software renderer draws about five
frames a second and the first frame after a rest takes about a second, so a hold under
two seconds may not move at all: hold for several seconds and compare screenshots. `e`
asks about the object in reach (its outline and the prompt at the bottom show which);
the answer box then has focus, so `xdotool type`, `Return` to reveal, and the grade
buttons are in the card at the top right. **Upstairs** / **Downstairs** show at the bottom
left inside a house with more than one floor (18 objects make a second floor). The frame
rate of the last stretch walked shows next to **Leave**; here it is far under 60, so the
moving view drops to 50% detail (a screenshot while a key is held is soft on purpose, one
taken at rest is sharp). To compare builds, time a walk with the `walk_bench` example.

## Workflow

1. Make the change and build (`mnemo_start` builds).
2. Drive the app to the state you changed (click, type, ask, scroll).
3. Take a full screenshot first to find coordinates, then crops of the part you changed.
4. Read the images and compare with what you meant to build. Check alignment, clipping,
   wrapping, overlap, colours and text.
5. For anything that moves, take a frame sequence and check every frame.
6. Fix, rebuild, repeat. Stop the app when done.

For the 3D model alone, the snapshot example renders PNGs without a window:
`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -q -p mnemo-app --example snapshot -- <out_dir>`.
For chat animations, `cargo run -q -p mnemo-app --example animation_frames -- <out_dir>`
renders contact sheets without a window (see the `chat-teaching-animations` skill).

## Mistakes made before (avoid them)

- Xvfb dies when the container restarts; `mnemo_start` restarts it.
- Typing without `xdotool windowfocus --sync` did nothing, and the check wrongly concluded
  typing was broken.
- A crop at the wrong height showed only text and missed the card under it: take a full
  shot first.
- Clicks taken from a cropped screenshot missed their buttons because the crop's offset
  was not added back: screen y = crop y + the crop's top. Read coordinates from full
  shots.
- Running `xdotool` from a fresh shell without `source scripts/headless.sh` (or
  `DISPLAY=:99`) fails with "Can't open display".
- Software rendering runs at a few frames per second, so animations advance slower than
  real time; judge timing from the frame sequence or the contact sheet.

Voice input without a microphone or a model: a container has neither, so start the app
with `MNEMO_VOICE_MOCK="some words"` (recording captures nothing and "Whisper" returns
those words after 1.5 s) and `MNEMO_WHISPER_URL=http://127.0.0.1:<port>` pointing at any
local server that answers `GET /ggml-base.bin` (send it slowly, a megabyte every quarter
second, to see the progress bar; with the variable set the SHA-1 check is skipped). Never
download a real model in a check. The microphone is left of Send (about 854, 807 in the
chat layout); before setup it opens the **Voice input** card above the composer, as does
**Voice input** in the footer (about 757, 844; the footer's links move with its text, so
take a crop of it first). **Set up Whisper** is at about (837, 689):
check "Downloading the Base model · 12 of 40 MB" with its bar and **Cancel**, then
"Whisper is ready · Base model", the file in `<projects-dir>/../Models/whisper` and
"Set up Whisper for voice input (Base model)" under Voice in Activity. Then the
microphone: "Listening · 0:03" with level dots and **Discard** above the text and a red
stop button; pressing it shows "Writing down what you said, on this computer…", then the
words in the composer (not sent) and "Wrote down N spoken words with Whisper" in Activity.
Once ready, **You speak** sits under the model (its menu at about 360, 714, the card open
from the footer link); pick Português (about 320, 310 in the open menu) and check
`"language": "pt"` in `<projects-dir>/../Settings/voice.json`. A stand-in model file (any
bytes named `ggml-base.bin` in `Models/whisper`) is enough for the ready card with the mock.
Stop the server and press **Remove model** (about 849, 714 before the language row was
added; take a crop first), then **Set up Whisper**, to see the error in red and **Try
again**. Words while speaking: with the mock they appear one every 0.4 s in italics under
"Listening". Palace walk: **Add an example** on the empty palace, **Walk & recall**, and the
walk card's microphone sits right of the answer box (about 1058, 200); the words land in
that box. Blank: in a chat, "fill in the blank please" (as a second message: a first one may
get the research-paper lesson), scroll down; the microphone is right of the gap (about 586,
596). Its Listening line shows above the composer and the chat scrolls up, so stop it with
the composer's red button (854, 807), not the blank's. The real engine can be tried from the command line
with `cargo run -p mnemo-voice --example transcribe -- <model> <wav>`.

Talking with Mnemo (`talk.rs`): the wave button is right of the microphone (about 853, 807
in the chat layout). Before Whisper and a voice are set up it opens the **Voice input**
card, whose **Talk with Mnemo** part has the voice list and **Set up voice** (about 846,
673 when Whisper is ready; the card grows, so take a full shot first). Serve the voice from
a local folder with `MNEMO_VOICES_URL=http://127.0.0.1:<port>`: it must answer
`GET /silero_vad.onnx` and `GET /<archive>.tar.bz2` (the voice is
`sherpa-onnx-supertonic-3-tts-int8-2026-05-11`, 123 MB; the archives come from sherpa-onnx's GitHub releases,
`tts-models/`, and `silero_vad.onnx` from `asr-models/`, both reachable from a container).
Throttle the server to see "Downloading the voice · 12 of 123 MB" and **Cancel**; then
"Unpacking the voice…", "Voice ready · Female voice 1" and the folder in
`<projects-dir>/../Models/voices`. With `MNEMO_VOICE_MOCK` set the learner "says" the mock
text once: the line above the text goes Getting ready, Listening (level dots), Hearing
you, Writing it down (about 3.6 s), Thinking, Speaking with **Skip** and **Stop talking**,
and the message is sent by itself. The real voice speaks it when it loaded (a container
has no speakers, so a clock plays the sound away at real speed); a stand-in voice folder
is read as silence. Activity then shows "Answered aloud N s after you stopped talking"
with the parts of the delay, and the request log has the tutor's spoken-reply note
("talking with you out loud"). In the workspace layout (430 px chat) the
composer's controls take two lines (wave about 349, 790 before connecting), the talk line's
hint sits under it and the card's buttons sit under their lists. Set `MNEMO_TEST_VOICES` to
a folder holding the unpacked Supertonic voice and `silero_vad.onnx` to run the real-voice and real-detector tests in
`mnemo-voice`; without it they skip.
