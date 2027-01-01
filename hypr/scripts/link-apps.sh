#!/usr/bin/env bash
# link-apps.sh - gives links and files opened from other programs (terminal,
# Thunar, chat apps) the launch-splash placeholder too. Everything there goes
# through desktop entries, so the slow apps get a copy in ~/.local/share whose
# commands run through app-open.sh. Runs at login to follow package updates;
# never touches an entry it did not write. "link-apps.sh remove" undoes it.

APPS=(firefox google-chrome codium thunar org.gnome.Loupe)
MARK="# written by link-apps.sh"
OPEN="$HOME/.config/dotfiles/hypr/scripts/app-open.sh"
OUT="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
mkdir -p "$OUT"

for id in "${APPS[@]}"; do
    src="/usr/share/applications/$id.desktop" dst="$OUT/$id.desktop"
    [[ -e "$dst" ]] && ! grep -qxF "$MARK" "$dst" && continue
    if [[ "$1" == remove || ! -e "$src" ]]; then
        rm -f "$dst"
        continue
    fi
    # D-Bus activation would bypass the command.
    { echo "$MARK"; sed -E "s|^Exec=|Exec=$OPEN $id |; /^DBusActivatable=/d" "$src"; } > "$dst.new"
    if cmp -s "$dst.new" "$dst"; then rm "$dst.new"; else mv "$dst.new" "$dst"; fi
done
command -v update-desktop-database >/dev/null && update-desktop-database -q "$OUT"
exit 0
