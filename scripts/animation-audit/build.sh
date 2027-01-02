#!/usr/bin/env bash
# Called under compare.py's build lock. Always use the commit's own assets.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$HOME/.rustup/toolchains/1.97.1-aarch64-apple-darwin/bin:$PATH"
sha=$(git rev-parse --verify --end-of-options "$1^{commit}")
dest=$2
target="$PWD/target/animation-audit/${3:?baseline or candidate}"
bin="$target/release/first-contact"
stamp="$target/traced-build"
mkdir "$dest"
# Fresh mtimes make Cargo rebuild workspace crates even for older revisions.
git archive "$sha" | tar -xm -C "$dest"
identity() { shasum -a 256 "$bin" | awk -v sha="$sha" '{print sha, $1}'; }
if [[ -f $bin && -s $stamp && $(cat "$stamp") == "$(identity)" ]]; then
    echo "Reusing $3 $sha" >&2
else
    rm -f "$stamp"
    (cd "$dest" && FC_ANIMATION_TRACE=1 cargo build --locked --release --bin first-contact --target-dir "$target")
    identity > "$stamp"
fi
cp "$bin" "$dest/first-contact"
