# Silas Ricing & Dotfiles 🚀

Dieses Repository enthält mein komplettes Hyprland- und Sway-Setup (inklusive UI, Statusleiste, Login-Screen und eigenen Rust-Modulen). Durch Symlinks können all diese Konfigurationen mit einem Klick auf einem neuen System hergestellt werden.

## Screenshots

![Desktop mit rustbar](assets/01-desktop.png)

| | |
|---|---|
| ![Kosmonaut](assets/02-kosmonaut.png)<br>ASCII-Kosmonaut, gerufen mit `elefant` | ![Terminals](assets/03-terminals.png)<br>Gekachelte Terminals mit Blur |
| ![Control Center](assets/04-control-center.png)<br>`control-center` | ![Launcher](assets/05-launcher.png)<br>App-Launcher (Rofi) |

Die `rustbar` in verschiedenen Situationen:

![rustbar](assets/06-rustbar.png)

## Vorbereitungen auf einem frischen System (Arch)

Bevor du dieses Repo installierst, musst du die Kern-Programme über `pacman` installieren:

### 📦 Benötigte Pakete (offizielle Repos)
- **Basis:** `hyprland` (≥ 0.55, für natives `hyprland.lua`), `sway`, `waybar`, `kitty`, `rofi-wayland`, `swaybg`, `fastfetch`
- **System:** `sddm` (Login Manager), `keyd` (Tastatur-Remapping)
- **Theming:** `papirus-icon-theme` (wird nicht im Repo gespeichert!)
- **Entwicklung:** `rust`, `cargo` (Rust-Shell-Module inkl. `fidget-rs`)
- **Screenshots/Clipboard:** `grim`, `slurp`, `wl-clipboard`
- **Audio/Media:** `pipewire`, `pipewire-pulse`, `wireplumber`, `playerctl`
- **Netzwerk/Bluetooth:** `networkmanager`, `bluez`, `bluez-utils`
- **Hardware/Power:** `brightnessctl`, `power-profiles-daemon`
- **Sonstiges:** `jq`, `hypridle` (nur Dimmen), `polkit-gnome` (Passwortdialog), `adw-gtk-theme` (GTK3-Theme), `thunar`
- **Ask-AI-Overlay (`hypr/scripts/ask-ai-overlay.py`):** `python-gobject`, `python-cairo`, `webkit2gtk-4.1`

### 📦 Benötigte Pakete (AUR, z. B. via `yay`/`paru`)
- `wallust` (Farbschema-Generator, nicht in den offiziellen Repos)

> Hinweis zu Hyprland: Seit Version 0.55 lädt Hyprland automatisch `hyprland.lua` statt `hyprland.conf`, wenn beide/eine Lua-Config vorhanden ist — kein zusätzliches Plugin nötig, aber du brauchst mindestens diese Version.

## 🛠️ Installation

1. **Repository klonen**
   Das Repo **muss** unter `~/.config/dotfiles` abgelegt werden:
   ```bash
   git clone https://github.com/DEIN_USERNAME/dotfiles.git ~/.config/dotfiles
   cd ~/.config/dotfiles
   ```

2. **Setup ausführen**
   Führe einfach das mitgelieferte Installationsskript aus. Es verlinkt alle Configs, kompiliert den Rust-Code und kopiert die System-Dateien für den Login-Screen:
   ```bash
   chmod +x install.sh
   ./install.sh
   ```

3. **Neustart**
   Starte das System neu, damit SDDM (Login Screen) und der Keyd-Daemon aktiv werden.

## ⚙️ Wie funktioniert das?
Anstatt Config-Dateien versteckt im System zu haben, liegen sie alle hier in `~/.config/dotfiles`.
Das Skript `install.sh` legt am Original-Ort (z.B. `~/.config/hypr`, `~/.config/sway`) einfach eine Verknüpfung an, die hier auf das Repo zeigt.
Wenn du etwas am Ricing änderst, änderst du automatisch die Dateien in diesem Git-Repo. Du musst danach nur noch pushen!

Das Shell-Ricing (`shell/custom_bash.sh`) wird sowohl in `~/.bashrc` als auch in `~/.zshrc` eingebunden.

### Eigene Rust-Programme (`hypr/scripts/`)
- `rustbar`, `control-center`: Leiste und Panel, gestartet über `keep-alive.sh` (Neustart nach Absturz).
- `timer`: `timer -s 90`, `-m 25`, `-h 2` oder `timer 14:30`; füllt in der `rustbar` den Rahmen um das Centerpiece. `timer info` zeigt den Rest, `timer stop` bricht ab. Verlinkt nach `~/.local/bin`.
- `tile-fullscreen.lua` (kein Rust, spricht aber mit `rustbar`): `SUPER + SHIFT + F` macht den ganzen Workspace randlos, also ohne Leiste, Border und Gaps.
- `launch-splash`: Platzhalterfenster mit App-Icon, bis die echte App fertig gezeichnet ist, dann Überblendung (`FADE` in `veil.rs`, braucht `grim`). `launch-splash/hyprland.lua` setzt die App exakt an seinen Platz. Schließen bricht den Start ab. Merkt sich schwebende Fenster und Ladefenster in `~/.cache/launch-splash.windows`. Liefert auch die App-Liste für Rofi (`app-launcher.sh`).
- `link-apps.sh`: gibt auch Links und Dateien aus anderen Programmen den Platzhalter (eigene Desktop-Einträge, `link-apps.sh remove` macht es rückgängig).
- `session-restore/` (Python + Lua): `SUPER + M`, mit der Leertaste (oder Pfeil runter + Enter) `[x] keep windows` ankreuzen: Nach dem nächsten Login gehen dieselben Apps auf denselben Workspaces in derselben Anordnung auf, frisch gestartet und nur einmal. Nutzt die Platzhalter von `launch-splash` und baut die Workspaces, ohne auf sie zu wechseln. Gemerkt in `~/.local/state/hypr-session.lua`.
- `login/login.py` (liegt neben `hypr/`): Savanne mit Session-Auswahl auf tty1, aufgerufen von `~/.local/bin/session-menu`. Stürzt sie ab, kommt das alte Menü, der Fehler steht in `~/.local/state/login-error.log`. Ansehen ohne Start: `login-test`.
- `bt-menu`: Bluetooth-Menü, spricht direkt mit BlueZ. `rofi-bluetooth-menu.sh` startet es und ist der Fallback.

### Theme
`theme/apply.py <theme.json>` erzeugt alle Farben, auch für GTK 3/4 (`gtk/`, graue Caelestia-Flächen mit dem Akzent des Themes), Qt (übernimmt GTK) und die Ordner-Icons (`Papirus-Dotfiles`). `--active` wendet das aktive Theme erneut an und läuft bei jedem Login.

Spotify bekommt statt Grün den Akzent des Themes (nur Farbwerte im CSS, ohne Spicetify). Einmal `spotify-accent` ausführen, nach Spotify-Updates macht das der pacman-Hook `system/spotify-accent.hook` (nach `/etc/pacman.d/hooks/` kopieren); `spotify-accent restore` stellt das Original wieder her. Nach einem Theme-Wechsel Spotify neu starten.
