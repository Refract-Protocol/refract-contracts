#!/usr/bin/env python3
"""Check that every SPEC.md clause maps to a test that exists.

Reads tests/conformance/clauses.toml, which lists, for each clause id, the
tests that check it. Exits non-zero when a clause has no test, or when a
listed test is not defined (as `fn <name>(`) in the named file. Also fails
when a clause id in the mapping does not appear in SPEC.md.

Usage: python3 scripts/check_clauses.py
"""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAPPING = ROOT / "tests" / "conformance" / "clauses.toml"
SPEC = ROOT / "SPEC.md"


def _line_of(text: str, needle: str) -> int:
    """Return the 1-based line number of the first line containing needle."""
    for number, line in enumerate(text.splitlines(), start=1):
        if needle in line:
            return number
    return 0


def main() -> int:
    with MAPPING.open("rb") as handle:
        clauses = tomllib.load(handle).get("clause", [])
    spec_text = SPEC.read_text(encoding="utf-8")
    mapping_rel = MAPPING.relative_to(ROOT)
    spec_rel = SPEC.relative_to(ROOT)

    errors: list[str] = []
    passed = 0
    failed = 0
    for clause in clauses:
        clause_id = clause.get("id", "<missing id>")
        tests = clause.get("tests", [])
        clause_errors: list[str] = []
        clause_line = _line_of(spec_text, f"### {clause_id} ")
        if not tests:
            clause_errors.append(
                f"{mapping_rel}:{clause_line or 1}: {clause_id}: no tests mapped"
            )
        if clause_line == 0:
            clause_errors.append(
                f"{spec_rel}:1: {clause_id}: not found as a heading in SPEC.md"
            )
        for test in tests:
            source = ROOT / test["file"]
            if not source.is_file():
                clause_errors.append(
                    f"{test['file']}:1: {clause_id}: file {test['file']} does not exist"
                )
                continue
            source_text = source.read_text(encoding="utf-8")
            pattern = rf"\bfn\s+{re.escape(test['name'])}\s*\("
            match = re.search(pattern, source_text)
            if not match:
                clause_errors.append(
                    f"{test['file']}:1: {clause_id}: test {test['name']} not found in {test['file']}"
                )
            else:
                line_no = source_text.count("\n", 0, match.start()) + 1
                # Record the location so a passing test still has a source
                # reference available if needed; failures use it below.
                _ = line_no
        if clause_errors:
            failed += 1
            errors.extend(clause_errors)
        else:
            passed += 1

    if errors:
        print(f"Clause conformance check failed: {len(errors)} problem(s) found")
        for error in errors:
            print(f"  - {error}")
        print(f"Summary: {passed} passed, {failed} failed")
        return 1
    # A bare "all mapped" cannot be told apart from a run that matched nothing,
    # so say how many clauses were read and which document they came from.
    print(
        f"Checked {len(clauses)} clauses from {spec_rel} "
        f"(mapping {mapping_rel}): all mapped to existing tests."
    )
    print(f"Summary: {passed} passed, {failed} failed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
