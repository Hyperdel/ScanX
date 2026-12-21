#!/usr/bin/env bash
# Local pre-push checks for ScanX:
#   formatting, unit tests (including the headless egui sweep), locale parity.
#
# Usage: scripts/check.sh          (from anywhere inside the repository)

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

step() { printf '\n\033[1;34m==>\033[0m %s\n' "$1"; }

step "cargo fmt --all -- --check"
cargo fmt --all -- --check

step "cargo test"
cargo test

step "ScanX --check-locales"
cargo run --quiet -- --check-locales

step "Python launchers: syntax"
if command -v python3 >/dev/null 2>&1; then
  python3 -m py_compile python/scanx_launcher.py python/scanx.py python/ScanX.pyw
  rm -rf python/__pycache__
else
  echo "python3 not found — skipped"
fi

printf '\n\033[1;32mAll checks passed.\033[0m\n'
