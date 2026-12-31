import unittest

from audit_abi import records, compare


def dump(offset, size):
    return f"""*** Dumping AST Record Layout
         0 | struct Tag
    {offset}:0-7 |   unsigned char count
           | [sizeof={size}, align=4]
*** Dumping IRgen Record Layout
Record: ignored
"""


class Layouts(unittest.TestCase):
    def test_bit_offset_even_when_size_matches(self):
        a, b = records(dump(4, 8)), records(dump(3, 8))
        self.assertEqual(list(compare(a, b))[0][:3], ("struct Tag", "changed", True))

    def test_duplicate_names_and_missing(self):
        a = records(dump(4, 8) + dump(3, 4))
        b = records(dump(4, 8))
        self.assertEqual([row[1] for row in compare(a, b)], ["same", "missing"])

    def test_truncated(self):
        with self.assertRaises(ValueError):
            records(dump(4, 8).split("[sizeof")[0])
