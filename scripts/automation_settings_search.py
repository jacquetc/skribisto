#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

"""The Settings search finds what is written on the pages, driven end to end.

The headless tests in `settings/search.rs` and `settings/tests.rs` prove the
index and that every page records what it shows. What only a live window can
prove is the journey: keys typed in the field, the list that takes the tree's
place, and where the keyboard is afterwards.

  1. **A word from a label** ("typewriter") lists the setting first, with a line
     saying how many settings match, and the focus stays in the field.
  2. **Down and Up** move the highlight and say the row to a screen reader.
  3. **Enter** opens the setting's page and puts the keyboard on its control.
  4. **A word written nowhere** ("hotkeys") finds the Keymap page.
  5. **A command's name** finds it on the Keymap page, and going to it fills that
     page's own filter with the name.
  6. **Escape** empties the search and gives the tree back with the page gone to
     highlighted and in view; a second Escape closes Settings.
  7. **A query that matches nothing** says so.

Locale pinned to en-US in a sandboxed config dir. Run it after
`cargo build -p teksilo_ui`. `PROBE_OUT=<dir>` keeps screenshots.
"""
import base64, json, os, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import automation_fixture as fixture  # noqa: E402

OUT = os.environ.get("PROBE_OUT")
EXAMPLE = fixture.repo_path("resources/examples/starforgers/Starforgers.skrib")
env = fixture.isolated_config(locale="en-US", label="settings-search", show_welcome=False)
pins = fixture.config_pins_file(
    {"ui.locale": "en-US", "ui.dark": False, "ui.show_welcome": False}, label="settings-search")
work = fixture.working_copy(EXAMPLE, label="settings-search")
log = tempfile.NamedTemporaryFile(suffix=".log", delete=False).name
app = subprocess.Popen(fixture.launch_argv(work, pins=pins), stdout=open(log, "w"),
                       stderr=subprocess.STDOUT, env=env)
s = None
failures = []


def finish():
    if s:
        s.close()
    if app.poll() is None:
        app.terminate()
    for f in failures:
        print("FAIL:", f)
    print("PASS" if not failures else f"{len(failures)} failure(s)")
    sys.exit(1 if failures else 0)


def die(msg):
    failures.append(msg)
    finish()


def check(ok, msg):
    print(("  ok   " if ok else "  FAIL ") + msg)
    if not ok:
        failures.append(msg)


def wait(cond, timeout=15.0):
    end = time.time() + timeout
    while time.time() < end:
        got = cond()
        if got:
            return got
        time.sleep(0.3)
    return None


def lab(n):
    return (n.get("label") or "").strip()


def on(n, key):
    return str(n.get(key)).lower() == "true"


def shot(name):
    if not OUT:
        return
    res = s.request("tools/call", {"name": "screenshot", "arguments": {}})
    for c in res.get("content", []):
        if c.get("type") == "image":
            open(os.path.join(OUT, name), "wb").write(base64.b64decode(c["data"]))


def tool_text(name):
    """A bridge answer that may be a bare list, which `McpSession.call` drops."""
    res = s.request("tools/call", {"name": name, "arguments": {}})
    return "".join(c.get("text", "") for c in res.get("content", []) if c.get("type") == "text")


def options():
    """The rows of the results list, and of that list alone: a page may have a
    list of its own (the rules of Text replacements), whose rows are options too."""
    nodes = s.nodes()
    by_id = {n["id"]: n for n in nodes}
    lists = [n for n in nodes if lab(n) == "Search results"]
    found, queue = [], [c for l in lists for c in (l.get("children") or [])]
    while queue:
        n = by_id.get(queue.pop(0))
        if not n:
            continue
        if n.get("role") == "ListBoxOption":
            found.append(n)
        queue.extend(n.get("children") or [])
    return found


def highlighted():
    return next((r for r in options() if on(r, "selected")), None)


def field():
    return next((n for n in s.nodes() if n.get("role") == "SearchInput"
                 and lab(n) == "Search settings"), None)


def focused():
    return [(n.get("role"), lab(n)) for n in s.nodes() if on(n, "focused")]


def settings_open():
    return any(lab(n) == "Reset to defaults" for n in s.nodes())


def search(text):
    """Empty the field with Escape if something is in it, then type `text`."""
    f = field()
    if not f:
        die("no search field")
    s.call("focus_node", {"node": f["id"]})
    if options() or any(n.get("role") == "ListBox" and lab(n) == "Search results"
                        for n in s.nodes()):
        s.call("inject_key", {"key": "Escape"})
        s.settle()
    s.call("type_text", {"node": field()["id"], "text": text})
    s.settle()
    time.sleep(0.4)


try:
    s = fixture.McpSession(fixture.wait_for_bridge(log, app, timeout=90), "settings-search")
except RuntimeError as e:
    die(str(e))
if not wait(lambda: any(lab(n) == "Chapter 3" for n in s.nodes()), 120):
    die("the binder never populated")
s.call("inject_key", {"key": ",", "command": True})
if not wait(settings_open):
    die("Settings did not open")

print("1. a word from a label")
search("typewriter")
rows = options()
check(bool(rows) and lab(rows[0]) == "Typewriter scrolling",
      f"the setting is listed first: {[lab(r) for r in rows]}")
check(bool(rows) and on(rows[0], "selected"), "the first result is highlighted")
check(any(lab(n).startswith("Matches:") or (n.get("value") or "").startswith("Matches:")
          for n in s.nodes()), "a line says how many settings match")
check(("SearchInput", "Search settings") in focused(), "the focus stays in the field")
shot("1-results.png")

print("2. the arrows")
tool_text("pull_announcements")
s.call("inject_key", {"key": "ArrowDown"})
s.settle()
rows = options()
check(len(rows) > 1 and on(rows[1], "selected") and not on(rows[0], "selected"),
      "Down highlights the second result")
said = tool_text("pull_announcements")
check(len(rows) > 1 and lab(rows[1]) in said, f"the row is said to a screen reader: {said!r}")
s.call("inject_key", {"key": "ArrowUp"})
s.settle()
rows = options()
check(bool(rows) and on(rows[0], "selected") and not any(on(r, "selected") for r in rows[1:]),
      "Up goes back to the first result")

print("3. Enter")
s.call("inject_key", {"key": "Enter"})
time.sleep(0.3)
shot("2-arrived.png")
s.settle()
check(("Switch", "Typewriter scrolling") in focused(),
      f"the keyboard is on the setting: {focused()}")
check(any(lab(n) == "Highlight around the caret" for n in s.nodes()), "the Focus page is shown")

print("4. a word written nowhere")
search("hotkeys")
check(any(lab(r) == "Keymap" for r in options()),
      f"'hotkeys' finds the Keymap page: {[lab(r) for r in options()]}")

print("5. a command's name")
search("command palette")
rows = options()
names = [lab(r) for r in rows]
best = highlighted()
name = lab(best) if best else ""
check(name.lower() == "command palette",
      f"a command is found by its name, and highlighted: {name!r} among {names}")
if best:
    s.call("inject_key", {"key": "Enter"})
    time.sleep(0.5)
    s.settle()
    shot("3-keymap.png")
    filt = next((n for n in s.nodes() if n.get("role") == "SearchInput"
                 and lab(n) != "Search settings"), None)
    check(bool(filt) and (filt.get("value") or "") == name,
          f"the Keymap filter holds the command's name: {filt and filt.get('value')!r}")

print("6. Escape")
search("text replacements")
s.call("inject_key", {"key": "Enter"})
time.sleep(0.4)
s.settle()
f = field()
s.call("focus_node", {"node": f["id"]})
s.call("inject_key", {"key": "Escape"})
s.settle()
time.sleep(0.4)
check(settings_open(), "the first Escape leaves Settings open")
check(not options(), "the results are gone")
row = next((n for n in s.nodes() if n.get("role") == "TreeItem" and on(n, "selected")
            and lab(n) == "Text replacements"), None)
check(bool(row), "the tree is back with the page gone to highlighted")
if row:
    # In view is under the search field and inside the Settings card.
    b = row.get("bounds") or {}
    top = (field() or {}).get("bounds") or {}
    card = next((n.get("bounds") or {} for n in s.nodes()
                 if n.get("role") in ("Dialog", "AlertDialog", "Window") and lab(n) == "Settings"), {})
    check(bool(top) and bool(card) and b.get("height", 0) > 0
          and top.get("y", 0) + top.get("height", 0) <= b.get("y", 0)
          and b.get("y", 0) + b.get("height", 0) <= card.get("y", 0) + card.get("height", 0),
          f"and its row is in view: {b} under {top} in {card}")
shot("4-tree-back.png")
s.call("inject_key", {"key": "Escape"})
s.settle()
check(wait(lambda: not settings_open(), 5) is not None, "a second Escape closes Settings")

print("7. nothing matches")
s.call("inject_key", {"key": ",", "command": True})
if not wait(settings_open):
    die("Settings did not open again")
search("zzqqxx")
check(not options(), "no result is listed")
check(any("No setting matches" in lab(n) or "No setting matches" in (n.get("value") or "")
          for n in s.nodes()), "a line says nothing matches")
shot("5-none.png")
finish()
