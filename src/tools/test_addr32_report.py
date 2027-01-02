import unittest
from collections import defaultdict
from pathlib import Path
from unittest.mock import patch
from subprocess import CompletedProcess

import pclink
from addr32_report import inventory, validate_tables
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


class NativeTables(unittest.TestCase):
    def setUp(self):
        self.address = 0x8017D5D0
        self.rows = [
            dict(image=image, object=obj, compiled=True, missing_static=[], layout_errors=[],
                 static_functions=["callback"] if signature else [], port_data=[],
                 functions=[dict(name="callback", address=self.address, signature=signature)] if signature else [])
            for image, obj, signature in (
                ("main", "empty", None), ("main", "first", "i32_p"), ("other", "first", "v_u32"),
                ("data", "empty", None))
        ]
        self.reserved = []
        self.pairs = [({"object": row["object"]}, row["image"]) for row in self.rows]
        self.snapshot = {
            image: (self.address, 0x40, 0x20, 0, 0, pclink.thunks_digest(addresses), 0, 0, 0)
            for image, addresses in (("main", [self.address]), ("other", [self.address]), ("data", []))
        }
        self.enterContext(patch("pclink.snapshot_fingerprints", return_value=self.snapshot))

    def check_failure(self, image, reason):
        results, signatures, port, defects = validate_tables(self.rows, self.pairs, self.reserved)
        self.assertEqual(results, [])
        self.assertEqual(port, {"thunks": [], "data": []})
        self.assertEqual(signatures, {})
        self.assertIn(reason, "\n".join(defects[image]))

    def test_same_address_in_distinct_images_and_empty_table(self):
        results, signatures, port, defects = validate_tables(self.rows, self.pairs, self.reserved)
        self.assertEqual(defects, {})
        self.assertEqual(port, {"thunks": [], "data": []})
        self.assertEqual(signatures, {("main", self.address): "i32_p", ("other", self.address): "v_u32"})
        self.assertEqual(pclink.image_thunks(results), {
            "main": [(self.address, "pcfn_main_8017D5D0_callback")],
            "other": [(self.address, "pcfn_other_8017D5D0_callback")],
            "data": [],
        })

    def test_missing_pair_even_when_addresses_match(self):
        self.rows.pop(0)
        self.check_failure("main", "empty: missing pair")

    def test_expected_pairs_must_cover_snapshot(self):
        self.rows.pop()
        self.pairs.pop()
        self.check_failure("data", "image missing from expected pairs")
        del self.snapshot["other"]
        self.check_failure("other", "missing snapshot fingerprint")

    def test_duplicate_and_unexpected_pairs(self):
        self.rows.append(self.rows[0])
        self.check_failure("main", "duplicate pair")
        self.rows.pop()
        self.pairs.append(self.pairs[0])
        self.check_failure("main", "duplicate expected pair")
        self.pairs.pop()
        self.rows.append(dict(self.rows[0], object="extra"))
        self.check_failure("main", "unexpected pair")

    def test_incomplete_or_unchecked_build(self):
        row = self.rows[0]
        for key, value, reason in (
            ("compiled", False, "compilation incomplete"),
            ("generation_error", "failed", "compilation incomplete"),
            ("compile_error", "failed", "compilation incomplete"),
            ("layout_errors", None, "unchecked layout"),
            ("layout_errors", ["offset changed"], "layout mismatch"),
            ("missing_static", None, "unchecked statics"),
            ("missing_static", ["missing"], "missing or unchecked statics"),
            ("static_functions", ["missing"], "missing static entry"),
        ):
            with self.subTest(key=key, value=value), patch.dict(row, {key: value}):
                self.check_failure("main", reason)

    def test_duplicate_address_before_deduplication(self):
        self.rows[0]["functions"].append(self.rows[1]["functions"][0])
        self.check_failure("main", "duplicate address 0x8017D5D0")

    def test_address_alignment_range_and_fingerprint(self):
        function = self.rows[1]["functions"][0]
        for offset in (-4, 1, 0x40):
            with self.subTest(offset=offset):
                function["address"] = self.address + offset
                self.check_failure("main", "invalid address")
        function["address"] = self.address + 4
        self.check_failure("main", "fingerprint mismatch")

    def test_signature_must_match_addr32_types(self):
        function = self.rows[1]["functions"][0]
        for signature in (None, "", "p_v", "i32__p", "i32_i24", "v_float", "v_p\n", "i32_"):
            with self.subTest(signature=signature):
                function["signature"] = signature
                self.check_failure("main", "invalid signature")
        function["signature"] = "v_u8_i16_u32_i64_f_d_p"
        self.assertEqual(validate_tables(self.rows, self.pairs, self.reserved)[3], {})

    def add_port(self):
        self.reserved = [
            dict(name="hook", address=0x80800000, function=True, local=False, object="first", image="main"),
            dict(name="table", address=0x80810000, function=False, local=False, object="first", image="main"),
        ]
        self.rows[1]["functions"].append(dict(name="hook", address=0x80800000, signature="v_p"))
        self.rows[1]["port_data"].append(dict(name="table", address=0x80810000, size=6))

    def test_port_entries_keep_image_fingerprint(self):
        self.add_port()
        results, signatures, port, defects = validate_tables(self.rows, self.pairs, self.reserved)
        self.assertEqual(defects, {})
        self.assertEqual(port, {"thunks": [(0x80800000, "pcfn_main_80800000_hook", "v_p")],
                                "data": [(0x80810000, 6)]})
        self.assertNotIn(0x80800000, [a for r in results for a, _ in r.thunks])
        self.assertNotIn(("main", 0x80800000), signatures)

    def test_port_function_must_be_reserved_and_defined(self):
        self.add_port()
        self.reserved.pop(0)
        self.check_failure("main", "port function hook")
        self.reserved.insert(0, dict(name="hook", address=0x80800000, function=True, local=False,
                                     object="first", image="main"))
        self.rows[1]["functions"].pop()
        self.check_failure("main", "defined 0 times")

    def test_port_data_overlap(self):
        self.add_port()
        self.reserved.append(dict(name="next", address=0x80810004, function=False, local=False,
                                  object="first", image="main"))
        self.rows[1]["port_data"].append(dict(name="next", address=0x80810004, size=4))
        self.check_failure("main", "overlaps")
