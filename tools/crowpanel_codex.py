"""Session-targeted settings over the owning Codex app-server's local control socket."""
import json
import time

from websockets.sync.client import unix_connect
from websockets.exceptions import WebSocketException


class CodexOwner:
    def __init__(self, socket_path):
        self.seq = 0
        try:
            self.connection = unix_connect(str(socket_path), open_timeout=3, close_timeout=1, max_size=4*1024*1024)
        except WebSocketException as exc:
            raise OSError("Owner handshake failed") from exc
        try:
            self.call("initialize", {"clientInfo": {"name": "token-cafe-dial", "version": "1"},
                                     "capabilities": {"experimentalApi": True}})
            self.connection.send(json.dumps({"method":"initialized"}))
        except Exception:
            self.close()
            raise

    def close(self):
        self.connection.close()

    def call(self, method, params):
        self.seq += 1
        until = time.monotonic() + 5
        try:
            self.connection.send(json.dumps({"id": self.seq, "method": method, "params": params}))
            while time.monotonic() < until:
                msg = json.loads(self.connection.recv(timeout=max(.01, until-time.monotonic())))
                if msg.get("id") == self.seq and "method" not in msg:
                    if "error" in msg:
                        raise ValueError("Owner declined " + method)
                    return msg["result"]
        except WebSocketException as exc:
            raise OSError("Owner disconnected") from exc
        raise TimeoutError("Owner timed out")

    def pages(self, method):
        cursor = None
        while True:
            result = self.call(method, {"limit": 100, "cursor": cursor})
            yield from result["data"]
            cursor = result.get("nextCursor")
            if not cursor:
                return

    def catalog(self):
        return [{"name": m["model"], "efforts": [x["reasoningEffort"] for x in m["supportedReasoningEfforts"]]}
                for m in self.pages("model/list") if not m.get("hidden")]

    def settings(self, thread):
        row = self.call("thread/read", {"threadId": thread, "includeTurns": False})["thread"]
        if row.get("id") != thread:
            raise ValueError("Different owner thread")
        return row.get("model"), row.get("reasoningEffort")

    def apply(self, thread, model, effort, previous):
        if thread not in self.pages("thread/loaded/list"):
            raise ValueError("Session closed")
        options = next((m["efforts"] for m in self.catalog() if m["name"] == model), None)
        if options is None or (effort not in options if options else bool(effort)):
            raise ValueError("Model catalog changed")
        if self.settings(thread) != previous:
            raise ValueError("Settings changed on Mac")
        self.call("thread/settings/update", {"threadId": thread, "model": model, "effort": effort or None})
        if self.settings(thread) != (model, effort or None):
            raise ValueError("Check settings on Mac")
