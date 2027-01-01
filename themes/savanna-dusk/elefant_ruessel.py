#!/usr/bin/env python3
"""Elefantenruessel schiebt sich vom rechten Rand herein, schwingt einmal hoch und zieht
sich wieder zurueck. Bestaetigung fuer Elefanten-Session an/aus.

Aufruf: elefant_ruessel.py [an|aus]   ("off" geht auch fuer aus). Ctrl+C beendet.
"""
import shutil, sys, time

DELAY = 0.13   # Sekunden pro Frame beim Wedeln
SLIDE = 0.07   # Sekunden pro Spalte beim Herein-/Herausschieben
SLIDE_OFF = 0.13  # "aus": Ruessel zieht sich langsamer zurueck
COLOR = 33     # ANSI-Farbe (33 = gelb, wie im fastfetch-Logo)

# Kopfansatz des stehenden Elefanten (schaut nach links), rechts vom Bildrand
# abgeschnitten: nur Stirnrand, ohne Auge.
HEAD = [
 r"          _",
 r"        /  ",
 r"       /   ",
 r"       |   ",
 r"       \   ",
]
HEIGHT, WIDTH = 8, 11

# Ruessel, ganze Zeilen 0-7 ueber dem Kopf (Leerzeichen sind durchsichtig). Er dreht
# sich als Ganzes um den Ansatz am Gesicht: oberer Rand endet immer bei ")" unter
# der Stirn, unterer Rand immer beim "'" ganz rechts unten (Kinn). Laenge und Dicke
# bleiben gleich, nur die Kruemmung kippt: haengend unten eingerollt -> waagerecht
# gestreckt -> schraeg hoch -> senkrecht, oben eingerollt (fast vertikal gespiegelt).
# Im Hochschwung liegt der Ruessel vor der Stirn, Stirnlinie und Hinterkante fallen
# zusammen.
TRUNK = {
 "rest": ["", "", "",
          r"  __",
          r" '. \ ",
          r"   \ '._)",
          r"    \.",
          r"      '._.'"],
 "flat": ["", "", "", "", "",
          r"  ______)",
          r" (_______.",
          r"          '"],
 "diag": ["",
          r"   __",
          r"   \ \ ",
          r"    \ \ ",
          r"     \ \ ",
          r"      \ )",
          r"       \ ",
          r"        '-'"],
 "up":   ["", "",
          r"  .----.",
          r" / .-. |",
          r" '-' | \ ",
          r"     |  )",
          r"     \ ",
          r"      '._.'"],
}
# Ein Schwung: hoch, oben kurz halten, auf demselben Weg zurueck. (Pose, Frames)
SWING = [("flat", 1), ("diag", 1), ("up", 4), ("diag", 1), ("flat", 1), ("rest", 2)]

def sprite(pose):
    """Kopfansatz + Ruessel in der Pose -> Zeilen (WIDTH breit)."""
    g = [list(l.ljust(WIDTH)) for l in HEAD] + [[" "] * WIDTH for _ in range(HEIGHT - len(HEAD))]
    for r, s in enumerate(TRUNK[pose]):
        for c, ch in enumerate(s):
            if ch != " ":
                g[r][c] = ch
    return ["".join(l) for l in g]

def place(pose, shown, cols):
    """Sprite so an den rechten Rand, dass `shown` Spalten davon sichtbar sind."""
    x = cols - shown
    out = []
    for l in sprite(pose):
        line = " " * max(0, x) + l[max(0, -x):]
        out.append(line[:cols].ljust(cols))
    return out

def frames(cols, off=False):
    """Ganze Animation -> [(Zeilen, Sekunden)]. Zeilen: HEIGHT Stueck, je `cols` breit,
    unten buendig gedacht. Getrennt von der Ausgabe, damit das GTK-Overlay sie
    uebernehmen kann."""
    # Spalte 0 ist in der Ruhepose leer: herein ab 2 sichtbaren Spalten bis ganz
    steps = range(2, WIDTH + 1)
    out = [(place("rest", n, cols), SLIDE) for n in steps]
    out[-1] = (out[-1][0], DELAY * 2)                    # kurz ankommen
    out += [(place(p, WIDTH, cols), DELAY * n) for p, n in SWING]   # Schwung + Pause
    back = SLIDE_OFF if off else SLIDE
    out += [(place("rest", n, cols), back) for n in reversed(steps[:-1])]
    out.append(([" " * cols] * HEIGHT, back))
    return out

def main():
    off = len(sys.argv) > 1 and sys.argv[1].lower() in ("aus", "off")
    out = sys.stdout
    out.write("\033[?1049h\033[?25l\033[%dm" % COLOR)
    try:
        cols, rows = shutil.get_terminal_size()
        top = ["\033[2K"] * max(0, rows - HEIGHT)
        for lines, t in frames(cols, off):
            out.write("\033[H" + "\n".join(top + lines[-rows:]))
            out.flush()
            time.sleep(t)
    except KeyboardInterrupt:
        pass
    finally:
        out.write("\033[0m\033[?25h\033[?1049l")
        out.flush()

if __name__ == "__main__":
    main()
