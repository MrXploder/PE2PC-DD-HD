import platform
import subprocess
import tempfile
import unittest
from pathlib import Path

import build_game
from audit_abi import layout_differences

UNIT = """typedef struct Node {
    struct Node *next;
    int value;
    int (*cb)(int);
    char *name;
} Node;

typedef struct Holder {
    Node *items[2];
    Node **link;
    unsigned long stamp;
    long delta;
    unsigned char *cursor;
} Holder;

static Node *head;

unsigned long run(Holder *h, Node *a, Node *b, unsigned char *buf)
{
    Node *local;
    Node **pp = &local;
    unsigned long total = 0;
    unsigned char *old;
    unsigned addr;
    a->next = b;
    b->next = 0;
    h->items[0] = a;
    h->items[1] = b;
    h->link = &a->next;
    local = h->items[0];
    *pp = (*pp)->next;
    head = a;
    h->cursor = buf;
    h->cursor++;
    old = h->cursor++;
    h->cursor += 2;
    h->stamp = sizeof(Node *) + sizeof(h->items[0]) + sizeof(Holder);
    h->delta = -5L;
    if (!h->link)
        total++;
    if (h->items[0] == h->items[1])
        total += 100;
    if (a->next != 0)
        total += 1;
    if (a == b)
        total += 1000;
    if (h->items[1] > buf)
        total += 10;
    addr = (unsigned)h->items[0];
    a->name = (char *)(addr + 8);
    b->name = (char *)buf;
    b->cb = a->cb;
    total += (unsigned)buf == 0;
    total += (unsigned long)old;
    return total + (local == b) + (unsigned)h->link;
}
"""

MAIN = """#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <pc/memory.h>

kern_return_t reserve_window(mach_vm_address_t *base);
kern_return_t map_window(mach_vm_address_t base);
unsigned run(void *h, void *a, void *b, void *buf);

static int word(uint32_t address, uint32_t expected)
{
    return *(uint32_t *)pc_ptr(address) == expected ? 0 : 1;
}

int main(void)
{
    mach_vm_address_t base = 0;
    if (reserve_window(&base) || map_window(base) || !pc_bind_window(base))
        return 100;
    int bad = run(pc_ptr(0x80002000), pc_ptr(0x80001000), pc_ptr(0x80001010), pc_ptr(0x80003000)) != 0x4003u;
    bad += word(0x80001000, 0x80001010) + word(0x80001004, 0) + word(0x80001008, 0) + word(0x8000100c, 0x80001008);
    bad += word(0x80001010, 0) + word(0x8000101c, 0x80003000);
    bad += word(0x80002000, 0x80001000) + word(0x80002004, 0x80001010) + word(0x80002008, 0x80001000);
    bad += word(0x8000200c, 32) + word(0x80002010, 0xfffffffbu) + word(0x80002014, 0x80003004);
    return bad;
}
"""

ARM = "aarch64-apple-darwin"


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

    def compile_args(self, generated: Path):
        return ["clang", f"--target={ARM}", "-ffp-contract=off", "-funsigned-char", "-fwrapv", "-w",
                f"-I{generated}", f"-I{build_game.ROOT / 'port' / 'include'}", "-include", "pc/memory.h"]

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

    @unittest.skipUnless(platform.system() == "Darwin" and platform.machine() == "arm64", "needs macOS ARM64")
    def test_rewritten_unit_keeps_layout_and_words(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "unit.c").write_text(UNIT)
            outs = [Path(tmp) / "a", Path(tmp) / "b"]
            for out in outs:
                proc = self.run_tool(root, out, "unit.c")
                self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertEqual(tree(outs[0]), tree(outs[1]))
            generated = outs[0]
            dump = ["-c", "-o", "/dev/null", "-Xclang", "-fdump-record-layouts"]
            original = subprocess.run(["clang", "--target=i686-pc-windows-msvc", "-w", *dump, root / "unit.c"],
                                      capture_output=True, text=True, env=self.env, check=True)
            rewritten = subprocess.run([*self.compile_args(generated), *dump, generated / "unit.c"],
                                       capture_output=True, text=True, env=self.env)
            self.assertEqual(rewritten.returncode, 0, rewritten.stderr)
            self.assertEqual(layout_differences(original.stdout, rewritten.stdout), [])
            (Path(tmp) / "main.c").write_text(MAIN)
            exe = Path(tmp) / "check"
            sources = [Path(tmp) / "main.c", generated / "unit.c", build_game.ROOT / "tools" / "window_macos.c",
                       build_game.ROOT / "port" / "src" / "address.c"]
            subprocess.run([*self.compile_args(generated), "-O1", *sources, "-o", exe], env=self.env, check=True,
                           capture_output=True, text=True)
            self.assertEqual(subprocess.run([exe]).returncode, 0)

    def test_macro_with_conflicting_expansions_stops(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "macro.c").write_text("struct S { char *p; int i; };\n#define SET(f, v) ((f) = (v))\n"
                                          "void g(struct S *s, char *q, int n)\n{\n    SET(s->p, q);\n"
                                          "    SET(s->i, n);\n}\n")
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "macro.c")
            self.assertEqual(proc.returncode, 1)
            self.assertIn("macro.c:2:9: addr32: macro 'SET'", proc.stderr)
            self.assertIn("macro.c:5 and macro.c:6", proc.stderr)
            self.assertFalse(out.exists() and any(out.rglob("*")))


if __name__ == "__main__":
    unittest.main()
