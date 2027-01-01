# Fastfetch Switch (bash + zsh)
# Sway / eigenes Hyprland -> generierte Config (Theme-Logo bzw. Elefant, Theme-Farbe)
# Alles andere (TTY, Caelestia, Plasma ...) -> Standard-Config mit Arch-Logo

_ff_custom_session() {
    [[ -n "$SWAYSOCK" ]] && return 0
    [[ -n "$HYPRLAND_INSTANCE_SIGNATURE" && -z "$CAELESTIA" \
        && "$(readlink -f ~/.config/hypr 2>/dev/null)" != *caelestia* ]]
}

if _ff_custom_session; then
    _ff_config=~/.config/dotfiles/theme/generated/fastfetch.jsonc
    # Fallback, solange noch kein Theme angewendet wurde
    [[ -f "$_ff_config" ]] || _ff_config=~/.config/fastfetch/config-hyprland.jsonc
    fastfetch --config "$_ff_config"
    unset _ff_config
else
    fastfetch
fi

unset -f _ff_custom_session
