#!/usr/bin/env bash
# Take the README's two stills of the Overview, from the main scene:
#
#   hero   the test run stopped on Claude Code's permission prompt for
#          `npm test`, in the left column, with the finished export beside
#          it, and the queue saying which needs you;
#   diff   the same two once the export has finished, its column showing
#          what it changed.
#
#   scripts/record-demo/stills.sh
#   DEMO_THEME=light scripts/record-demo/stills.sh
#
# Writes hero-<theme>.png and diff-<theme>.png into the run dir. A still is
# the window alone (`screencapture -l`), so whatever else is on screen stays
# out of it; the window is still brought to the front once, as in the other
# scenes, and the pointer parked, because a window behind others is not
# drawn at full rate.
#
# Claude Code runs on haiku here (DEMO_CLAUDE_MODEL), and three Claude Code
# sessions rather than one Codex: a still is two turns of a cheap model.
# Everything else - the sign-in, the stage, what is allowed - is the main
# scene's; see record.sh.

set -euo pipefail

export DEMO_CODEX="${DEMO_CODEX:-0}"
export DEMO_CLAUDE_MODEL="${DEMO_CLAUDE_MODEL:-haiku}"
# Wider than the clips' window: the queue and two columns side by side, each
# column's header with room for its name and its buttons.
export DEMO_WINDOW_W="${DEMO_WINDOW_W:-1680}" DEMO_WINDOW_H="${DEMO_WINDOW_H:-1050}"
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
demo_init main --rehearse

THEME="${DEMO_THEME:-dark}"
SESSION_ID() {
  python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["projects"][0]["surfaces"][int(sys.argv[2])]["agent"]["session_id"])' \
    "$SESSION_SEED" "$1"
}
EXPORT_SESSION="$(SESSION_ID 0)"
TESTS_SESSION="$(SESSION_ID 2)"

shot() {
  local name="$1" wid
  swift "$HERE/window-bounds.swift" park-pointer || true
  sleep 1
  wid="$(swift "$HERE/window-bounds.swift" id "$APP_PID")" || die "no window for pid $APP_PID"
  screencapture -x -o -l "$wid" "$RUN_DIR/$name-$THEME.png" || die "screencapture failed"
  say "wrote $RUN_DIR/$name-$THEME.png"
}

demo_launch
wait_surfaces 3 30 || die "expected three surfaces, got ${#SURFACES[@]}"
for sid in "${SURFACES[@]}"; do
  cli wait --match "$sid" --idle --for 2000 --timeout 60 >/dev/null || die "surface $sid never settled"
done
sleep 1

cli send "${SURFACES[0]}" --submit \
  "Add a --json flag to \`ledger export\` that prints the entries as a JSON array. Edit the code only; do not run any commands." >/dev/null
sleep 1.5
cli send "${SURFACES[1]}" --submit \
  "Read src/parse.js and explain in two sentences what it does. Do not run any commands." >/dev/null
sleep 1.5
cli send "${SURFACES[2]}" --submit \
  "Run npm test and tell me which test fails and why. Do not change any files." >/dev/null

say "waiting for the permission prompt in 'tests', and the export to finish"
wait_claude_status waiting 1 180 "$TESTS_SESSION" || die "the tests agent never reached 'waiting' in 180 s"
wait_claude_status idle 1 240 "$EXPORT_SESSION" || die "the export never finished in 240 s"
# The queue's pass, so its rows say what the terminals already show.
sleep 4
shot hero
# The export's column becomes current, and its diff takes the terminal's
# place there; the diff is computed off the render thread.
focus 0
sleep 1
rpc app.dispatch_action '{"action": "open_diff_view"}' >/dev/null
sleep 7
shot diff

demo_finish
