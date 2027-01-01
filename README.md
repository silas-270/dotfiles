<div align="center">

# silas' dotfiles

**Hyprland auf Arch, mit selbst geschriebener Shell in Rust und einem Kosmonauten, der ab und zu vorbeihüpft.**

`Hyprland` · `Rust` · `Python` · `Lua` · `I use Arch btw`

![Desktop mit Red-Moon-Theme und rustbar](assets/01-desktop.png)

</div>

## Der Kosmonaut

![Der ASCII-Kosmonaut hüpft ins Bild, sagt einen Spruch und hüpft wieder raus](assets/kosmonaut.gif)

Hüpft in Mondschwerkraft über den Desktop, erzählt einen Spruch und verschwindet wieder. Die Bilder sind aus einem 3D-Modell in ASCII vorgerechnet.

- `SUPER + ALT + E` ruft ihn sofort, `SUPER + E` startet eine Session: Dann schaut er alle 40 bis 70 Minuten von selbst vorbei.
- Unter 7 % Akku kommt er ungefragt und warnt.
- In den anderen Themes übernimmt ein **Elefant** den Job.

## rustbar

![rustbar im Leerlauf, mit Lyrics, mit Timer und bei leerem Akku](assets/06-rustbar.png)

Eigene Leiste in Rust, ohne GTK oder Waybar.

- **Synced Lyrics:** `SUPER + B`, mit `Tab` auf den Song, `Leertaste`: Statt des Titels läuft der Text mit.
- **Timer im Rahmen:** `timer -m 25` oder `timer 14:30`, und der Rahmen um die Mitte füllt sich, bis die Zeit um ist.
- Komplett mit der Tastatur bedienbar.

## Was sonst noch drin ist

| | |
|:---:|:---:|
| ![Control Center](assets/04-control-center.png) | ![Terminals](assets/03-terminals.png) |
| **Control Center** (`SUPER + C`), auch in Rust: WLAN, Bluetooth, Helligkeit, Lautstärke, Musik, Session | **Terminals** in kitty mit Blur, fastfetch-Logo passend zum Theme |
| ![App-Launcher](assets/05-launcher.png) | ![Kosmonaut neben dem Astronauten](assets/02-kosmonaut.png) |
| **App-Launcher** (`SUPER + Leertaste`): Rofi mit Apps, Befehlen und Fenstern | **Houston** hat jetzt auch ein Problem |

- **launch-splash:** Jede App bekommt sofort ein Platzhalterfenster mit Icon und blendet über, sobald sie fertig gezeichnet ist.
- **session-restore:** Im Power-Menü `keep windows` ankreuzen, und nach dem nächsten Login liegen alle Apps wieder auf ihren Workspaces.
- **anti-steal:** Zieht jemand am gesperrten Laptop das Ladekabel, kommt eine Signal-Nachricht aufs Handy.
- **ask-ai:** Screenshot vom Fenster oder Bereich, dazu ein Chat-Overlay (`SUPER + A`).
- **Login-Screen:** eine Savanne aus Textzeichen, direkt auf der TTY.

## Themes

`SUPER + T` wechselt das Theme, `SUPER + W` das Wallpaper.

| Theme | |
|---|---|
| **Red Moon** | fast schwarz mit rotem Akzent, Mond-Wallpaper, Kosmonaut |
| **Savanna Dusk** | Savanne, Elefant |
| **Matrix Green** | genau das, was du denkst |

Eine `theme.json` färbt alles: Hyprland, Leiste, Control Center, Rofi, kitty, GTK 3/4, Qt, Ordner-Icons und sogar Spotify.

## Tasten

| Taste | Aktion |
|---|---|
| `SUPER + Enter` | Terminal |
| `SUPER + Leertaste` | App-Launcher |
| `SUPER + C` | Control Center |
| `SUPER + B` | Leiste mit der Tastatur bedienen |
| `SUPER + T` | Theme wechseln |
| `SUPER + W` / `SUPER + SHIFT + W` | nächstes / voriges Wallpaper |
| `SUPER + E` / `SUPER + ALT + E` | Begleiter-Session an und aus / sofort rufen |
| `SUPER + A` / `SUPER + SHIFT + A` | KI zum Fenster / zu einem Bereich fragen |
| `SUPER + A` im Lockscreen | anti-steal scharf stellen |
| `SUPER + F` / `SUPER + SHIFT + F` | Fenster im Vollbild / ganzer Workspace randlos |
| `SUPER + Q` / `SUPER + V` | Fenster schließen / schweben lassen |
| `SUPER + 1` bis `5` / `SUPER + SHIFT + 1` bis `5` | Workspace wechseln / Fenster verschieben |
| `SUPER + L` / `SUPER + M` | sperren / Power-Menü |
| `Druck` | Screenshot von einem Bereich |

## Installation

> [!WARNING]
> Das ist mein persönliches Setup. `install.sh` ersetzt Configs in `~/.config` (echte Ordner werden als `.bak` gesichert) und kopiert mit `sudo` Dateien für SDDM und keyd. Lies es vorher durch.

**1. Pakete** (Arch, Hyprland ab 0.55 wegen der Lua-Config)

```bash
sudo pacman -S --needed hyprland hyprlock hyprshot hypridle sway waybar kitty rofi swaybg fastfetch \
  sddm keyd rust jq python-gobject python-cairo webkit2gtk-4.1 \
  grim slurp wl-clipboard playerctl pipewire pipewire-pulse wireplumber \
  networkmanager bluez bluez-utils brightnessctl power-profiles-daemon \
  polkit-gnome adw-gtk-theme papirus-icon-theme ttf-jetbrains-mono-nerd thunar
```

Dazu `wallust` aus dem AUR.

**2. Klonen und installieren.** Das Repo muss unter `~/.config/dotfiles` liegen:

```bash
git clone https://github.com/silas-270/dotfiles.git ~/.config/dotfiles
cd ~/.config/dotfiles
./install.sh
```

**3. Neu starten**, dann mit `SUPER + T` ein Theme aussuchen.

`install.sh` verlinkt die Ordner aus dem Repo nach `~/.config`. Wer dort etwas ändert, ändert also direkt das Repo. `shell/custom_bash.sh` wird in `~/.bashrc` und `~/.zshrc` eingebunden.

## Unter der Haube

<details>
<summary><b>Die eigenen Programme im Detail</b> (<code>hypr/scripts/</code>)</summary>

- **`rustbar`, `control-center`**: gestartet über `keep-alive.sh`, das sie nach einem Absturz neu startet.
- **`timer`**: `timer -s 90`, `-m 25`, `-h 2` oder `timer 14:30`. `timer info` zeigt den Rest, `timer stop` bricht ab. Muss von Hand verlinkt werden: `ln -s ~/.config/dotfiles/hypr/scripts/timer ~/.local/bin/`
- **`tile-fullscreen.lua`**: `SUPER + SHIFT + F` macht den ganzen Workspace randlos, also ohne Leiste, Border und Gaps.
- **`launch-splash`**: `launch-splash/hyprland.lua` setzt die App exakt an den Platz des Platzhalters. Schließen bricht den Start ab. Merkt sich schwebende Fenster und Ladefenster in `~/.cache/launch-splash.windows`. Liefert auch die App-Liste für Rofi (`app-launcher.sh`). Überblendung: `FADE` in `veil.rs`, braucht `grim`.
- **`link-apps.sh`**: gibt auch Links und Dateien aus anderen Programmen den Platzhalter (eigene Desktop-Einträge, `link-apps.sh remove` macht es rückgängig).
- **`session-restore/`**: `SUPER + M`, mit der Leertaste `[x] keep windows` ankreuzen. Die Apps starten frisch und nur einmal, die Workspaces werden gebaut, ohne auf sie zu wechseln. Gemerkt in `~/.local/state/hypr-session.lua`.
- **`bt-menu`**: Bluetooth-Menü, spricht direkt mit BlueZ. `rofi-bluetooth-menu.sh` startet es und ist der Fallback.
- **`anti-steal.sh`**: braucht ein eingerichtetes `signal-cli`. Entschärft wird nur durch Entsperren.
- **`login/login.py`** (neben `hypr/`): Savanne mit Session-Auswahl auf tty1. Wird von einem eigenen `session-menu` aufgerufen, das nicht im Repo liegt. Ansehen ohne Start: `python3 login/login.py`

</details>

<details>
<summary><b>Wie die Farben überall hinkommen</b></summary>

`theme/apply.py <theme.json>` erzeugt alle Farben, auch für GTK 3/4 (`gtk/`), Qt (übernimmt GTK) und die Ordner-Icons (`Papirus-Dotfiles`). `--active` wendet das aktive Theme erneut an und läuft bei jedem Login.

Spotify bekommt statt Grün den Akzent des Themes (nur Farbwerte im CSS, ohne Spicetify). Einmal `shell/spotify-accent` ausführen. Nach Spotify-Updates macht das der pacman-Hook `system/spotify-accent.hook` (nach `/etc/pacman.d/hooks/` kopieren). `spotify-accent restore` stellt das Original wieder her. Nach einem Theme-Wechsel Spotify neu starten.

</details>

<details>
<summary><b>Was wo liegt</b></summary>

| Ordner | Inhalt |
|---|---|
| `hypr/` | Hyprland-Config in Lua, eigene Programme und Skripte |
| `themes/`, `theme/` | Themes mit Wallpapern, Farbgenerator |
| `kitty/`, `rofi/`, `gtk/`, `fastfetch/`, `wallust/` | Configs der einzelnen Programme |
| `shell/` | Ergänzungen für bash und zsh |
| `login/`, `system/` | Login-Screen, SDDM, keyd, pacman-Hook |
| `sway/`, `waybar/` | das alte Setup, läuft als Ausweichlösung |
| `vpnlock/`, `usenet-dl/` | eigene VPN- und Download-Dienste |

Designregeln stehen in [STYLEGUIDE.md](STYLEGUIDE.md).

</details>
