#!/usr/bin/env bash
set -euo pipefail

STEP=""
CMD=""

cleanup() {
    local exit_code=$?
    if [ $exit_code -ne 0 ]; then
        echo "ERROR: step '${STEP}' failed (command: ${CMD})" >&2
        if [ "${STEP}" = "build" ]; then
            rm -f target/wasm32-unknown-unknown/release/*.wasm
        fi
    fi
    exit $exit_code
}

trap cleanup EXIT

STEP="fmt"
CMD="cargo fmt --all --check"
$CMD

STEP="clippy"
CMD="cargo clippy --all-targets -- -D warnings"
$CMD

STEP="test"
CMD="cargo test --all"
$CMD

STEP="build"
CMD="cargo build --target wasm32-unknown-unknown --release"
$CMD
