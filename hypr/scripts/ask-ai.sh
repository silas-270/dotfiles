#!/usr/bin/env bash
# Screenshot the active window (or a selected region with "region") and open an AI chat overlay about it.
set -euo pipefail

# A hidden overlay comes back instead of opening a new one
HIDDEN_PID=$(hyprctl clients -j | jq -r 'first(.[] | select(.class == "ask-ai-overlay" and (.workspace.name | startswith("special:"))) | .pid) // empty')
if [ -n "$HIDDEN_PID" ]; then
    WS=$(hyprctl activeworkspace -j | jq -r .id)
    hyprctl eval "hl.dispatch(hl.dsp.window.move({ workspace = '$WS', window = 'pid:$HIDDEN_PID' }))" >/dev/null
    hyprctl eval "hl.dispatch(hl.dsp.window.pin({ window = 'pid:$HIDDEN_PID' }))" >/dev/null
    hyprctl eval "hl.dispatch(hl.dsp.focus({ window = 'pid:$HIDDEN_PID' }))" >/dev/null
    exit 0
fi

if [ "${1:-}" = "--demo" ]; then
    exec python3 "$HOME/.config/hypr/scripts/ask-ai-overlay.py" --demo
fi

DIR="/tmp/ask-ai"
mkdir -p "$DIR"
FILE="shot-$(date +%s%N).png"

if [ "${1:-}" = "region" ]; then
    MODE=(-m region)
else
    MODE=(-m window -m active)
fi

hyprshot "${MODE[@]}" -s -o "$DIR" -f "$FILE" || true

IMG="$DIR/$FILE"
if [ ! -f "$IMG" ]; then
    # Cancelling the region selection is not an error
    [ "${1:-}" = "region" ] && exit 0
    notify-send "Ask AI" "Screenshot failed" || true
    exit 1
fi

exec python3 "$HOME/.config/hypr/scripts/ask-ai-overlay.py" "$IMG"
