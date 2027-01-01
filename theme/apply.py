#!/usr/bin/env python3
import colorsys
import json
import sys
import os
import re
import subprocess

def to_hex_raw(val):
    if not val:
        return "FFFFFF"
    val = str(val).strip().lstrip("#")
    if val.startswith("0x") or val.startswith("0X"):
        val = val[2:]
        if len(val) == 8:
            val = val[2:]  # strip alpha
    if len(val) == 6:
        return val.upper()
    return "FFFFFF"

def to_hypr_color(val, alpha=None):
    if not val:
        return "rgb(255, 255, 255)"
    val = str(val).strip()
    if val.startswith("#"):
        h = val.lstrip("#")
        if len(h) == 6:
            r, g, b = int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16)
            if alpha is not None and alpha < 1.0:
                return f"rgba({r}, {g}, {b}, {alpha:.2f})"
            return f"rgb({r}, {g}, {b})"
        elif len(h) == 8:
            r, g, b, a = int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), int(h[6:8], 16) / 255.0
            if alpha is not None:
                a = alpha
            return f"rgba({r}, {g}, {b}, {a:.2f})"
    elif val.startswith("0x") or val.startswith("0X"):
        h = val[2:]
        if len(h) == 8:
            a, r, g, b = int(h[0:2], 16) / 255.0, int(h[2:4], 16), int(h[4:6], 16), int(h[6:8], 16)
            if alpha is not None:
                a = alpha
            if a < 1.0:
                return f"rgba({r}, {g}, {b}, {a:.2f})"
            return f"rgb({r}, {g}, {b})"
    elif val.startswith("rgba"):
        if alpha is not None:
            parts = re.findall(r"[\d\.]+", val)
            if len(parts) >= 3:
                return f"rgba({parts[0]}, {parts[1]}, {parts[2]}, {alpha:.2f})"
        return val
    elif val.startswith("rgb"):
        return val
    return f"rgb({val})"

def parse_rgb(val):
    """(r, g, b) of a #RRGGBB color."""
    h = str(val).strip().lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))

def hex_of(rgb):
    return "#%02X%02X%02X" % tuple(max(0, min(255, round(c))) for c in rgb)

def mix(a, b, t):
    """Color a with share t of color b."""
    return hex_of(x + (y - x) * t for x, y in zip(parse_rgb(a), parse_rgb(b)))

def luminance(val):
    lin = [c / 12.92 if c <= 0.03928 else ((c + 0.055) / 1.055) ** 2.4
           for c in (x / 255 for x in parse_rgb(val))]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]

def contrast(a, b):
    hi, lo = sorted((luminance(a), luminance(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)

def ui_palette(colors):
    """Colors for GTK and Qt apps: Caelestia's dark grays, whatever the theme,
    with the theme's accent."""
    accent = colors.get("accent", "#FF8C00")
    return {
        "window": "#0C0E12",
        "low": "#111318",      # content areas
        "raised": "#171A1F",   # cards, menus
        "button": "#1D2026",
        "border": "#22262D",
        "text": "#E3E5EF",
        "muted": "#A8ABB5",
        "accent": accent,
        "accent_hover": colors.get("accent_hover", accent),
        "on_accent": max(("#0C0E12", "#FFFFFF"), key=lambda c: contrast(c, accent)),
        "danger": colors.get("danger", "#E74C3C"),
        "warning": colors.get("warning", "#FF9800"),
        "success": colors.get("color2", "#2ECC71"),
        "link": accent if contrast(accent, "#0C0E12") >= 4.5 else mix(accent, "#E3E5EF", 0.35),
    }

def write_if_changed(path, content):
    try:
        with open(path, "r", encoding="utf-8") as f:
            if f.read() == content:
                return
    except OSError:
        pass
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(content)

def write_gtk(colors, repo):
    """gtk.css for GTK 3 (adw-gtk3) and GTK 4 (libadwaita); both use the same names."""
    c = ui_palette(colors)
    roles = [
        ("accent_color", c["link"]), ("accent_bg_color", c["accent"]), ("accent_fg_color", c["on_accent"]),
        ("destructive_color", c["danger"]), ("destructive_bg_color", c["danger"]), ("destructive_fg_color", "#FFFFFF"),
        ("error_color", c["danger"]), ("error_bg_color", c["danger"]), ("error_fg_color", "#FFFFFF"),
        ("warning_color", c["warning"]), ("warning_bg_color", c["warning"]), ("warning_fg_color", "#000000"),
        ("success_color", c["success"]), ("success_bg_color", c["success"]), ("success_fg_color", "#000000"),
        ("window_bg_color", c["window"]), ("window_fg_color", c["text"]),
        ("view_bg_color", c["low"]), ("view_fg_color", c["text"]),
        ("headerbar_bg_color", c["window"]), ("headerbar_fg_color", c["text"]),
        ("headerbar_backdrop_color", c["window"]), ("headerbar_border_color", c["window"]),
        ("sidebar_bg_color", c["window"]), ("sidebar_fg_color", c["text"]),
        ("sidebar_backdrop_color", c["window"]), ("sidebar_border_color", c["window"]),
        ("secondary_sidebar_bg_color", c["window"]), ("secondary_sidebar_fg_color", c["text"]),
        ("card_bg_color", c["raised"]), ("card_fg_color", c["text"]),
        ("dialog_bg_color", c["low"]), ("dialog_fg_color", c["text"]),
        ("popover_bg_color", c["raised"]), ("popover_fg_color", c["text"]),
        ("thumbnail_bg_color", c["raised"]), ("thumbnail_fg_color", c["text"]),
        ("theme_unfocused_fg_color", c["muted"]),
    ]
    head = "/* Auto-generated by theme/apply.py - DO NOT EDIT MANUALLY */\n"
    defs = "".join(f"@define-color {k} {v};\n" for k, v in roles)
    with open(os.path.join(repo, "gtk", "thunar.css.in"), "r", encoding="utf-8") as f:
        thunar = f.read()
    # Caelestia rewrites these files with its own colors through the same
    # symlinks, so they are complete here and restored at every session start.
    write_if_changed(os.path.join(repo, "gtk", "gtk-3.0", "gtk.css"), head + defs + '\n@import "thunar.css";\n')
    write_if_changed(os.path.join(repo, "gtk", "gtk-3.0", "thunar.css"), head + thunar)
    write_if_changed(os.path.join(repo, "gtk", "gtk-4.0", "gtk.css"), head + defs
        # libadwaita takes the accent from the desktop settings, not from the
        # color names above, unless it is set here.
        + "\n:root {\n"
        + f"    --accent-bg-color: {c['accent']};\n"
        + f"    --accent-fg-color: {c['on_accent']};\n"
        + f"    --accent-color: {c['link']};\n"
        + "}\n")

ICON_THEME = "Papirus-Dotfiles"
# Papirus folder colors by hue.
FOLDER_HUES = {"red": 0, "deeporange": 15, "orange": 32, "yellow": 48, "green": 120, "teal": 168, "cyan": 187,
               "blue": 215, "indigo": 235, "violet": 275, "magenta": 310, "pink": 335}

def write_icons(colors):
    """Papirus-Dark with folders in the color closest to the accent. A small
    theme of links in ~/.local/share/icons, so it needs no root and survives
    updates of Papirus."""
    source = "/usr/share/icons/Papirus-Dark"
    if not os.path.isdir(source):
        return
    hue, _, saturation = colorsys.rgb_to_hls(*(x / 255 for x in parse_rgb(ui_palette(colors)["accent"])))
    hue *= 360
    color = "grey" if saturation < 0.15 else min(
        FOLDER_HUES, key=lambda c: min(abs(FOLDER_HUES[c] - hue), 360 - abs(FOLDER_HUES[c] - hue)))
    target = os.path.expanduser(f"~/.local/share/icons/{ICON_THEME}")
    index = ["[Icon Theme]", f"Name={ICON_THEME}", f"Comment=Papirus-Dark with {color} folders",
             "Inherits=Papirus-Dark,Papirus,breeze-dark,hicolor"]
    sizes = [n for n in (16, 22, 24, 32, 48, 64) if os.path.isdir(f"{source}/{n}x{n}/places")]
    index.append("Directories=" + ",".join(f"{n}x{n}/places" for n in sizes))
    for n in sizes:
        largest = 512 if n == 64 else n
        index += ["", f"[{n}x{n}/places]", "Context=Places", f"Size={n}", "Type=Scalable",
                  f"MinSize={n}", f"MaxSize={largest}"]
    index = "\n".join(index) + "\n"
    try:
        with open(f"{target}/index.theme", encoding="utf-8") as f:
            if f.read() == index:
                return
    except OSError:
        pass
    for n in sizes:
        places = f"{target}/{n}x{n}/places"
        os.makedirs(places, exist_ok=True)
        for old in os.scandir(places):
            if old.is_symlink():
                os.unlink(old.path)
        for name in os.listdir(f"{source}/{n}x{n}/places"):
            # folder-orange-music.svg becomes folder-music.svg
            m = re.fullmatch(rf"(folder|user)-{color}((?:-.+)?\.svg)", name)
            if m:
                os.symlink(f"{source}/{n}x{n}/places/{name}", f"{places}/{m[1]}{m[2]}")
    write_if_changed(f"{target}/index.theme", index)

def update_spotify():
    """Accent instead of green in Spotify, if shell/spotify-accent was run once.
    A running Spotify shows it after a restart."""
    script = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "shell", "spotify-accent")
    try:
        subprocess.run([script, "--update"], timeout=20, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except (OSError, subprocess.TimeoutExpired):
        pass

def generate_theme_files(preset_path):
    if not os.path.exists(preset_path):
        print(f"Error: Preset file {preset_path} not found.")
        sys.exit(1)

    with open(preset_path, 'r', encoding='utf-8') as f:
        data = json.load(f)

    colors = data.get("colors", {})
    name = data.get("name", "Custom Theme")

    generated_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "generated")
    os.makedirs(generated_dir, exist_ok=True)

    # 1. Save colors.json
    colors_json_path = os.path.join(generated_dir, "colors.json")
    with open(colors_json_path, 'w', encoding='utf-8') as f:
        json.dump(data, f, indent=2)

    # 2. Save colors.conf (Kitty / Hyprland config format)
    colors_conf_path = os.path.join(generated_dir, "colors.conf")
    conf_lines = [
        "# Auto-generated by theme/apply.py - DO NOT EDIT MANUALLY",
        f"background {colors.get('term_bg', colors.get('color0', '#1E1E2E'))}",
        f"foreground {colors.get('term_fg', colors.get('color15', '#CDD6F4'))}",
        f"selection_background {colors.get('accent', '#CBA6F7')}",
        f"selection_foreground {colors.get('term_bg', colors.get('color0', '#1E1E2E'))}",
        "",
        "# 16-color ANSI Palette"
    ]
    for i in range(16):
        key = f"color{i}"
        if key in colors:
            conf_lines.append(f"{key} {colors[key]}")
    with open(colors_conf_path, 'w', encoding='utf-8') as f:
        f.write("\n".join(conf_lines) + "\n")

    # 3. Save colors.css (Waybar / GTK CSS format)
    colors_css_path = os.path.join(generated_dir, "colors.css")
    css_lines = ["/* Auto-generated by theme/apply.py - DO NOT EDIT MANUALLY */"]
    css_mapping = [
        ("bg-base", colors.get("bg_base")),
        ("bg-input", colors.get("bg_input")),
        ("bg-box", colors.get("bg_box")),
        ("bg-box-solid", colors.get("bg_box_solid")),
        ("fg-primary", colors.get("fg_primary")),
        ("fg-muted", colors.get("fg_muted")),
        ("fg-dark", colors.get("fg_dark")),
        ("accent", colors.get("accent")),
        ("accent-hover", colors.get("accent_hover")),
        ("accent-bg", colors.get("accent_bg")),
        ("border", colors.get("border")),
        ("border-subtle", colors.get("border_subtle")),
        ("inner-border", colors.get("inner_border")),
        ("waybar-border", colors.get("waybar_border", "transparent")),
        ("cc-border", colors.get("cc_border", "transparent")),
        ("warning", colors.get("warning")),
        ("danger", colors.get("danger")),
        ("term-bg", colors.get("term_bg")),
        ("term-fg", colors.get("term_fg")),
    ]
    for key, val in css_mapping:
        if val:
            css_lines.append(f"@define-color {key} {val};")
    for i in range(16):
        key = f"color{i}"
        if key in colors:
            css_lines.append(f"@define-color {key} {colors[key]};")
    with open(colors_css_path, 'w', encoding='utf-8') as f:
        f.write("\n".join(css_lines) + "\n")

    # 4. Save colors.rasi (Rofi theme format)
    colors_rasi_path = os.path.join(generated_dir, "colors.rasi")
    rasi_lines = [
        "/* Auto-generated by theme/apply.py - DO NOT EDIT MANUALLY */",
        "* {"
    ]
    for key, val in css_mapping:
        if val:
            rasi_lines.append(f"    {key}: {val};")
    for i in range(16):
        key = f"color{i}"
        if key in colors:
            rasi_lines.append(f"    {key}: {colors[key]};")
    rasi_lines.append("}")
    with open(colors_rasi_path, 'w', encoding='utf-8') as f:
        f.write("\n".join(rasi_lines) + "\n")

    # 5. Save colors.lua (Neovim / Lua format)
    colors_lua_path = os.path.join(generated_dir, "colors.lua")
    lua_lines = [
        "-- Auto-generated by theme/apply.py - DO NOT EDIT MANUALLY",
        "return {"
    ]
    lua_items = []
    for key in ["bg_base", "bg_input", "bg_box", "bg_box_solid", "fg_primary", "fg_muted", "fg_dark", 
                "accent", "accent_hover", "accent_bg", "border", "border_subtle", "inner_border", 
                "waybar_border", "cc_border", "warning", "danger", "hypr_active_border", 
                "hypr_inactive_border", "term_bg", "term_fg"]:
        if key in colors:
            lua_items.append(f'    {key} = "{colors[key]}"')
    for i in range(16):
        key = f"color{i}"
        if key in colors:
            lua_items.append(f'    {key} = "{colors[key]}"')
    lua_lines.append(",\n".join(lua_items))
    lua_lines.append("}")
    with open(colors_lua_path, 'w', encoding='utf-8') as f:
        f.write("\n".join(lua_lines) + "\n")

    # 6. Save colors-hyprlock.conf (Hyprlock format)
    colors_hyprlock_path = os.path.join(generated_dir, "colors-hyprlock.conf")
    hyprlock_lines = [
        "# Auto-generated by theme/apply.py - DO NOT EDIT MANUALLY",
        f"$bg_base = {to_hypr_color(colors.get('bg_base', '#54382B'))}",
        f"$bg_base_alpha = {to_hypr_color(colors.get('bg_base', '#54382B'), alpha=0.95)}",
        f"$bg_input = {to_hypr_color(colors.get('bg_input', '#664839'))}",
        f"$border = {to_hypr_color(colors.get('border', '#7A523D'))}",
        f"$border_subtle = {to_hypr_color(colors.get('border_subtle', colors.get('border', '#7A523D')), alpha=0.5)}",
        f"$fg_primary = {to_hypr_color(colors.get('fg_primary', '#F2E3D5'))}",
        f"$fg_muted = {to_hypr_color(colors.get('fg_muted', '#C2AA95'))}",
        f"$accent = {to_hypr_color(colors.get('accent', '#FF8C00'))}",
        f"$accent_hover = {to_hypr_color(colors.get('accent_hover', '#FFA022'))}",
        f"$danger = {to_hypr_color(colors.get('danger', '#E74C3C'))}",
        f"$warning = {to_hypr_color(colors.get('warning', '#FF9800'))}",
        "",
        "# Raw hex codes for Pango markup in hyprlock",
        f"$fg_muted_hex = {to_hex_raw(colors.get('fg_muted', 'C2AA95'))}",
        f"$accent_hex = {to_hex_raw(colors.get('accent', 'FF8C00'))}",
        f"$danger_hex = {to_hex_raw(colors.get('danger', 'E74C3C'))}",
        f"$warning_hex = {to_hex_raw(colors.get('warning', 'FF9800'))}",
    ]
    with open(colors_hyprlock_path, 'w', encoding='utf-8') as f:
        f.write("\n".join(hyprlock_lines) + "\n")

    # 7. Save fastfetch.jsonc (Hyprland fastfetch config tinted with the accent)
    fastfetch_src = os.path.join(os.path.dirname(generated_dir), "..", "fastfetch", "config-hyprland.jsonc")
    if os.path.exists(fastfetch_src):
        with open(fastfetch_src, 'r', encoding='utf-8') as f:
            fastfetch = json.load(f)
        accent = colors.get("accent", "#FF8C00")
        fastfetch.setdefault("logo", {})["color"] = {"1": accent}
        fastfetch.setdefault("display", {})["color"] = {"keys": accent, "title": accent}
        # Theme-specific logo: themes/<theme>/logo.txt overrides the default logo
        theme_logo = os.path.join(os.path.dirname(os.path.abspath(preset_path)), "logo.txt")
        if os.path.exists(theme_logo):
            fastfetch["logo"]["source"] = theme_logo
        # Theme-specific module list: "fastfetch_modules" in the preset overrides the default modules
        if "fastfetch_modules" in data:
            fastfetch["modules"] = data["fastfetch_modules"]
        with open(os.path.join(generated_dir, "fastfetch.jsonc"), 'w', encoding='utf-8') as f:
            json.dump(fastfetch, f, indent=2)

    # 8. GTK and Qt applications
    write_gtk(colors, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    write_icons(colors)
    update_spotify()

    print(f"Successfully applied theme '{name}' from {preset_path}")

if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python3 apply.py <path_to_preset.json> | --active")
        sys.exit(1)
    preset = sys.argv[1]
    if preset == "--active":
        # Re-apply whatever theme is active; run at session start.
        try:
            with open(os.path.expanduser("~/.config/active_theme"), "r", encoding="utf-8") as f:
                active = f.read().strip()
        except OSError:
            active = "savanna-dusk"
        repo = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        preset = os.path.join(repo, "themes", active, "theme.json")
    generate_theme_files(preset)
