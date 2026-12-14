#!/usr/bin/env bash
# Build and run QuantumGuard.
# Usage: ./run.sh            # release build (default)
#        ./run.sh --debug    # debug build
set -euo pipefail

cd "$(dirname "$0")"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust from https://rustup.rs" >&2
  exit 1
fi

if [[ ! -f .env ]]; then
  echo "warning: .env not found — AI features may not work." >&2
fi

if [[ "${1:-}" == "--debug" ]]; then
  shift
  exec cargo run -- "$@"
else
  exec cargo run --release -- "$@"
fi
