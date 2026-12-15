---
name: mnemo-ui-conventions
description: Required conventions for building or changing any part of the Mnemo iced 0.14 user interface (chat column, viewer controls, run panel, editor, sidebar, cards, buttons): the claude.ai-style light palette and style helpers in ui.rs, the message/update/view structure, layout rules and the iced 0.14 API pitfalls already hit. Use whenever a request adds or restyles a screen, panel, button, card or other widget.
---

# Mnemo UI conventions (iced 0.14)

The app's look comes from Garcy Studio's site (an Awwwards Site of the Day, picked at
random): a warm paper off-white page, black ink, and one acid-yellow highlight
(`#F9FC50`). Cards, chips, inputs and the composer have crisp 1.5 px black outlines and
hard, unblurred offset shadows (`ui::hard_shadow`) that sink in when pressed, like paper
cut-outs; chips and primary buttons are fully rounded pills that turn yellow on hover.
Big headings use the bundled heavy display face `ui::DISPLAY` (Inter Display ExtraBold,
SIL OFL, `assets/fonts`). Follow this so new screens look like they belong.

## Mandatory rules

1. **Use the palette and style helpers in `crates/mnemo-app/src/ui.rs`.** Never write a
   colour inline in a view.
   - Colours: `BG` (page), `SIDEBAR_BG` (warmer paper), `EDITOR_BG` (white cards),
     `TEXT`, `MUTED` (secondary), `FAINT` (hints), `LINE` (black outlines), `BORDER` and
     `GUIDE` (quiet dividers), `HOVER`, `SELECTED` (yellow highlighter on a selected
     row), `ACCENT` (acid yellow, **a fill only**: primary buttons, active toggles,
     badges, selection), `ON_ACCENT` (black text and icons on it), `ACCENT_INK` (where
     an accent colours text or an icon on paper: yellow would not read), `LINK`, `OK`,
     `BUSY`, `BAD`, `USER_BUBBLE` (pale yellow).
   - Never put white text on `ACCENT`; for text on any fill use `ui::on(fill)`.
   - Sliders always take `.style(ui::slider)` (ink rail, yellow handle); every button
     takes a style (`ui::chip`, `ui::round`, …): iced's default is a flat yellow box.
   - Code shows in ink colours on white: highlight with iced's `Base16Ocean` and map each
     colour through `ui::code_colour` (the file viewer does this; chat code blocks go
     through `chat::PaperCode`, a markdown `Viewer`). Never use iced's dark code block.
   - Button styles: `ui::chip` (small secondary), `ui::pill(active)` (toggles),
     `ui::round(colour, enabled)` (primary, filled), `ui::row_button(selected)` (list rows), `ui::toggle_chip(active)` (header toggles),
     `ui::icon_button`, `ui::file_tab(active)`.
   - Containers: `ui::editor_panel` (white card with border), `ui::sidebar_panel`,
     `ui::composer_box`. Inputs: `ui::filter_input`, `ui::quiet_pick`, `ui::quiet_menu`.
   - Pieces: `ui::icon`, `ui::swatch`, `ui::line`.
2. **One primary action per area**, in `ACCENT` with `ON_ACCENT` text; everything else is a chip
   or pill. When a choice has a suggested answer (Claude's mark on a palace walk), make the
   suggestion the primary button rather than adding a second accent; the others stay
   chips, so the learner can still pick them. Follow-ups under a chat reply (**I get it**,
   **Explain it another way ▾**) are a chip and a `quiet_pick`, never accent: they sit
   only under the latest finished reply, and a choice sends an ordinary learner message
   (`Message::ChatSuggest`) so the conversation shows what was asked.
3. **Text sizes:** 15 for chat text, 14 for titles and primary buttons, 13 for labels and
   captions, 12 for small controls and hints. Titles are semibold
   (`Font { weight: Weight::Semibold, ..Font::DEFAULT }`).
4. **Layout that never breaks at 1440 × 860:** no wrapping in toolbars (`wrapping(None)`
   on button text), right padding beside scrollbars so rows aren't covered, one line per
   axis in inspectors, long paths shortened in status messages.
5. **Every new message goes through `Message` in `main.rs`**, handled in `update`. Views are
   functions `fn view(app: &App) -> Element<'_, Message>` in their own module. Subscriptions
   (`iced::time::every`, `iced::window::frames()`) run only while needed.
6. **Check every change in the running app** (`headless-app-verification` skill) and run
   `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings) and
   `cargo test --workspace`.

## Structure

- `main.rs`: `App` state, `Message`, `update`, `view`, `subscription` and the layout. By
  default the chat fills the window (content centred at `chat::READING_WIDTH` = 760) next
  to the sidebar on Activity; with `workspace_open` (the chat's 3D button) the chat narrows
  to `chat::WIDTH` = 430 and the 3D workspace (viewer, run panel, editor, file tabs) sits
  in the middle. A new screen goes in one of these places, not a new top-level column.
  Anything in the chat must fit 430 px: a row of lists and buttons that doesn't measures its
  width with `responsive(..).height(Length::Shrink)` and goes onto two lines below a
  threshold (the composer's controls, `voice_ui::card`'s list and button, the talk line).
- `chat.rs`: chat column, Markdown replies (`markdown::view` with `markdown_settings()`),
  animation, palace and video cards (a card's settings open inside it, like the video card's
  **Video AI** panel), composer (Enter sends, Shift+Enter new line), suggestions.
- `voice_ui.rs`: the composer's microphone (`mic_button`, left of Send: a quiet icon that
  becomes a red stop button while listening), the wave button beside it for talking with
  Mnemo (`talk_button`, a dark round button while talking), the line above the text while
  listening, writing down or talking (`banner`, `talk_banner`, inside the composer's
  `above` column) and the **Voice input** card above the composer (`card`, with its **Talk
  with Mnemo** part; like the Connect Claude card, only one of the two is open). An app-wide setting gets a card there, opened from a link in the footer.
- `cards.rs`: the memory cards panel (shown in place of the messages, like Past chats,
  from the header's **Cards** toggle), a card's faces in a review, and the card under a
  reply that made some. A panel with a form keeps its text in one `Form` struct on `App`
  and one wrapped message enum (`Message::Card(FormMsg)`).
- `slash.rs`: the composer's slash commands as a pure list (`slash::matches` over a
  `Ctx`); `chat::slash_menu` draws them inside the composer, above the text.
- Anything that spends the learner's money (paid video clips today) shows its estimate in
  plain words next to the button that starts it ("Charged to your Gemini account: about
  $1.68 for 24 s of video"), says the estimate's price and when it was checked, and starts
  on its own only after the learner has pressed that button once at that price. Show the
  month's estimated total in the feature's settings panel. While paid work runs, show a
  **Cancel** chip (`ui::chip`) in its place that turns into a disabled "Cancelling…" once
  pressed; cancelled is not a failure. A spending limit the learner set is enforced before
  starting, automatic starts included: say why in red on the card and grey out the button.
  Work held back on purpose (a scene waiting for the first one) says why on its own line
  in `MUTED` ("Waits for the first scene, to keep the same look"), never a bare "Queued".
- `engine_run.rs`, `engine_captions.rs`: run panel and caption card. `editor.rs`: engine
  editor. `palace_view.rs`: the memory palace (its own `PalaceMsg` wrapped in
  `Message::Palace`, its own camera and scene, cards over the 3D view). Its `update`
  returns an `Option<WalkReport>` when a recall walk ends, and `main.rs` logs it in
  Activity: a sub-view hands results up as a return value rather than reaching into app
  state. To frame one part instead of the whole scene, set `Viewer::frame_part`;
  to glide there, set `Viewer::camera_move`. Camera animations run on
  `iced::window::frames()` subscribed only while they are under way, and take their
  progress from elapsed time (not frame counts) so slow renderers finish on time.
- Counts on buttons and tabs use `ui::count_badge(n)` (accent pill, "99+" past 99), shown
  only when n > 0; explain them with an iced `tooltip` styled `ui::tooltip_box`. A count
  that changes with the clock needs a slow `iced::time::every` subscription (only while
  something can change) so it redraws while the app is idle.
- System notifications go through `mnemo_app::notify::send` (never a new crate), only when
  the window is not focused (track `window::Event::Focused`/`Unfocused` with
  `iced::event::listen_with`), rate-limited, logged in Activity, and with a visible
  control to turn them off. `sidebar.rs`: Files, Activity, You (what the learner knows and how they learn best) and Part. `viewer.rs`: the 3D shader widget.
- A long sidebar list grouped under headings (the You tab's subjects) uses a header
  button styled `ui::row_button(false)`: `CHEVRON_DOWN` when open and `CHEVRON_RIGHT` when
  folded, the name in `SEMIBOLD`, a short count on the right in `MUTED`, and, if useful, a
  4 px bar of status segments (`Length::FillPortion(n)` each) under it. Folding is
  session state on `App` (a list of folded keys), not saved. Group only when there are
  two or more groups.
- Library code that examples or tests need without the app lives in `lib.rs` modules
  (`animations`, `stroke`, `engine_sound`, `renderer`, `viewer`); app-only views stay in the
  binary.

## iced 0.14 pitfalls already hit

- `Column`/`Row` have no `push_maybe`: use `if let Some(x) = … { col = col.push(x) }`.
- Widget state (a text editor's focus and cursor, a scrollable's offset) is matched by
  position among its parent's children. Pushing something before a stateful widget only
  sometimes (a banner, a menu) moves it and resets that state: the composer lost focus
  whenever the slash menu opened or closed, and the next keys went nowhere. Put the
  optional parts in one wrapper that is always there (the composer's `above` column),
  so the stateful widget keeps its index.
- `Padding` doesn't take `[a, b, c, d]`: use `Padding { top, right, bottom, left }` or
  `[vertical, horizontal]`.
- Closures that capture a loop variable for `on_press` or styles need `move`.
- `canvas` needs the iced `canvas` feature (enabled). Text in a canvas: `canvas::Text` with
  `align_x: text::Alignment`, `align_y: alignment::Vertical`, `size: Pixels`.
- `LineDash` borrows its segments: use a `&'static [f32]` such as `&[4.0, 4.0]`.
- iced's wgpu device allows only two bind groups per pipeline (see `3d-model-quality`).
- Hover-only controls: wrap the element in `mouse_area(...).on_enter(..).on_exit(..)` and
  keep a `Space` of the same height when hidden, so the layout doesn't jump.
- Keys that act on what is shown (answer keys): the composer's `text_editor` captures
  every key while focused, so a global `iced::event::listen_with` only sees keys when
  nothing has focus (skip `event::Status::Captured`). For keys that should also work from
  the composer, return `text_editor::Binding::Custom(..)` from its `key_binding` closure,
  only for keys that would act right now and only while it is empty, so typing is never
  eaten. Subscribe the listener only while there is something to act on.
- A small button inside a row that is itself a button (the You tab's history clock in a
  row that opens the lesson): iced's button lets its content handle the press first and
  stops if it was captured, so the inner button acts alone. It still works when the
  outer button is disabled (`on_press_maybe(None)`).
- Focusing an input after a message: give it an id (`text_input(..).id(ID)`,
  `text_editor(..).id(ID)`) and return `iced::widget::operation::focus(ID)` from `update`.
- A large enum variant (e.g. `markdown::Content`) inside a `Vec` triggers clippy's
  `large_enum_variant`: box it.
- Tooltips that follow the pointer over the 3D view: set `track_pointer: true` on the
  `Viewer`; it then sends `ViewerMessage::HoverAt(part, point)` on every move over a part.
  Put the card in a `Stack` layer inside a container padded by the point.
- A card over the 3D view does not stop clicks reaching the view below: wrap it in
  `mouse_area` with an `on_press`, and use `on_enter`/`on_exit` to hide the tooltip while
  the pointer is on the card.
- iced 0.14 can't end a line with "…" (no ellipsis in `iced_core`), so clipping a
  one-line label cuts it mid-letter. For a title beside buttons, use
  `responsive(..).height(Length::Shrink)`, measure with `ui::text_width(s, size, font)`
  (the same text engine that draws it) and shorten with `ui::ellipsize(s, room, width)`;
  when it was shortened, put the whole text in a `tooltip` (see `chat::header_title`).
  `responsive` fills its parent's height unless told `Shrink`, which would stretch a row.
