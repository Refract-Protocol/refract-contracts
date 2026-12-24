#!/usr/bin/env python3
"""Tests for ttl_keeper.py bump reporting (#646)."""

import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

TESTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(TESTS_DIR))
sys.path.insert(0, str(TESTS_DIR.parent))
import _tomllib_shim  # noqa: F401,E402
import ttl_keeper as tk  # noqa: E402


CONFIG = {
    "keeper": {
        "rpc_url": "http://rpc",
        "stellar_cli": "stellar",
        "source_account": "deployer",
        "network": "testnet",
        "threshold": 100,
        "extend_to": 200,
    },
    "contracts": [
        {
            "name": "pool",
            "id": "CPOOL",
            "ttl_keys": ["key"],
            "bump_command": ["{stellar_cli}", "contract", "extend", "{contract_id}"],
        }
    ],
}


class TtlKeeperReportingTest(unittest.TestCase):
    def setUp(self):
        self.config_file = tempfile.NamedTemporaryFile(
            mode="w", suffix=".toml", delete=False
        )
        self.config_file.write("placeholder")
        self.config_file.close()

    def tearDown(self):
        os.unlink(self.config_file.name)

    def run_main(self, action="bump", dry_run=False, proc=None, run_mock=None):
        out, err = io.StringIO(), io.StringIO()
        argv = [action, "--config", self.config_file.name]
        if dry_run:
            argv.append("--dry-run")
        with mock.patch.object(tk.tomllib, "load", return_value=CONFIG), mock.patch.object(
            tk,
            "query_contract_ttl",
            return_value={
                "contract": "pool",
                "configured": True,
                "ledger": 1,
                "remaining_ttl": 5,
                "entries": [5],
            },
        ), mock.patch.object(
            tk.subprocess,
            "run",
            side_effect=run_mock or mock.Mock(return_value=proc),
        ), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = tk.main(argv)
        return rc, out.getvalue(), err.getvalue()

    def test_successful_bump_logs_key_hash_and_status(self):
        proc = subprocess.CompletedProcess(
            [], 0, stdout=json.dumps({"tx_hash": "abc123", "status": "success"}), stderr=""
        )
        rc, out, err = self.run_main(proc=proc)
        self.assertEqual(rc, 0)
        self.assertIn("level=info key=pool tx_hash=abc123 status=success", err)
        report = json.loads(out)
        self.assertEqual(report["results"][0]["action"], "bumped")
        self.assertEqual(report["results"][0]["status"], "success")

    def test_failed_bump_logs_reason_and_exits_failed(self):
        proc = subprocess.CompletedProcess(
            [],
            0,
            stdout=json.dumps(
                {"tx_hash": "deadbeef", "status": "error", "reason": "fee too low"}
            ),
            stderr="",
        )
        rc, out, err = self.run_main(proc=proc)
        self.assertEqual(rc, 1)
        self.assertIn("level=error key=pool", err)
        self.assertIn("status=failure", err)
        self.assertIn('reason="fee too low"', err)
        report = json.loads(out)
        self.assertEqual(report["results"][0]["action"], "failed")

    def test_nonzero_exit_is_a_failure_even_with_a_hash(self):
        proc = subprocess.CompletedProcess(
            [], 1, stdout='{"tx_hash": "hashvalue"}', stderr="bump rejected"
        )
        rc, _, err = self.run_main(proc=proc)
        self.assertEqual(rc, 1)
        self.assertIn("status=failure", err)
        self.assertIn("bump rejected", err)

    def test_dry_run_logs_status_without_invoking_cli(self):
        run_mock = mock.Mock(side_effect=AssertionError("CLI must not run"))
        rc, out, err = self.run_main(dry_run=True, run_mock=run_mock)
        self.assertEqual(rc, 0)
        self.assertIn("status=dry_run", err)
        self.assertEqual(json.loads(out)["results"][0]["action"], "dry_run_bump")

    def _run_zero_scanned(self, action="bump"):
        """Run with a config where no contracts have id/ttl_keys set."""
        zero_config = {
            "keeper": CONFIG["keeper"],
            "contracts": [
                {"name": "unset", "id": "", "ttl_keys": [], "bump_command": []},
            ],
        }
        out, err = io.StringIO(), io.StringIO()
        argv = [action, "--config", "/dev/null"]
        with mock.patch.object(tk.tomllib, "load", return_value=zero_config), \
             mock.patch.object(tk, "query_contract_ttl", return_value={
                 "contract": "unset",
                 "configured": False,
                 "remaining_ttl": None,
             }), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = tk.main(argv)
        return rc, out.getvalue(), err.getvalue()

    def test_zero_scanned_exits_nonzero(self):
        rc, _out, err = self._run_zero_scanned()
        self.assertEqual(rc, 1)
        self.assertIn("zero entries scanned", err)

    def test_tick_summary_printed_to_stderr(self):
        proc = subprocess.CompletedProcess(
            [], 0, stdout=json.dumps({"tx_hash": "abc123", "status": "success"}), stderr=""
        )
        rc, _out, err = self.run_main(proc=proc)
        self.assertEqual(rc, 0)
        self.assertIn("tick summary:", err)
        self.assertIn("scanned=1", err)
        self.assertIn("extended=1", err)
        self.assertIn("skipped=0", err)


class TtlKeeperConfigErrorTest(unittest.TestCase):
    """#742: a snapshot/config the keeper can't read must exit non-zero and
    name the path on stderr, distinctly per failure mode."""

    def test_missing_config_file_exits_nonzero_and_names_path(self):
        missing = os.path.join(tempfile.gettempdir(), "does-not-exist-ttl-keeper.toml")
        self.assertFalse(os.path.exists(missing))
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = tk.main(["status", "--config", missing])
        self.assertEqual(rc, 1)
        self.assertIn(missing, err.getvalue())
        self.assertEqual(out.getvalue(), "")

    def test_malformed_config_exits_nonzero_and_names_path(self):
        config_file = tempfile.NamedTemporaryFile(mode="w", suffix=".toml", delete=False)
        config_file.write("placeholder")
        config_file.close()
        self.addCleanup(os.unlink, config_file.name)
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(
            tk.tomllib, "load", side_effect=tk.tomllib.TOMLDecodeError("bad toml")
        ), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = tk.main(["status", "--config", config_file.name])
        self.assertEqual(rc, 1)
        self.assertIn(config_file.name, err.getvalue())
        self.assertIn("not valid TOML", err.getvalue())

    @unittest.skipIf(
        hasattr(os, "getuid") and os.getuid() == 0,
        "root bypasses permission bits, so this can't exercise PermissionError",
    )
    def test_unreadable_config_exits_nonzero_and_names_path(self):
        config_file = tempfile.NamedTemporaryFile(mode="w", suffix=".toml", delete=False)
        config_file.write("[keeper]\n")
        config_file.close()
        self.addCleanup(os.unlink, config_file.name)
        os.chmod(config_file.name, 0o000)
        self.addCleanup(os.chmod, config_file.name, 0o644)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = tk.main(["status", "--config", config_file.name])
        self.assertEqual(rc, 1)
        self.assertIn(config_file.name, err.getvalue())

    def test_successful_config_load_is_unaffected(self):
        """A readable, valid config must still reach the normal tick logic
        (exercised via the existing CONFIG fixture), not the new error path."""
        config_file = tempfile.NamedTemporaryFile(mode="w", suffix=".toml", delete=False)
        config_file.write("placeholder")
        config_file.close()
        self.addCleanup(os.unlink, config_file.name)
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(tk.tomllib, "load", return_value=CONFIG), mock.patch.object(
            tk, "query_contract_ttl", return_value={
                "contract": "pool", "configured": True, "ledger": 1,
                "remaining_ttl": 999, "entries": [999],
            }
        ), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = tk.main(["status", "--config", config_file.name])
        self.assertEqual(rc, 0)
        self.assertEqual(json.loads(out.getvalue())["results"][0]["action"], "noop")


if __name__ == "__main__":
    unittest.main()
