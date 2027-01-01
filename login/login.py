#!/usr/bin/env python3
"""login.py - the screen before Hyprland starts, for the plain Linux console.

A savanna in characters and the sessions next to it; the greeting is another one
every time. Arrows or j/k and Enter, or the number; q or Esc is the TTY.

session-menu runs `login.py --pick FILE`, which writes the choice into FILE, and
starts it. Without that (`login-test`) nothing happens but the picture.
"""
import json
import os
import random
import re
import select
import signal
import subprocess
import sys
import termios
import time
import tty

# In characters. One is 8x16 pixels on the console, so 2 columns = 1 row.
SIDEBAR = 40
GAP_X, GAP_Y = 2, 1

# What the sidebar shows, and what it is called in session-menu
SESSIONS = [("Hyprland", "hyprland"), ("Caelestia", "caelestia"), ("Sway", "sway"), ("TTY", "tty")]



def art(text):
    return text.strip("\n").split("\n")


# The one fastfetch shows, fastfetch/bashlogo-hyprland.txt
ELEPHANT = art(r"""
                        ____
                   .---'-    \
      .-----------/           \
     /           (         ^  |   __
&   (             \        O  /  / .'
'._/(              '-'  (.   (_.' /
     \                    \     ./
      |    |       |    |/ '._.'
       )   @).____\|  @ |
   .  /    /       (    |
  \|, '_:::\  . ..  '_:::\ ..\).
""")
# Mirrored, so he looks at the sidebar
ELEPHANT = [line.ljust(max(map(len, ELEPHANT)))[::-1].translate(str.maketrans("/\\()<>[]{}", "\\/)(><][}{")) for line in ELEPHANT]

# One after the other, a new one every time; Portuguese by the time of day is the last
GREETINGS = [art(text) for text in (
    r"""
 ____         _            _        _
|  _ \  _ __ (_)__      __(_)  ___ | |_
| |_) || '__|| |\ \ /\ / /| | / _ \| __|
|  __/ | |   | | \ V  V / | ||  __/| |_
|_|    |_|   |_|  \_/\_/ _/ | \___| \__|
                        |__/
""",
)]

# Bom dia, boa tarde, boa noite
PORTUGUESE = [art(text) for text in (
    r"""
 ____                             _  _
| __ )   ___   _ __ ___        __| |(_)  __ _
|  _ \  / _ \ | '_ ` _ \      / _` || | / _` |
| |_) || (_) || | | | | |    | (_| || || (_| |
|____/  \___/ |_| |_| |_|     \__,_||_| \__,_|
""",
    r"""
 ____                     _                   _
| __ )   ___    __ _     | |_  __ _  _ __  __| |  ___
|  _ \  / _ \  / _` |    | __|/ _` || '__|/ _` | / _ \
| |_) || (_) || (_| |    | |_| (_| || |  | (_| ||  __/
|____/  \___/  \__,_|     \__|\__,_||_|   \__,_| \___|
""",
    r"""
 ____                                   _  _
| __ )   ___    __ _      _ __    ___  (_)| |_  ___
|  _ \  / _ \  / _` |    | '_ \  / _ \ | || __|/ _ \
| |_) || (_) || (_| |    | | | || (_) || || |_|  __/
|____/  \___/  \__,_|    |_| |_| \___/ |_| \__|\___|
""",
)]

SUN = art(r"""
                    \        |        /
         '.                                   .'
           '.         _.-~~~~~~~-._         .'
                   .-'             '-.
     '-._        .'                   '.        _.-'
                /                       \
               /                         \
              ;                           ;
  --- -- -    |                           |    - -- ---
""")

TREE = art(r"""
                     _.-~~-._      __..--~~--..__
            _..--~~''        ''-~~''             ''~-._
        .-~'      .    '         .       '     .       '~-.
      .'    '         .     .         '      .      '      '.
     (   .       '       '        .       '      .      .    )
      '~-..__ .     .  __..__  .     __..__    '    __..--~'
             ''~~--~~''\ \   ''~~--~~'/ /  ''~~--~~''
                        \ \    \ \   / /    / /
                         \ \    \ \ / /   / /
                          \ '.   \ ' /  .' /
                           '. '.  | | .' .'
                             '. '.| |' .'
                               '. '  .'
                                 \   |
                                  |  |
                                  |  |
                                  |  (
                                  |   |
                                 /    |
                                /     \
                            _.-'  /\   '-._
""")

SMALL_TREE = art(r"""
    _.--~~--._
 .-'  .    '  '-.
(___.____.____.__)
     \ \  | /
      '.\ |/
         ||
         ||
""")

BIRDS = art(r"""
 _   _
  '.'      _   _
            '.'
    _   _
     '.'
""")

TUFTS = ["\\|,", "..\\).", ". ..", ",", ".", "\\|/", "."]  # like the grass at his feet

STATE = os.environ.get("LOGIN_STATE") or os.path.expanduser("~/.local/state/login-greeting")
COLORS = os.path.expanduser("~/.config/theme/generated/colors.json")


def theme():
    colors = {"term_bg": "#1E130D", "fg_muted": "#C2AA95", "accent": "#FF8C00"}
    try:
        with open(COLORS) as f:
            colors.update({k: v for k, v in json.load(f).items() if k in colors})
    except (OSError, ValueError, AttributeError):
        pass
    return colors


def mix(a, b, part):
    a, b = (([int(c.lstrip("#")[i:i + 2], 16) for i in (0, 2, 4)]) for c in (a, b))
    return "#" + "".join(f"{round(x + (y - x) * part):02X}" for x, y in zip(a, b))


def console():
    """The Linux console this ends up on (`/dev/tty` if directly), None in other terminals.

    tmux rounds colours to the eight basic ones there, so those are what we use,
    and what they look like has to be told to the console itself.
    """
    if os.environ.get("TERM") == "linux":
        return "/dev/tty"
    if os.environ.get("TMUX"):
        try:
            out = subprocess.run(["tmux", "display-message", "-p", "#{client_termname} #{client_tty}"],
                                 capture_output=True, text=True, timeout=1).stdout.split()
        except (OSError, subprocess.SubprocessError):
            return None
        if len(out) == 2 and out[0] == "linux":
            return out[1]
    return None


def tell(tty_path, text):
    try:
        with open(tty_path, "w") as f:
            f.write(text)
    except OSError:
        pass


# What is drawn in which colour
STYLE = {}


def palette(colors, on_console):
    """Fills STYLE; returns what sets up the console, which knows 16 colours but lets us say which."""
    names = {"text": ("7", colors["fg_muted"]), "line": ("4", colors["fg_muted"]), "accent": ("3", mix(colors["accent"], colors["fg_muted"], 0.35)),
             "dim": ("1", mix(colors["term_bg"], colors["fg_muted"], 0.45))}
    if on_console:
        STYLE.update(text="\033[0;37m", line="\033[0;34m", accent="\033[0;33m", dim="\033[0;31m")
        slots = dict(names.values())  # the background stays black
        return "".join(f"\033]P{n}{c.lstrip('#')[:6]}" for n, c in slots.items())
    for name, (_, c) in names.items():
        STYLE[name] = "\033[0;38;2;" + ";".join(str(int(c.lstrip("#")[i:i + 2], 16)) for i in (0, 2, 4)) + "m"
    return ""


def portuguese(hour):
    return PORTUGUESE[0 if 5 <= hour < 12 else 1 if 12 <= hour < 19 else 2]


def next_greeting():
    greetings = [*GREETINGS, portuguese(time.localtime().tm_hour)]
    try:
        with open(STATE) as f:
            n = (int(f.read()) + 1) % len(greetings)
    except (OSError, ValueError):
        n = 0
    try:
        os.makedirs(os.path.dirname(STATE), exist_ok=True)
        with open(STATE, "w") as f:
            f.write(str(n))
    except OSError:
        pass
    return greetings[n]


def frame(x, y, w, h):
    """A frame with its top left corner at column x, row y (from 0)."""
    if w < 2 or h < 2:
        return ""
    at = lambda row: f"\033[{row + 1};{x + 1}H"
    out = [at(y) + "┌" + "─" * (w - 2) + "┐"]
    for row in range(y + 1, y + h - 1):
        out.append(at(row) + "│" + f"\033[{row + 1};{x + w}H" + "│")
    out.append(at(y + h - 1) + "└" + "─" * (w - 2) + "┘")
    return "".join(out)


def layout():
    """Both frames as (x, y, width, height)."""
    cols, rows = os.get_terminal_size()
    height = rows - 2 * GAP_Y
    side = min(SIDEBAR, cols // 3)
    main_x = GAP_X + side + GAP_X
    return (GAP_X, GAP_Y, side, height), (main_x, GAP_Y, cols - main_x - GAP_X, height)


def show(text):
    sys.stdout.write(text)
    sys.stdout.flush()


def menu(current):
    """The sessions, only drawn with characters: `> Hyprland` is the chosen one."""
    x, y, w, h = layout()[0]
    x, y, w, h = x + 3, y + 2, w - 6, h - 4  # inside the frame
    step = 2 if h >= 2 * len(SESSIONS) else 1  # an empty row in between if it fits
    if w < 1 or h < len(SESSIONS):
        return ""
    out = []
    for i, (name, _) in enumerate(SESSIONS):
        color, mark = (STYLE["accent"], "> ") if i == current else (STYLE["text"], "  ")
        out.append(f"{color}\033[{y + i * step + 1};{x + 1}H" + (mark + name)[:w].ljust(w))
    return "".join(out) + "\033[0m"


class Canvas:
    """Characters with a style; pictures only go where they fit and nothing else is."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.cells = {}

    def free(self, x, y, w, h):
        return 0 <= x and 0 <= y and x + w <= self.w and y + h <= self.h and not any(
            (c, r) in self.cells for r in range(y, y + h) for c in range(x, x + w))

    def put(self, lines, x, y, style, margin=0):
        w = max(map(len, lines))
        if not (0 <= x and x + w <= self.w and 0 <= y and y + len(lines) <= self.h):
            return False
        if margin and any((x + c + near, y + r) in self.cells for r, line in enumerate(lines)
                          for c, char in enumerate(line) if char != " " for near in range(-margin, margin + 1)):
            return False
        for r, line in enumerate(lines):
            for c, char in enumerate(line):
                if char != " ":
                    self.cells[x + c, y + r] = (char, style)
        return True

    def text(self, x0, y0):
        out, last, style = [], None, None
        for (x, y), (char, name) in sorted(self.cells.items(), key=lambda i: (i[0][1], i[0][0])):
            if (x - 1, y) != last:
                out.append(f"\033[{y0 + y + 1};{x0 + x + 1}H")
            if name != style:
                out.append(STYLE[name])
                style = name
            out.append(char)
            last = (x, y)
        return "".join(out) + "\033[0m"


def savanna(w, h, greeting):
    """He walks towards the setting sun. Smaller screens get less of it."""
    canvas = Canvas(w, h)
    wide = lambda lines: max(map(len, lines))
    ground = h - 1 - h // 5  # the row his feet are in
    on_ground = lambda lines, x, style: canvas.put(lines, x, ground - len(lines) + 1, style, margin=2)

    if not on_ground(ELEPHANT, (w - wide(ELEPHANT)) // 2, "accent"):
        return canvas
    above = ground - len(ELEPHANT) + 1
    canvas.put(greeting, (w - wide(greeting)) // 2, max(1, (above - 6) * 2 // 5), "text", margin=1)
    edge = min(len(line) - len(line.lstrip()) for line in SUN)
    for margin in range(w // 24, 0, -1):  # both closer to the frame if it is tight
        if on_ground(TREE, w - margin - wide(TREE), "line"):
            break
    for margin in range(margin, 0, -1):
        if on_ground(SUN, margin - edge, "line"):
            canvas.put(BIRDS, margin - edge + wide(SUN) - 6, ground - len(SUN) - 9, "line", margin=1)
            break
    on_ground(SMALL_TREE, (w + wide(ELEPHANT)) // 2 + 10, "dim")  # far away

    same = random.Random(7)  # the same picture every time
    x = 1
    while x < w - 6:  # the grass at his feet goes on to both sides
        tuft = same.choice(TUFTS)
        canvas.put([tuft], x, ground, "dim", margin=1)
        x += len(tuft) + same.randint(2, 7)
    for row in range(ground + 1, h):  # and gets sparser towards us
        x = same.randint(0, 14)
        while x < w - 6:
            tuft = same.choice(TUFTS)
            canvas.put([tuft], x, row, "dim", margin=1)
            x += len(tuft) + same.randint(9, 34)
    for _ in range(w * above // 110):
        x, y = same.randrange(1, w - 1), int(above * same.random() ** 1.4)
        if canvas.free(max(0, x - 3), max(0, y - 1), 7, 3):
            canvas.put([same.choice("....'+*")], x, y, "dim")
    return canvas


def draw(current, greeting):
    side, rest = layout()
    x, y, w, h = rest
    show("\033[0m\033[2J" + STYLE["line"] + frame(*side) + frame(*rest)
         + savanna(max(0, w - 2), max(0, h - 2), greeting).text(x + 1, y + 1) + menu(current))


def keys(data):
    """Single keys from what the terminal sent; arrows are \\033[A and so on."""
    return re.findall(r"\033[\[O][0-9;]*[A-Za-z~]|.", data.decode(errors="ignore"), re.S)


def choose(fd, wake):
    """Runs the menu; the chosen session, or None if it was left."""
    current, greeting = 0, next_greeting()
    draw(current, greeting)
    while True:
        ready, _, _ = select.select([fd, wake], [], [])
        if wake in ready:
            os.read(wake, 64)
            draw(current, greeting)
        if fd not in ready:
            continue
        data = os.read(fd, 64)
        if not data:
            return None
        for key in keys(data):
            if key in ("\033[A", "\033OA", "k"):
                current = (current - 1) % len(SESSIONS)
            elif key in ("\033[B", "\033OB", "j"):
                current = (current + 1) % len(SESSIONS)
            elif key in ("\n", "\r"):
                return SESSIONS[current][1]
            elif key.isdecimal() and 1 <= int(key) <= len(SESSIONS):
                return SESSIONS[int(key) - 1][1]
            elif key in ("q", "Q", "\033"):
                return None
        show(menu(current))


def main():
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        sys.exit("login.py braucht ein Terminal")
    fd = sys.stdin.fileno()
    before = termios.tcgetattr(fd)
    wake_r, wake_w = os.pipe()
    os.set_blocking(wake_w, False)
    signal.set_wakeup_fd(wake_w)
    signal.signal(signal.SIGWINCH, lambda *_: None)  # wakes select below
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
    chosen, screen = None, console()
    try:
        tty.setcbreak(fd)
        colors = palette(theme(), bool(screen))
        if screen:
            tell(screen, colors)
        show("\033[?25l")
        chosen = choose(fd, wake_r)
    except KeyboardInterrupt:
        pass
    finally:
        termios.tcsetattr(fd, termios.TCSADRAIN, before)
        if screen:
            tell(screen, "\033]R")
        show("\033[0m\033[?25h\033[2J\033[H")
    if len(sys.argv) == 3 and sys.argv[1] == "--pick":
        with open(sys.argv[2], "w") as f:
            f.write(chosen or "tty")
    elif chosen:
        print(f"Test: hier würde jetzt '{chosen}' starten.")


if __name__ == "__main__":
    main()
