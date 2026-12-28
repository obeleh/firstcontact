#!/usr/bin/env python3
"""Fail on rustfmt and Clippy problems in the lines a change touches.

The tree has older formatting drift and Clippy warnings (#156). Blocking every
change on them would stop unrelated work, so this script reports only the
problems that overlap a line added or changed since BASE. Older problems are
counted and left alone.

    python3 scripts/lint-changed.py [BASE] [--no-default-features]

BASE defaults to origin/main. Run it from the repository root. It needs the
same toolchain as `cargo test`. Extra arguments go to `cargo clippy`.
"""

import json
import os
import re
import subprocess
import sys
from collections import Counter

ROOT = os.getcwd()


def run(*cmd, check=True):
    out = subprocess.run(cmd, capture_output=True, encoding="utf-8", errors="replace")
    if check and out.returncode not in (0, 1):
        sys.exit(f"{' '.join(cmd)} failed:\n{out.stderr}")
    return out


def relative(path):
    """The path from the root as git writes it, also on Windows."""
    path = path.removeprefix("\\\\?\\")  # rustfmt's long form of a Windows path
    path = os.path.normpath(os.path.join(ROOT, path))
    return os.path.relpath(path, ROOT).replace(os.sep, "/")


def changed_lines(base):
    """Map each changed .rs file to the set of its added or edited lines."""
    diff = run("git", "diff", "-U0", "--no-color", "--no-ext-diff", base, "--", "*.rs").stdout
    changed, path = {}, None
    for line in diff.splitlines():
        if line.startswith("+++ "):
            path = None if line == "+++ /dev/null" else line[6:]
        elif line.startswith("@@") and path:
            m = re.match(r"@@ -\S+ \+(\d+)(?:,(\d+))? @@", line)
            assert m, line
            start, count = int(m[1]), int(m[2] or 1)
            changed.setdefault(path, set()).update(range(start, start + count))
    return changed


def rustfmt_hunks():
    """Yield (file, lines) for each hunk `cargo fmt --check` would change."""
    out = run("cargo", "fmt", "--all", "--check", "--", "--color", "never")
    hunk, at = None, 0
    for line in out.stdout.splitlines():
        line = re.sub(r"\x1b\[[0-9;]*m|\x1b\(B", "", line)
        m = re.match(r"Diff in (.*):(\d+):$", line)
        if m:
            if hunk:
                yield hunk
            hunk, at = (relative(m[1]), set()), int(m[2])
        elif hunk and line[:1] in (" ", "-"):
            if line[0] == "-":
                hunk[1].add(at)
            at += 1
        elif hunk and line[:1] == "+":
            hunk[1].add(at)  # An insertion touches the line it lands on.
    if hunk:
        yield hunk


def clippy_warnings(extra):
    """Yield (file, lines, lint, rendered) for each Clippy or rustc warning."""
    out = run(
        "cargo", "clippy", "--locked", "--workspace", "--all-targets",
        "--message-format=json", *extra, check=False,
    )
    seen = set()
    for line in out.stdout.splitlines():
        try:
            msg = json.loads(line)
        except ValueError:
            continue
        if msg.get("reason") != "compiler-message":
            continue
        msg = msg["message"]
        spans = [s for s in msg["spans"] if s["is_primary"]]
        if msg["level"] not in ("warning", "error") or not spans:
            continue
        span = spans[0]
        lint = (msg.get("code") or {}).get("code") or msg["level"]
        key = (relative(span["file_name"]), span["line_start"], lint)
        if key in seen:  # The same file is built for several targets.
            continue
        seen.add(key)
        lines = set(range(span["line_start"], span["line_end"] + 1))
        yield key[0], lines, lint, msg["rendered"]
    if out.returncode != 0 and not seen:
        sys.exit(f"cargo clippy failed:\n{out.stderr[-4000:]}")


def main():
    sys.stdout.reconfigure(errors="replace")  # A Windows console may lack a character.
    args = sys.argv[1:]
    base = args.pop(0) if args and not args[0].startswith("-") else "origin/main"
    base = run("git", "merge-base", base, "HEAD").stdout.strip() or base
    changed = changed_lines(base)
    touched = lambda path, lines: bool(changed.get(path, set()) & lines)

    fmt_new, fmt_old = [], 0
    for path, lines in rustfmt_hunks():
        if touched(path, lines):
            fmt_new.append(f"{path}:{min(lines)}")
        else:
            fmt_old += 1

    lint_new, lint_old = [], Counter()
    for path, lines, lint, rendered in clippy_warnings(args):
        if touched(path, lines):
            lint_new.append(rendered)
        else:
            lint_old[lint] += 1

    print(f"Baseline left alone: {fmt_old} rustfmt hunks, {sum(lint_old.values())} warnings.")
    for lint, n in lint_old.most_common(10):
        print(f"  {n:4} {lint}")
    for where in fmt_new:
        print(f"rustfmt: {where} is not formatted. Run `cargo fmt` on the lines you changed.")
    for rendered in lint_new:
        print(rendered, end="")
    if fmt_new or lint_new:
        sys.exit(f"{len(fmt_new)} rustfmt hunks and {len(lint_new)} warnings touch changed lines.")
    print("No new rustfmt or Clippy problems in changed lines.")


if __name__ == "__main__":
    main()
