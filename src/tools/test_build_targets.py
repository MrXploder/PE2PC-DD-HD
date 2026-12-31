import unittest
from unittest.mock import patch

import build


class Targets(unittest.TestCase):
    def invoke(self, system, machine, *args):
        with patch.object(build.platform, "system", return_value=system), \
             patch.object(build.platform, "machine", return_value=machine), \
             patch.dict(build.os.environ), patch.object(build.sys, "argv", ["build.py", *args]), \
             patch.object(build, "step") as step, patch.object(build, "install") as install:
            build.main()
            return step.call_args_list, install.call_args

    def test_reference(self):
        calls, install = self.invoke("Linux", "x86_64", "--install")
        self.assertEqual(calls[1].args[1][-1], build.I686)
        self.assertEqual(calls[2].args[1], ["cargo", "build", "--release"])
        self.assertEqual(install.args[0], build.ROOT / "target" / build.I686 / "release" / "pe2.exe")

    def test_mac_rejects_reference_and_install(self):
        for args in (("--target", build.I686), ("--toolchain-check", "--install"), ("--install",)):
            with self.subTest(args=args), patch("sys.stderr"), self.assertRaises(SystemExit) as error:
                self.invoke("Darwin", "arm64", *args)
            self.assertEqual(error.exception.code, 2)

    def test_pilot_is_isolated(self):
        for system, machine, args in (("Linux", "x86_64", ()), ("Darwin", "arm64", ("--install",)),
                                      ("Darwin", "arm64", ("--toolchain-check",))):
            with self.subTest(system=system, args=args), patch("sys.stderr"), self.assertRaises(SystemExit) as error:
                self.invoke(system, machine, "--pilot", *args)
            self.assertEqual(error.exception.code, 2)
