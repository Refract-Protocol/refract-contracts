#!/usr/bin/env bash
# Panic-free policy gate for the backstop, bounty, grants and treasury crates.
#
# Non-test code must not use panic!, .unwrap() or .expect(). Test code, meaning
# everything after the first #[cfg(test)] in a file, is not checked.
#
# Existing violations are listed in scripts/panic_free_allowlist.txt as
# "<file>: <trimmed line>". The gate fails on any violation not in that list,
# and on allowlist entries that no longer match, so the list only shrinks.
#
# Not covered: unchecked arithmetic, which needs a clippy lint, and overflow
# checks in code that is not one of the four crates.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ALLOWLIST="$ROOT/scripts/panic_free_allowlist.txt"

# The allowlist is required: without it every scanned violation would be
# treated as new and the gate would vacuously pass on an empty result.
# A missing file is always a configuration error, not a clean tree.
if [ ! -f "$ALLOWLIST" ]; then
  echo "error: allowlist file not found: $ALLOWLIST" >&2
  exit 1
fi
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

for crate in "${CRATES[@]}"; do
  for file in "$ROOT/$crate"/src/*.rs; do
    rel="${file#"$ROOT"/}"
    # Print non-test lines of the file, then keep only the ones that match.
    awk '/#\[cfg\(test\)\]/ { exit } { print }' "$file" \
      | grep -E "$PATTERN" \
      | sed -e 's/^[[:space:]]*//' -e "s|^|$rel: |" >> "$found" || true
  done
done

status=0

new="$(comm -23 <(sort -u "$found") <(sort -u "$ALLOWLIST"))"
if [[ -n "$new" ]]; then
  echo "Panic-free policy violations (not in the allowlist):" >&2
  echo "$new" >&2
  status=1
fi

stale="$(comm -13 <(sort -u "$found") <(sort -u "$ALLOWLIST"))"
if [[ -n "$stale" ]]; then
  echo "Allowlist entries that no longer match code. Remove them:" >&2
  echo "$stale" >&2
  status=1
fi

if [[ $status -eq 0 ]]; then
  echo "Panic-free policy: no new violations."
fi
exit "$status"
