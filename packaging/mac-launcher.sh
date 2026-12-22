#!/bin/bash
set -euo pipefail
app="${1:-First Contact.app}"
arch="${2:-$(uname -m)}"
mkdir -p "$app/Contents/MacOS"
cp packaging/Info.plist "$app/Contents/"
xcrun swiftc -O -target "$arch-apple-macosx13.0" packaging/Join.swift -o "$app/Contents/MacOS/Join"
codesign --force --sign - "$app"
codesign --verify "$app"
