import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class Probe(unittest.TestCase):
    def test_exit_codes(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "case.c"
            units = Path(tmp) / "units.json"
            units.write_text(json.dumps([{"object": "case", "source": str(source), "defines": {}}]))
            cmd = [sys.executable, "-B", str(Path(__file__).with_name("probe_units.py")), "--units", str(units)]
            source.write_text('const int a __attribute__((section(".data"))) = 1;\n'
                              'int b __attribute__((section(".data"))) = 2;\n')
            self.assertEqual(subprocess.run(cmd, capture_output=True).returncode, 0)
            source.write_text("int a = ;")
            self.assertEqual(subprocess.run(cmd, capture_output=True).returncode, 1)
            self.assertEqual(subprocess.run([*cmd, "--filter", "other"], capture_output=True).returncode, 2)
