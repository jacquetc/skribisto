#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# SPDX-FileCopyrightText: 2026 Cyril Jacquet

"""Drive a live Skribisto through *Work ▸ Exchange with another device…*.

Against a scratch copy of the bundled example, in a private sandbox: settings,
data (the key and the devices remembered live in `<data dir>/sync/device-link`),
cache and state all under the scratch folder, never the operator's own.

  0. the Work menu does not offer the exchange, unless the run is started with
     `SKRIBISTO_EXCHANGE=1`, as every instance below is;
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
     it shows; the second is told whom it reached (met for the first time) while
     the first says a device is deciding, and says yes (*Send*); the first is then
     asked about the second by name, says yes, and both say the two hold the same
     version;
  7. two more, each having written in a different scene: the host is told both
     changed, brings the two together through the copies' review, the window
     reopens the merged project with the dialog still up, the merged project
     goes back, and the guest replaces its project with it: both files then hold
     both scenes' words;
  8. a host's yes that sent nothing asks again, and the next one exchanges;
  9. the guest says no (*Don't send*): nothing is sent, the guest says so, and
     the host is told the other device declined.

No other device is addressed: the guest's refusals are the backend's own, made
before any connection; the host listens only while its code is on screen, on
this computer's private addresses, with a single-use secret; in 6 and 7 the guest
connects to this computer's own address. A computer with no private network
address fails the probe, unless `--allow-no-network` is given (then 6 and 7 are
skipped, and said so).

Screenshots are saved only when `$EXCHANGE_SHOTS` names a folder: they show the
example's text and this computer's addresses, and belong with a report, never in
the repository. Everything else the probe makes (sandboxes, copies, logs) is
removed when it ends, whatever the outcome.
"""
import base64, json, os, re, select, shutil, subprocess, sys, tempfile, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import automation_fixture as fixture  # noqa: E402

MCP = fixture.mcp_binary()
EXAMPLE = fixture.repo_path("resources/examples/starforgers/Starforgers.skrib")
SCRATCH = fixture.SCRATCH if os.path.isdir(fixture.SCRATCH) else tempfile.gettempdir()
SHOTS = os.environ.get("EXCHANGE_SHOTS")
ALLOW_NO_NETWORK = "--allow-no-network" in sys.argv[1:]
#: Every session and folder this run made, taken down at the end.
SESSIONS = []
MADE = []
#: Screenshots that show a code (their name holds "code"), kept in memory and
#: written only once the whole run has passed: a failing run leaves no drawn
#: code on disk.
CODE_SHOTS = []


#: A typed code (five groups of four), the full text of a code, the code named
#: in the drawn code's text alternative, and the code spelled out for a screen
#: reader: never printed, even by a failing run.
SECRETS = [
    (re.compile(r"\b[0-9A-Za-z]{4}(?:-[0-9A-Za-z]{4}){4}\b"), "####-####-####-####-####"),
    (re.compile(r"skribisto-link:\S+", re.IGNORECASE), "skribisto-link:<masked>"),
    (re.compile(r"(the code )\S+"), r"\1<masked>"),
    (re.compile(r"(Code: )[^\n'\"]+"), r"\1<masked>"),
]


def mask(text):
    """`text` with every code in it masked."""
    text = str(text)
    for pattern, masked in SECRETS:
        text = pattern.sub(masked, text)
    return text


def fail(msg, s=None):
    print("FAIL:", mask(msg))
    if s is not None:
        print("--- app log tail ---")
        print(mask("\n".join(open(s.log).read().splitlines()[-30:])))
        s.close()
    sys.exit(1)


class Session:
    def __init__(self, project, dark, label=None, offered=True):
        label = label or ("exchange-dark" if dark else "exchange")
        SESSIONS.append(self)
        self.app = None
        self.mcp = None
        root = os.path.join(SCRATCH, f"probe-{label}-{os.getpid()}")
        MADE.append(root)
        extra = {name: os.path.join(root, sub) for name, sub in (
            ("XDG_DATA_HOME", "data"), ("XDG_CACHE_HOME", "cache"), ("XDG_STATE_HOME", "state"))}
        for path in extra.values():
            os.makedirs(path, exist_ok=True)
        env = fixture.isolated_config(locale="en-US", label=label, dark=dark,
                                      show_welcome=False)
        env.update(extra)
        env.pop("SKRIBISTO_EXCHANGE", None)
        if offered:
            env["SKRIBISTO_EXCHANGE"] = "1"
        self.data_home = extra["XDG_DATA_HOME"]
        pins = fixture.config_pins_file(
            {"ui.locale": "en-US", "ui.dark": dark, "ui.show_welcome": False}, label=label)
        MADE.append(pins)
        MADE.append(os.path.join(SCRATCH, f"probe-config-{label}-{os.getpid()}"))
        self.log = tempfile.NamedTemporaryFile(suffix=".log", delete=False, dir=root).name
        self.app = subprocess.Popen(fixture.launch_argv(project, pins=pins),
                                    stdout=open(self.log, "w"), stderr=subprocess.STDOUT,
                                    env=env)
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
        """The window as an image: saved as `name` when screenshots are asked for.
        Returns the PNG bytes and the device scale, for a probe that reads it."""
        res, _ = self.call("screenshot")
        png, scale = None, 1.0
        for c in res.get("content", []):
            if c.get("type") == "image":
                png = base64.b64decode(c["data"])
            elif c.get("type") == "text" and c.get("text", "").strip().startswith("{"):
                scale = float(json.loads(c["text"]).get("scale", 1.0) or 1.0)
        if png and SHOTS:
            path = os.path.join(SHOTS, name)
            if "code" in name:
                CODE_SHOTS.append((path, png))
                print(f"  screenshot (written if the run passes) -> {path}")
            else:
                open(path, "wb").write(png)
                print(f"  screenshot -> {path}")
        return png, scale

    def close(self):
        for p in (self.mcp, self.app):
            if p is None:
                continue
            if p and p.poll() is None:
                p.terminate()
        if self.app is not None:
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
    """*Show a code*: the code's node, or a failure. A computer with no private
    address is refused in words; that fails the probe unless asked to allow it."""
    s.click("Show a code", role="Button")
    end = time.time() + 30
    while time.time() < end:
        code = s.find("A code another device can read.", exact=False, timeout=1)
        if code is not None:
            print(f"  the code is shown: {code.get('role')}")
            s.shot(shot)
            if stop:
                s.click("Stop", role="Button")
                if s.find("Show a code", role="Button") is None:
                    fail("Stop did not go back to the choice", s)
            return code
        if s.find("no address on a private local network", exact=False, timeout=1):
            s.shot(shot)
            if ALLOW_NO_NETWORK:
                print("  this computer has no private network address: refused in words")
                return None
            fail("this computer has no private network address (--allow-no-network to allow)", s)
    fail("Show a code neither showed a code nor said why", s)


def png_pixels(png):
    """(width, height, rows of (r, g, b)) of an 8-bit RGB or RGBA PNG."""
    import struct
    import zlib
    if png[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, idat, width = 8, b"", 0
    while pos < len(png):
        length, kind = struct.unpack(">I4s", png[pos:pos + 8])
        data = png[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            width, height, depth, colour = struct.unpack(">IIBB", data[:10])
            if depth != 8 or colour not in (2, 6):
                raise ValueError(f"PNG depth {depth}, colour type {colour}")
            bpp = 3 if colour == 2 else 4
        elif kind == b"IDAT":
            idat += data
        pos += 12 + length
    raw = zlib.decompress(idat)
    stride = width * bpp
    rows, prev = [], bytearray(stride)
    for y in range(height):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for x in range(stride):
            a = line[x - bpp] if x >= bpp else 0
            b = prev[x]
            c = prev[x - bpp] if x >= bpp else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                pred = a if pa <= pb and pa <= pc else b if pb <= pc else c
                line[x] = (line[x] + pred) & 255
        rows.append([tuple(line[i:i + 3]) for i in range(0, stride, bpp)])
        prev = line
    return width, height, rows


def check_code_colours(s, code, name):
    """The drawn code, read back from the window's pixels: only black and white,
    both present, and a white border (the quiet zone) all round."""
    png, scale = s.shot(name)
    if not png:
        fail("no screenshot to read the code from", s)
    _, _, rows = png_pixels(png)
    b = code["bounds"]
    x0, y0 = int(round(b["x"] * scale)) + 2, int(round(b["y"] * scale)) + 2
    x1, y1 = int(round((b["x"] + b["width"]) * scale)) - 2, int(round((b["y"] + b["height"]) * scale)) - 2
    dark = light = other = 0
    for y in range(y0, y1):
        for x in range(x0, x1):
            r, g, bl = rows[y][x]
            if max(r, g, bl) <= 24:
                dark += 1
            elif min(r, g, bl) >= 231:
                light += 1
            else:
                other += 1
    if not dark or not light or other > (dark + light) // 100:
        fail(f"the code is not black on white: {dark} dark, {light} light, {other} other", s)
    border = [rows[y0][x] for x in range(x0, x1)] + [rows[y][x0] for y in range(y0, y1)]
    if any(min(p) < 231 for p in border):
        fail("the code has no white quiet zone on its edge", s)
    print(f"  the code reads black on white ({dark} dark, {light} light, {other} other px)")


def write_in(s, row_label, words):
    """Open the binder row `row_label` and type `words` into its text."""
    row = s.find(row_label, exact=True, timeout=20)
    if row is None:
        fail(f"no {row_label!r} row in the binder", s)
    s.call("invoke_action", {"node": row["id"], "action": "click"})
    time.sleep(1.0)
    editors = [n for n in s.nodes() if n.get("role") == "MultilineTextInput"]
    if not editors:
        fail(f"no editor after opening {row_label!r}", s)
    body = max(editors, key=lambda n: (n.get("bounds") or {}).get("height", 0))
    s.call("type_text", {"node": body["id"], "text": words})
    time.sleep(0.8)


def holds(path, words):
    """Whether the project file at `path` (one file, a zip) holds `words`."""
    import zipfile
    with zipfile.ZipFile(path) as z:
        return any(words.encode() in z.read(n) for n in z.namelist())


def reach(host, guest, prefix):
    """Host shows a code, guest types it in; returns once the guest is asked
    whether to send its copy to the host it reached, and the host says so."""
    open_exchange(host)
    code = show_code(host, f"{prefix}-host-code.png", stop=False)
    if code is None:
        return False
    m = re.search(r"the address (\S+) and the code (\S+)\.", code.get("label") or "")
    if not m:
        fail(f"the code's text alternative names no address and code: {mask(code)}", host)
    open_exchange(guest)
    guest.click("Enter a code", role="Button")
    guest.type_into(0, m.group(1))
    guest.type_into(1, m.group(2))
    guest.click("Connect", role="Button")
    if guest.find("Send this project's copy to", exact=False, timeout=60) is None:
        fail("the guest was not asked about the host it reached", guest)
    if guest.find("You reached", exact=False, timeout=5) is None:
        fail("the guest was not told whom it reached", guest)
    if host.find("A device reached this computer. Its writer is deciding", exact=False,
                 timeout=30) is None:
        fail("the host did not say the guest decides", host)
    if host.find("wants to exchange this project", exact=False, timeout=1) is not None:
        fail("the host was asked before the guest said yes", host)
    return True


def connect(host, guest, prefix):
    """`reach`, then the guest's yes; returns once the host is asked."""
    if not reach(host, guest, prefix):
        return False
    guest.click("Send", role="Button")
    if host.find("wants to exchange this project", exact=False, timeout=60) is None:
        fail("the host was not asked about the device that came", host)
    if guest.find("Exchanging with", exact=False, timeout=10) is None:
        fail("the guest does not name the host while it waits", guest)
    return True


def main():
    if SHOTS:
        os.makedirs(SHOTS, exist_ok=True)
    scratch = tempfile.mkdtemp(prefix="skribisto-exchange-", dir=SCRATCH)
    MADE.append(scratch)
    project = os.path.join(scratch, "Starforgers.skrib")
    shutil.copy2(EXAMPLE, project)
    try:
        run(scratch, project)
        for path, png in CODE_SHOTS:
            open(path, "wb").write(png)
    finally:
        CODE_SHOTS.clear()
        for x in SESSIONS:
            x.close()
        for path in MADE:
            if os.path.isdir(path):
                shutil.rmtree(path, ignore_errors=True)
            elif os.path.exists(path):
                os.remove(path)
    print("PASS")


def not_offered(project):
    """The exchange has no row in the menu of a run that does not ask for it."""
    s = Session(project, dark=False, label="exchange-not-offered", offered=False)
    if s.find("Starforgers", exact=False, timeout=30) is None:
        fail("the example did not load", s)
    s.click("Menu", role="Button")
    s.click("Work", role="MenuItem")
    for label in ("Save a copy for another device…", "Bring in a copy…"):
        if s.find(label, role="MenuItem") is None:
            fail(f"the Work menu does not offer {label!r}", s)
    if s.find("Exchange with another device…", role="MenuItem", timeout=2) is not None:
        fail("the Work menu offers the exchange", s)
    s.shot("exchange-0-not-offered.png")
    s.close()


def run(scratch, project):
    # 0. Hidden unless asked for.
    not_offered(project)

    s = Session(project, dark=False)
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

    # 3. An address outside any private network: refused before anything is written.
    s.click("Enter a code", role="Button")
    time.sleep(0.5)
    if len(s.fields()) < 2:
        fail("the guest's two fields are not there", s)
    s.shot("exchange-3-enter.png")
    s.type_into(0, "203.0.113.5:41234")
    s.type_into(1, "ABCD-EFGH-JKMN-PQRS-TVWX")
    s.click("Connect", role="Button")
    if s.find("is not on a private local network", exact=False, timeout=60) is None:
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
    code = show_code(s, "exchange-6-code.png", stop=False)
    if code is not None:
        check_code_colours(s, code, "exchange-6-code.png")
        s.click("Stop", role="Button")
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
        print(f"  the device key is in the sandbox's sync/device-link, mode {oct(mode)}")
    s.close()

    # The dark theme: the code stays black on white, read from the pixels.
    d = Session(project, dark=True)
    if d.find("Starforgers", exact=False, timeout=30) is None:
        fail("the example did not load (dark)", d)
    open_exchange(d)
    code = show_code(d, "exchange-7-code-dark.png", stop=False)
    if code is not None:
        check_code_colours(d, code, "exchange-7-code-dark.png")
        d.click("Stop", role="Button")
    d.click_in("Close", "Exchange with another device")
    d.close()

    # 6. Two instances of this checkout, the same version.
    other = os.path.join(scratch, "guest")
    os.makedirs(other)
    shutil.copy2(EXAMPLE, os.path.join(other, "Starforgers.skrib"))
    host = Session(project, dark=False, label="exchange-host")
    guest = Session(os.path.join(other, "Starforgers.skrib"), dark=False, label="exchange-guest")
    for x in (host, guest):
        if x.find("Starforgers", exact=False, timeout=30) is None:
            fail("the example did not load", x)
    if not reach(host, guest, "exchange-8"):
        print("SKIP part 6 to 9: no private network address (allowed)")
        return
    if guest.find("reaches", exact=False, timeout=3) is None or \
            guest.find("for the first time", exact=False, timeout=3) is None:
        fail("a host met for the first time is not said so to the guest", guest)
    guest.shot("exchange-8b-guest-confirming.png")
    host.shot("exchange-8c-host-guest-deciding.png")
    guest.click("Send", role="Button")
    if host.find("wants to exchange this project", exact=False, timeout=60) is None:
        fail("the host was not asked after the guest said yes", host)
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
    host.close()
    guest.close()

    # 7. Both changed: merged on the host, sent back, replaced on the guest.
    both = os.path.join(scratch, "both")
    os.makedirs(os.path.join(both, "guest"))
    mine = os.path.join(both, "Starforgers.skrib")
    theirs = os.path.join(both, "guest", "Starforgers.skrib")
    shutil.copy2(EXAMPLE, mine)
    shutil.copy2(EXAMPLE, theirs)
    host = Session(mine, dark=False, label="exchange-merge-host")
    guest = Session(theirs, dark=False, label="exchange-merge-guest")
    for x in (host, guest):
        if x.find("Starforgers", exact=False, timeout=30) is None:
            fail("the example did not load", x)
    written_here, written_there = "Written on the desk qz7.", "Written on the laptop kw3."
    write_in(host, "Prologue", written_here)
    write_in(guest, "Chapter 1", written_there)
    connect(host, guest, "exchange-13")
    host.click("Exchange", role="Button")
    if host.find("waits for your decision", exact=False, timeout=120) is None:
        fail("the host was not asked what to send back", host)
    host.shot("exchange-14-host-deciding.png")
    guest.shot("exchange-15-guest-waiting-merge.png")
    host.click("Compare and decide…", role="Button")
    if host.find("Bring them together…", role="Button", timeout=60) is None:
        fail("the comparison did not offer to bring the two together", host)
    host.shot("exchange-16-host-both-changed.png")
    host.click("Bring them together…", role="Button")
    if host.find("Bring together", role="Button", timeout=60) is None:
        fail("the review did not open", host)
    host.shot("exchange-17-host-review.png")
    # Every text both changed is a question: keep both versions of each, so
    # that both sides' words are in the merged project.
    both_buttons = [n for n in host.nodes() if n.get("label") == "Both"]
    if not both_buttons and host.find("answers are still needed", exact=False, timeout=1):
        fail("the review asks questions but offers no 'Both'", host)
    for n in both_buttons:
        host.call("invoke_action", {"node": n["id"], "action": "click"})
        time.sleep(0.3)
    host.click("Bring together", role="Button")
    sent = "The merged project reached"
    if host.find(sent, exact=False, timeout=180) is None:
        host.shot("exchange-debug-host-merge.png")
        fail("the merged project was not sent back", host)
    host.shot("exchange-18-host-sent.png")
    if guest.find("has a newer version of this project", exact=False, timeout=120) is None:
        guest.shot("exchange-debug-guest-merge.png")
        fail("the guest did not receive the merged project", guest)
    guest.shot("exchange-19-guest-received.png")
    guest.click("Compare and decide…", role="Button")
    if guest.find("Replace this project", role="Button", timeout=60) is None:
        fail("the guest's comparison does not offer to replace", guest)
    guest.shot("exchange-20-guest-newer.png")
    guest.click("Replace this project", role="Button")
    end = time.time() + 60
    while time.time() < end and not holds(theirs, written_here):
        time.sleep(0.5)
    for path, side in ((mine, "host"), (theirs, "guest")):
        for words in (written_here, written_there):
            if not holds(path, words):
                fail(f"the {side}'s project does not hold {words!r}", host)
    print("  both projects hold both scenes' words")
    guest.shot("exchange-21-guest-replaced.png")
    # The copy that came is used: opening the dialog again shows the choice, not
    # the ending, and its scratch folder is gone.
    open_exchange(guest)
    if guest.find("Compare and decide…", role="Button", timeout=2) is not None:
        fail("the dialog still offers a copy that was used", guest)
    end = time.time() + 30
    while time.time() < end and offered_copies(guest):
        time.sleep(0.5)
    if offered_copies(guest):
        fail("the scratch folder of a copy that was used is still there", guest)
    guest.shot("exchange-21b-guest-after-use.png")
    guest.click_in("Close", "Exchange with another device")
    print("  a copy used is let go: the dialog opens on the choice, the folder is gone")
    host.close()
    guest.close()

    # 8. The host's yes sends nothing (its copy no longer reads as it is about to
    #    be sent): the other device still waits, the host is asked again, and the
    #    next yes writes the copy again and exchanges.
    again = os.path.join(scratch, "again")
    os.makedirs(os.path.join(again, "guest"))
    mine = os.path.join(again, "Starforgers.skrib")
    theirs = os.path.join(again, "guest", "Starforgers.skrib")
    shutil.copy2(EXAMPLE, mine)
    shutil.copy2(EXAMPLE, theirs)
    host = Session(mine, dark=False, label="exchange-again-host")
    guest = Session(theirs, dark=False, label="exchange-again-guest")
    for x in (host, guest):
        if x.find("Starforgers", exact=False, timeout=30) is None:
            fail("the example did not load", x)
    connect(host, guest, "exchange-22")
    offered = offered_copies(host)
    if len(offered) != 1:
        fail(f"expected the one copy offered, found {len(offered)}", host)
    with open(offered[0], "wb") as f:
        f.write(b"no longer a project")
    host.click("Exchange", role="Button")
    if host.find("still waits for your answer", exact=False, timeout=120) is None:
        fail("a yes that sent nothing did not ask again", host)
    if host.find("could not be read back", exact=False, timeout=5) is None:
        fail("a yes that sent nothing did not say why", host)
    host.shot("exchange-23-host-asked-again.png")
    if guest.find("Waiting for", exact=False, timeout=5) is None:
        fail("the guest stopped waiting", guest)
    guest.shot("exchange-24-guest-still-waiting.png")
    host.click("Exchange", role="Button")
    same = "hold the same version of this project. Nothing was sent."
    if host.find(same, exact=False, timeout=120) is None:
        fail("the second yes did not exchange", host)
    if guest.find(same, exact=False, timeout=120) is None:
        fail("the guest did not hear the second yes", guest)
    host.shot("exchange-25-host-after-retry.png")
    guest.shot("exchange-26-guest-after-retry.png")
    print("  a yes that sent nothing was asked again, and the next one exchanged")
    host.close()
    guest.close()

    # 9. The guest says no: nothing is sent, and both sides say so.
    no = os.path.join(scratch, "no")
    os.makedirs(os.path.join(no, "guest"))
    mine = os.path.join(no, "Starforgers.skrib")
    theirs = os.path.join(no, "guest", "Starforgers.skrib")
    shutil.copy2(EXAMPLE, mine)
    shutil.copy2(EXAMPLE, theirs)
    host = Session(mine, dark=False, label="exchange-no-host")
    guest = Session(theirs, dark=False, label="exchange-no-guest")
    for x in (host, guest):
        if x.find("Starforgers", exact=False, timeout=30) is None:
            fail("the example did not load", x)
    reach(host, guest, "exchange-27")
    guest.click("Don't send", role="Button")
    if guest.find("You did not send this project to", exact=False, timeout=30) is None:
        fail("the guest's no was not said on the guest", guest)
    if host.find("The other device declined", exact=False, timeout=60) is None:
        fail("the host was not told the other device declined", host)
    if host.find("Show a new code", role="Button", timeout=5) is None:
        fail("the host is not offered a new code after the guest's no", host)
    host.shot("exchange-28-host-declined.png")
    guest.shot("exchange-29-guest-did-not-send.png")
    # Each side holds only the copy it wrote itself: nothing came from the other.
    for x, side in ((host, "host"), (guest, "guest")):
        copies = offered_copies(x)
        if len(copies) != 1 or "received-" in os.path.basename(copies[0]):
            fail(f"the {side} holds {len(copies)} copies after the guest's no", x)
    host.click_in("Close", "Exchange with another device")
    guest.click_in("Close", "Exchange with another device")
    print("  the guest's no: nothing was sent, both sides said so")


def offered_copies(s):
    """The copies the session `s` wrote in its exchange's scratch folder."""
    found = []
    for d, _, files in os.walk(s.data_home):
        if os.path.basename(d).startswith("skrib-scratch-"):
            found += [os.path.join(d, f) for f in files if f.endswith(".skrib")]
    return found


if __name__ == "__main__":
    main()
