#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

"""Prove, in a running window, what a project learns from the folder it lives in.

The probe plays the other computer: it writes into the project's folder the
files a sync service would bring, and reads the window through the bridge.

  1. A project opened from a folder leaves a presence file beside itself
     (`Name.skrib.<8 hex>.presence`), holding this computer's name.
  2. Another computer's presence file brings up "Also open on «Atelier»".
  3. A conflict copy with the project's id brings up "A sync service kept
     another version", and "Leave it" takes the notice away and keeps the file.
  4. The project replaced on disk brings up "This work changed on disk" within
     a few seconds, with nothing typed and no save asked for.
  5. The project put back takes that notice away again.
  6. Quitting removes this computer's presence file and leaves the other's.

Everything the application writes for itself goes into a sandbox: settings,
and the data directory (the device id, the copies set aside), so nothing of
the operator's own installation is read or written.

Run: python3 scripts/automation_sync_safety.py [project.skrib]
"""
import datetime
import glob
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import automation_fixture as fixture  # noqa: E402

SRC = os.path.abspath(
    sys.argv[1] if len(sys.argv) > 1
    else fixture.repo_path("resources", "examples", "starforgers", "Starforgers.skrib"))

# The project lives in a folder of its own, as it would in a synced folder.
BASE = fixture.SCRATCH if os.path.isdir(fixture.SCRATCH) else tempfile.gettempdir()
FOLDER = os.path.join(BASE, f"probe-sync-safety-{os.getpid()}")
if os.path.isdir(FOLDER):
    shutil.rmtree(FOLDER)
os.makedirs(FOLDER)
PROJECT = os.path.join(FOLDER, "Novel.skrib")
shutil.copyfile(SRC, PROJECT)
os.chmod(PROJECT, 0o644)
ORIGINAL = open(PROJECT, "rb").read()

PINS_DICT = {
    "ui.locale": "en-US",
    "ui.show_welcome": False,
    "editor.autosave": False,
    "sync.announce_presence": True,
    "sync.device_label": "Bureau",
    "sync.catch_up_when_clean": False,
}
ENV = fixture.sandbox_env(
    os.path.join(FOLDER, "config"),
    extra={"XDG_DATA_HOME": os.path.join(FOLDER, "data")})
fixture.write_settings(os.path.join(FOLDER, "config"), locale="en-US", show_welcome=False)
PINS = fixture.config_pins_file(PINS_DICT, label="sync-safety")

OTHER_DEVICE = "9f8e7d6c"
OTHER_PRESENCE = f"{PROJECT}.{OTHER_DEVICE}.presence"
CONFLICT = os.path.join(FOLDER, "Novel (conflicted copy 2026-12-07 140200).skrib")

log = tempfile.NamedTemporaryFile(suffix=".log", delete=False).name
app = subprocess.Popen(fixture.launch_argv(PROJECT, pins=PINS), stdout=open(log, "w"),
                       stderr=subprocess.STDOUT, env=ENV)
session = None
failures = []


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


def own_presences():
    return [p for p in glob.glob(PROJECT + ".*.presence") if p != OTHER_PRESENCE]


def click(label):
    for node in session.nodes():
        if node.get("label") == label or node.get("name") == label:
            session.call("invoke_action", {"node": node["id"], "action": "click"})
            return True
    return False


try:
    bridge = fixture.wait_for_bridge(log, proc=app)
    session = fixture.McpSession(bridge, "sync-safety")
    if not fixture.wait_for_load(session.nodes, ["Prologue", "Starforgers"], timeout=90):
        bail("the project never opened")

    # 1 ── this computer announces itself ────────────────────────────────────
    print("\n== 1. presence ==")
    check(wait_until(lambda: len(own_presences()) == 1, 20),
          "a presence file appears beside the open project",
          f"found {glob.glob(PROJECT + '.*')}")
    if own_presences():
        mine = json.load(open(own_presences()[0], encoding="utf-8"))
        check(mine.get("label") == "Bureau", "it carries the name set in Settings",
              f"label {mine.get('label')!r}")
        check(len(mine.get("device", "")) == 8, "and an eight-digit device id")
        device_file = os.path.join(fixture.app_data_dir(ENV), "sync", "device")
        check(os.path.isfile(device_file), "the id is kept in the sandbox's data folder",
              device_file)
    check(not shown("Also open on"), "alone, nothing says the work is open elsewhere")

    # 2 ── another computer opens the project ────────────────────────────────
    print("\n== 2. open on another computer ==")
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    with open(OTHER_PRESENCE, "w", encoding="utf-8") as fh:
        json.dump({"v": 1, "device": OTHER_DEVICE, "host": "atelier", "label": "Atelier",
                   "session": "s1", "app": "3.7.0", "opened_at": now, "seen_at": now}, fh)
    check(wait_until(lambda: shown("Also open on «Atelier»"), 75),
          "the other computer's presence brings up a notice")

    # 3 ── a sync service keeps both versions ────────────────────────────────
    print("\n== 3. another version beside the project ==")
    shutil.copyfile(PROJECT, CONFLICT)
    check(wait_until(lambda: shown("A sync service kept another version"), 75),
          "a conflict copy with the project's id brings up a notice")
    check(shown("Novel (conflicted copy 2026-12-07 140200).skrib"), "naming the file")
    check(click("Leave it"), "the notice offers to leave it")
    check(wait_until(lambda: not shown("A sync service kept another version"), 10),
          "leaving it takes the notice away")
    check(os.path.isfile(CONFLICT), "and the file stays where it is")

    # 4 ── the other computer's save arrives ─────────────────────────────────
    print("\n== 4. the project changes on disk ==")
    check(not shown("changed on disk since you opened it"), "nothing is said before it does")
    with open(PROJECT, "wb") as fh:
        fh.write(b"the other computer's version")
    check(wait_until(lambda: shown("This work changed on disk since you opened it here"), 30),
          "the change is said within seconds, with nothing typed and no save asked for")

    # 5 ── and is put back ───────────────────────────────────────────────────
    print("\n== 5. the project is put back ==")
    with open(PROJECT, "wb") as fh:
        fh.write(ORIGINAL)
    check(wait_until(
        lambda: not shown("This work changed on disk since you opened it here"), 30),
        "the notice goes when the project on disk is the known one again")

    # 6 ── leaving ───────────────────────────────────────────────────────────
    print("\n== 6. quitting ==")
    session.close()
    session = None
    app.terminate()
    try:
        app.wait(timeout=60)
    except subprocess.TimeoutExpired:
        app.kill()
        check(False, "the application quits when asked")
    check(own_presences() == [], "this computer's presence file is gone",
          f"left: {own_presences()}")
    check(os.path.isfile(OTHER_PRESENCE), "the other computer's is untouched")
    check(open(PROJECT, "rb").read() == ORIGINAL, "and the project was never written")
finally:
    stop()

print()
if failures:
    print(f"FAIL: {len(failures)} check(s) failed:")
    for f in failures:
        print(f"  - {f}")
    print(f"(folder kept: {FOLDER}; log: {log})")
    sys.exit(1)
shutil.rmtree(FOLDER, ignore_errors=True)
print("PASS: presence, the other computer, the other version and the change on disk are all said")
