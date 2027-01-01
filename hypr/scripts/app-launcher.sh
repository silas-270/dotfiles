#!/usr/bin/env bash
# app-launcher.sh - rofi's app list, starting apps with an instant placeholder
# window (see launch-splash/). Plain drun while that is not built.

SPLASH="$HOME/.config/dotfiles/hypr/scripts/target/release/launch-splash"
if [[ -x "$SPLASH" ]]; then
    exec rofi -modi "apps:$SPLASH --rofi,run,window" -show apps -display-apps "[ apps ]"
fi
exec rofi -show drun
