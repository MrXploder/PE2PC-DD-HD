import unittest
from collections import defaultdict
from pathlib import Path
from unittest.mock import patch
from subprocess import CompletedProcess

from addr32_report import inventory
from gen_units import unit_pairs
from gen_port_headers import Translator


class Inventory(unittest.TestCase):
    def test_native_gte_address_and_byte_offset(self):
        translator = Translator([], [("r", "matrix"), ("r", "offset")])
        translator.emit("lhu $12, %1(%0)")
        code = translator.render("matrix, offset")
        self.assertIn("unsigned char* _a0", code)
        self.assertIn("uintptr_t _a1", code)
        self.assertIn("PCMEM_LHU((_a0 + _a1))", code)

    def test_distinct_images_and_duplicate_paths(self):
        unit = {"object": "shared", "overlays": ["one", "two"]}
        self.assertEqual(unit_pairs([unit], "two"), [(unit, "two")])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            unit_pairs([unit, unit])
        with self.assertRaisesRegex(ValueError, "unlinked"):
            unit_pairs([dict(unit, overlays=[])])

    @patch("addr32_report.subprocess.run")
    def test_visibility_and_missing_statics(self, run):
        rows = [dict(image=image, object="unit", compiled=image != "failed")
                for image in ("main", "first", "second", "failed")]
        run.side_effect = [CompletedProcess([], 0, stdout=text) for text in (
            "_resident T 0 0\n", "_private T 0 0\n__cb t 0 0\n",
            "_resident U 0 0\n_private U 0 0\n")]
        expected = defaultdict(set, {("first", "unit"): {"_cb", "other"}})
        result = inventory(rows, Path("."), {}, expected, "aarch64-apple-darwin")
        self.assertEqual(result["second"], ["_private"])
        self.assertEqual(rows[1]["missing_static"], ["other"])
        self.assertIsNone(rows[-1]["missing_static"])
        self.assertEqual(run.call_count, 3)
