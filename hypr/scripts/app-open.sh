#!/usr/bin/env bash
# app-open.sh <desktop id> <command...> - what the desktop entries made by
# link-apps.sh run. Shows the launch-splash placeholder; without it (not built,
# removed) the app starts as usual.

SPLASH="$HOME/.config/dotfiles/hypr/scripts/target/release/launch-splash"
id=$1; shift
[[ -x "$SPLASH" ]] && exec "$SPLASH" --open "$id" "$@"
exec "$@"
