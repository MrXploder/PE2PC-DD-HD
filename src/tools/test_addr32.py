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

CALLS_UNIT = """typedef struct Node {
    int (*cb)(int);
    char *name;
    struct Node *next;
} Node;

typedef int (*Fn)(int);

static int twice(int x) { return x * 2; }
int plus(int x) { return x + 1; }

Fn gTable[2] = { twice, plus };
int (*gHook)(int) = plus;
Node *gHead;
static int counter = 7;

int run(Node *n)
{
    static int calls;
    Fn local = twice;
    n->cb = plus;
    n->next = gHead;
    gHead = n;
    calls++;
    counter += local(3);
    counter += n->cb(10);
    counter += gTable[1](1);
    counter += (*gHook)(0);
    return counter + calls;
}
"""

CALLS_SYMBOLS = (
    "twice\t80010000\tfl\tbuild/USA/src/unit.i\n"
    "plus\t80010010\tf\t\n"
    "gTable\t80002020\t\t\n"
    "gHook\t80002028\t\t\n"
    "gHead\t80002004\t\t\n"
    "counter\t80002000\tl\tbuild/USA/src/unit.i\n"
    "calls\t80002010\tl\tbuild/USA/src/unit.i\n"
)

CALLS_MAIN = """#include <mach/mach.h>
#include <mach/mach_vm.h>
#include <pc/memory.h>

kern_return_t reserve_window(mach_vm_address_t *base);
kern_return_t map_window(mach_vm_address_t base);
int run(void *n);

static int twice(int x) { return x * 2; }
static int plus_one(int x) { return x + 1; }

static void put(uint32_t address, uint32_t value) { *(uint32_t *)pc_ptr(address) = value; }

static int word(uint32_t address, uint32_t expected)
{
    return *(uint32_t *)pc_ptr(address) == expected ? 0 : 1;
}

int main(void)
{
    mach_vm_address_t base = 0;
    if (reserve_window(&base) || map_window(base) || !pc_bind_window(base))
        return 100;
    const PcThunk functions[] = {{0x80010000, (PcNative)twice, "i32_i32"},
                                 {0x80010010, (PcNative)plus_one, "i32_i32"}};
    PcImageThunks image = {"main", functions, 2, 0x80010000, 32};
    if (pc_install_image_thunks(&image) != 2)
        return 101;
    put(0x80002000, 7);
    put(0x80002020, 0x80010000u);
    put(0x80002024, 0x80010010u);
    put(0x80002028, 0x80010010u);
    int bad = run(pc_ptr(0x80001000)) != 28;
    bad += word(0x80002000, 27) + word(0x80002004, 0x80001000) + word(0x80002010, 1);
    bad += word(0x80001000, 0x80010010u) + word(0x80001008, 0);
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
                f"-I{generated}", f"-I{build_game.ROOT / 'port' / 'include'}", "-include", "pc/memory.h",
                "-include", str(generated / "pc_calls.h")]

    def run_tool(self, root: Path, out: Path, source: str, symbols: Path | None = None, defines=(), signatures=False, port: Path | None = None):
        return subprocess.run(
            [self.binary, "--root", root, "--out", out, "--image", "main", "--object", Path(source).stem,
             *(["--symbols", symbols] if symbols else []), *(["--signatures"] if signatures else []),
             *(["--port-symbols", port] if port else []), "--", "--target=i686-pc-windows-msvc",
             f"-resource-dir={self.resource_dir}", "-w", "-Wno-error=implicit-function-declaration", *defines,
             source],
            cwd=root, capture_output=True, text=True)

    def test_array_bounds_and_pointer_initializers(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            (root / "unit.c").write_text(
                '#define ARRAY_SIZE(a) ((int)(sizeof(a) / sizeof((a)[0])))\n'
                'char gHead[4];\n'
                'int count(void) { char *items[2] = {gHead, gHead}; return ARRAY_SIZE(items); }\n')
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "unit.c", symbols)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            generated = (out / "unit.c").read_text()
            self.assertIn("return 2;", generated)
            self.assertEqual(generated.count("0x80002004u"), 2)

    def test_removed_initializer_does_not_constrain_live_macro(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            (root / "unit.c").write_text(
                "#define ARRAY_SIZE(a) ((int)(sizeof(a) / sizeof((a)[0])))\n"
                "#define CHECK(e) typedef char check[(e) ? 1 : -1]\n"
                "char *items[3];\n"
                "static int counter = ARRAY_SIZE(items);\n"
                "CHECK(ARRAY_SIZE(items) == 3);\n"
                "int read_count(void) { return counter; }\n")
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "unit.c", symbols)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            text = (out / "unit.c").read_text()
            self.assertNotIn("counter = ARRAY_SIZE", text)
            self.assertIn("0x80002000u", text)
            check = subprocess.run([*self.compile_args(out), "-fsyntax-only", out / "unit.c"],
                                   env=self.env, capture_output=True, text=True)
            self.assertEqual(check.returncode, 0, check.stderr)

    def test_port_symbols_get_fixed_addresses(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            port = Path(tmp) / "reserved.tsv"
            port.write_text("fn\t80800000\tfl\tbuild/USA/src/unit.i\tmain\n"
                            "desc\t80810000\tl\tbuild/USA/src/unit.i\tmain\n"
                            "text\t80810010\tl\tbuild/USA/src/unit.i\tmain\n"
                            "portCount\t80810020\tl\tbuild/USA/src/unit.i\tmain\n")
            (root / "unit.c").write_text(
                "struct S { int (*call)(int); char *name; };\n"
                "static int fn(int v) { return v + 1; }\n"
                "static struct S desc = { fn, 0 };\n"
                'static char text[] = "Yes";\n'
                "static int portCount;\n"
                "void setup(struct S *s) { s->name = text; portCount = 2; }\n")
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "unit.c", symbols, signatures=True, port=port)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            generated = (out / "unit.c").read_text()
            self.assertIn("0x80800000u", generated)
            self.assertIn("0x80810010u", generated)
            self.assertIn("pc_port_init_80810000", generated)
            self.assertIn("pc_port_init_80810010", generated)
            self.assertIn("extern", generated)
            self.assertEqual((out / "signatures.tsv").read_text(), f"fn\t{0x80800000}\ti32_i32\n")
            self.assertEqual((out / "port_data.tsv").read_text(),
                             f"desc\t{0x80810000}\t8\nportCount\t{0x80810020}\t4\ntext\t{0x80810010}\t4\n")
            check = subprocess.run([*self.compile_args(out), "-fsyntax-only", out / "unit.c"],
                                   env=self.env, capture_output=True, text=True)
            self.assertEqual(check.returncode, 0, check.stderr)

    def test_signature_inventory(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            (root / "unit.c").write_text("static int twice(char *p, unsigned short k) { return *p + k; }\n")
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "unit.c", symbols, signatures=True)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertEqual((out / "signatures.tsv").read_text(), f"twice\t{0x80010000}\ti32_p_u16\n")

    def test_signature_transparent_word_parameter_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            for name, attr, definition, expected in [
                ("signed", "int", "int twice(Word w) { return w.bits; }", "i32_i32"),
                ("unsigned", "unsigned", "int twice(Word w) { return w.bits; }", "i32_u32"),
                ("ordinary", "", "int twice(Word w) { return w.bits; }", ""),
                ("result", "int", "Word twice(Word w) { return w; }", ""),
            ]:
                annotation = " __attribute__((transparent_union))" if attr else ""
                (root / "unit.c").write_text(
                    f"typedef union {{ {attr or 'int'} bits; void *pointer; }} Word{annotation};\n"
                    f"static {definition}\n")
                out = Path(tmp) / name
                proc = self.run_tool(root, out, "unit.c", symbols, signatures=True)
                self.assertEqual(proc.returncode, 0, proc.stderr)
                self.assertEqual((out / "signatures.tsv").read_text(), f"twice\t{0x80010000}\t{expected}\n")

    def test_named_alias_and_inline_record_keep_storage_layout(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text("tableA\t80002000\t\t\ntableB\t80003000\t\t\n"
                               "point\t80004000\tl\tbuild/USA/src/unit.i\n")
            (root / "unit.c").write_text(
                "#if DAY\n#define TABLE tableA\n#else\n#define TABLE tableB\n#endif\n"
                "int TABLE[2] = { 1, 2 };\n"
                "static const struct { short x; short y; } point = { 3, 4 };\n"
                "int read_point(void) { return TABLE[1] + point.y; }\n")
            for day, table, address in [(1, "tableA", "0x80002000u"), (0, "tableB", "0x80003000u")]:
                out = Path(tmp) / table
                define = f"-DDAY={day}"
                proc = self.run_tool(root, out, "unit.c", symbols, defines=(define,))
                self.assertEqual(proc.returncode, 0, proc.stderr)
                text = (out / "unit.c").read_text()
                self.assertIn("extern int " + table, text)
                self.assertIn("static const struct { short x; short y; } point", text)
                self.assertNotIn("{ 3, 4 }", text)
                self.assertIn(address, text)
                self.assertIn("0x80004000u", text)
                check = subprocess.run([*self.compile_args(out), define, "-fsyntax-only", out / "unit.c"],
                                       env=self.env, capture_output=True, text=True)
                self.assertEqual(check.returncode, 0, check.stderr)

    def test_alias_spelling_preserved(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            source = ('#define DEFINE_ALIAS(orig, alias) extern __typeof__(orig) alias; '
                      '__asm__("_" #alias " = _" #orig)\n'
                      'int gHead; DEFINE_ALIAS(gHead, other);\n')
            (root / "unit.c").write_text(source)
            out = Path(tmp) / "out"
            proc = self.run_tool(root, out, "unit.c", symbols)
            self.assertEqual(proc.returncode, 0, proc.stderr)
            self.assertIn("DEFINE_ALIAS(gHead, other)", (out / "unit.c").read_text())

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
            self.assertEqual(set(tree(outs[0])), {"unit.c", "unit.h", "pc_calls.h"})
            self.assertEqual(tree(outs[0])["unit.c"], (root / "unit.c").read_bytes())
            self.assertEqual(tree(outs[0])["unit.h"], (root / "unit.h").read_bytes())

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
        self.check_layout_and_words(UNIT)

    @unittest.skipUnless(platform.system() == "Darwin" and platform.machine() == "arm64", "needs macOS ARM64")
    def test_complete_macro_at_pointer_expression_boundary(self):
        source = "#define STEP 8\n#define NODE(p) ((Node *)(p))\n" + UNIT
        source = source.replace("*pp = (*pp)->next;", "*pp = NODE(*pp)->next;")
        source = source.replace("a->name = (char *)(addr + 8);", "a->name = (char *)a + STEP;")
        self.check_layout_and_words(source)

    def check_layout_and_words(self, source):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "unit.c").write_text(source)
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

    @unittest.skipUnless(platform.system() == "Darwin" and platform.machine() == "arm64", "needs macOS ARM64")
    def test_functions_and_statics_use_psx_addresses(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "unit.c").write_text(CALLS_UNIT)
            symbols = Path(tmp) / "main.tsv"
            symbols.write_text(CALLS_SYMBOLS)
            outs = [Path(tmp) / "a", Path(tmp) / "b"]
            for out in outs:
                proc = self.run_tool(root, out, "unit.c", symbols)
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
            (Path(tmp) / "main.c").write_text(CALLS_MAIN)
            exe = Path(tmp) / "check"
            sources = [Path(tmp) / "main.c", generated / "unit.c", build_game.ROOT / "tools" / "window_macos.c",
                       build_game.ROOT / "port" / "src" / "address.c", build_game.ROOT / "port/src/calls.c"]
            subprocess.run([*self.compile_args(generated), "-O1", *sources, "-o", exe], env=self.env, check=True,
                           capture_output=True, text=True)
            self.assertEqual(subprocess.run([exe]).returncode, 0)

    def test_unsafe_function_and_native_addresses_stop(self):
        cases = {
            "int TASK_MESSAGE_DISPATCH_POINTER(void*, int, const void*, int);\n"
            "int g(void) { int local; return TASK_MESSAGE_DISPATCH_POINTER(0, 0, &local, 0); }\n":
                "stack address in message payload: local",
            "int g(int (*f)())\n{\n    return f(1);\n}\n": "bad.c:3:12: addr32: indirect call without a prototype",
            "struct S { int (*cb)(int); };\nint h(int x) { return x; }\n"
            "void g(struct S *s)\n{\n    s->cb = h;\n}\n": "bad.c:5:13: addr32: function 'h'",
            "struct S { char *p; };\nvoid g(struct S *s)\n{\n    s->p = \"x\";\n}\n":
                "bad.c:4:12: addr32: address of a string literal",
        }
        for source, message in cases.items():
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp) / "src"
                root.mkdir()
                (root / "bad.c").write_text(source)
                symbols = Path(tmp) / "main.tsv"
                symbols.write_text("")
                out = Path(tmp) / "out"
                proc = self.run_tool(root, out, "bad.c", symbols)
                self.assertEqual(proc.returncode, 1)
                self.assertIn(message, proc.stderr)
                self.assertFalse(out.exists() and any(out.rglob("*")))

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

    def test_manual_fix_under_pc_port_keeps_psx_branch(self):
        original = ("struct S { char *p; int i; };\n#define SET(f, v) ((f) = (v))\n"
                    "void g(struct S *s, char *q, int n)\n{\n    SET(s->p, q);\n    SET(s->i, n);\n}\n")
        fixed = original.replace("    SET(s->p, q);\n",
                                 "#ifdef PC_PORT\n    s->p = q;\n#else\n    SET(s->p, q);\n#endif\n")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "src"
            root.mkdir()
            (root / "original.c").write_text(original)
            (root / "fixed.c").write_text(fixed)
            proc = self.run_tool(root, Path(tmp) / "out", "fixed.c", defines=("-DPC_PORT",))
            self.assertEqual(proc.returncode, 0, proc.stderr)
            psx = [subprocess.run(["clang", "--target=i686-pc-windows-msvc", "-E", "-P", root / name],
                                  capture_output=True, text=True, env=self.env, check=True).stdout
                   for name in ("original.c", "fixed.c")]
            self.assertEqual(psx[0], psx[1])


if __name__ == "__main__":
    unittest.main()
