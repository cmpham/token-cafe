"""Regression checks for identity changes between a dial preview and a physical press."""
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch
from crowpanel_bridge import DesktopFollow


class SelectionTest(unittest.TestCase):
    def setUp(self):
        self.row = {"id": "codex:a", "generation": "window/1", "title": "First", "provider": "codex", "state": "Working"}
        self.follow = DesktopFollow(SimpleNamespace(codex_socket=Path("/unused"), claude_socket=None), lambda: self.row)
        replacement = patch("crowpanel_bridge.Registry", autospec=True)
        self.owner = replacement.start().return_value
        self.addCleanup(replacement.stop)
        self.owner.snapshot.return_value = {"sessions": [{"id": "collector-key", "models": []}]}
        self.owner.targets = {"collector-key": True}

    def test_action_received_after_desktop_has_moved(self):
        old = self.follow.snapshot()["sessions"][0]
        self.row = {**self.row, "id": "claude:b", "provider": "claude", "title": "Second", "generation": "window/2"}
        self.assertEqual(self.follow.action({"id": old["id"]}), "Selection changed")
        new = self.follow.snapshot()["sessions"][0]
        self.assertEqual((new["title"], new["provider"]), ("Second", "Claude"))
        self.assertNotEqual(old["id"], new["id"])
        self.owner.action.assert_not_called()

    def test_deselection_and_reselecting_same_session_invalidate_original_action(self):
        original = self.row
        old = self.follow.snapshot()["sessions"][0]
        self.row = None
        self.assertEqual(self.follow.snapshot(), {"followDesktop": True, "sessions": []})
        self.row = {**original, "generation": "window/3"}
        new = self.follow.snapshot()["sessions"][0]
        self.assertNotEqual(old["id"], new["id"])
        self.assertEqual(self.follow.action({"id": old["id"]}), "Selection changed")
        self.follow.action({"id": new["id"], "action": "settings"})
        self.owner.action.assert_called_once_with({"id": "collector-key", "action": "settings"})


if __name__ == "__main__":
    unittest.main()
