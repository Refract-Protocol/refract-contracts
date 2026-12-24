#!/usr/bin/env python3
"""Tests for deploy.py pre-submit target logging (#743).

cmd_deploy must print the network, contract name, and target address for a
contract before submitting its deploy, and print the same identifiers
alongside the error if that submission fails.
"""

import argparse
import contextlib
import hashlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

TESTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(TESTS_DIR))
sys.path.insert(0, str(TESTS_DIR.parent))
import deploy  # noqa: E402


DEPLOYER = "GBXEAS6ALJH4H45A4MNM5QQ2LCJUXAOXZVIIYTX7WH3LSHNKGUX3DTRT"
WASM = b"wasm-bytes"
CID = "CALPHA"


class FakeStellar:
    """Mirrors deploy.Stellar's real signature, including deploy()'s `name`
    argument, so these tests exercise the actual call site in cmd_deploy."""

    def __init__(self, *_args, **_kwargs):
        pass

    def address(self):
        return DEPLOYER

    def ensure_native_sac(self):
        return "CNATIVE"

    def native_sac(self):
        return "CNATIVE"

    def fetch_wasm_sha256(self, _cid):
        return None

    def deploy(self, _wasm, _salt, _name="?"):
        return CID

    def invoke(self, *_args, **_kwargs):
        return subprocess.CompletedProcess([], 0, stdout="", stderr="")


class FailingDeployStellar(FakeStellar):
    """Same as FakeStellar, but deploy() fails the way the real Stellar CLI
    wrapper does: via deploy.die(), i.e. a logged error and sys.exit(1)."""

    def deploy(self, _wasm, _salt, _name="?"):
        deploy.die("stellar contract deploy failed: simulated RPC error")


class DeployTargetLoggingTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        wasm_dir = self.root / "wasm"
        wasm_dir.mkdir()
        (wasm_dir / "alpha.wasm").write_bytes(WASM)
        (wasm_dir / "manifest.json").write_text(
            json.dumps(
                {"contracts": [{"file": "alpha.wasm", "sha256": hashlib.sha256(WASM).hexdigest()}]}
            )
        )
        self.args = argparse.Namespace(
            network="testnet",
            source="deployer",
            wasm_dir=str(wasm_dir),
            only=None,
        )
        self.cfg = {
            "contracts": [{"name": "alpha", "init": {}}],
            "wiring": [],
            "networks": {
                "testnet": {
                    "rpc_url": "http://rpc",
                    "network_passphrase": "standalone",
                    "params": {},
                }
            },
        }

    def patches(self, stellar_cls, verify=None):
        return (
            mock.patch.object(deploy, "Stellar", stellar_cls),
            mock.patch.object(deploy, "contract_id_for", return_value=CID),
            mock.patch.object(
                deploy,
                "load_registry",
                return_value={"contracts": {}, "wiring_done": [], "schema_version": 1},
            ),
            mock.patch.object(deploy, "save_registry"),
            mock.patch.object(
                deploy,
                "registry_path",
                return_value=deploy.REPO_ROOT / "deployments" / "testnet.json",
            ),
            mock.patch.object(deploy, "cmd_verify", side_effect=verify or (lambda *_a: None)),
        )

    def test_target_is_logged_before_submission(self):
        out = io.StringIO()
        with contextlib.ExitStack() as stack:
            for p in self.patches(FakeStellar):
                stack.enter_context(p)
            with contextlib.redirect_stdout(out):
                deploy.cmd_deploy(self.args, self.cfg)
        stdout = out.getvalue()
        self.assertIn(f"network=testnet contract=alpha address={CID}", stdout)
        # Must be printed before the deploy outcome, i.e. before submission.
        self.assertLess(
            stdout.index(f"network=testnet contract=alpha address={CID}"),
            stdout.index(f"alpha: {CID}"),
        )

    def test_no_ansi_escapes_in_target_line(self):
        out = io.StringIO()
        with contextlib.ExitStack() as stack:
            for p in self.patches(FakeStellar):
                stack.enter_context(p)
            with contextlib.redirect_stdout(out):
                deploy.cmd_deploy(self.args, self.cfg)
        self.assertNotIn("\x1b[", out.getvalue())

    def test_identifiers_are_logged_on_submission_failure(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.ExitStack() as stack:
            for p in self.patches(FailingDeployStellar):
                stack.enter_context(p)
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(
                err
            ), self.assertRaises(SystemExit):
                deploy.cmd_deploy(self.args, self.cfg)
        combined = out.getvalue() + err.getvalue()
        self.assertIn(f"network=testnet contract=alpha address={CID}", combined)
        self.assertIn("simulated RPC error", combined)


if __name__ == "__main__":
    unittest.main()
