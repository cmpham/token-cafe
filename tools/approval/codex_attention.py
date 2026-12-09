#!/usr/bin/env python3
"""Opt-in Codex attention observer and hooks.json installer."""

import argparse
import json
import os
from pathlib import Path
import re
import shlex
import stat
import sys
import tempfile


EVENTS = ("PermissionRequest", "PreModelRequest", "Stop", "Interrupt")
ID = re.compile(r"[a-zA-Z0-9_-]{1,80}")


def private_directory(path, create):
    if create:
        path.mkdir(mode=0o700, exist_ok=True)
    info = path.lstat()
    return stat.S_ISDIR(info.st_mode) and info.st_mode & 0o077 == 0 and info.st_uid == os.geteuid()


def observe(event, home):
    if not isinstance(event, dict) or event.get("hook_event_name") not in EVENTS:
        return
    session, turn = event.get("session_id"), event.get("turn_id")
    if not all(isinstance(value, str) and ID.fullmatch(value) for value in (session, turn)):
        return
    opened = event["hook_event_name"] == "PermissionRequest"
    parent = home / ".token-cafe"
    directory = parent / "codex-attention"
    if not private_directory(parent, opened) or not private_directory(directory, opened):
        return
    marker = directory / f"{session}.{turn}"
    if opened:
        # Keep the timestamp of the first request in a group of parallel calls.
        fd = os.open(marker, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        os.close(fd)
    else:
        marker.unlink(missing_ok=True)


def edit_hooks(action, path):
    if path.is_symlink():
        raise ValueError("hooks.json is a symlink; edit the target explicitly")
    original = path.read_bytes() if path.exists() else None
    data = json.loads(original) if original is not None else {}
    if not isinstance(data, dict) or not isinstance(data.get("hooks", {}), dict):
        raise ValueError("hooks.json must contain a hooks object")
    hooks = data.setdefault("hooks", {})
    script = Path(__file__).resolve()
    command = shlex.join((sys.executable, str(script), "hook"))

    def owned(handler):
        if not isinstance(handler, dict) or handler.get("type") != "command" or not isinstance(handler.get("command"), str):
            return False
        try:
            words = shlex.split(handler["command"])
        except ValueError:
            return False
        return len(words) == 3 and Path(words[1]) == script and words[2] == "hook"

    for event in EVENTS:
        groups = hooks.get(event, [])
        if not isinstance(groups, list):
            raise ValueError(f"{event} hook groups must be an array")
        handlers = []
        for group in groups:
            if not isinstance(group, dict) or not isinstance(group.get("hooks"), list):
                raise ValueError(f"{event} has an invalid hook group")
            remaining = [handler for handler in group["hooks"] if not owned(handler)]
            if remaining or not group["hooks"]:
                handlers.append({**group, "hooks": remaining})
        if action == "install":
            handlers.append({"hooks": [{"type": "command", "command": command, "timeout": 2}]})
        if handlers:
            hooks[event] = handlers
        else:
            hooks.pop(event, None)

    if data == (json.loads(original) if original is not None else {"hooks": {}}):
        return
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", prefix=".hooks-", dir=path.parent, delete=False) as file:
        temporary = Path(file.name)
        try:
            json.dump(data, file, indent=2)
            file.write("\n")
            file.close()
            if path.is_symlink() or (path.read_bytes() if path.exists() else None) != original:
                raise ValueError("hooks.json changed during setup; try again")
            temporary.replace(path)
        finally:
            temporary.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("install", "remove", "hook"))
    action = parser.parse_args().action
    if action == "hook":
        try:
            # Consume stdin but persist only the session and turn IDs in an empty file.
            observe(json.load(sys.stdin), Path.home())
        except (OSError, ValueError):
            pass
        # Codex expects JSON for Stop. An empty object carries no decision.
        print("{}")
        return
    path = Path(os.environ.get("CODEX_HOME") or Path.home() / ".codex") / "hooks.json"
    try:
        edit_hooks(action, path)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Could not update {path}: {error}\n")
    print(f"Token Café Codex hooks {'registered' if action == 'install' else 'removed'} in {path}")


if __name__ == "__main__":
    main()
