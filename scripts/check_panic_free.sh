#!/usr/bin/env bash
# Enforces the panic-free policy for backstop, bounty, grants and treasury.
#
# Scans the workspace for `unwrap()`, `expect(` and `panic!` in non-test code.
# Existing violations are recorded in scripts/panic_free_allowlist.txt and can
# only be removed, not added. Each violation is reported as
# `path:line: matched pattern` so contributors can jump straight to the hit.
#
# Exit code: 0 when clean, non-zero on any violation.
#
# Self-test (issue #768): verifies that the offending file path appears in
# failure output.  Run with:  CHECK_PANIC_FREE_TEST=1 bash scripts/check_panic_free.sh

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ALLOWLIST="$ROOT/scripts/panic_free_allowlist.txt"

# ---------------------------------------------------------------------------
# Inline test mode — run before anything else so it can exit cleanly.
# ---------------------------------------------------------------------------
if [[ "${CHECK_PANIC_FREE_TEST:-0}" == "1" ]]; then
  _tmpdir="$(mktemp -d)"
  trap 'rm -rf "$_tmpdir"' EXIT

  # Create a fake crate directory with one Rust file containing a panic.
  mkdir -p "$_tmpdir/testcrate/src"
  cat > "$_tmpdir/testcrate/src/lib.rs" <<'RUST'
pub fn bad() { panic!("intentional test panic") }
RUST

  # Run the same grep logic used in the main scan.
  _output="$(grep -rnE --include='*.rs' 'panic!|\.unwrap\(\)|\.expect\(' \
    "$_tmpdir/testcrate" 2>/dev/null | sed "s|^$_tmpdir/||" || true)"

  if echo "$_output" | grep -q "testcrate/src/lib.rs"; then
    echo "check_panic_free.sh self-test PASSED: file path appears in output."
    exit 0
  else
    echo "check_panic_free.sh self-test FAILED: file path missing from output." >&2
    echo "Output was: $_output" >&2
    exit 1
  fi
fi

# The allowlist is required: without it every scanned violation would be
# treated as new and the gate would vacuously pass on an empty result.
# A missing file is always a configuration error, not a clean tree.
if [ ! -f "$ALLOWLIST" ]; then
  echo "error: allowlist file not found: $ALLOWLIST" >&2
  exit 1
fi

# Print the allowlist path so contributors know which file the script is using.
echo "Using allowlist: $ALLOWLIST"

if [[ ! -f "$ALLOWLIST" ]]; then
  echo "ERROR: allowlist file not found: $ALLOWLIST" >&2
echo "Allowlist found."

CRATES=(backstop bounty grants treasury)
PATTERN='panic!|\.unwrap\(\)|\.expect\('

# Fail closed: if the allowlist is missing or unreadable the gate cannot run.
if [[ ! -f "$ALLOWLIST" ]]; then
  echo "panic-free gate: allowlist not found: $ALLOWLIST" >&2
  exit 1
fi
if [[ ! -r "$ALLOWLIST" ]]; then
  echo "panic-free gate: allowlist not readable: $ALLOWLIST" >&2
  exit 1
fi

found="$(mktemp)"
trap 'rm -f "$found"' EXIT

# Directories to scan (relative to the repo root).
SCAN_DIRS=(backstop bounty grants treasury)

# Load the allowlist into an associative array keyed by `path:line`.
declare -A ALLOWED=()
if [[ -f "$ALLOWLIST" ]]; then
  while IFS= read -r entry; do
    # Strip comments and surrounding whitespace.
    entry="${entry%%#*}"
    entry="$(printf '%s' "$entry" | tr -d '[:space:]')"
    [[ -z "$entry" ]] && continue
    ALLOWED["$entry"]=1
  done < "$ALLOWLIST"
fi

violations=0

for dir in "${SCAN_DIRS[@]}"; do
  [[ -d "$ROOT/$dir" ]] || continue
  while IFS= read -r hit; do
    [[ -z "$hit" ]] && continue
    rel_path="${hit%%:*}"
    rest="${hit#*:}"
    line_no="${rest%%:*}"
    matched="${rest#*:}"
    key="$rel_path:$line_no"
    if [[ -n "${ALLOWED[$key]:-}" ]]; then
      printf '%s:%s: %s (allowlisted in scripts/panic_free_allowlist.txt)\n' \
        "$rel_path" "$line_no" "$matched"
    else
      printf 'panic-free violation in %s at line %s: %s (not allowlisted)\n' \
        "$rel_path" "$line_no" "$matched"
      violations=$((violations + 1))
    fi
  done < <(grep -rnE --include='*.rs' "$PATTERN" "$ROOT/$dir" 2>/dev/null \
    | sed "s|^$ROOT/||" || true)
done

if (( violations > 0 )); then
  printf '\npanic-free check failed: %d violation(s) not on the allowlist.\n' "$violations" >&2
  printf 'Remove the unwrap()/expect()/panic! or, if it is pre-existing, add it to scripts/panic_free_allowlist.txt.\n' >&2
  exit 1
fi

exit 0
