#!/usr/bin/env python3
"""Kosmonaut huepft in Mondschwerkraft ueber den Desktop: der Begleiter vom Red-Moon-Theme.

Gestartet wird er ueber elefant-overlay.py, sobald das Theme "begleiter": "kosmonaut" hat
(theme.json), oder direkt. Aufruf und Bedienung sind dieselben wie beim Elefanten, Fenster,
Blase und Tasten kommen von dort: von rechts rein bis zu einem Viertel der Bildschirmbreite,
mit Text winkt er und redet, dann dreht er sich um und huepft raus.
Mit --ruessel an|aus lehnt er sich nur von rechts rein: an = winken, aus = salutieren.

Die Bilder sind aus einem 3D-Modell vorgerechnet, Zeichen so gross wie im Terminal
(dotfiles/themes/red-moon/kosmonaut/mini_bauen.py). Die Spruenge sind pixelgenau."""
import gzip, importlib.util, json, math, os, random, sys

HERE = os.path.dirname(os.path.realpath(__file__))
_s = importlib.util.spec_from_file_location("elefant_overlay", os.path.join(HERE, "elefant-overlay.py"))
E = importlib.util.module_from_spec(_s); _s.loader.exec_module(E)
from gi.repository import GLib, Gtk
import cairo

HOPS = 4                   # Spruenge bis zum Halt (und wieder raus)
AIR = 1.25                 # Sekunden in der Luft
CROUCH = 0.30              # Sekunden in den Knien zwischen zwei Spruengen
PEAK = 105                 # Sprunghoehe in Pixeln
TICK = 1 / 40              # Bildabstand in Bewegung
SETTLE = 0.5               # Sekunden zum Aufrichten nach der letzten Landung
TURN = 0.75                # Sekunden fuers Umdrehen
DUST = 0.45                # Sekunden, die der Staub nach einer Landung fliegt
HALO = 36                  # Rand des Hintergrunds in Pixeln
TAIL_ROW = 4               # Zeile der Figur, auf die der Blasenzipfel zeigt (Visier)
TAIL_GAP = 10              # Spalten von der Koerpermitte bis zur Zipfelspitze
PEEK = 25                  # so viele Spalten schaut er beim Reinlehnen raus
SLIDE, LIFT = 0.5, 0.25    # Sekunden: reinlehnen, Arm heben
GREET = {"an": 1.6, "aus": 0.9}    # Sekunden winken bzw. salutieren

with gzip.open(os.path.join(HERE, "..", "..", "themes", "red-moon", "kosmonaut",
                            "kosmonaut-frames.json.gz")) as f:
    DATA = json.load(f)
SEQ, ROWS, COLS = DATA["seq"], DATA["rows"], DATA["cols"]
MIDDLE = COLS // 2

SUIT = E.bar_color("fg_primary", (0.89, 0.90, 0.91))
RED = E.bar_color("accent_hover", (0.87, 0.29, 0.25))
INK = {"s": SUIT, "m": tuple(.86 * v for v in SUIT), "r": RED, "v": (.60, .61, .64)}

def craters(length=157):
    """Mondboden statt Gras."""
    rng = random.Random(11)
    bits = ["\\__/", ".", "\\_/", "_.-._", "o", "\\___/", ". .", ".:", "\\__/"]
    g, x = [" "] * length, 0
    while True:
        x += rng.randint(3, 8)
        t = rng.choice(bits)
        if x + len(t) >= length: return "".join(g)
        g[x:x + len(t)] = t; x += len(t)

# Masse des Elefantenfensters auf den Kosmonauten umstellen, oben Luft fuer den Sprung
E.HEIGHT, E.WIDTH, E.HALO_PAD = ROWS, COLS, math.ceil(PEAK / E.CELL_H) + 2
E.make_ground = craters

def pick(name, u):
    """Bild beim Anteil u (0..1) der Bildfolge."""
    s = SEQ[name]
    return s[max(0, min(len(s) - 1, int(u * len(s))))]

class Kosmonaut(E.Overlay):
    def __init__(self, texts=(), greet=None):
        super().__init__(texts)
        self.greet = greet if greet in (None, "aus") else "an"
        if self.greet: self.phase = "greet"
        self.start = self.now()
        self.px = float(self.cols)         # linke Kante in Spalten, darf krumm sein
        self.py = 0.0                      # Hoehe ueber dem Boden in Pixeln
        self.puffs = []                    # (Zeit, Spalte Koerpermitte)
        self.n = -1                        # laufender Sprung
        self.later(TICK)

    @staticmethod
    def now(): return GLib.get_monotonic_time() / 1e6

    def enter(self, phase):
        self.phase, self.start = phase, self.now()

    def tick(self):
        self.timer = None
        t = self.now() - self.start
        if self.phase in ("in", "out"):
            out = self.phase == "out"
            n, rest = divmod(t, CROUCH + AIR)
            if n != self.n:                # aufgekommen
                if self.n >= 0: self.puffs.append((self.now(), self.px + MIDDLE))
                self.n = n
            if n >= HOPS:
                if out:
                    Gtk.main_quit(); return False
                self.x = self.stop
                self.px, self.py = float(self.stop), 0.0
                self.enter("settle")
            else:
                u = max(0.0, (rest - CROUCH) / AIR)
                self.py = PEAK * 4 * u * (1 - u)
                way = (n + u) / HOPS * (self.cols - self.stop)
                self.px = self.stop + way if out else self.cols - way
        elif self.phase == "settle" and t > SETTLE:
            self.enter("talk" if self.lines else "turn")
        elif self.phase == "talk":
            if self.typed < self.total: self.typed += 1
        elif self.phase == "turn" and t > TURN:
            self.n = -1
            self.enter("out")
        elif self.phase == "greet":
            end = 2 * (SLIDE + LIFT) + GREET[self.greet]
            if t > end:
                Gtk.main_quit(); return False
            u = max(0.0, min(1.0, t / SLIDE, (end - t) / SLIDE))
            self.px = self.cols - PEEK * u * u * (3 - 2 * u)
        self.build()
        self.queue_draw()
        delay = TICK
        if self.phase == "talk":
            if self.typed == 0: self.grab(True)
            if self.top is None and self.typed >= self.total: self.typed_out()
            delay = (E.FRAME_DELAY if self.top is not None else
                     E.TYPE_DELAY if self.typed else E.BUBBLE_PAUSE)
        self.later(delay)
        return False

    def frame_now(self):
        t = self.now() - self.start
        if self.phase in ("in", "out"):
            step = CROUCH + AIR
            return pick("hopR" if self.phase == "out" else "hopL", t % step / step)
        if self.phase == "settle": return pick("settle", t / SETTLE)
        if self.phase == "turn": return pick("turn", t / TURN)
        if self.phase == "greet":
            t -= SLIDE
            hold = GREET[self.greet]
            up = "greet_up" if self.greet == "an" else "salute"
            if t < LIFT: return pick(up, t / LIFT)
            if t > LIFT + hold: return pick(up, 1 - (t - LIFT - hold) / LIFT)
            return pick("greet_wave", (t - LIFT) / (hold / 2) % 1) if self.greet == "an" else SEQ[up][-1]
        w = t % 12                         # beim Reden ab und zu winken
        if w < .3: return pick("raise", w / .3)
        if w < 2.5: return pick("wave", (w - .3) / 1.1 % 1)
        if w < 2.8: return pick("raise", (2.8 - w) / .3)
        return SEQ["stand"][0]

    def close_bubble(self):
        self.grab(False)
        self.enter("turn")
        self.build(); self.queue_draw()
        self.later(TICK)

    def build(self):
        """Figur waehlen, Blase ins Raster; gezeichnet wird die Figur in on_draw."""
        self.frame = self.frame_now()
        self.grid = [[" "] * self.cols for _ in range(self.above + ROWS)]
        self.speech, self.box = set(), None
        if self.phase == "talk":
            b, top, left, self.box = self.place_bubble()
            for r, line in enumerate(b, top):
                for c, ch in enumerate(line, left):
                    if ch != " " and 0 <= c < self.cols: self.grid[r][c] = ch
            self.speech = self.halo(b, top, left)

    def place_bubble(self):
        """Blase links neben dem Helm, Zipfel in der rechten Kante
        -> (Zeilen, oben, links, klickbarer Kasten im Raster)."""
        raw = E.bubble(self.lines, self.typed, self.top)
        head, body = raw[0], raw[1:-1 - len(E.BUBBLE_TAIL)]
        body += ["|" + " " * (len(head) - 2) + "|"] * (2 - len(body))   # Zipfel braucht zwei Zeilen
        at = (len(body) - 1) // 2
        body[at] = body[at][:-1] + "'-."
        body[at + 1] = body[at + 1][:-1] + ".-'"
        b = [head] + body + ["'" + head[1:-1] + "'"]
        top = self.above + TAIL_ROW - 1 - at
        left = self.x + MIDDLE - TAIL_GAP - len(head) - 2
        return b, top, left, (left, top, left + len(head) - 1, top + len(b) - 1)

    def figure_back(self, ox, oy):
        """Hintergrund der Figur: jede Zeile gefuellt, rundum HALO Pixel Rand."""
        out, n = [], HALO // self.lh
        for r, (text, _, _) in enumerate(self.frame, self.above):
            if not text: continue
            a, b = len(text) - len(text.lstrip()), len(text)
            for d in range(-n, n + 1):
                pad = int(math.sqrt(HALO ** 2 - (d * self.lh) ** 2))
                out.append(cairo.RectangleInt(a * self.cw - pad + ox, (r + d) * self.lh + oy,
                                              (b - a) * self.cw + 2 * pad, self.lh))
        return out

    def on_draw(self, _w, ctx):
        cw, lh = self.cw, self.lh
        ctx.set_operator(cairo.OPERATOR_SOURCE)
        ctx.set_source_rgba(0, 0, 0, 0); ctx.paint()
        ctx.set_operator(cairo.OPERATOR_OVER)
        if not self.grid: return
        ox, oy = round(self.px * cw), -round(self.py)
        # Region statt einzelner Rechtecke: Ueberlappung von Figur und Blase zaehlt einmal
        reg = cairo.Region(self.figure_back(ox, oy)
                           + [cairo.RectangleInt(c * cw, r * lh, cw, lh) for r, c in self.speech])
        for i in range(reg.num_rectangles()):
            q = reg.get_rectangle(i); ctx.rectangle(q.x, q.y, q.width, q.height)
        ctx.set_source_rgba(*E.BUBBLE_BG, E.BUBBLE_ALPHA); ctx.fill()
        ctx.select_font_face(E.FONT); ctx.set_font_size(E.SIZE)

        def char(x, y, ch, rgb, a=1.0):
            ctx.set_source_rgba(*rgb, a); ctx.move_to(x, y + self.ascent); ctx.show_text(ch)
        floor = (self.above + ROWS - 1) * lh
        if self.phase != "greet":
            # Boden waechst ein Stueck voraus und verschwindet hinter ihm wieder
            edge = self.px if self.phase == "out" else self.px - 10
            mid = int(self.px) + MIDDLE
            body = range(mid - 7, mid + 7) if self.py < lh * 1.5 else ()
            for c in range(max(0, math.ceil(edge)), self.cols):
                if self.ground[c] != " " and c not in body:
                    char(c * cw, floor, self.ground[c], SUIT, .75)
        # Staub: fliegt in flachen Boegen zur Seite weg
        now = self.now()
        self.puffs = [q for q in self.puffs if now - q[0] < DUST]
        for t0, mid in self.puffs:
            u = (now - t0) / DUST
            for side in (-1, 1):
                for dist, high, ch in ((4, 10, "."), (6, 18, "'"), (8, 7, ".")):
                    char((mid + side * (5 + dist * u)) * cw, floor - high * 4 * u * (1 - u), ch,
                         SUIT, 1 - u)
        for r, row in enumerate(self.grid):
            for c, ch in enumerate(row):
                if ch != " ": char(c * cw, r * lh, ch, SUIT)
        for r, (text, mat, lum) in enumerate(self.frame, self.above):
            for c, ch in enumerate(text):
                if ch != " ":
                    v = .5 + .055 * int(lum[c])
                    char(c * cw + ox, r * lh + oy, ch, [min(1, k * v) for k in INK[mat[c]]])

if __name__ == "__main__":
    args = sys.argv[1:]
    if args[:1] == ["--ruessel"]:
        win = Kosmonaut(greet=args[1] if len(args) > 1 else "an")
    else:
        win = Kosmonaut(args)
    win.show_all()
    Gtk.main()
