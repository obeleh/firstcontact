#!/bin/bash
# Keep the launcher, writable game directory and updater layout identical to the ZIP.
set -euo pipefail
archive=$1
image="${archive%.zip}.dmg"
case "$archive" in
  *-arm64.zip) arch=arm64 ;;
  *-x64.zip) arch=x86_64 ;;
  *) echo "Expected a Mac architecture ZIP" >&2; exit 1 ;;
esac
stage=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/fc-dmg.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
game="$stage/root/First Contact"
mkdir -p "$game"
ditto -x -k "$archive" "$game"
for executable in "$game/first-contact" "$game/First Contact.app/Contents/MacOS/Join"; do
  test -x "$executable"
  lipo "$executable" -verify_arch "$arch"
done
codesign --verify "$game/first-contact"
codesign --verify --strict "$game/First Contact.app"
test -s "$game/assets/maps/embassy.map.json"
test ! -e "$game/assets/maps/castle.map.json"
ln -s /Applications "$stage/root/Applications"
printf '%s\n' 'Drag the entire First Contact folder to Applications.' \
  'Open First Contact.app inside the copied folder to play.' \
  'Keep the app, first-contact executable and assets together.' > "$stage/root/Install.txt"
hdiutil create -quiet -ov -format UDZO -fs HFS+ -volname "First Contact" \
  -srcfolder "$stage/root" "$image"
hdiutil verify -quiet "$image"
