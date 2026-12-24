#!/bin/sh
set -eu
root=$(git rev-parse --show-toplevel)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
git init -q -b main
git config user.name Test
git config user.email test@example.invalid
git config commit.gpgSign false
printf '[package]\nname = "first-contact"\nversion = "0.1.0"\n' >Cargo.toml
sed 's/\[package\]/[[package]]/' Cargo.toml >Cargo.lock
git add .
git commit -qm seed
python3 "$root/scripts/fc_version.py" install
reject() {
    if "$@"; then echo "Unexpected success: $*" >&2; exit 1; fi
}
stage() { echo change >>file; git add file; }
check() { test "$(python3 "$root/scripts/release_version.py")" = "$1"; }
stage
reject git commit -m "invalid subject"
for f in Cargo.toml Cargo.lock; do
    sed 's/0.1.0/0.1.1/' "$f" >updated
    mv updated "$f"
    git add "$f"
    reject git commit -m "fix: manual bump"
done
git restore --source=HEAD --staged --worktree Cargo.toml Cargo.lock
mkdir scripts
cp "$root/scripts/release_version.py" scripts/
git add scripts
git fc-commit "ci: start release numbering"
check 0.1.1
git worktree add -qb side "$tmp/side"
(cd side && echo work >other && git add other && git fc-commit "feat: worktree" &&
    echo detail >>other && git add other && git fc-commit "fix: detail")
stage
git fc-commit "fix(net): retry"
check 0.1.2
git merge --no-commit --no-ff side
git fc-commit "chore(merge): integrate side"
check 0.2.0
stage
git fc-commit "feat(api)!: change wire format"
check 1.0.0
stage
git fc-commit -m "refactor: change API" -m "BREAKING CHANGE: remove an endpoint"
check 2.0.0
python3 "$root/scripts/fc_version.py" verify HEAD~1
git diff --exit-code HEAD~4 -- Cargo.toml Cargo.lock
for pass in 1 2; do
    python3 "$root/scripts/release_version.py" --stamp --changelog notes.txt
    grep -Fxq "v0.2.0  feat  worktree" notes.txt
    grep -Fxq "v0.2.0  fix  detail" notes.txt
    grep -Fxq "v0.1.2  fix(net)  retry" notes.txt
    for f in Cargo.toml Cargo.lock; do grep -Fxq 'version = "2.0.0"' "$f"; done
done
