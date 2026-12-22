#!/bin/sh
set -eu
root=$(git rev-parse --show-toplevel)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cd "$tmp"
git init -q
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
check() {
    for f in Cargo.toml Cargo.lock; do
        git show "HEAD:$f" | grep -Fxq "version = \"$1\""
    done
}
stage
reject git commit -m "fix: no bump"
git fc-bump "fix: valid"
git restore --staged Cargo.lock
reject git commit -m "fix: missing lock bump"
reject git fc-commit "fix: unstaged lock"
git add Cargo.lock
reject git commit -m "invalid subject"
reject git commit -m "feat: wrong bump"
git fc-commit "fix(net): retry"
check 0.1.1
stage
git fc-commit "feat: feature"
check 0.2.0
stage
git fc-commit "feat(api)!: change wire format"
check 1.0.0
stage
git fc-commit -m "refactor: change API" -m "BREAKING CHANGE: remove an endpoint"
check 2.0.0
git worktree add -qb side "$tmp/side"
(cd side && stage && git fc-commit "feat: worktree")
git merge --no-commit --no-ff side
git fc-commit "chore(merge): integrate side"
check 2.1.1
