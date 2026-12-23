#!/bin/sh
# Wrap a built game binary in a background-only macOS app and print the path to run.
# macOS never activates it, so a test client renders without taking focus from the
# window the developer is using. Usage: scripts/background-app.sh [binary]
set -eu
bin=${1:-target/debug/first-contact}
app="$(dirname "$bin")/FirstContactTest.app"
mkdir -p "$app/Contents/MacOS"
# A hard link keeps the executable path inside the bundle, which is how macOS finds Info.plist.
ln -f "$bin" "$app/Contents/MacOS/first-contact"
cat >"$app/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.firstcontact.test</string>
<key>CFBundleName</key><string>First Contact Test</string>
<key>CFBundleExecutable</key><string>first-contact</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSBackgroundOnly</key><true/>
</dict></plist>
EOF
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app"
echo "$app/Contents/MacOS/first-contact"
