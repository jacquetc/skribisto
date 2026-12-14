#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

"""Drive a live Skribisto through *Work ▸ Exchange with another device…*.

Against a scratch copy of the bundled example, in a private sandbox: settings,
data (the key and the devices remembered live in `<data dir>/sync/device-link`),
cache and state all under the scratch folder, never the operator's own.

  1. Work ▸ Exchange with another device… opens the dialog on its three choices;
  2. *Devices exchanged with…* lists none in a fresh sandbox;
  3. *Enter a code* with an address outside any private network is refused
     before anything is sent, in words, with *Try again* (never "show a code");
  4. a text that is no address is refused as such;
  5. *Show a code* shows a code another device can read, named by the address
     and the code to type, then *Stop* closes the session; under the dark theme
     too, where the code stays dark on light;
  6. two instances of this checkout, each in its own sandbox with its own copy
     of the example: one shows a code, the other types the address and the code
     it shows; the first is asked about the second by name, says yes, and both
     say the two hold the same version.

No other device is addressed: the guest's refusals are the backend's own, made
before any connection; the host listens only while its code is on screen (a few
seconds), on this computer's private addresses, with a single-use secret; and in
6 the guest connects to this computer's own address.

Screenshots go to `$EXCHANGE_SHOTS` when set, else the scratch folder.
"""
import base64, json, os, re, select, shutil, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import automation_fixture as fixture  # noqa: E402

MCP = fixture.mcp_binary()
EXAMPLE = fixture.repo_path("resources/examples/starforgers/Starforgers.skrib")
SCRATCH = fixture.SCRATCH if os.path.isdir(fixture.SCRATCH) else tempfile.gettempdir()
SHOTS = os.environ.get("EXCHANGE_SHOTS") or SCRATCH


def fail(msg, s=None):
    print("FAIL:", msg)
    if s is not None:
        print("--- app log tail ---")
        print("\n".join(open(s.log).read().splitlines()[-30:]))
        s.close()
    sys.exit(1)


class Session:
    def __init__(self, project, dark, label=None):
        label = label or ("exchange-dark" if dark else "exchange")
        root = os.path.join(SCRATCH, f"probe-{label}-{os.getpid()}")
        extra = {name: os.path.join(root, sub) for name, sub in (
            ("XDG_DATA_HOME", "data"), ("XDG_CACHE_HOME", "cache"), ("XDG_STATE_HOME", "state"))}
        for path in extra.values():
            os.makedirs(path, exist_ok=True)
        env = fixture.isolated_config(locale="en-US", label=label, dark=dark,
                                      show_welcome=False)
        env.update(extra)
        self.data_home = extra["XDG_DATA_HOME"]
        pins = fixture.config_pins_file(
            {"ui.locale": "en-US", "ui.dark": dark, "ui.show_welcome": False}, label=label)
        self.log = tempfile.NamedTemporaryFile(suffix=".log", delete=False).name
        self.app = subprocess.Popen(fixture.launch_argv(project, pins=pins),
                                    stdout=open(self.log, "w"), stderr=subprocess.STDOUT,
                                    env=env)
        self.mcp = None
        try:
            endpoint = fixture.wait_for_bridge(self.log, self.app)
        except RuntimeError as e:
            fail(str(e), self)
        self._id = 0
        self.mcp = subprocess.Popen(fixture.mcp_argv(endpoint, MCP), stdin=subprocess.PIPE,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                    text=True, bufsize=1)
        self._send("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                                  "clientInfo": {"name": "exchange-probe", "version": "1"}})
        if self._recv(timeout=15) is None:
            fail("could not connect MCP", self)
        self._send("notifications/initialized", notif=True)

    def _send(self, method, params=None, notif=False):
        msg = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        if not notif:
            self._id += 1
            msg["id"] = self._id
        self.mcp.stdin.write(json.dumps(msg) + "\n")
        self.mcp.stdin.flush()

    def _recv(self, timeout=20):
        end = time.time() + timeout
        while time.time() < end:
            r, _, _ = select.select([self.mcp.stdout], [], [], max(0.0, end - time.time()))
            if not r:
                break
            line = self.mcp.stdout.readline()
            if not line:
                break
            if line.strip():
                return json.loads(line)
        return None

    def call(self, name, args=None):
        self._send("tools/call", {"name": name, "arguments": args or {}})
        reply = self._recv()
        if reply is None:
            fail(f"no answer to {name}", self)
        result = reply.get("result", {})
        payload = result.get("structuredContent")
        if payload is None:
            text = "".join(c.get("text", "") for c in result.get("content", [])
                           if c.get("type") == "text")
            payload = json.loads(text) if text.strip().startswith("{") else {}
        return result, payload

    def nodes(self):
        # Deep: a dialog opened over the exchange dialog hangs below it.
        _, p = self.call("snapshot_tree", {"max_depth": 256})
        return p.get("nodes", [])

    def find(self, label, role=None, timeout=10, exact=True):
        end = time.time() + timeout
        while time.time() < end:
            if exact and role:
                args = {"label": label}
                if role:
                    args["role"] = role
                _, found = self.call("find_node", args)
                node = found.get("node") if isinstance(found, dict) else None
                if node is not None:
                    _, read = self.call("read_node", {"node": node})
                    if isinstance(read, dict) and read.get("id") is not None:
                        return read
                    return {"id": node, "label": label, "role": role,
                            "actions": ["click"]}
            for n in self.nodes():
                text = " ".join(filter(None, (n.get("label"), str(n.get("value") or ""),
                                              (n.get("text") or {}).get("document_text")))).strip()
                hit = (label in text) if exact else label.lower() in text.lower()
                if hit and (role is None or n.get("role") == role):
                    return n
            time.sleep(0.3)
        return None

    def click(self, label, role=None):
        n = self.find(label, role)
        if n is None:
            fail(f"nothing labelled {label!r} on screen", self)
        if "click" in (n.get("actions") or []):
            self.call("invoke_action", {"node": n["id"], "action": "click"})
        else:
            b = n["bounds"]
            self.call("inject_pointer", {"x": b["x"] + b["width"] / 2,
                                         "y": b["y"] + b["height"] / 2, "action": "click"})
        time.sleep(0.8)

    def click_in(self, label, dialog):
        """Click the button `label` that lies inside the dialog named `dialog`."""
        nodes = self.nodes()
        box = next((n.get("bounds") for n in nodes
                    if n.get("role") == "Dialog" and n.get("label") == dialog), None)
        if not box:
            fail(f"no dialog {dialog!r}", self)
        for n in nodes:
            b = n.get("bounds") or {}
            if n.get("role") == "Button" and (n.get("label") or "").strip() == label and "x" in b:
                cx, cy = b["x"] + b["width"] / 2, b["y"] + b["height"] / 2
                if box["x"] <= cx <= box["x"] + box["width"] and \
                        box["y"] <= cy <= box["y"] + box["height"]:
                    self.call("invoke_action", {"node": n["id"], "action": "click"})
                    time.sleep(0.8)
                    return
        fail(f"no {label!r} inside {dialog!r}", self)

    def fields(self):
        return [n for n in self.nodes() if n.get("role") in ("TextInput", "TextField")]

    def type_into(self, nth, text):
        fields = self.fields()
        if len(fields) <= nth:
            fail(f"no field {nth} (fields: {len(fields)})", self)
        self.call("type_text", {"node": fields[nth]["id"], "text": text})
        time.sleep(0.4)

    def shot(self, name):
        res, _ = self.call("screenshot")
        for c in res.get("content", []):
            if c.get("type") == "image":
                path = os.path.join(SHOTS, name)
                open(path, "wb").write(base64.b64decode(c["data"]))
                print(f"  screenshot -> {path}")
                return
        print(f"  (no screenshot for {name})")

    def close(self):
        for p in (self.mcp, self.app):
            if p and p.poll() is None:
                p.terminate()
        try:
            self.app.wait(timeout=5)
        except Exception:
            self.app.kill()


def open_exchange(s):
    s.click("Menu", role="Button")
    s.click("Work", role="MenuItem")
    item = s.find("Exchange with another device…", role="MenuItem")
    if item is None:
        fail("no 'Exchange with another device…' in the Work menu", s)
    s.click("Exchange with another device…", role="MenuItem")
    if s.find("Show a code", role="Button") is None:
        fail("the exchange dialog did not open", s)


def show_code(s, shot, stop=True):
    s.click("Show a code", role="Button")
    code = s.find("A code another device can read.", exact=False, timeout=15)
    refused = s.find("no address on a private local network", exact=False, timeout=1)
    if code is not None:
        print(f"  the code is shown: {code.get('role')} {code.get('label')[:60]}…")
        s.shot(shot)
        if stop:
            s.click("Stop", role="Button")
            if s.find("Show a code", role="Button") is None:
                fail("Stop did not go back to the choice", s)
        return code
    if refused is not None:
        # A computer on no private network: said so, and nothing listens.
        print("  this computer has no private network address: refused in words")
        s.shot(shot)
        return False
    fail("Show a code neither showed a code nor said why", s)


def main():
    os.makedirs(SHOTS, exist_ok=True)
    scratch = tempfile.mkdtemp(prefix="skribisto-exchange-", dir=SCRATCH)
    project = os.path.join(scratch, "Starforgers.skrib")
    shutil.copy2(EXAMPLE, project)

    s = Session(project, dark=False)
    try:
        if s.find("Starforgers", exact=False, timeout=30) is None:
            fail("the example did not load", s)

        # 1. The dialog, on its three choices.
        open_exchange(s)
        for label in ("Enter a code", "Devices exchanged with…", "Close"):
            if s.find(label, role="Button", timeout=3) is None:
                fail(f"the dialog does not offer {label!r}", s)
        s.shot("exchange-1-start.png")

        # 2. No device in a fresh sandbox.
        s.click("Devices exchanged with…", role="Button")
        if s.find("No device yet.", timeout=5) is None:
            fail("the devices dialog does not say it lists none", s)
        s.shot("exchange-2-devices.png")
        s.click_in("Close", "Devices exchanged with")

        # 3. An address outside any private network: refused before anything is sent.
        s.click("Enter a code", role="Button")
        time.sleep(0.5)
        if len(s.fields()) < 2:
            fail("the guest's two fields are not there", s)
        s.shot("exchange-3-enter.png")
        s.type_into(0, "203.0.113.5:41234")
        s.type_into(1, "ABCD-EFGH-JKMN-PQRS-TVWX")
        s.click("Connect", role="Button")
        said = s.find("is not on a private local network", exact=False, timeout=60)
        if said is None:
            fail("an address outside a private network was not refused in words", s)
        if s.find("Try again", role="Button", timeout=2) is None:
            fail("a refused guest is not offered to try again", s)
        if s.find("Show a new code", role="Button", timeout=1) is not None:
            fail("a guest was offered to show a code", s)
        s.shot("exchange-4-not-private.png")

        # 4. A text that is no address.
        s.click("Try again", role="Button")
        s.type_into(0, " (no address here)")
        s.click("Connect", role="Button")
        if s.find("does not read as an address and a code", exact=False, timeout=60) is None:
            fail("a text that is no address was not refused as such", s)
        s.shot("exchange-5-not-a-code.png")
        s.click("Try again", role="Button")
        s.click("Back", role="Button")

        # 5. The code, then Stop.
        show_code(s, "exchange-6-code.png")
        s.click_in("Close", "Exchange with another device")
        keys = [os.path.join(d, f) for d, _, files in os.walk(s.data_home)
                for f in files if f == "device-key"]
        if not keys:
            fail("no device key in the sandbox's data directory", s)
        for key in keys:
            if os.path.basename(os.path.dirname(key)) != "device-link" or \
                    os.path.basename(os.path.dirname(os.path.dirname(key))) != "sync":
                fail(f"the device key is not in sync/device-link: {key}", s)
            mode = os.stat(key).st_mode & 0o777
            if mode != 0o600:
                fail(f"the device key is readable by others ({oct(mode)})", s)
            print(f"  the device key is in the sandbox, {key}, mode {oct(mode)}")
    finally:
        s.close()

    # The dark theme: the code stays dark on light.
    d = Session(project, dark=True)
    try:
        if d.find("Starforgers", exact=False, timeout=30) is None:
            fail("the example did not load (dark)", d)
        open_exchange(d)
        show_code(d, "exchange-7-code-dark.png")
        d.click_in("Close", "Exchange with another device")
    finally:
        d.close()

    # Two instances of this checkout: a host and a guest on this computer.
    other = os.path.join(scratch, "guest")
    os.makedirs(other)
    shutil.copy2(EXAMPLE, os.path.join(other, "Starforgers.skrib"))
    host = Session(project, dark=False, label="exchange-host")
    guest = Session(os.path.join(other, "Starforgers.skrib"), dark=False, label="exchange-guest")
    try:
        for x in (host, guest):
            if x.find("Starforgers", exact=False, timeout=30) is None:
                fail("the example did not load", x)
        open_exchange(host)
        code = show_code(host, "exchange-8-host-code.png", stop=False)
        if not code:
            print("SKIP: this computer has no private network address to listen on")
            sys.exit(fixture.SKIP_EXIT)
        m = re.search(r"the address (\S+) and the code (\S+)\.", code.get("label") or "")
        if not m:
            fail(f"the code's text alternative names no address and code: {code}", host)
        address, typed = m.group(1), m.group(2)
        open_exchange(guest)
        guest.click("Enter a code", role="Button")
        guest.type_into(0, address)
        guest.type_into(1, typed)
        guest.click("Connect", role="Button")
        if host.find("wants to exchange this project", exact=False, timeout=60) is None:
            fail("the host was not asked about the device that came", host)
        if host.find("This is the first time", exact=False, timeout=3) is None:
            fail("a device met for the first time is not said so", host)
        host.shot("exchange-9-host-asking.png")
        guest.shot("exchange-10-guest-waiting.png")
        host.click("Exchange", role="Button")
        same = "hold the same version of this project. Nothing was sent."
        if host.find(same, exact=False, timeout=120) is None:
            fail("the host did not say the two are the same", host)
        if guest.find(same, exact=False, timeout=120) is None:
            fail("the guest did not say the two are the same", guest)
        host.shot("exchange-11-host-ended.png")
        guest.shot("exchange-12-guest-ended.png")
        host.click_in("Close", "Exchange with another device")
        guest.click_in("Close", "Exchange with another device")
    finally:
        host.close()
        guest.close()
    print("PASS")


if __name__ == "__main__":
    main()
