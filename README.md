<div align="center">

# silas' dotfiles

**Hyprland on Arch, with a hand-written shell in Rust and a cosmonaut who hops by every now and then.**

`Hyprland` · `Rust` · `Python` · `Lua` · `I use Arch btw`

![Desktop with the Red Moon theme and rustbar](assets/01-desktop.png)

</div>

## The cosmonaut

![The ASCII cosmonaut hops into view, says a line and hops out again](assets/kosmonaut.gif)

Hops across the desktop in lunar gravity, drops a line (in German) and leaves again. The frames are pre-rendered to ASCII from a 3D model.

- `SUPER + ALT + E` calls him right away. `SUPER + E` starts a session: he then drops by on his own every 40 to 70 minutes.
- Below 7 % battery he shows up uninvited to warn you.
- In the other themes, an **elephant** does the job.

## rustbar

![rustbar when idle, with lyrics, with a timer and with a low battery](assets/06-rustbar.png)

My own bar, written in Rust, without GTK or Waybar.

- **Synced lyrics:** `SUPER + B`, `Tab` to the song, `Space`, and the lyrics run along in place of the title.
- **Timer in the border:** `timer -m 25` or `timer 14:30`, and the border around the center fills up until time is up.
- Fully usable from the keyboard.

## What else is in here

| | |
|:---:|:---:|
| ![Control center](assets/04-control-center.png) | ![Terminals](assets/03-terminals.png) |
| **Control center** (`SUPER + C`), also in Rust: Wi-Fi, Bluetooth, brightness, volume, music, session | **Terminals** in kitty with blur and a fastfetch logo that matches the theme |
| ![App launcher](assets/05-launcher.png) | ![Cosmonaut next to the astronaut](assets/02-kosmonaut.png) |
| **App launcher** (`SUPER + Space`): Rofi with apps, commands and windows | **Houston** has a problem now, too |

- **launch-splash:** every app instantly gets a placeholder window with its icon and fades in once it has finished drawing.
- **session-restore:** tick `keep windows` in the power menu, and after the next login all apps are back on their workspaces.
- **anti-steal:** if someone pulls the charger while the laptop is locked, my phone gets a Signal message.
- **ask-ai:** a screenshot of a window or region, with a chat overlay next to it (`SUPER + A`).
- **Login screen:** a savanna made of text characters, right on the TTY.

## Themes

`SUPER + T` switches the theme, `SUPER + W` the wallpaper.

| Theme | |
|---|---|
| **Red Moon** | almost black with a red accent, moon wallpaper, cosmonaut |
| **Savanna Dusk** | savanna, elephant |
| **Matrix Green** | exactly what you think it is |

A single `theme.json` colors everything: Hyprland, bar, control center, Rofi, kitty, GTK 3/4, Qt, folder icons and even Spotify.

## Keys

| Key | Action |
|---|---|
| `SUPER + Enter` | Terminal |
| `SUPER + Space` | App launcher |
| `SUPER + C` | Control center |
| `SUPER + B` | Control the bar with the keyboard |
| `SUPER + T` | Switch theme |
| `SUPER + W` / `SUPER + SHIFT + W` | Next / previous wallpaper |
| `SUPER + E` / `SUPER + ALT + E` | Toggle companion session / call him now |
| `SUPER + A` / `SUPER + SHIFT + A` | Ask AI about the window / a region |
| `SUPER + A` on the lock screen | Arm anti-steal |
| `SUPER + F` / `SUPER + SHIFT + F` | Fullscreen window / borderless workspace |
| `SUPER + Q` / `SUPER + V` | Close window / toggle floating |
| `SUPER + 1` to `5` / `SUPER + SHIFT + 1` to `5` | Switch workspace / move window |
| `SUPER + L` / `SUPER + M` | Lock / power menu |
| `Print` | Screenshot of a region |

## Installation

> [!WARNING]
> This is my personal setup. `install.sh` replaces configs in `~/.config` (real folders are backed up as `.bak`) and uses `sudo` to copy files for SDDM and keyd. Read it first.

**1. Packages** (Arch, Hyprland 0.55 or newer because of the Lua config)

```bash
sudo pacman -S --needed hyprland hyprlock hyprshot hypridle sway waybar kitty rofi swaybg fastfetch \
  sddm keyd rust jq python-gobject python-cairo webkit2gtk-4.1 \
  grim slurp wl-clipboard playerctl pipewire pipewire-pulse wireplumber \
  networkmanager bluez bluez-utils brightnessctl power-profiles-daemon \
  polkit-gnome adw-gtk-theme papirus-icon-theme ttf-jetbrains-mono-nerd thunar
```

Plus `wallust` from the AUR.

**2. Clone and install.** The repo has to live in `~/.config/dotfiles`:

```bash
git clone https://github.com/silas-270/dotfiles.git ~/.config/dotfiles
cd ~/.config/dotfiles
./install.sh
```

**3. Reboot**, then pick a theme with `SUPER + T`.

`install.sh` symlinks the folders from the repo into `~/.config`, so any change made there changes the repo directly. `shell/custom_bash.sh` is sourced from `~/.bashrc` and `~/.zshrc`.

## Under the hood

<details>
<summary><b>The custom programs in detail</b> (<code>hypr/scripts/</code>)</summary>

- **`rustbar`, `control-center`**: started through `keep-alive.sh`, which restarts them after a crash.
- **`timer`**: `timer -s 90`, `-m 25`, `-h 2` or `timer 14:30`. `timer info` shows the time left, `timer stop` cancels. Has to be linked by hand: `ln -s ~/.config/dotfiles/hypr/scripts/timer ~/.local/bin/`
- **`tile-fullscreen.lua`**: `SUPER + SHIFT + F` makes the whole workspace borderless: no bar, borders or gaps.
- **`launch-splash`**: `launch-splash/hyprland.lua` puts the app exactly where the placeholder was. Closing the placeholder cancels the launch. Remembers floating windows and loading windows in `~/.cache/launch-splash.windows`. Also provides the app list for Rofi (`app-launcher.sh`). Crossfade: `FADE` in `veil.rs`, needs `grim`.
- **`link-apps.sh`**: gives links and files opened from other programs the placeholder, too (custom desktop entries, `link-apps.sh remove` undoes it).
- **`session-restore/`**: `SUPER + M`, then tick `[x] keep windows` with `Space`. The apps start fresh and only once, and the workspaces are built without switching to them. Stored in `~/.local/state/hypr-session.lua`.
- **`bt-menu`**: Bluetooth menu that talks to BlueZ directly. `rofi-bluetooth-menu.sh` starts it and is the fallback.
- **`anti-steal.sh`**: needs a configured `signal-cli`. Only unlocking disarms it.
- **`login/login.py`** (next to `hypr/`): savanna with a session picker on tty1. Called by my own `session-menu`, which is not part of this repo. Preview it without starting anything: `python3 login/login.py`

</details>

<details>
<summary><b>How the colors get everywhere</b></summary>

`theme/apply.py <theme.json>` generates all colors, including GTK 3/4 (`gtk/`), Qt (follows GTK) and the folder icons (`Papirus-Dotfiles`). `--active` reapplies the active theme and runs on every login.

Spotify gets the theme's accent instead of green (only color values in the CSS, no Spicetify). Run `shell/spotify-accent` once. After Spotify updates, the pacman hook `system/spotify-accent.hook` takes care of it (copy it to `/etc/pacman.d/hooks/`). `spotify-accent restore` brings back the original. Restart Spotify after switching themes.

</details>

<details>
<summary><b>What lives where</b></summary>

| Folder | Contents |
|---|---|
| `hypr/` | Hyprland config in Lua, custom programs and scripts |
| `themes/`, `theme/` | Themes with wallpapers, color generator |
| `kitty/`, `rofi/`, `gtk/`, `fastfetch/`, `wallust/` | Configs for the individual programs |
| `shell/` | Additions for bash and zsh |
| `login/`, `system/` | Login screen, SDDM, keyd, pacman hook |
| `sway/`, `waybar/` | The old setup, kept as a fallback |
| `vpnlock/`, `usenet-dl/` | Custom VPN and download services |

Design rules are in [STYLEGUIDE.md](STYLEGUIDE.md).

</details>
