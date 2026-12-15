#!/usr/bin/env bash
# Drive the Mnemo app in a headless Linux container: start it under Xvfb with software
# Vulkan, click, type, ask the chat a question, and take screenshots or frame sequences.
#
#   source scripts/headless.sh
#   mnemo_start                      # builds, starts Xvfb :99 and the app, waits for its window
#   mnemo_ask "How does the engine work?" 12   # types into the chat, sends, waits 12 s
#   mnemo_chats                      # show or hide the list of past chats
#   mnemo_3d                         # open or close the 3D workspace (closed at start)
#   mnemo_cards                      # show or hide the memory cards panel
#   mnemo_palace                     # show the memory palace (opens the workspace)
#   mnemo_shot out/chat.png          # whole screen (1440x860)
#   mnemo_shot out/card.png 420x340+0+400      # a crop: WIDTHxHEIGHT+X+Y
#   mnemo_frames out/anim 6 0.5 420x340+0+400  # 6 crops 0.5 s apart + out/anim_sheet.png
#   mnemo_click 200 411              # left click at x, y
#   mnemo_scroll up 3                # up explodes the model, down pulls it back together
#   mnemo_stop
#
# Needs: Xvfb, xdotool, ImageMagick (import, montage), mesa lavapipe
# (/usr/share/vulkan/icd.d/lvp_icd.json). Screen coordinates are for a 1440x860 screen.
#
# The app starts with the chat filling the window next to the Activity panel; the 3D button
# opens the workspace and narrows the chat to a 430 px column. MNEMO_LAYOUT (chat or
# workspace) tracks which, so the helpers click the right places; mnemo_3d keeps it in step.

: "${MNEMO_ROOT:=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
: "${MNEMO_DISPLAY:=:99}"
: "${MNEMO_SCREEN:=1440x860x24}"
: "${MNEMO_LOG:=${TMPDIR:-/tmp}/mnemo-app.log}"

_mnemo_env() {
  export DISPLAY="$MNEMO_DISPLAY" WINIT_UNIX_BACKEND=x11 \
    VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
}

# Build and start the app (extra arguments go to mnemo-app, e.g. --projects-dir DIR).
mnemo_start() {
  _mnemo_env
  (cd "$MNEMO_ROOT" && cargo build -q -p mnemo-app) || return 1
  if ! xdotool getdisplaygeometry >/dev/null 2>&1; then
    (Xvfb "$MNEMO_DISPLAY" -screen 0 "$MNEMO_SCREEN" >/dev/null 2>&1 &)
    sleep 1
  fi
  mnemo_stop 2>/dev/null || true
  (nohup "$MNEMO_ROOT/target/debug/mnemo-app" "$@" >"$MNEMO_LOG" 2>&1 &)
  MNEMO_LAYOUT=chat
  for _ in $(seq 1 60); do
    if [ -n "$(mnemo_window)" ]; then sleep 2; echo "mnemo window $(mnemo_window)"; return 0; fi
    sleep 0.5
  done
  echo "mnemo-app did not open a window; log: $MNEMO_LOG" >&2
  tail -20 "$MNEMO_LOG" >&2
  return 1
}

mnemo_window() { _mnemo_env; xdotool search --name Mnemo 2>/dev/null | head -1; }

mnemo_stop() { pkill -f target/debug/mnemo-app || true; }

mnemo_click() { _mnemo_env; xdotool mousemove "$1" "$2" click 1; sleep "${3:-0.5}"; }

# Type text into whatever has focus (the window gets keyboard focus first).
mnemo_type() {
  _mnemo_env
  xdotool windowfocus --sync "$(mnemo_window)"
  xdotool type --delay 20 "$1"
}

mnemo_key() { _mnemo_env; xdotool windowfocus --sync "$(mnemo_window)"; xdotool key "$@"; }

mnemo_scroll() {
  _mnemo_env
  local button=4; [ "$1" = down ] && button=5
  xdotool mousemove "${3:-770}" "${4:-300}"
  for _ in $(seq 1 "${2:-1}"); do xdotool click "$button"; sleep 0.1; done
}

# Where the chat's controls are in the current layout: composer, new chat, Chats, 3D.
_mnemo_at() {
  if [ "${MNEMO_LAYOUT:-chat}" = workspace ]; then
    case $1 in composer) echo "200 772" ;; new) echo "399 22" ;; chats) echo "115 22" ;; cards) echo "200 22" ;; palace) echo "286 22" ;; 3d) echo "356 22" ;; esac
  else
    case $1 in composer) echo "555 772" ;; new) echo "1042 22" ;; chats) echo "759 22" ;; cards) echo "844 22" ;; palace) echo "929 22" ;; 3d) echo "999 22" ;; esac
  fi
}

# Ask the main chat a question and wait for the streamed reply (default 12 s).
mnemo_ask() {
  # shellcheck disable=SC2046
  mnemo_click $(_mnemo_at composer) 0.2
  mnemo_type "$1"
  mnemo_key Return
  sleep "${2:-12}"
}

# Start a new chat (the + at the top of the chat).
# shellcheck disable=SC2046
mnemo_new_chat() { mnemo_click $(_mnemo_at new) 1; }

# Show or hide the list of past chats.
# shellcheck disable=SC2046
mnemo_chats() { mnemo_click $(_mnemo_at chats) 1; }

# Show or hide the memory cards panel.
# shellcheck disable=SC2046
mnemo_cards() { mnemo_click $(_mnemo_at cards) 1; }

# Open the memory palace in the workspace (opens the workspace too).
mnemo_palace() {
  # shellcheck disable=SC2046
  mnemo_click $(_mnemo_at palace) 3
  MNEMO_LAYOUT=workspace
}

# Open or close the 3D workspace.
mnemo_3d() {
  # shellcheck disable=SC2046
  mnemo_click $(_mnemo_at 3d) 2
  if [ "${MNEMO_LAYOUT:-chat}" = workspace ]; then MNEMO_LAYOUT=chat; else MNEMO_LAYOUT=workspace; fi
}

# Screenshot of the whole screen, or of a crop WIDTHxHEIGHT+X+Y.
mnemo_shot() {
  _mnemo_env
  mkdir -p "$(dirname "$1")"
  if [ -n "$2" ]; then import -window root -crop "$2" +repage "$1"; else import -window root "$1"; fi
}

# N screenshots INTERVAL seconds apart (optionally cropped), plus PREFIX_sheet.png.
# Software rendering is slow, so animations advance less than real time between frames.
mnemo_frames() {
  local prefix=$1 n=${2:-6} interval=${3:-0.5} crop=$4 files=()
  for i in $(seq 1 "$n"); do
    mnemo_shot "${prefix}_$i.png" "$crop"
    files+=("${prefix}_$i.png")
    sleep "$interval"
  done
  montage "${files[@]}" -tile 3x -geometry +4+4 "${prefix}_sheet.png"
  echo "${prefix}_sheet.png"
}
