#!/usr/bin/env bash
# Build the current checkout once. Pass a fresh, local-only output folder.
set -euo pipefail
export PATH="$HOME/.rustup/toolchains/1.97.1-aarch64-apple-darwin/bin:$PATH"
exec uv run -q "$(dirname "$0")/judge_set.py" "$@"
