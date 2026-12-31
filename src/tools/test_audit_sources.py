import csv
import tempfile
import unittest
from pathlib import Path

from audit_sources import audit, findings


class SourceAudit(unittest.TestCase):
    def test_c_locations_and_categories(self):
        code = """/* sizeof
        int *ignored; */
        #pragma pack(1)
        unsigned flag : 2;
        extern void (*run)(long);
        memcpy(dst, src, sizeof(*src));
        __asm__("long");
        """
        rows = list(findings(Path("test.h"), code))
        self.assertEqual({key for _, _, key in rows}, {
            "packed", "sign", "bitfield", "ffi", "function", "width", "pointer", "memory", "assembly",
        })
        self.assertIn((5, 22, "pointer"), rows)
        self.assertFalse(any(line < 3 for line, _, _ in rows))

    def test_rust_lifetimes_and_literals(self):
        code = """fn test<'a, 'b>(a: &'a u8, b: &'b u8) {
            let text = r#"unsafe extern "C""#;
            unsafe { std::ptr::read_unaligned(a as *const u8) };
        }
        unsafe extern "C" fn pc_demo(p: *mut u8) -> usize { 0 }
        """
        rows = list(findings(Path("test.rs"), code))
        self.assertFalse(any(line == 2 for line, _, _ in rows))
        self.assertIn((3, 13, "unsafe"), rows)
        self.assertIn((5, 16, "ffi"), rows)
        self.assertIn((5, 53, "width"), rows)

    def test_shared_source_and_empty_header(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "snapshot").mkdir()
            (root / "snapshot/units.json").write_text('[{"source":"a.c"},{"source":"a.c"}]')
            (root / "decomp").mkdir()
            (root / "decomp/a.c").write_bytes(b"/*\x95*/ int *p;")
            (root / "port").mkdir()
            (root / "port/empty.h").touch()
            audit(root, root)
            with (root / "sources-files.tsv").open() as stream:
                rows = list(csv.DictReader(stream, delimiter="\t"))
            self.assertEqual([(r["units"], r["findings"]) for r in rows], [("2", "1"), ("0", "0")])
