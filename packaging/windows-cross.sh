#!/usr/bin/env bash
set -euo pipefail
export CARGO_BUILD_JOBS=3
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
target=x86_64-pc-windows-gnu
cargo build --release --locked --bin first-contact --target "$target"
exe="$CARGO_TARGET_DIR/$target/release/first-contact.exe"
file "$exe" | grep -F 'PE32+ executable'
# The zip ships only the exe, so it may import only DLLs that every Windows
# install provides. A GCC runtime such as libstdc++-6.dll stops it from
# starting (#1071).
system_dlls="advapi32.dll bcrypt.dll bcryptprimitives.dll combase.dll d3d11.dll d3d12.dll
d3dcompiler_47.dll dbghelp.dll dwmapi.dll dxgi.dll gdi32.dll imm32.dll kernel32.dll
msvcrt.dll ntdll.dll ole32.dll oleaut32.dll opengl32.dll pdh.dll powrprof.dll propsys.dll
psapi.dll rpcrt4.dll secur32.dll setupapi.dll shell32.dll shlwapi.dll uiautomationcore.dll
user32.dll userenv.dll uxtheme.dll version.dll winmm.dll ws2_32.dll"
imports=$(x86_64-w64-mingw32-objdump -p "$exe" | awk '/DLL Name:/ { print tolower($3) }' | sort -u)
echo "$imports"
unexpected=$(grep -vxF -f <(tr ' ' '\n' <<<"$system_dlls") <<<"$imports" | grep -v '^api-ms-win-' || true)
if [ -n "$unexpected" ]; then
  echo "error: first-contact.exe imports DLLs that Windows does not provide:" >&2
  echo "$unexpected" >&2
  echo "Link them statically, or add a real Windows system DLL to system_dlls." >&2
  exit 1
fi
mkdir dist
zip -j dist/first-contact-windows-x64.zip "$exe"
zip -qr dist/first-contact-windows-x64.zip assets README.md -x assets/maps/castle.map.json
