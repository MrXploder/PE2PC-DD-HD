import subprocess
import tempfile
import unittest
from pathlib import Path

import build_game


def tree(root: Path) -> dict[str, bytes]:
    return {p.relative_to(root).as_posix(): p.read_bytes() for p in sorted(root.rglob("*")) if p.is_file()}


class Addr32(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        try:
            cls.binary = build_game.build_addr32()
            cls.env = build_game.tool_env()
            cls.resource_dir = subprocess.run(["clang", "-print-resource-dir"], capture_output=True, text=True,
                                              check=True, env=cls.env).stdout.strip()
        except (subprocess.CalledProcessError, FileNotFoundError, OSError, SystemExit) as error:
            raise unittest.SkipTest(f"addr32 tool unavailable (toolchain missing): {error}")

    def run_tool(self, root: Path, out: Path, source: str):
        return subprocess.run(
            [self.binary, "--root", root, "--out", out, "--image", "main", "--", "--target=i686-pc-windows-msvc",
             f"-resource-dir={self.resource_dir}", "-w", "-Wno-error=implicit-function-declaration", source],
            cwd=root, capture_output=True, text=True)

    def test_identical_and_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "unit.h").write_text("#define N 3\nint twice(int x);\n")
            (root / "unit.c").write_text('#include "unit.h"\nint twice(int x) { return x * 2 + N; }\n')
            outs = [Path(tmp) / "a", Path(tmp) / "b"]
            for out in outs:
                self.assertEqual(self.run_tool(root, out, "unit.c").returncode, 0)
            self.assertEqual(tree(outs[0]), tree(outs[1]))
            self.assertEqual(tree(outs[0]), {"unit.c": (root / "unit.c").read_bytes(),
                                             "unit.h": (root / "unit.h").read_bytes()})

    def test_implicit_declaration_stops(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "bad.c").write_text("int f(void) {\n    return missing(1);\n}\n")
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "bad.c")
            self.assertEqual(proc.returncode, 1)
            self.assertIn("bad.c:2:", proc.stderr)
            self.assertFalse(out.exists() and any(out.rglob("*")))


if __name__ == "__main__":
    unittest.main()
