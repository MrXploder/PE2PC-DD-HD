import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import pclink


class SymbolNames(unittest.TestCase):
    def test_target_prefixes(self):
        names = [pclink.psx_sym(0x80010000), pclink.pcjmp_sym(0x80010000),
                 pclink.native_fn("main", 0x80010000, "_entry"), pclink.runtime_fn("call"), "_local"]
        self.assertEqual(names, ["psx_80010000", "pcjmp_80010000", "pcfn_main_80010000__entry",
                                 "pcrt_call", "_local"])
        for target, prefix in (("i686-pc-windows-msvc", "_"), ("aarch64-apple-darwin", "_"),
                               ("x86_64-unknown-linux-gnu", ""), ("x86_64-pc-windows-msvc", "")):
            for name in names:
                sym = pclink.object_symbol(name, target)
                self.assertEqual(sym, prefix + name)
                self.assertEqual(pclink.c_name(sym, target), name)


class ImageTables(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.output = self.root / "link"
        self.enterContext(patch.dict(os.environ, PE2_SNAPSHOT="1"))
        self.enterContext(patch.object(pclink, "SNAPSHOT", self.root))
        symbols = self.root / "symbols"
        symbols.mkdir()
        (symbols / "main.tsv").write_text(
            "main\t80010000\tft\t\n"
            "twice\t80010010\tflt\tbuild/USA/src/unit.i\n"
            "GEnv\t80010020\t\t\n"
            "main_BSS_START\t80010030\ta\t\n"
            "main_BSS_END\t80010040\ta\t\n"
            "main_VRAM_END\t80010040\ta\t\n"
            "external\t80010028\ta\t\n")
        (self.root / "undefined_funcs_auto.main.txt").write_text("external = 0x80010028;\n")
        self.units = [{"object": "unit", "overlays": ["main"]}]
        self.results = [pclink.Result("main", "unit", thunks=[
            (0x80010010, "pcfn_main_80010010_twice"), (0x80010000, "pcfn_main_80010000_main")])]
        self.signatures = {("main", 0x80010000): "i32", ("main", 0x80010010): "i32_i32"}
        self.address = 0x8017D5D0
        for image, signature in (("first", "v_p"), ("second", "i32_u32")):
            (symbols / f"{image}.tsv").write_text("callback\t8017D5D0\tft\t\n")
            self.units.append({"object": image, "overlays": [image]})
            fn = pclink.native_fn(image, self.address, "callback")
            self.results.append(pclink.Result(image, image, thunks=[(self.address, fn)]))
            self.signatures[image, self.address] = signature
        rows = []
        for image, thunks in pclink.image_thunks(self.results).items():
            load = 0x80010000 if image == "main" else self.address
            digest = pclink.thunks_digest([addr for addr, _ in thunks])
            text = "0\t0000000000000000\t0000000000000000" if image == "main" else (
                "4\t0000000000000003\t0000000000000004")
            rows.append(f"{image}\t{load:08X}\t40\t20\t0000000000000001\t0000000000000002\t{digest}\t{text}\n")
        (self.root / "images.tsv").write_text("".join(rows))
        self.catalog = pclink.ImageCatalog(self.units)

    def write(self, port=None):
        pclink.write_image_tables(self.results, self.catalog, self.output, signatures=self.signatures,
                                  port={"thunks": [], "data": []} if port is None else port)
        return (self.output / "thunks.c").read_text()

    def test_native_tables(self):
        self.results.append(self.results[0])
        source = self.write()
        self.assertIn('{0x8017D5D0u, pcfn_first_8017D5D0_callback, "v_p"}', source)
        self.assertIn('{0x8017D5D0u, pcfn_second_8017D5D0_callback, "i32_u32"}', source)
        self.assertEqual(source.count("extern void pcfn_main_80010010_twice"), 1)
        self.assertLess(source.index("pcfn_main_80010000_main"), source.index("pcfn_main_80010010_twice"))
        self.assertEqual((self.output / "images.tsv").read_bytes(), (self.root / "images.tsv").read_bytes())
        self.assertFalse((self.output / "pcrt_stubs.c").exists())
        self.assertFalse((self.output / "psx_abs.s").exists())
        self.results.reverse()
        self.assertEqual(self.write(), source)

    def test_port_tables(self):
        self.assertIn("const PcPort pc_port = {0, 0, 0, 0};", self.write())
        source = self.write({"thunks": [(0x80800000, "pcfn_main_80800000_fn", "v_p")],
                             "data": [(0x80810000, 6), (0x80810008, 4)]})
        self.assertIn("extern void pcfn_main_80800000_fn(void);", source)
        self.assertIn('{0x80800000u, pcfn_main_80800000_fn, "v_p"}', source)
        self.assertIn("{0x80810008u, pc_port_init_80810008, 4u}", source)
        self.assertIn("const PcPort pc_port = {port_thunks, 1, port_data, 2};", source)

    def test_port_only_with_signatures(self):
        with self.assertRaisesRegex(ValueError, "port tables"):
            pclink.write_image_tables(self.results, self.catalog, self.output, signatures=None,
                                      port={"thunks": [], "data": []})
        pclink.write_image_tables(self.results, self.catalog, self.output, signatures=None)
        self.assertNotIn("port", (self.output / "thunks.c").read_text())

    def test_missing_signature_and_duplicate_address(self):
        self.signatures.pop(("first", self.address))
        with self.assertRaisesRegex(ValueError, "first: missing or invalid signature"):
            self.write()
        self.signatures["first", self.address] = "v_p"
        self.results[1].thunks.append((self.address, "other"))
        with self.assertRaisesRegex(ValueError, "first: multiple bodies"):
            self.write()
        self.assertFalse(self.output.exists())

    def test_partial_image(self):
        self.results[0].thunks.pop(0)
        row = pclink.fingerprint_inventory(self.results)["main"]
        self.assertEqual(row["count"], 1)
        self.assertNotEqual(row["digest"], row["expected"])
        with self.assertRaisesRegex(SystemExit, "snapshot/ does not fit image main"):
            self.write()
        self.assertFalse(self.output.exists())

    @unittest.skipUnless(shutil.which("clang"), "clang unavailable")
    def test_i686_rewrite(self):
        obj = self.root / "obj"
        obj.mkdir()
        self.enterContext(patch.object(pclink, "OBJ_DIR", obj))
        self.enterContext(patch.object(pclink, "LINK_DIR", self.output))
        source = """
        extern int external(int);
        static int twice(int x) { return 2*x; }
        int (*table[])(int) = {twice};
        int main(void) { return external(table[0](1)); }
        """
        subprocess.run(["clang", "--target=i686-pc-windows-msvc", "-ffreestanding", "-c", "-x", "c", "-",
                        "-o", obj / "unit.o"], input=source, text=True, check=True)
        linker = pclink.Linker(self.units[:1])
        result = linker.rewrite(self.units[0], "main")
        self.assertIn((0x80010010, "pcfn_main_80010010_twice"), result.thunks)
        rewritten = pclink.read_coff(self.output / "obj/main/unit.obj")
        names = {s.name for s in rewritten.syms}
        self.assertTrue({"_pcfn_main_80010010_twice", "_pcfn_main_80010000_main",
                         "_psx_80010010", "_pcrt_external"} <= names)
        pclink.write_outputs([result], linker)
        self.assertIn("extern void pcfn_main_80010010_twice(void);", (self.output / "thunks.c").read_text())
        self.assertIn("/alternatename:_pcrt_external=_pcrt_stub_external",
                      (self.output / "pcrt_stubs.c").read_text())
        self.assertIn(".set _psx_80010010, 0x80010010", (self.output / "psx_abs.s").read_text())
