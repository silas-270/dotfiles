#!/usr/bin/env bash
# power-menu.sh - shut down, reboot, log out. The box below them (space, or arrow
# down and Enter) brings the open apps back after the next login, see
# session-restore/. Rofi runs this script again for every key press.

shutdown="󰐥"
reboot="󰜉"
logout="󰍃"

if [[ -z "$ROFI_RETV" ]]; then
    exec rofi -modi "power:$0" -show power -theme ~/.config/rofi/powermenu.rasi \
        -kb-custom-1 space \
        -kb-row-down "Control+n" -kb-custom-2 Down \
        -kb-row-up "Control+p" -kb-custom-3 Up
fi

# Which part has the focus and whether the box is ticked
read -r focus keep <<< "${ROFI_DATA:-buttons 0}"

run() {
    [[ "$keep" == 1 ]] && timeout 5 python3 ~/.config/dotfiles/hypr/scripts/session-restore/save.py
    case "$1" in
        *"$shutdown"*) systemctl poweroff ;;
        *"$reboot"*) systemctl reboot ;;
        *"$logout"*)
            if [ -n "$SWAYSOCK" ]; then
                swaymsg exit
            else
                uwsm stop || hyprctl dispatch 'hl.dsp.exit()' || loginctl terminate-session "${XDG_SESSION_ID:-self}"
            fi
            ;;
    esac
}

case "$ROFI_RETV" in
    1)
        if [[ "$focus" == box ]]; then
            keep=$((1 - keep))
        else
            run "$1" > /dev/null 2>&1 < /dev/null &
            exit # no output closes rofi
        fi
        ;;
    10) keep=$((1 - keep)) ;;
    11) focus=box ;;
    12) focus=buttons ;;
esac

if [[ -n "$SWAYSOCK" ]]; then # nothing to restore there
    focus=buttons keep=0
else
    [[ "$keep" == 1 ]] && box="[x] keep windows" || box="[ ] keep windows"
    printf '\0message\x1f%s\n' "$box"
fi
if [[ "$focus" == box ]]; then
    printf '\0theme\x1f%s\n' 'textbox { text-color: @accent; } element selected.normal { background-color: @bg-input; text-color: @fg-primary; border-color: @border; }'
else
    printf '\0theme\x1f%s\n' 'textbox { text-color: @fg-primary; } element selected.normal { background-color: @accent; text-color: @bg-base; border-color: @accent; }'
fi
printf '\0use-hot-keys\x1ftrue\n\0keep-selection\x1ftrue\n\0data\x1f%s\n' "$focus $keep"
printf '%s\n' "$shutdown" "$reboot" "$logout"
