"""Install and run First Contact's repository-local commit checks (Python 3.9+)."""
import argparse
from pathlib import Path
import re
import shutil
import subprocess
import sys

HOOKS = ("pre-commit", "commit-msg", "pre-merge-commit")
FILES = ("Cargo.toml", "Cargo.lock")
HEADER = re.compile(r"([a-z][a-z0-9-]*)(?:\([^()\s]+\))?(!)?: \S.*")
PACKAGE = re.compile(r'(?m)^name = "first-contact"\r?\nversion = "((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))"\r?$')


def git(*args):
    return subprocess.check_output(["git", *args])


def require(condition, message):
    if not condition:
        raise SystemExit("First Contact: " + message)


def install():
    common = Path(git("rev-parse", "--git-common-dir").decode().strip()).resolve()
    hooks = common / "hooks"
    hooks.mkdir(exist_ok=True)
    require(subprocess.run(["git", "config", "--get", "core.hooksPath"],
                               stdout=subprocess.DEVNULL).returncode != 0,
            "custom core.hooksPath configured. Integrate the checks there first.")
    commands = {"fc-commit": "commit", "fc-bump": "bump"}
    for name in HOOKS:
        path = hooks / name
        require(not path.exists() or "# First Contact version hook" in path.read_text(errors="replace"),
                f"refusing to overwrite {path}")
    for alias, action in commands.items():
        cmd = '!python3 "$(git rev-parse --git-common-dir)/hooks/fc_version.py" ' + action
        existing = subprocess.run(["git", "config", "--get", "alias." + alias], capture_output=True)
        require(not existing.stdout or existing.stdout.decode().strip() == cmd, f"alias {alias} already exists")
        git("config", "--local", "alias." + alias, cmd)
    shutil.copyfile(__file__, hooks / "fc_version.py")
    for name in HOOKS:
        action = "message" if name.endswith("msg") else "check"
        path = hooks / name
        path.write_text('#!/bin/sh\n# First Contact version hook\nexec python3 "$(dirname "$0")/fc_version.py" '
                        + action + ' "$@"\n')
        path.chmod(0o755)
    print("Installed First Contact hooks and git fc-commit for all local worktrees.")


def version(text):
    matches = list(PACKAGE.finditer(text))
    require(len(matches) == 1, 'expected one first-contact package with a numeric X.Y.Z version')
    return tuple(map(int, matches[0].group(1).split(".")))


def formatted(v):
    return ".".join(map(str, v))


def release_type(message):
    lines = message.strip("\r\n").splitlines()
    header = HEADER.fullmatch(lines[0]) if lines else None
    require(header and (len(lines) < 2 or not lines[1].strip()),
            "use type(scope): summary, e.g. fix(net): smooth movement. Separate the body with a blank line.")
    if header[2] or any(re.match(r"^BREAKING[ -]CHANGE: \S", line) for line in lines[2:]):
        return "major"
    return "minor" if header[1] == "feat" else "patch"


def run(action, message=""):
    if action == "bump":
        raise SystemExit("Versions are assigned on main. Use git fc-commit instead.")
    base, tree = (message, "HEAD") if action == "verify" else ("HEAD", "")
    expected = version(git("show", base + ":Cargo.toml").decode())
    for path in FILES:
        require(version(git("show", tree + ":" + path).decode()) == expected,
                f"keep the first-contact version at {formatted(expected)} in {path}. "
                "Release CI assigns the version after merge.")
    if action in ("check", "verify"):
        return
    release_type(message)
    if action == "commit":
        subprocess.run(["git", "commit", "-m", message], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["install", "commit", "bump", "check", "message", "verify"])
    parser.add_argument("text", nargs="?")
    parser.add_argument("-m", "--message", action="append")
    args = parser.parse_args()
    try:
        if args.action == "install":
            install()
        elif args.action == "message":
            run("message", Path(args.text).read_text())
        else:
            run(args.action, "\n\n".join(args.message or [args.text or ""]))
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
