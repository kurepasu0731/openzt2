"""Regression-runner contract tests, without a Rust toolchain."""
import unittest
from pathlib import Path
from unittest.mock import patch
import classic_regressions as runner


class RegressionRunnerTests(unittest.TestCase):
    def test_requires_at_least_one_passing_test(self):
        self.assertEqual(runner.test_pass_count(
            "test result: ok. 47 passed; 0 failed; 0 ignored;"), 47)
        for output in ("test result: ok. 0 passed; 0 failed;",
                       "test result: FAILED. 1 passed; 1 failed;",
                       "no result"):
            with self.subTest(output=output), self.assertRaises(RuntimeError):
                runner.test_pass_count(output)

    def test_collects_only_selected_unit_test_harnesses(self):
        selected = {"package-a": "a"}
        binaries, paths = {}, set()
        event = {"reason": "compiler-artifact", "package_id": "package-a",
                 "profile": {"test": True}, "target": {"kind": ["lib"]},
                 "executable": "target/a.exe"}
        runner.collect_artifact(dict(event, package_id="other"), selected, binaries, paths)
        runner.collect_artifact(dict(event, profile={"test": False}), selected, binaries, paths)
        runner.collect_artifact(dict(event, target={"kind": ["bin"]}), selected, binaries, paths)
        self.assertEqual(binaries, {})
        runner.collect_artifact(event, selected, binaries, paths)
        self.assertEqual(binaries, {"a": Path("target/a.exe")})
        with self.assertRaises(RuntimeError):
            runner.collect_artifact(dict(event, executable="target/b.exe"), selected, binaries, paths)

    def test_preserves_all_existing_filter_groups(self):
        self.assertGreaterEqual(sum(map(len, runner.FILTERS.values())), 32)
        self.assertEqual(len(runner.FILTERS), 8)
        self.assertIn("openzt2_zoo_staff", runner.COMPILE_ONLY)


if __name__ == "__main__":
    unittest.main()
