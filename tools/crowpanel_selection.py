"""Selection snapshots from running Token Café desktop windows."""
import json
from pathlib import Path
import socket


def desktop_selection(directory=None):
    windows = []
    for path in (directory or Path.home() / ".token-cafe").glob("desktop-*.sock"):
        try:
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
                client.settimeout(.5)
                client.connect(str(path))
                with client.makefile("rb") as stream:
                    record = stream.readline(4096)
            if not record.endswith(b"\n"):
                return None
            window = json.loads(record)
            if (path.name != f"desktop-{window['instance']}.sock"
                    or type(window["focus"]) is not int or type(window["generation"]) is not int):
                return None
            windows.append(window)
        except (FileNotFoundError, ConnectionRefusedError):
            continue
        except (OSError, UnicodeError, ValueError, TypeError, KeyError):
            return None
    if not windows:
        return None
    windows.sort(key=lambda w: w["focus"], reverse=True)
    if len(windows) > 1 and windows[0]["focus"] == windows[1]["focus"]:
        return None
    window = windows[0]
    row = window.get("selected")
    if not isinstance(row, dict) or row.get("provider") not in ("codex", "claude"):
        return None
    if not all(isinstance(row.get(k), str) for k in ("id", "title", "state")) or not row["id"]:
        return None
    return {**row, "generation": f"{window['instance']}/{window['generation']}"}
