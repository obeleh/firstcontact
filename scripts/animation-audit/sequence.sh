#!/usr/bin/env bash
# Run in the muted character worktree. Give a fresh output directory.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$HOME/.rustup/toolchains/1.97.1-aarch64-apple-darwin/bin:$PATH"
mkdir -p tmp
FC_ANIMATION_TRACE=1 cargo build --locked --release --bin first-contact
exec uv run -q scripts/animation-audit/sequence.py "$@"
