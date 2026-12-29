#!/usr/bin/env bash
# POSIX mirror of scripts/verify.ps1 (same checks as CI):
#   fmt check -> clippy -D warnings -> test -> openidea-plugin build/check -> wasm size budget
set -euo pipefail

cd "$(dirname "$0")/.."

wasm_limit=306090 # baseline 278,264 bytes (0.1.1) + 10%

echo "==> cargo fmt --check"
cargo fmt --all -- --check

echo "==> cargo clippy -D warnings"
cargo clippy --all-targets -- -D warnings

echo "==> cargo test"
cargo test
if [ -n "${XIDL_CORPUS_ROOT:-}" ]; then
  echo "XIDL_CORPUS_ROOT set: running corpus audit"
  cargo test --test corpus_audit -- --nocapture
fi

echo "==> openidea-plugin build"
openidea-plugin build

echo "==> openidea-plugin check"
openidea-plugin check

size=$(stat -c %s dist/plugin.wasm)
echo "dist/plugin.wasm: ${size} bytes (budget ${wasm_limit})"
if [ "$size" -gt "$wasm_limit" ]; then
  echo "FAILED: wasm size exceeds budget" >&2
  exit 1
fi
echo "OK: all checks passed"
