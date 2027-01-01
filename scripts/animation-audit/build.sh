#!/usr/bin/env bash
# Build the complete commit in a fresh directory, without changing the checkout.
set -euo pipefail
cd "$(dirname "$0")/../.."
sha=$(git rev-parse --verify --end-of-options "$1^{commit}")
dest=$2
mkdir "$dest"
# Do not restore historical timestamps. Cargo's shared dependency cache
# must rebuild workspace crates even if the second revision is older.
git archive "$sha" | tar -xm -C "$dest"
target="$PWD/target/animation-audit"
(
  cd "$dest"
  FC_ANIMATION_TRACE=1 cargo build --locked --release --bin first-contact --target-dir "$target"
  cp "$target/release/first-contact" ./first-contact
)
