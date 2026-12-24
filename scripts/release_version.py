"""Compute a release from the checked-out main commit, independent of CI order."""
import argparse
from pathlib import Path

from fc_version import FILES, HEADER, PACKAGE, formatted, git, release_type, require, version


def release(notes=None):
    require(git("rev-parse", "--is-shallow-repository").strip() == b"false",
            "release builds require full history (checkout fetch-depth: 0)")
    # The first main commit carrying this script marks the transition. Older
    # previews keep the literal version they shipped, even on a later rerun.
    intro = git("log", "--first-parent", "--diff-filter=A", "--format=%H",
                "--", "scripts/release_version.py").decode().splitlines()
    require(len(intro) == 1, "expected one release version migration on main")
    base = intro[0] + "^1"
    major, minor, patch = version(git("show", base + ":Cargo.toml").decode())
    # Walk each newly introduced commit once, even when a branch has pulled
    # main into itself. A merge represents one release, with the strongest bump.
    history = base + "..HEAD"
    fields = git("log", "-z", "--format=%H%x00%P%x00%B", history).decode(errors="replace").split("\0")
    pending = {sha: (parents.split(), body) for sha, parents, body in
               zip(fields[::3], fields[1::3], fields[2::3])}
    for sha in git("rev-list", "--first-parent", "--reverse", history).decode().splitlines():
        changes = set()
        entries = []
        stack = [sha]
        while stack:
            entry = pending.pop(stack.pop(), None)
            if entry is None:
                continue
            parents, body = entry
            stack.extend(parents)
            if len(parents) <= 1 and HEADER.fullmatch(body.partition("\n")[0]):
                changes.add(release_type(body))
                subject = body.splitlines()[0]
                kind, title = subject.split(": ", 1)
                entries.append(f"{kind}  {title}")
        if "major" in changes:
            major, minor, patch = major + 1, 0, 0
        elif "minor" in changes:
            minor, patch = minor + 1, 0
        else:
            patch += 1
        if notes is not None and entries:
            number = formatted((major, minor, patch))
            notes.append("\n".join(f"v{number}  {entry}" for entry in reversed(entries)))
    return formatted((major, minor, patch))


def stamp(number):
    # Only CI's disposable checkout changes. Preserve dependency versions.
    for path in map(Path, FILES):
        raw = path.read_bytes().decode()
        version(raw)
        match = PACKAGE.search(raw)
        path.write_bytes((raw[:match.start(1)] + number + raw[match.end(1):]).encode())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stamp", action="store_true", help="stamp a disposable build checkout")
    parser.add_argument("--changelog", type=Path, help="write offline desktop release history")
    args = parser.parse_args()
    notes = []
    number = release(notes)
    if args.changelog:
        args.changelog.write_text("\n".join(reversed(notes)) + "\n", encoding="utf-8")
    if args.stamp:
        stamp(number)
    print(number)
