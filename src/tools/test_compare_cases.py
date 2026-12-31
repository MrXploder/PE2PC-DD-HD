import json
import tempfile
import unittest
from pathlib import Path

from compare_cases import compare, replay


class Cases(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.a = Path(folder.name) / "a"
        self.b = Path(folder.name) / "b"
        self.rows = [
            dict(type="case", version=1, name="test", revision="a", architecture="x86",
                 config={}, seed=0, inputs=[]),
            dict(type="event", seq=1, name="start", data={}),
            dict(type="state", seq=2, name="position", fields={"x": 1}),
            dict(type="event", seq=3, name="pause", data={}),
            dict(type="event", seq=4, name="resume", data={}),
            dict(type="end", status="ok", count=4),
        ]
        self.a.write_text(self.encode())

    def encode(self):
        return "".join(json.dumps(row) + "\n" for row in self.rows)

    def check(self, expected):
        self.b.write_text(self.encode())
        code, detail = compare(self.a, self.b)
        self.assertEqual(code, expected)
        return detail

    def test_equal(self):
        self.check(0)
        self.rows[0].update(revision="b", architecture="x64")
        self.rows[2]["fields"]["_time"] = 9
        self.check(0)

    def test_first_difference(self):
        self.rows[2]["fields"]["x"] = 2
        self.rows[3]["name"] = "other"
        detail = self.check(1)
        self.assertIn("seq=2", detail)
        self.assertIn("$.fields.x", detail)

    def test_swap(self):
        self.rows[3]["name"], self.rows[4]["name"] = "resume", "pause"
        self.assertIn("intercambiados", self.check(1))

    def test_incomplete(self):
        self.rows.pop()
        for tail in ("", "{"):
            self.b.write_text(self.encode() + tail)
            with self.assertRaises(ValueError):
                compare(self.a, self.b)

    def test_skipped(self):
        self.rows[-1].update(status="skipped", reason="missing")
        self.check(3)

    def test_conditions(self):
        self.rows[0]["seed"] = 1
        self.check(2)

    def test_replay(self):
        self.b.write_text("pe2: replay: out of step at update 7: x\n")
        self.assertEqual(replay(self.b)[0], 2)
        self.b.write_text(self.b.read_text() + "pe2: replay: done at update 9\n")
        self.assertEqual(replay(self.b)[0], 1)
