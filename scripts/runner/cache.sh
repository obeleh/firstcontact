#!/usr/bin/env bash
# The local-path provisioner may expose node capacity instead of the claim size.
set -euo pipefail
cd /cache
mountpoint -q /cache || { echo "Missing runner cache mount" >&2; exit 1; }
for dir in target registry; do
  [[ ! -L "$dir" ]] || exit 1
done
mkdir -p target registry
gib=1048576 # KiB
used=$(du -skx . | cut -f1)
free_kib() { df -Pk . | awk 'END {print $4}'; }
available=$(free_kib)
echo "Rust cache uses ${used} KiB of 100 GiB, filesystem has ${available} KiB free"
# Allow 10 GiB for growth and leave 10 GiB for other workloads.
if (( used >= 90*gib || available < 20*gib )); then
  echo "Clearing cached build outputs and downloaded crates"
  rm -rf --one-file-system -- target registry
  mkdir target registry
  if (( $(free_kib) < 20*gib )); then
    echo "Insufficient disk space after clearing Rust cache" >&2
    exit 1
  fi
fi
