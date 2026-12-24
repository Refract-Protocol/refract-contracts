#!/usr/bin/env python3
"""Tests for audit.py clean-run summary (#648)."""

import contextlib
import io
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

TESTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(TESTS_DIR))
sys.path.insert(0, str(TESTS_DIR.parent))
import _tomllib_shim  # noqa: F401,E402
import audit  # noqa: E402


def report(*, vulnerable=False):
    return {
        "vulnerabilities": {
            "list": [
                {
                    "advisory": {"id": "RUSTSEC-0000-0001", "title": "bad crate"},
                    "package": {"name": "bad", "version": "1.0.0"},
                }
            ]
            if vulnerable
            else []
        },
        "warnings": {},
        "database": {
            "source": "https://example.test/advisory-db",
            "last-updated": "2026-01-02",
        },
        "lockfile": {"dependency-count": 42},
    }


class AuditSummaryTest(unittest.TestCase):
    def run_main(self, data):
        out = io.StringIO()
        with mock.patch.object(audit, "load_policy", return_value=({}, [])), mock.patch.object(
            audit, "validate_deny_policy", return_value=([], None)
        ), mock.patch.object(audit, "classify", return_value=lambda _n, _v: "runtime"), mock.patch.object(
            audit, "cargo_audit", return_value=(data, 0)
        ), mock.patch.object(audit, "write_summary"), contextlib.redirect_stdout(out):
            rc = audit.main()
        return rc, out.getvalue()

    def test_clean_run_prints_audit_ok_summary(self):
        rc, stdout = self.run_main(report())
        self.assertEqual(rc, 0)
        self.assertIn(
            "AUDIT OK: checked 42 packages using advisory database "
            "https://example.test/advisory-db (updated 2026-01-02)",
            stdout,
        )

    def test_failing_run_does_not_print_audit_ok(self):
        rc, stdout = self.run_main(report(vulnerable=True))
        self.assertEqual(rc, 1)
        self.assertNotIn("AUDIT OK", stdout)

    def run_main_with_exit_status(self, data, audit_exit_status=0, deny_exit_status=None):
        out = io.StringIO()
        with mock.patch.object(audit, "load_policy", return_value=({}, [])), mock.patch.object(
            audit, "validate_deny_policy", return_value=([], deny_exit_status)
        ), mock.patch.object(audit, "classify", return_value=lambda _n, _v: "runtime"), mock.patch.object(
            audit, "cargo_audit", return_value=(data, audit_exit_status)
        ), contextlib.redirect_stdout(out):
            rc = audit.main()
        return rc, out.getvalue()

    def test_check_exit_status_in_summary(self):
        rc, stdout = self.run_main_with_exit_status(report(), audit_exit_status=0, deny_exit_status=0)
        self.assertEqual(rc, 0)
        # Check statuses table must appear in the written summary (write_summary is not mocked here).
        self.assertIn("Check exit statuses", stdout)
        self.assertIn("cargo audit", stdout)
        self.assertIn("cargo deny", stdout)

    def test_nonzero_audit_exit_no_findings_is_reported_as_error(self):
        # cargo audit exits non-zero (e.g. a crash) with an empty findings
        # list: this should fail the run, not be silently swallowed.
        rc, _stdout = self.run_main_with_exit_status(report(), audit_exit_status=1)
        self.assertEqual(rc, 1)

    def test_zero_audit_exit_with_findings_is_normal_fail(self):
        # Findings cause a non-zero exit regardless of audit exit code.
        rc, stdout = self.run_main_with_exit_status(report(vulnerable=True), audit_exit_status=1)
        self.assertEqual(rc, 1)
        self.assertNotIn("AUDIT OK", stdout)


class AuditTimingSummaryTest(unittest.TestCase):
    """#745: each check's wall-clock duration is reported, slowest first."""

    CHECKS = ("load_policy", "validate_deny_policy", "classify", "cargo_audit")

    def run_main(self, data):
        out = io.StringIO()
        with mock.patch.object(audit, "load_policy", return_value=({}, [])), mock.patch.object(
            audit, "validate_deny_policy", return_value=[]
        ), mock.patch.object(audit, "classify", return_value=lambda _n, _v: "runtime"), mock.patch.object(
            audit, "cargo_audit", return_value=data
        ), mock.patch.object(audit, "write_summary"), contextlib.redirect_stdout(out):
            rc = audit.main()
        return rc, out.getvalue()

    def test_timing_summary_has_one_line_per_check(self):
        rc, stdout = self.run_main(report())
        self.assertEqual(rc, 0)
        self.assertIn("### Check timings", stdout)
        for name in self.CHECKS:
            self.assertRegex(stdout, rf"{name}: \d+\.\d{{3}}s")

    def test_timing_summary_is_sorted_slowest_first(self):
        # Make validate_deny_policy visibly slower than the rest by sleeping
        # inside it, so the sort order is unambiguous without mocking the
        # clock itself (which perf_counter-based code shouldn't need to).
        def slow_validate_deny_policy():
            time.sleep(0.05)
            return []

        out = io.StringIO()
        with mock.patch.object(audit, "load_policy", return_value=({}, [])), mock.patch.object(
            audit, "validate_deny_policy", side_effect=slow_validate_deny_policy
        ), mock.patch.object(audit, "classify", return_value=lambda _n, _v: "runtime"), mock.patch.object(
            audit, "cargo_audit", return_value=report()
        ), mock.patch.object(audit, "write_summary"), contextlib.redirect_stdout(out):
            rc = audit.main()
        self.assertEqual(rc, 0)
        stdout = out.getvalue()
        summary = stdout[stdout.index("### Check timings"):]
        self.assertLess(
            summary.index("validate_deny_policy"),
            summary.index("load_policy"),
            "the slower check must be listed before the faster ones",
        )


if __name__ == "__main__":
    unittest.main()
