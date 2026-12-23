#!/usr/bin/env bash
set -eu
cd /work
mkdir -p /work/cargo /work/project
ln -s /cache/registry /work/cargo/registry
ln -s /cache/target /work/project/target
if [[ $1 == cross ]]; then
mkdir -p lists/partial debs/partial tools
echo 'deb https://deb.debian.org/debian bookworm main' > /work/repos.list
opts=(-o Dir::Etc::sourcelist=/work/repos.list -o Dir::Etc::sourceparts=- -o Dir::State::lists=/work/lists -o Dir::Cache::archives=/work/debs -o Debug::NoLocking=1 -o Acquire::Languages=none)
apt-get "${opts[@]}" update
apt-get "${opts[@]}" -y --no-install-recommends --download-only install gcc-mingw-w64-x86-64-posix g++-mingw-w64-x86-64-posix zip zstd
for archive in debs/*.deb; do dpkg-deb -x "$archive" tools; done
cd tools/usr/bin
for tool in gcc g++ cpp; do ln -sf "x86_64-w64-mingw32-$tool-posix" "x86_64-w64-mingw32-$tool"; done
cd /work
export PATH=/work/tools/usr/bin:$PATH
export RUSTUP_HOME=/work/rustup
rustup toolchain install 1.96.0 --profile minimal --target x86_64-pc-windows-gnu --no-self-update
rustup default 1.96.0
echo 'fn main() {}' > hello.rs
rustc --target x86_64-pc-windows-gnu hello.rs
file hello.exe
else
  export RUSTUP_HOME=/work/rustup
  rustup toolchain install 1.96.0 --profile minimal --no-self-update
  rustup default 1.96.0
fi
mkdir -p /work/runner2
cd /work/runner2
curl -fsSL --retry 3 https://github.com/actions/runner/releases/download/v2.339.1/actions-runner-linux-x64-2.339.1.tar.gz -o runner.tar.gz
echo '54f810059f43463d2caf9d57fec2fc04fab8f57fd207c6d77be57ff7f07ba11f  runner.tar.gz'|sha256sum -c -
tar -xzf runner.tar.gz
rm runner.tar.gz
