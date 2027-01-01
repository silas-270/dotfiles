#!/usr/bin/env python3
"""save.py - remembers which apps are open and how they are arranged.

Run by power-menu.sh ("keep windows"). The next Hyprland start opens them again, once
(hyprland.lua next to this file). Only app, workspace and arrangement are kept:
every app starts fresh.
"""
import glob
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import time

FILE = os.environ.get("SESSION_FILE") or os.path.expanduser("~/.local/state/hypr-session.lua")
# Helpers of this desktop, they come and go on their own.
SKIP = {"launch-splash", "ask-ai-overlay", "control-center", "elefant", "rofi", "aquamarine",
        "hyprland-donate-screen", "hyprland-update-screen", "polkit-gnome-authentication-agent-1"}


def hyprctl(*args):
    return json.loads(subprocess.run(["hyprctl", "-j", *args], capture_output=True, text=True, check=True).stdout)


def entries():
    """All desktop entries as (id, wm class, name, command, runs in a terminal, hidden, id as written)."""
    data = [os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share")]
    data += (os.environ.get("XDG_DATA_DIRS") or "/usr/local/share:/usr/share").split(":")
    seen = set()
    for d in data:
        for path in sorted(glob.glob(os.path.join(d, "applications", "*.desktop"))):
            ident = os.path.basename(path)[:-8]
            if ident in seen:
                continue
            seen.add(ident)
            keys, main = {}, False
            for line in open(path, encoding="utf-8", errors="replace"):
                line = line.strip()
                if line.startswith("["):
                    main = line == "[Desktop Entry]"
                elif main and "=" in line:
                    k, v = line.split("=", 1)
                    keys.setdefault(k.strip(), v.strip())
            try:
                cmd = [w for w in shlex.split(keys.get("Exec", "")) if not re.fullmatch(r"%\w", w)]
            except ValueError:
                continue
            # link-apps.sh wraps some apps: app-open.sh <id> <command>
            if len(cmd) > 2 and os.path.basename(cmd[0]) == "app-open.sh":
                cmd = cmd[2:]
            if cmd and shutil.which(cmd[0]):
                yield (ident.lower(), keys.get("StartupWMClass", "").lower(), keys.get("Name", "").lower(),
                       cmd, keys.get("Terminal") == "true", keys.get("NoDisplay") == "true", ident)


def command_for(win, known):
    """How to start the app of a window, as (desktop id or "", command), or None."""
    cls = win["initialClass"].lower()
    tests = (lambda e: e[0] == cls, lambda e: e[1] == cls,
             lambda e: e[0].split(".")[-1] == cls,
             lambda e: os.path.basename(e[3][0]).lower() == cls, lambda e: e[2] == cls)
    for test in tests:
        hits = [e for e in known if not e[4] and test(e)]
        if hits:
            hit = min(hits, key=lambda e: (e[5], len(e[3])))
            return hit[6], hit[3]
    # No desktop entry (AppImage, own program): the command it runs as.
    try:
        argv = open(f"/proc/{win['pid']}/cmdline").read().rstrip("\0").split("\0")
    except OSError:
        return None
    return ("", argv) if argv[0] and shutil.which(argv[0]) else None


def tree(wins, strict=True):
    """The dwindle tree behind some tiles: a window, or {axis, share, first, second}.

    Dwindle splits wide boxes side by side and tall ones on top of each other,
    so a tree that does the same is the real one. None if there is no such tree.
    """
    if len(wins) == 1:
        return wins[0]["slot"]
    x0, y0 = (min(w["at"][i] for w in wins) for i in (0, 1))
    x1, y1 = (max(w["at"][i] + w["size"][i] for w in wins) for i in (0, 1))
    wide = 0 if x1 - x0 >= y1 - y0 else 1
    for axis in ((wide,) if strict else (wide, 1 - wide)):
        lo, hi = ((x0, x1), (y0, y1))[axis]
        for w in sorted(wins, key=lambda w: w["at"][axis]):
            cut = w["at"][axis]
            a = [v for v in wins if v["at"][axis] + v["size"][axis] <= cut]
            b = [v for v in wins if v["at"][axis] >= cut]
            if not a or len(a) + len(b) != len(wins):
                continue
            first, second = tree(a, strict), tree(b, strict)
            if first is None or second is None:
                continue
            end = max(v["at"][axis] + v["size"][axis] for v in a)
            return {"axis": "xy"[axis], "share": round((end - lo) / (hi - lo), 5), "first": first, "second": second}
    if strict:
        return None
    # Cannot be cut (tabbed group): just next to each other.
    return {"axis": "xy"[wide], "share": 0.5, "first": wins[0]["slot"], "second": tree(wins[1:], False)}


def lua(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        return '"' + "".join(c if c.isprintable() and c not in '"\\' and ord(c) < 128
                             else "".join(f"\\{b:03d}" for b in c.encode()) for c in v) + '"'
    if isinstance(v, dict):
        return "{" + ", ".join(f"{k} = {lua(x)}" for k, x in v.items()) + "}"
    return "{" + ", ".join(lua(x) for x in v) + "}"


def main():
    def windows():
        return [w for w in hyprctl("clients") if w["mapped"] and w["workspace"].get("id", 0) > 0 and not w["pinned"]
                and w["initialClass"] and w["initialClass"].lower() not in SKIP]

    wins = windows()
    full = {w["address"]: w["fullscreen"] for w in wins if w["fullscreen"]}
    for addr in full:  # a fullscreen window hides which tile it is
        subprocess.run(["hyprctl", "dispatch", f'hl.dsp.window.fullscreen({{ window = "address:{addr}" }})'],
                       stdout=subprocess.DEVNULL)
    if full:
        time.sleep(0.1)
        wins = windows()

    known = list(entries())
    tiled_pids = {w["pid"] for w in wins if not w["floating"]}
    slots, workspaces = [], {}
    for w in sorted(wins, key=lambda w: (w["workspace"]["id"], w["at"])):
        if w["floating"] and w["pid"] in tiled_pids:
            continue  # a dialog, the app opens it itself when needed
        found = command_for(w, known)
        if not found:
            print(f"kein Startbefehl für {w['initialClass']}, übersprungen", file=sys.stderr)
            continue
        slot = {"class": w["initialClass"], "id": shlex.quote(found[0]) if found[0] else "",
                "cmd": shlex.join(found[1]), "pid": w["pid"],
                "ws": w["workspace"]["id"], "full": full.get(w["address"], 0)}
        if w["floating"]:
            mon = next(m for m in hyprctl("monitors") if m["id"] == w["monitor"])
            slot["float"] = {"x": w["at"][0] - mon["x"], "y": w["at"][1] - mon["y"],
                             "w": w["size"][0], "h": w["size"][1]}
        if w["focusHistoryID"] == 0:
            slot["focused"] = True
        slots.append(slot)
        w["slot"] = len(slots)
        if not w["floating"]:
            workspaces.setdefault(w["workspace"]["id"], []).append(w)

    if not slots:
        if os.path.exists(FILE):
            os.remove(FILE)
        return
    trees = [{"ws": ws, "tree": tree(ts) or tree(ts, strict=False)} for ws, ts in workspaces.items()]
    state = {"active": max(1, hyprctl("activeworkspace").get("id", 1)), "slots": slots, "trees": trees}
    os.makedirs(os.path.dirname(FILE), exist_ok=True)
    with open(FILE + ".new", "w") as f:
        f.write("return " + lua(state) + "\n")
        f.flush()
        os.fsync(f.fileno())
    os.replace(FILE + ".new", FILE)


main()
