#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

"""Live-app probe for the **tip in the status bar**.

The headless tests pin which tip is chosen, how long it stays, what pauses it
and what the row looks like in a bar of a given width. What only the running
app can show is that the pieces meet: that a project finishing its load starts
the clock, that the window is woken for it with nobody touching anything, that
the tip is drawn in the real bar without pushing or covering its neighbours,
and that which tips were shown reaches `tips.toml`.

Asserts, against the running app, with `ui.show_tips` on:

  1. the project opens and its status bar shows **no** tip at once;
  2. with no input at all, a tip appears within the startup delay (8 s) plus a
     margin: this is the wake being asked for and honoured;
  3. it is announced once, as "Tip: " and the sentence, and the sentence in the
     bar is the one announced;
  4. the tip's buttons stand in order (read, [show me], next, hide), inside the
     window, left of the button that jumps to an item, and no
     other button of the bar overlaps them;
  5. the items on either side of the tip did not move when it arrived;
  6. **Next tip** shows a different sentence and announces it;
  7. **Hide this tip** removes it, and the neighbours are where they were;
  8. Help > **Show a tip** brings a third, different one back;
  9. `tips.toml` in the sandbox lists the three tips shown, in order;
 10. the keyboard focus was never taken by a tip arriving.

The fixture turns tips off for every other probe (`show_tips=False` in
`automation_fixture.write_settings`); this one asks for them.

A screenshot of the bar with a tip in it goes to `target/tips-probe/`.

Run: python3 scripts/automation_tips.py [project.skrib]
"""
import base64
import json
import os
import subprocess
import sys
import tempfile
import time
import tomllib

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import automation_fixture as fixture  # noqa: E402

SRC = os.path.abspath(
    sys.argv[1] if len(sys.argv) > 1
    else fixture.repo_path("resources", "examples", "starforgers", "Starforgers.skrib"))
fixture.assert_no_running_instance()
# Never open the checked-in fixture: autosave is real.
PROJECT = fixture.working_copy(SRC, label="tips")
PINS_DICT = {
    "ui.locale": "en-US",
    "ui.dark": False,
    "ui.show_welcome": False,
    "ui.show_tips": True,
}
ENV = fixture.isolated_config(locale="en-US", label="tips", show_welcome=False, show_tips=True)
PINS = fixture.config_pins_file(PINS_DICT, label="tips")
TIPS_TOML = os.path.join(fixture.app_config_dir(ENV), "tips.toml")
SHOTS = fixture.repo_path("target", "tips-probe")
os.makedirs(SHOTS, exist_ok=True)

READ = "Read this tip in full"
SHOW_ME = "Show me"
NEXT = "Next tip"
HIDE = "Hide this tip"
SAID = "Tip: "
MENU_ROW = "Show a tip"
#: The start of the name of the bar's "Go to" button, the tip's right-hand neighbour.
GO_TO = "Jump to any item in the binder"
#: The startup delay is 8 s; a debug build on a busy machine gets a margin.
APPEARS_WITHIN = 25.0

log = tempfile.NamedTemporaryFile(suffix=".log", delete=False).name
app = subprocess.Popen(fixture.launch_argv(PROJECT, pins=PINS), stdout=open(log, "w"),
                       stderr=subprocess.STDOUT, env=ENV)
session = None
seq = 0


def stop():
    if session:
        session.close()
    if app.poll() is None:
        app.terminate()
        try:
            app.wait(timeout=15)
        except subprocess.TimeoutExpired:
            app.kill()


def fail(message):
    print("FAIL:", message)
    print("--- app log tail ---")
    try:
        print("\n".join(open(log, encoding="utf-8", errors="replace").read().splitlines()[-25:]))
    except OSError:
        pass
    stop()
    sys.exit(1)


def call(tool, args=None):
    try:
        return session.call(tool, args)
    except fixture.McpError as e:
        fail(str(e))


def nodes():
    return call("snapshot_tree").get("nodes", [])


def settle(times=3):
    for _ in range(times):
        call("settle")


def text_of(n):
    return " ".join(str(n.get(k, "")) for k in ("label", "value", "name") if n.get(k))


def named(ns, name, role="Button"):
    return [n for n in ns if n.get("role") == role and text_of(n).strip() == name
            and n.get("bounds")]


def wait_for(pred, what, timeout=30.0, interval=0.3):
    end = time.time() + timeout
    while time.time() < end:
        hit = pred(nodes())
        if hit:
            return hit
        time.sleep(interval)
    fail(f"timed out waiting for {what}")


def focus_of(ns):
    return sorted(f"{n.get('role')} {text_of(n)[:40]!r}" for n in ns if n.get("focused"))


def heard():
    """What has been announced since the last call."""
    global seq
    # Read raw: the reply is a JSON list, and `McpSession.call` only decodes
    # an object.
    try:
        res = session.request("tools/call", {"name": "pull_announcements",
                                             "arguments": {"since_seq": seq}})
    except fixture.McpError as e:
        fail(str(e))
    text = "".join(c.get("text", "") for c in res.get("content", []) if c.get("type") == "text")
    items = res.get("structuredContent")
    if items is None:
        items = json.loads(text) if text.strip() else []
    if isinstance(items, dict):
        items = items.get("announcements", [])
    if items:
        seq = max(a["seq"] for a in items)
    return [a["text"] for a in items]


def heard_tips(what, timeout=5.0):
    """The tips announced since the last call: exactly one is expected."""
    end = time.time() + timeout
    got = []
    while time.time() < end:
        got += [t for t in heard() if t.startswith(SAID)]
        if got:
            # One more look, so a second announcement of the same tip is seen.
            time.sleep(0.6)
            got += [t for t in heard() if t.startswith(SAID)]
            break
        time.sleep(0.2)
    if len(got) != 1:
        fail(f"{what}: expected one tip to be announced, heard {got}")
    return got[0][len(SAID):].strip()


def click(node):
    b = node["bounds"]
    call("inject_pointer", {"x": b["x"] + b["width"] / 2, "y": b["y"] + b["height"] / 2,
                            "button": "primary"})
    settle(3)


def right(b):
    return b["x"] + b["width"]


def overlap(a, b):
    return (a["x"] < right(b) - 0.5 and b["x"] < right(a) - 0.5
            and a["y"] < b["y"] + b["height"] - 0.5 and b["y"] < a["y"] + a["height"] - 0.5)


def tip_buttons(ns):
    """The tip's buttons present, left to right by where they should stand."""
    out = []
    for name in (READ, SHOW_ME, NEXT, HIDE):
        hit = named(ns, name)
        if len(hit) > 1:
            fail(f"{len(hit)} buttons named {name!r}")
        if hit:
            out.append(hit[0])
    return out


def sentence_in_bar(ns, said):
    return [n for n in ns if text_of(n).strip() == said and n.get("bounds")
            and n.get("role") != "Button"]


def bar_neighbours(ns, band):
    """Every other button on the status bar's line, by name, with its bounds."""
    tips = {READ, SHOW_ME, NEXT, HIDE}
    out = {}
    for n in ns:
        b = n.get("bounds")
        name = text_of(n).strip()
        if (n.get("role") == "Button" and b and name and name not in tips
                and b["y"] < band["y"] + band["height"] and band["y"] < b["y"] + b["height"]):
            out[name] = (round(b["x"], 1), round(b["width"], 1))
    return out


def shot(name):
    settle(3)
    time.sleep(0.4)
    try:
        res = session.request("tools/call", {"name": "screenshot", "arguments": {}})
    except fixture.McpError as e:
        fail(str(e))
    for c in res.get("content", []):
        if c.get("type") == "image" and c.get("data"):
            path = os.path.join(SHOTS, name)
            with open(path, "wb") as fh:
                fh.write(base64.b64decode(c["data"]))
            print(f"    screenshot -> {path}")
            return
    fail("the bridge returned no screenshot")


def seen_on_disk(want, timeout=10.0):
    end = time.time() + timeout
    got = None
    while time.time() < end:
        try:
            with open(TIPS_TOML, "rb") as fh:
                got = tomllib.load(fh).get("seen")
        except (OSError, tomllib.TOMLDecodeError):
            got = None
        if got is not None and len(got) == want:
            return got
        time.sleep(0.25)
    fail(f"{TIPS_TOML} lists {got!r}, expected {want} tips")


def show_a_tip_from_the_menu():
    menu = named(nodes(), "Menu")
    if not menu:
        fail("no Menu button in the title bar")
    click(menu[0])
    # Ids and bounds are good only once the menu has finished opening.
    time.sleep(1.0)
    helps = wait_for(lambda ns: [n for n in ns if n.get("role") == "MenuItem" and n.get("bounds")
                                 and text_of(n).replace("&", "").strip() == "Help"],
                     "the Help menu")
    click(helps[0])
    time.sleep(1.0)
    row = wait_for(lambda ns: [n for n in ns if n.get("role", "").startswith("MenuItem")
                               and n.get("bounds")
                               and text_of(n).replace("&", "").strip() == MENU_ROW],
                   f"the Help menu row {MENU_ROW!r}")
    click(row[0])


try:
    bridge = fixture.wait_for_bridge(log, app, timeout=90)
    session = fixture.McpSession(bridge, "tips-probe")
except (RuntimeError, fixture.McpError) as e:
    fail(str(e))

try:
    # ── 1. The project is open and the bar shows no tip yet ─────────────────
    go_to = wait_for(lambda ns: [n for n in ns if n.get("role") == "Button" and n.get("bounds")
                                 and text_of(n).strip().startswith(GO_TO)],
                     "the status bar's button that jumps to an item", timeout=90)[0]
    opened = time.time()
    ns = nodes()
    if tip_buttons(ns):
        fail("a tip was on screen the moment the project opened")
    band = go_to["bounds"]
    before = bar_neighbours(ns, band)
    focus_before = focus_of(ns)
    window = max((n["bounds"] for n in ns if n.get("bounds")), key=lambda b: b["width"])
    heard()
    print(f"OK  the project is open, no tip yet; the bar holds {sorted(before)}")

    # ── 2. It arrives by itself ─────────────────────────────────────────────
    # No input from here: only the wake the tip asked for can draw it.
    ns = wait_for(lambda ns: ns if named(ns, NEXT) else None,
                  "a tip to appear with nobody touching anything",
                  timeout=APPEARS_WITHIN, interval=0.5)
    waited = time.time() - opened
    print(f"OK  a tip appeared {waited:.1f} s after the bar did")
    if waited < 3.0:
        fail("the tip came at once: the startup delay did not apply")

    # ── 3. Announced once, and the bar shows the sentence announced ─────────
    first = heard_tips("the startup tip")
    ns = nodes()
    if not sentence_in_bar(ns, first):
        fail(f"the bar does not show the sentence announced: {first!r}")
    print(f"OK  announced once and shown: {first!r}")

    # ── 4. The buttons stand in order, inside the window, clear of the rest ─
    buttons = tip_buttons(ns)
    names = [text_of(b).strip() for b in buttons]
    if names not in ([READ, NEXT, HIDE], [READ, SHOW_ME, NEXT, HIDE]):
        fail(f"the tip's buttons are {names}")
    xs = [b["bounds"]["x"] for b in buttons]
    if xs != sorted(xs):
        fail(f"the tip's buttons are out of order: {list(zip(names, xs))}")
    for a, b in zip(buttons, buttons[1:]):
        if overlap(a["bounds"], b["bounds"]):
            fail(f"{text_of(a)!r} and {text_of(b)!r} overlap")
    for b in buttons:
        bb = b["bounds"]
        if bb["x"] < window["x"] or right(bb) > right(window) + 0.5:
            fail(f"{text_of(b)!r} is outside the window: {bb}")
        for n in ns:
            if (n.get("role") == "Button" and n.get("bounds") and n is not b
                    and text_of(n).strip() not in (READ, SHOW_ME, NEXT, HIDE)
                    and overlap(bb, n["bounds"])):
                fail(f"{text_of(b)!r} overlaps {text_of(n)!r}")
    if right(buttons[-1]["bounds"]) > go_to["bounds"]["x"] + 0.5:
        fail("the tip runs past the button that jumps to an item")
    print(f"OK  {names} stand in order, inside the window, left of the jump button")

    # ── 5. Nothing else in the bar moved ────────────────────────────────────
    after = bar_neighbours(ns, band)
    if after != before:
        moved = {k: (before.get(k), after.get(k)) for k in set(before) | set(after)
                 if before.get(k) != after.get(k)}
        fail(f"the tip arriving moved the bar: {moved}")
    if focus_of(ns) != focus_before:
        fail(f"the tip took the focus: {focus_before} -> {focus_of(ns)}")
    print("OK  the rest of the bar is where it was, and the focus did not move")
    shot("tip-in-the-bar.png")

    # ── 6. Next tip ─────────────────────────────────────────────────────────
    click(named(nodes(), NEXT)[0])
    second = heard_tips("Next tip")
    if second == first:
        fail("Next tip showed the same tip again")
    wait_for(lambda ns: sentence_in_bar(ns, second), "the bar to show the next sentence",
             timeout=5)
    print(f"OK  Next tip: {second!r}")

    # ── 7. Hide ─────────────────────────────────────────────────────────────
    click(named(nodes(), HIDE)[0])
    ns = wait_for(lambda ns: ns if not tip_buttons(ns) else None, "the tip to go", timeout=5)
    if bar_neighbours(ns, band) != before:
        fail("hiding the tip moved the bar")
    print("OK  Hide this tip removes it and moves nothing")

    # ── 8. Help > Show a tip ────────────────────────────────────────────────
    heard()
    show_a_tip_from_the_menu()
    third = heard_tips("Help > Show a tip")
    if third in (first, second):
        fail("Help > Show a tip repeated a tip already shown")
    wait_for(lambda ns: sentence_in_bar(ns, third), "the bar to show the tip asked for",
             timeout=5)
    print(f"OK  Help > {MENU_ROW}: {third!r}")

    # ── 9. Remembered ───────────────────────────────────────────────────────
    seen = seen_on_disk(3)
    if len(set(seen)) != 3:
        fail(f"tips.toml repeats a tip: {seen}")
    print(f"OK  tips.toml remembers them in order: {seen}")

    print(f"\nscreenshots in {SHOTS}")
    print("All tips assertions passed.")
finally:
    stop()
