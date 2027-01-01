#!/usr/bin/env python3
"""Ask AI: WebKitGTK Overlay for Screenshot Q&A with Markdown & KaTeX Math."""

import os
import base64
import json
import shutil
import subprocess
import sys
import threading
import warnings
import cairo

warnings.filterwarnings("ignore", category=DeprecationWarning)

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
gi.require_version("JavaScriptCore", "4.1")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, WebKit2

# Claude runs here so it doesn't pick up the home directory's CLAUDE.md / memory
WORK_DIR = os.path.expanduser("~/.cache/ask-ai")

# The API rejects images above 5 MB base64; stay safely below that
MAX_IMAGE_BYTES = 3_500_000

# Batch streamed tokens so WebKit isn't flooded with one JS call per token
CHUNK_FLUSH_MS = 50

MATH_SYS_PROMPT = (
    "You are a concise AI study aid. "
    "You have NO tools: you cannot run commands, read or write files, or browse. "
    "If asked to do any of that, say briefly that you can't and never write tool calls or XML as text. "
    "MANDATORY FORMATTING: Format ALL mathematical notation, formulas, symbols, variables, sets, and equations in LaTeX. "
    "Use $...$ for inline math (e.g. $X \\subset \\mathbb{R}^n$, $\\bar{x} \\in X$, $\\bar{y} := f(\\bar{x}) \\in Y$, $\\mathfrak{M}$, $f \\in C^k(X; Y)$, $f'(\\bar{x})$) "
    "and $$...$$ for display equations. "
    "NEVER use raw unicode characters for math (do NOT use ℝ, ⁿ, ᵐ, ᵏ, ⊂, ∈, ⁻¹, x̄, ȳ, 𝔐). Always use proper LaTeX macros (\\mathbb{R}^n, \\subset, \\in, \\mathfrak{M}, \\bar{x}, \\bar{y}, ^{-1})."
)


def find_claude_binary():
    candidate = shutil.which("claude")
    if candidate:
        return candidate
    local_path = os.path.expanduser("~/.local/bin/claude")
    if os.path.isfile(local_path) and os.access(local_path, os.X_OK):
        return local_path
    cargo_path = os.path.expanduser("~/.cargo/bin/claude")
    if os.path.isfile(cargo_path) and os.access(cargo_path, os.X_OK):
        return cargo_path
    return "claude"


def load_theme_colors():
    paths = [
        os.path.expanduser("~/.config/theme/generated/colors.json"),
        os.path.expanduser("~/.config/dotfiles/theme/generated/colors.json"),
        os.path.expanduser("~/dotfiles/theme/generated/colors.json"),
    ]
    colors_path = next((p for p in paths if os.path.isfile(p)), paths[0])
    if os.path.isfile(colors_path):
        try:
            with open(colors_path, "r", encoding="utf-8") as f:
                data = json.load(f)
                return data.get("colors", {})
        except Exception as e:
            print(f"[ask-ai] could not load colors.json: {e}", file=sys.stderr)
    return {
        "bg_base": "#54382B",
        "bg_input": "#664839",
        "fg_primary": "#F2E3D5",
        "fg_muted": "#C2AA95",
        "accent": "#FF8C00",
        "border": "#7A523D",
    }


def load_image_block(path):
    """Read the screenshot into an API image block, shrinking it if too large."""
    if not path or not os.path.isfile(path):
        return None
    try:
        with open(path, "rb") as f:
            data = f.read()
        if len(data) > MAX_IMAGE_BYTES:
            pixbuf = GdkPixbuf.Pixbuf.new_from_file(path)
            while len(data) > MAX_IMAGE_BYTES:
                pixbuf = pixbuf.scale_simple(
                    int(pixbuf.get_width() * 0.75),
                    int(pixbuf.get_height() * 0.75),
                    GdkPixbuf.InterpType.HYPER,
                )
                _ok, data = pixbuf.save_to_bufferv("png", [], [])
        return {
            "type": "image",
            "source": {
                "type": "base64",
                "media_type": "image/png",
                "data": base64.b64encode(data).decode("ascii"),
            },
        }
    except Exception as e:
        print(f"[ask-ai] could not load screenshot: {e}", file=sys.stderr)
        return None
    finally:
        try:
            os.remove(path)
        except OSError:
            pass


class AskAiOverlay:

    def __init__(self, screenshot_path=None, demo_mode=False):
        self.demo_mode = demo_mode
        self.image_block = load_image_block(screenshot_path)
        self.theme_colors = load_theme_colors()
        self.claude_bin = find_claude_binary()

        # One long-lived Claude process per overlay; follow-ups go to its stdin
        self.proc = None
        self.image_sent = False
        self.turn_active = False
        self.closing = False
        self.stderr_lines = []
        self.chunk_buffer = []
        self.chunk_lock = threading.Lock()
        self.flush_scheduled = False

        GLib.set_prgname("ask-ai-overlay")
        GLib.set_application_name("ask-ai-overlay")

        # Window setup
        self.window = Gtk.Window(type=Gtk.WindowType.TOPLEVEL)
        self.window.set_wmclass("ask-ai-overlay", "ask-ai-overlay")
        self.window.set_title("Ask AI")
        self.window.set_default_size(900, 650)
        self.window.set_position(Gtk.WindowPosition.CENTER)
        self.window.set_decorated(False)

        # Transparency & visual setup
        screen = self.window.get_screen()
        visual = screen.get_rgba_visual()
        if visual and screen.is_composited():
            self.window.set_visual(visual)
        self.window.set_app_paintable(True)

        css_provider = Gtk.CssProvider()
        css_provider.load_from_data(b"""
            window, decoration, .background {
                background-color: transparent;
                background-image: none;
                box-shadow: none;
                border: none;
            }
        """)
        Gtk.StyleContext.add_provider_for_screen(
            screen, css_provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        self.window.connect("destroy", self.quit)
        self.window.connect("key-press-event", self.on_key_press)
        self.window.connect("draw", self.on_draw)

        # WebKit content manager and bridge
        self.content_manager = WebKit2.UserContentManager()
        self.content_manager.register_script_message_handler("pybridge")
        self.content_manager.connect(
            "script-message-received::pybridge", self.on_js_message
        )

        self.webview = WebKit2.WebView.new_with_user_content_manager(
            self.content_manager
        )
        bg = Gdk.RGBA()
        bg.parse("rgba(0,0,0,0)")
        self.webview.set_background_color(bg)

        # Settings
        settings = self.webview.get_settings()
        settings.set_enable_javascript(True)
        settings.set_enable_developer_extras(True)
        # The software renderer drops semi-transparent content on Wayland
        # (backgrounds, text on them); the GPU path keeps RGBA transparency
        settings.set_hardware_acceleration_policy(
            WebKit2.HardwareAccelerationPolicy.ALWAYS
        )

        self.window.add(self.webview)

        # Load UI
        ui_dir = os.path.dirname(os.path.abspath(__file__))
        html_path = os.path.join(ui_dir, "ask-ai-ui", "index.html")
        self.webview.load_uri(f"file://{html_path}")

    def show(self):
        self.window.show_all()

    def quit(self, *_args):
        self.stop_claude()
        Gtk.main_quit()

    def on_draw(self, _widget, cr):
        cr.set_operator(cairo.OPERATOR_CLEAR)
        cr.paint()
        return False

    def on_key_press(self, _widget, event):
        if event.keyval == Gdk.KEY_Escape:
            self.quit()
            return True
        return False

    def eval_js(self, script):
        GLib.idle_add(lambda: self.webview.run_javascript(script, None, None, None))

    def on_js_message(self, _manager, js_result):
        try:
            val_str = js_result.get_js_value().to_string()
            data = json.loads(val_str)
            action = data.get("action")

            if action == "ready":
                colors_json = json.dumps(self.theme_colors)
                self.eval_js(f"setTheme({colors_json});")
                if self.demo_mode:
                    self.load_demo()

            elif action == "ask":
                prompt = data.get("prompt", "")
                if prompt:
                    self.ask(prompt)

            elif action == "hide":
                self.hide()

            elif action == "log":
                print(f"[ask-ai js] {data.get('message')}", file=sys.stderr)

            elif action == "error":
                print(f"[ask-ai js error] {data.get('message')}", file=sys.stderr)

        except Exception as e:
            print(f"[ask-ai] JS message error: {e}", file=sys.stderr)

    def hide(self):
        # Park the window on a special workspace; ask-ai.sh brings it back
        pid = os.getpid()
        try:
            clients = json.loads(subprocess.run(
                ["hyprctl", "clients", "-j"], capture_output=True, text=True
            ).stdout)
            # Pinned windows stay on every workspace, so unpin first
            if any(c.get("pid") == pid and c.get("pinned") for c in clients):
                subprocess.run(["hyprctl", "eval",
                    f"hl.dispatch(hl.dsp.window.pin({{ window = 'pid:{pid}' }}))"],
                    capture_output=True)
            subprocess.run(["hyprctl", "eval",
                f"hl.dispatch(hl.dsp.window.move({{ workspace = 'special:ask-ai', window = 'pid:{pid}', follow = false }}))"],
                capture_output=True)
        except Exception as e:
            print(f"[ask-ai] could not hide: {e}", file=sys.stderr)

    def load_demo(self):
        demo_q = "Ich checke den IFT nicht"
        demo_a = (
            "**Satz 4.32 (IFT):** Sei $X \\subset \\mathbb{R}^n$, $Y \\subset \\mathbb{R}^m$ offen, $n > m$, $f \\in C^k(X; Y)$.\n\n"
            "Sei $\\bar{x} \\in X$, $\\bar{y} := f(\\bar{x}) \\in Y$. Ist $f'(\\bar{x})$ **surjektiv**, dann ist\n\n"
            "$$\\mathfrak{M} := f^{-1}(\\{\\bar{y}\\})$$\n\n"
            "bei $\\bar{x}$ eine lokale $(n-m)$-dimensionale Untermannigfaltigkeit der Klasse $C^k$, mit Tangentialraum\n\n"
            "$$T_{\\bar{x}}\\mathfrak{M} = \\ker f'(\\bar{x}).$$\n\n"
            "**Intuition:** Die Niveaumenge (Lösungsmenge von $f(x) = \\bar{y}$) einer Abbildung mit surjektiver Ableitung ist lokal eine glatte Fläche der Dimension \"Anzahl Variablen minus Anzahl Gleichungen\", und ihr Tangentialraum ist genau der Kern der Ableitung."
        )
        self.eval_js(f"addUserMessage({json.dumps(demo_q)});")
        self.eval_js(f"appendAiChunk({json.dumps(demo_a)});")
        self.eval_js("finishAiResponse();")

    def start_claude(self):
        os.makedirs(WORK_DIR, exist_ok=True)
        # No tools at all: the screenshot is untrusted content, so a prompt
        # injection in it must not be able to run anything.
        cmd = [
            self.claude_bin,
            "-p",
            "--input-format", "stream-json",
            "--output-format", "stream-json",
            "--include-partial-messages",
            "--verbose",
            "--tools", "",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--append-system-prompt", MATH_SYS_PROMPT,
        ]
        proc = subprocess.Popen(
            cmd,
            cwd=WORK_DIR,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.proc = proc
        self.image_sent = False
        self.stderr_lines = []

        def drain_stderr():
            for line in proc.stderr:
                self.stderr_lines.append(line)

        threading.Thread(target=drain_stderr, daemon=True).start()
        threading.Thread(target=self.read_output, args=(proc,), daemon=True).start()

    def stop_claude(self):
        self.closing = True
        proc = self.proc
        if not proc or proc.poll() is not None:
            return
        try:
            proc.stdin.close()
        except OSError:
            pass
        proc.terminate()
        try:
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            proc.kill()

    def ask(self, user_prompt):
        self.turn_active = True
        try:
            if not self.proc or self.proc.poll() is not None:
                self.start_claude()

            content = []
            if self.image_block and not self.image_sent:
                content.append(self.image_block)
                text = (
                    "Answer this question about the screenshot concisely and directly, like a study aid — "
                    f"no preamble, no restating the question, format ALL math in LaTeX $...$: {user_prompt}"
                )
                self.image_sent = True
            else:
                text = user_prompt
            content.append({"type": "text", "text": text})

            line = json.dumps(
                {"type": "user", "message": {"role": "user", "content": content}}
            ) + "\n"
        except FileNotFoundError:
            self.end_turn(f"Claude CLI executable not found at: {self.claude_bin}")
            return
        except Exception as e:
            self.end_turn(str(e))
            return

        # The image can exceed the pipe buffer; don't block the UI while Claude starts
        proc = self.proc

        def write():
            try:
                proc.stdin.write(line)
                proc.stdin.flush()
            except (OSError, ValueError) as e:
                GLib.idle_add(self.end_turn, f"Could not send question to Claude: {e}")

        threading.Thread(target=write, daemon=True).start()

    def read_output(self, proc):
        got_text = False
        for line in proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError:
                continue
            evt_type = obj.get("type")

            if evt_type == "stream_event":
                event = obj.get("event", {})
                if event.get("type") == "content_block_delta":
                    text = event.get("delta", {}).get("text")
                    if text:
                        got_text = True
                        self.queue_chunk(text)

            elif evt_type == "result":
                err = None
                if obj.get("is_error"):
                    err = "\n".join(obj.get("errors") or []) or obj.get("result") or "Claude returned an error."
                elif not got_text and obj.get("result"):
                    self.queue_chunk(obj["result"])
                elif not got_text:
                    err = "No response received from Claude."
                got_text = False
                GLib.idle_add(self.end_turn, err)

        proc.wait()
        if proc is self.proc and not self.closing and self.turn_active:
            stderr_text = "".join(self.stderr_lines).strip()
            GLib.idle_add(
                self.end_turn,
                stderr_text or f"Claude exited with status {proc.returncode}",
            )

    def queue_chunk(self, text):
        with self.chunk_lock:
            self.chunk_buffer.append(text)
            if self.flush_scheduled:
                return
            self.flush_scheduled = True
        GLib.timeout_add(CHUNK_FLUSH_MS, self.flush_chunks)

    def flush_chunks(self):
        with self.chunk_lock:
            text = "".join(self.chunk_buffer)
            self.chunk_buffer.clear()
            self.flush_scheduled = False
        if text:
            self.webview.run_javascript(f"appendAiChunk({json.dumps(text)});", None, None, None)
        return False

    def end_turn(self, err):
        # Runs on the GTK thread; flush first so the last tokens land before finishing
        if not self.turn_active:
            return False
        self.turn_active = False
        self.flush_chunks()
        if err:
            print(f"[ask-ai error] {err}", file=sys.stderr)
            self.webview.run_javascript(f"showAiError({json.dumps(err)});", None, None, None)
        else:
            self.webview.run_javascript("finishAiResponse();", None, None, None)
        return False


def main():
    args = sys.argv[1:]
    demo_mode = "--demo" in args

    screenshot_path = None
    if not demo_mode and args:
        screenshot_path = args[0]

    app = AskAiOverlay(screenshot_path=screenshot_path, demo_mode=demo_mode)
    app.show()
    Gtk.main()


if __name__ == "__main__":
    main()
