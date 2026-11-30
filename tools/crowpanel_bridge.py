#!/usr/bin/env python3
"""USB companion for the 360 px dial. Run with the ESP-IDF Python environment."""
import argparse
import json
import os
import hashlib
import subprocess
import time
from pathlib import Path

import socket

import serial
from serial.tools.list_ports import comports
from crowpanel_codex import CodexOwner
from crowpanel_selection import desktop_selection

ROOT = Path(__file__).resolve().parents[1]
SERIAL = "44:BD:8D:71:D4:04"
MAX_SCAN = 4 * 1024 * 1024


class Telemetry:
    """Follow only the collector-resolved transcript. Keep bounded last-turn observations."""
    def __init__(self):
        self.cache = {}

    def read(self, session):
        path = session.get("transcript")
        if not path:
            return {}
        try:
            stat = os.stat(path)
            key = (session["id"], path)
            offset, inode, data = self.cache.get(key, (0, 0, {}))
            if inode != stat.st_ino or stat.st_size < offset:
                offset, data = 0, {}
            if stat.st_size == offset:
                return data
            with open(path, "rb") as stream:
                start = max(offset, stat.st_size - MAX_SCAN)
                stream.seek(start)
                if start > offset:
                    stream.readline()
                for line in stream:
                    if not line.endswith(b"\n"):
                        break
                    offset = stream.tell()
                    if b'"turn_context"' not in line and b'"token_count"' not in line and b'"assistant"' not in line:
                        continue
                    try:
                        event = json.loads(line)
                    except (UnicodeError, ValueError):
                        continue
                    p = event.get("payload") or {}
                    if session["kind"] == "codex":
                        if event.get("type") == "turn_context":
                            data.update(model=p.get("model"), effort=p.get("effort"))
                        elif event.get("type") == "event_msg" and p.get("type") == "token_count" and p.get("info"):
                            info = p["info"]
                            data.update(used=(info.get("last_token_usage") or {}).get("total_tokens"),
                                        capacity=info.get("model_context_window"))
                    elif (event.get("type") == "assistant" and not event.get("isSidechain")
                          and event.get("sessionId") == session["id"]):
                        model = (event.get("message") or {}).get("model")
                        if model and model != "<synthetic>":
                            data["model"] = model
            self.cache[key] = (offset, stat.st_ino, data)
            return data
        except (ValueError, OSError):
            return {}

    def prune(self, rows):
        keys = {(r["id"], r.get("transcript")) for r in rows}
        self.cache = {k: v for k, v in self.cache.items() if k in keys}


def claude_request(path, session, action, **fields):
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.settimeout(4)
        client.connect(str(path))
        client.sendall(json.dumps({"session": session, "action": action, **fields}).encode()+b"\n")
        with client.makefile("rb") as stream:
            reply = json.loads(stream.readline(64 * 1024))
        if not isinstance(reply, dict) or reply.get("error"):
            raise ValueError("Check on Mac")
        return reply


class Registry:
    def __init__(self, codex_socket, session_key, claude_socket=None):
        self.telemetry = Telemetry()
        self.targets = {}
        self.session_key = session_key
        self.claude_socket = claude_socket
        self.socket = codex_socket
        self.owner = None
        self.confirmed = {}
        self.last_probe = -60
        self.catalog = []
        self.loaded = set()

    def disconnect_owner(self):
        if self.owner:
            self.owner.close()
        self.owner = None
        self.confirmed.clear()
        self.catalog.clear()
        self.loaded.clear()

    def poll_owner(self, rows):
        if time.monotonic()-self.last_probe < 10:
            return
        self.last_probe = time.monotonic()
        if not self.socket.is_socket():
            self.disconnect_owner()
            return
        try:
            if not self.owner:
                self.owner = CodexOwner(self.socket)
            self.loaded = set(self.owner.pages("thread/loaded/list"))
            self.catalog = self.owner.catalog()
            self.confirmed = {r["id"]: self.owner.settings(r["id"]) for r in rows
                              if r["kind"] == "codex" and r["id"] in self.loaded}
        except (OSError, ValueError, KeyError, subprocess.SubprocessError):
            self.disconnect_owner()

    def snapshot(self):
        # One collector instance follows the existing Token Café registry and navigation rules.
        raw = subprocess.check_output([str(ROOT/"target/release/token-cafe"), "--session-info"],
                                      timeout=6, stderr=subprocess.DEVNULL)
        rows = [r for r in json.loads(raw)["sessions"] if r["kind"] + ":" + r["id"] == self.session_key]
        if len(rows) != 1:
            rows = []
        self.telemetry.prune(rows)
        claude = {}
        raw_id = self.session_key.split(":", 1)[1]
        if self.session_key.startswith("codex:"):
            self.poll_owner(rows)
        elif self.claude_socket:
            try:
                claude = claude_request(self.claude_socket, raw_id, "read")
                if not rows:
                    rows = [{"kind":"claude","id":raw_id,"state":claude.get("state","unknown")}]
            except (ValueError, OSError):
                pass
        self.targets = {}
        wire = []
        for r in rows:
            key = hashlib.sha256(self.session_key.encode()).hexdigest()[:24]
            data = self.telemetry.read(r)
            model, effort = data.get("model"), data.get("effort")
            catalog = []
            if claude:
                model, effort = claude.get("model"), claude.get("effort")
                catalog = claude.get("models", [])
                data = {**data, "used":claude.get("used"), "capacity":claude.get("capacity")}
            if r["kind"] == "codex" and r["id"] in self.confirmed:
                model, effort = self.confirmed[r["id"]]
                if model and any(m["name"] == model for m in self.catalog):
                    catalog = self.catalog
            url = r.get("navigation") or ""
            expected = ("codex://threads/" if r["kind"] == "codex" else "claude://code/continue?session=") + r["id"]
            can_open = url == expected
            self.targets[key] = (url if can_open else "", (model, effort), bool(catalog))
            item = {"id": key, "provider": "Codex" if r["kind"] == "codex" else "Claude",
                    "title": "Pinned session", "state": {"work":"Working","wait":"Needs you","idle":"Idle"}.get(r["state"],"Unknown"),
                    "model": model, "effort": effort, "used": data.get("used"), "capacity": data.get("capacity"),
                    "open": can_open, "models": catalog}
            wire.append(item)
        return {"sessions": wire}

    def action(self, msg):
        key = msg.get("id")
        if key not in self.targets:
            return "Session unavailable"
        url, previous, writable = self.targets[key]
        if msg.get("action") == "open" and url:
            subprocess.run(["open", url], check=True, timeout=3)
            return "Open requested"
        if msg.get("action") == "settings" and (
            msg.get("expectedModel"), msg.get("expectedEffort")
        ) != tuple(value or "" for value in previous):
            return "Changed on Mac. Reopen settings"
        if msg.get("action") == "settings" and writable and self.claude_socket and self.session_key.startswith("claude:"):
            reply = claude_request(self.claude_socket, self.session_key.split(":", 1)[1], "apply",
                                   model=msg["model"], effort=msg["effort"], previous=previous)
            return "Settings confirmed" if reply.get("confirmed") else "Check on Mac"
        if msg.get("action") == "settings" and writable and self.owner:
            self.owner.apply(self.session_key.split(":", 1)[1], msg["model"], msg["effort"], previous)
            self.last_probe = -60
            return "Settings confirmed"
        return "Change on Mac"


def send(port, message):
    port.write(json.dumps(message, separators=(",",":"), ensure_ascii=False).encode() + b"\n")


def connect(serial_number):
    device = next((p for p in comports() if p.vid == 0x303a and p.pid == 0x1001
                   and p.serial_number and p.serial_number.upper() == serial_number.upper()), None)
    if not device:
        raise OSError("CrowPanel unavailable")
    port = serial.Serial(port=None, baudrate=115200, timeout=.25, write_timeout=2, exclusive=True)
    port.port = device.device
    port.open()
    try:
        port.reset_input_buffer()
        deadline = time.monotonic()+4
        while time.monotonic() < deadline:
            port.write(b"status\n")
            line = port.readline()
            if line.startswith(b'{"dial":1,'):
                return port
        raise OSError("CrowPanel firmware handshake unavailable")
    except BaseException:
        port.close()
        raise


class DesktopFollow:
    def __init__(self, args, selection=desktop_selection):
        self.args = args
        self.selection = selection
        self.current = None
        self.registry = None
        self.packet = {"followDesktop": True, "sessions": []}
        self.refresh = 0

    def snapshot(self):
        row = self.selection()
        changed = row != self.current
        if not changed and time.monotonic() < self.refresh:
            return self.packet
        identity = lambda s: (s["id"], s["generation"]) if s else None
        if identity(row) != identity(self.current):
            if self.registry:
                self.registry.disconnect_owner()
            self.registry = None
        self.current = row
        self.refresh = time.monotonic() + 2
        self.packet = {"followDesktop": True, "sessions": []}
        if not row:
            return self.packet
        # The scene also supports local demo and approval-only rows without a collector entry.
        item = {"model": None, "effort": None, "models": [], "open": False, "used": None, "capacity": None}
        if row["id"].startswith(row["provider"] + ":"):
            if self.registry is None:
                self.registry = Registry(self.args.codex_socket, row["id"], self.args.claude_socket)
            try:
                rows = self.registry.snapshot()["sessions"]
                if rows:
                    item.update(rows[0])
            except (OSError, ValueError, subprocess.SubprocessError):
                self.registry.targets.clear()
        # Selection can change while collecting telemetry. Suppress the obsolete record.
        if self.selection() != row:
            self.refresh = 0
            return self.packet
        item.update(id=hashlib.sha256((row["generation"] + "/" + row["id"]).encode()).hexdigest()[:24],
                    title=row["title"], state=row["state"], provider=row["provider"].capitalize())
        self.packet["sessions"] = [item]
        return self.packet

    def action(self, msg):
        rows = self.packet["sessions"]
        if (not rows or msg.get("id") != rows[0]["id"] or not self.registry
                or self.selection() != self.current or len(self.registry.targets) != 1):
            return "Selection changed"
        self.refresh = 0
        return self.registry.action({**msg, "id": next(iter(self.registry.targets))})


def run(args):
    follow = not args.session
    registry = DesktopFollow(args) if follow else Registry(args.codex_socket, args.session, args.claude_socket)
    while True:
        try:
            with connect(args.serial) as port:
                print("CrowPanel USB connected", flush=True)
                previous = None
                next_poll = heartbeat = 0
                while True:
                    if time.monotonic() >= next_poll:
                        state = registry.snapshot()
                        if state != previous:
                            send(port, state)
                            previous = state
                        elif time.monotonic() >= heartbeat:
                            port.write(b"ping\nstatus\n")
                            heartbeat = time.monotonic() + 2
                        next_poll = time.monotonic() + (.25 if follow else 2)
                    line = port.readline()
                    if not line:
                        continue
                    try:
                        msg = json.loads(line)
                    except (UnicodeError, ValueError):
                        continue
                    if not isinstance(msg, dict):
                        continue
                    if msg.get("dial") == 1 and not msg.get("linked"):
                        previous = None
                        next_poll = 0
                    if msg.get("sync") and previous is not None:
                        print("Dial synchronized ·", len(previous["sessions"]), "live sessions", flush=True)
                    if "action" in msg and type(msg.get("seq")) is int:
                        try:
                            outcome = registry.action(msg)
                        except (OSError, ValueError, KeyError, subprocess.SubprocessError):
                            outcome = "Check on Mac"
                        send(port, {"reply":msg["seq"], "message":outcome})
                        next_poll = 0
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            print("USB bridge retry ·", type(error).__name__, flush=True)
            time.sleep(2)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--serial", default=SERIAL)
    parser.add_argument("--codex-socket", type=Path, default=Path.home()/".codex/app-server-control/app-server-control.sock")
    parser.add_argument("--claude-socket", type=Path, help="Socket published by the pinned streaming SDK query")
    parser.add_argument("--session", help="Pin a provider-qualified ID instead of following the Token Café selection.")
    args = parser.parse_args()
    if args.session is not None and (not args.session.startswith(("codex:", "claude:")) or not args.session.split(":", 1)[1].strip()):
        parser.error("provide --session codex:ID or --session claude:ID")
    run(args)
