from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import replay_session as sessions


class SessionTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.folder = self.root / "sample"
        self.card = self.root / "initial.mcd"
        self.card.write_bytes(bytes(131072))
        self.exe = self.root / "original.exe"
        self.exe.write_bytes(b"synthetic")
        (self.root / "data/mods").mkdir(parents=True)
        (self.root / "data/mods/file").write_bytes(b"example")
        (self.root / "data/pe2.toml").write_text("[debug]\nrecord_input = false\n[video]\nscale = 8\n")
        self.start = "pe2: replay: sample.txt (1 changes over 30 updates)\n"
        self.done = "pe2: replay: done at update 30\n"
        self.output = self.start + self.done
        self.runs = []
        for mocked in (patch.object(sessions, "ROOT", self.root),
                       patch.object(sessions, "launch", self.simulate)):
            mocked.start()
            self.addCleanup(mocked.stop)

    def simulate(self, run, recording, timeout):
        self.runs.append(run)
        home = run / "home"
        if recording:
            (run / "session.log").write_text(self.output)
            return 0
        folder = home / "recordings"
        folder.mkdir()
        card = home / "card.mcd"
        name = "sample.mcd" if card.exists() else "none"
        if card.exists():
            (folder / name).write_bytes(card.read_bytes())
            card.write_bytes(b"changed")
        (folder / "sample.txt").write_text(
            f"# pe2 input recording 1\n# options 12\n# card {name}\n"
            "0 8 0001 0 80808080\nt 1 2\np 2 1 -3 4\n30\n")
        return 0

    def test_isolated_profiles(self):
        self.assertEqual(sessions.session(self.folder, self.exe, True, self.card, True)[0], 0)
        for _ in range(2):
            self.assertEqual(sessions.session(self.folder, self.exe)[0], 0)
        self.assertEqual(len(set(self.runs)), 3)
        self.assertEqual(self.card.read_bytes(), bytes(131072))
        self.assertEqual((self.folder / "inputs/sample.mcd").read_bytes(), self.card.read_bytes())
        for run in self.runs:
            self.assertEqual((run / "home/mods/file").read_bytes(), b"example")
        with self.assertRaises(FileExistsError):
            sessions.session(self.folder, self.exe, True)

    def test_modified_inputs(self):
        sessions.session(self.folder, self.exe, True, self.card)
        (self.folder / "inputs/sample.mcd").write_bytes(b"x" * 131072)
        with self.assertRaises(ValueError):
            sessions.session(self.folder, self.exe)
        self.assertEqual(len(self.runs), 1)

    def test_incomplete_and_divergent(self):
        sessions.session(self.folder, self.exe, True)
        for self.output, status in [
            (self.start, 2), (self.done, 2), (self.start + self.done.replace("30", "31"), 2),
            (self.start + "pe2: replay: out of step at update 2\n" + self.done, 1),
            (self.start + "pe2: replay: update 2 came after 3 blanks, 2 when recorded\n" + self.done, 1),
        ]:
            self.assertEqual(sessions.session(self.folder, self.exe)[0], status)

    def test_reject_card_outside_profile(self):
        sessions.session(self.folder, self.exe, True)
        path = self.folder / "inputs/sample.txt"
        path.write_text(path.read_text().replace("none", "../initial.mcd"))
        with self.assertRaises(ValueError):
            sessions.inspect(path.parent)
