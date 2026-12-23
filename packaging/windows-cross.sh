#!/usr/bin/env bash
set -euo pipefail
export PATH="/work/tools/usr/bin:/usr/local/cargo/bin:$PATH"
export CARGO_HOME=/work/cargo RUSTUP_HOME=/work/rustup CARGO_BUILD_JOBS=3
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
target=x86_64-pc-windows-gnu
cargo build --release --locked --bin first-contact --target "$target"
exe="$CARGO_TARGET_DIR/$target/release/first-contact.exe"
file "$exe" | grep -F 'PE32+ executable'
x86_64-w64-mingw32-objdump -p "$exe" | grep 'DLL Name'
mkdir dist
zip -j dist/first-contact-windows-x64.zip "$exe"
zip -qr dist/first-contact-windows-x64.zip assets README.md -x assets/maps/castle.map.json
