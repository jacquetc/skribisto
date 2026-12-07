#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

"""Prove, in a running window, what a project kept as a folder learns from it.

The probe plays the sync service: it leaves in the project's folder what one
would bring, and reads the window through the bridge.

  1. A folder holding a copy a sync service made of one of its files opens for
     reading: the banner says so and names the copy.
  2. The copy removed, the banner says the folder is whole again within
     seconds, and "Open for writing" opens it with no notice left.
  3. One text replaced on disk brings up "Files of this work changed on disk",
     naming the file, with nothing typed and no save asked for, and offers
     "Save mine as a single file…" but not "Keep my version".
  4. The text put back takes that notice away again.
  5. Quitting leaves every file of the folder as it was found.

Everything the application writes for itself goes into a sandbox: settings,
and the data directory, so nothing of the operator's own installation is read
or written.

Run: python3 scripts/automation_sync_safety_folder.py [project.skrib]
"""
import hashlib
import os
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import automation_fixture as fixture  # noqa: E402

SRC = os.path.abspath(
    sys.argv[1] if len(sys.argv) > 1
    else fixture.repo_path("resources", "examples", "starforgers", "Starforgers.skrib"))

BASE = fixture.SCRATCH if os.path.isdir(fixture.SCRATCH) else tempfile.gettempdir()
FOLDER = os.path.join(BASE, f"probe-sync-safety-folder-{os.getpid()}")
if os.path.isdir(FOLDER):
    shutil.rmtree(FOLDER)
os.makedirs(FOLDER)
# The project as a folder: the same files, laid out on disk.
PROJECT = os.path.join(FOLDER, "Novel")
with zipfile.ZipFile(SRC) as bundle:
    bundle.extractall(PROJECT)


def tree():
    """Every file of the project folder, by content."""
    found = {}
    for base, _dirs, names in os.walk(PROJECT):
        for name in names:
            path = os.path.join(base, name)
            with open(path, "rb") as fh:
                found[os.path.relpath(path, PROJECT)] = hashlib.sha256(fh.read()).hexdigest()
    return found


TEXTS = sorted(rel for rel in tree() if rel.endswith(".scene.djot"))
if not TEXTS:
    print("FAIL: the example holds no scene text")
    sys.exit(1)
TEXT = os.path.join(PROJECT, TEXTS[0])
TEXT_NAME = os.path.basename(TEXT)
ORIGINAL_TEXT = open(TEXT, "rb").read()
ORIGINAL = tree()
# What a sync service leaves when two computers wrote the same file.
stem, ext = TEXT_NAME.split(".", 1)
CONFLICT_NAME = f"{stem} (conflicted copy 2026-12-07 140200).{ext}"
CONFLICT = os.path.join(os.path.dirname(TEXT), CONFLICT_NAME)
with open(CONFLICT, "wb") as fh:
    fh.write(b"the other computer's version of this text\n")

PINS_DICT = {
    "ui.locale": "en-US",
    "ui.show_welcome": False,
    "editor.autosave": False,
    "sync.announce_presence": False,
    "sync.catch_up_when_clean": False,
}
ENV = fixture.sandbox_env(
    os.path.join(FOLDER, "config"),
    extra={"XDG_DATA_HOME": os.path.join(FOLDER, "data")})
fixture.write_settings(os.path.join(FOLDER, "config"), locale="en-US", show_welcome=False)
PINS = fixture.config_pins_file(PINS_DICT, label="sync-safety-folder")

log = tempfile.NamedTemporaryFile(suffix=".log", delete=False).name
app = subprocess.Popen(fixture.launch_argv(PROJECT, pins=PINS), stdout=open(log, "w"),
                       stderr=subprocess.STDOUT, env=ENV)
session = None
failures = []

READING = "This work is open for reading: its folder was not whole"
WHOLE = "The folder of this work is whole again"
CHANGED = "Files of this work changed on disk since you opened it here"


def stop():
    if session:
        session.close()
    if app.poll() is None:
        app.terminate()
        try:
            app.wait(timeout=30)
        except subprocess.TimeoutExpired:
            app.kill()


def bail(message):
    print("FAIL:", message)
    print("--- app log tail ---")
    try:
        print("\n".join(open(log, encoding="utf-8", errors="replace").read().splitlines()[-25:]))
    except OSError:
        pass
    stop()
    sys.exit(1)


def check(ok, what, detail=""):
    print(f"{'ok  ' if ok else 'FAIL'}  {what}")
    if not ok:
        if detail:
            print(f"        {detail}")
        failures.append(what)
    return ok


def texts():
    out = []
    for node in session.nodes():
        for key in ("label", "value", "name", "description"):
            value = node.get(key)
            if isinstance(value, str) and value:
                out.append(value)
    return out


def shown(fragment):
    return any(fragment in t for t in texts())


def wait_until(predicate, timeout, interval=0.5):
    """Poll `predicate`, pumping the window, until it holds or `timeout` passes."""
    deadline = time.time() + timeout
    while time.time() < deadline:
        if predicate():
            return True
        # A timer of the window only runs on a frame: ask for one.
        try:
            session.call("settle")
        except fixture.McpError:
            pass
        time.sleep(interval)
    return predicate()


def click(label):
    for node in session.nodes():
        if node.get("label") == label or node.get("name") == label:
            session.call("invoke_action", {"node": node["id"], "action": "click"})
            return True
    return False


try:
    bridge = fixture.wait_for_bridge(log, proc=app)
    session = fixture.McpSession(bridge, "sync-safety-folder")
    if not fixture.wait_for_load(session.nodes, ["Prologue", "Starforgers"], timeout=90):
        bail("the project never opened")

    # 1 ── a folder that is not whole ────────────────────────────────────────
    print("\n== 1. open for reading ==")
    check(wait_until(lambda: shown(READING), 20),
          "a folder holding a sync service's copy opens for reading")
    check(shown(CONFLICT_NAME), "and the banner names the copy",
          detail=f"looked for {CONFLICT_NAME!r}")
    check(shown("Save mine as a single file…"), "saving as a single file is offered")
    check(shown("Open for writing as it is"), "and so is opening it as it is")
    check(not shown("Keep my version"), "there is no version to keep over a folder")

    # 2 ── the folder becomes whole ──────────────────────────────────────────
    print("\n== 2. whole again ==")
    os.remove(CONFLICT)
    check(wait_until(lambda: shown(WHOLE), 45),
          "the copy removed, the banner says the folder is whole again")
    check(click("Open for writing"), "it offers to open the work for writing")
    check(wait_until(lambda: not shown(WHOLE) and not shown(READING), 60),
          "and opened again, no notice is left")
    if not fixture.wait_for_load(session.nodes, ["Prologue", "Starforgers"], timeout=90):
        bail("the project did not open again")

    # 3 ── another computer's text arrives ───────────────────────────────────
    print("\n== 3. a file changes on disk ==")
    check(not shown(CHANGED), "nothing is said before anything changes")
    with open(TEXT, "wb") as fh:
        fh.write(b"the other computer's version of this text\n")
    check(wait_until(lambda: shown(CHANGED), 45),
          "the change is said within seconds, with nothing typed and no save asked for")
    check(shown(TEXT_NAME), "naming the file", detail=f"looked for {TEXT_NAME!r}")
    check(shown("Save mine as a single file…"), "saving as a single file is the answer offered")
    check(not shown("Keep my version"), "writing over the folder is not")

    # 4 ── and is put back ───────────────────────────────────────────────────
    print("\n== 4. the file is put back ==")
    with open(TEXT, "wb") as fh:
        fh.write(ORIGINAL_TEXT)
    check(wait_until(lambda: not shown(CHANGED), 45),
          "the notice goes when the folder is the known one again")

    # 5 ── leaving ───────────────────────────────────────────────────────────
    print("\n== 5. quitting ==")
    session.close()
    session = None
    app.terminate()
    try:
        app.wait(timeout=60)
    except subprocess.TimeoutExpired:
        check(False, "the application quits when asked")
    after = tree()
    differing = sorted(k for k in set(after) | set(ORIGINAL) if after.get(k) != ORIGINAL.get(k))
    check(not differing, "every file of the folder is as it was found",
          detail=", ".join(differing[:8]))
finally:
    stop()

if failures:
    print(f"FAIL: {len(failures)} check(s) failed:")
    for failure in failures:
        print("  -", failure)
    sys.exit(1)
shutil.rmtree(FOLDER, ignore_errors=True)
print("PASS: a project kept as a folder is opened for reading while it is not whole, "
      "and nothing is written over a file that changed")
