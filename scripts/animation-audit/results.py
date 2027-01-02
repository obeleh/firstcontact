"""Extract the judge's answers, unblind the blind pass and print the score
table row. No game, references or judge needed.

    python3 scripts/animation-audit/results.py tmp/judgeNN

reads tmp/judgeNN/out.txt and the blind output and key beside the set
(tmp/judgeNN-blind-out.txt, tmp/judgeNN-blind-key.json), and writes
tmp/judgeNN/out.json and tmp/judgeNN-blind.json."""

import argparse
import json
import re
import statistics
import sys
from pathlib import Path

AXES = (
    "contact",
    "weight",
    "responsiveness",
    "military_posture",
    "expression",
    "continuity",
)
CATEGORIES = (
    "continuity",
    "face",
    "locomotion",
    "aim",
    "actions",
    "reactions",
    "secondary",
    "fairness",
    "military_posture",
    "sequence",
)


def beside(root, suffix):
    """A file next to the set, outside the named packet."""
    return root.parent / f"{root.name}-{suffix}"


def header(log):
    """The model and effort Codex reports it actually used."""
    text = log.read_text(errors="replace")[:20000]
    found = {}
    for field, pattern in (
        ("model", r"^model: (.+)$"),
        ("effort", r"^reasoning effort: (.+)$"),
    ):
        match = re.search(pattern, text, re.M)
        found[field] = match.group(1).strip() if match else None
    return found


def last_object(text, field):
    """The last JSON object in text that has field. A judge log repeats
    its prompt and can quote an earlier round's answer before its own."""
    decoder = json.JSONDecoder()
    found = None
    i = text.find("{")
    while i >= 0:
        try:
            value, end = decoder.raw_decode(text, i)
        except json.JSONDecodeError:
            i = text.find("{", i + 1)
            continue
        if isinstance(value, dict) and field in value:
            found = value
        i = text.find("{", end)
    if found is None:
        raise ValueError(f"No JSON object with {field!r} in the judge output")
    return found


def read_answer(paths, field):
    """The answer from the first existing file: the judge's last message
    if it was saved, else its whole log."""
    for path in paths:
        if path.is_file():
            return last_object(path.read_text(errors="replace"), field)
    raise FileNotFoundError(f"None of {[str(p) for p in paths]}")


def unblind(answer, key):
    """Each axis's scores for FC and for GASP. Sides without a number, or
    pairs missing from the key, are left out."""
    if set(answer["pairs"]) != set(key):
        raise ValueError(
            f"Blind pairs {sorted(answer['pairs'])} do not match the key {sorted(key)}"
        )
    found = {"fc": {a: [] for a in AXES}, "gasp": {a: [] for a in AXES}}
    for pair, sides in answer["pairs"].items():
        candidate = key[pair]["candidate"]
        for side, cell in sides.items():
            source = "fc" if side == candidate else "gasp"
            for axis in AXES:
                value = (cell.get("scores") or {}).get(axis)
                if isinstance(value, (int, float)) and not isinstance(value, bool):
                    found[source][axis].append(value)
    return found


def summary(found):
    """Mean and minimum per axis, None where nothing was scored."""
    return {
        source: {
            axis: {
                "mean": round(statistics.mean(v), 2) if v else None,
                "min": min(v) if v else None,
                "n": len(v),
            }
            for axis, v in axes.items()
        }
        for source, axes in found.items()
    }


def table_row(answer, manifest, judge, round_name):
    """One score table row: round, commit, model, effort, evidence, overall
    and every category."""
    scores = answer.get("scores", {})
    cells = [
        round_name,
        manifest.get("commit", "")[:8],
        judge.get("model") or "?",
        judge.get("effort") or "?",
        ", ".join(manifest.get("evidence", [])) or "?",
        f"**{answer.get('overall')}**",
        *(str(scores.get(c, "")) for c in CATEGORIES),
    ]
    rows = ["| " + " | ".join(cells) + " |"]
    for group, extra in (answer.get("new_evidence") or {}).items():
        scores = extra.get("scores", {})
        cells = [
            f"{round_name} new",
            cells[1],
            cells[2],
            cells[3],
            group,
            f"({extra.get('overall')})",
            *(str(scores.get(c, "")) for c in CATEGORIES),
        ]
        rows.append("| " + " | ".join(cells) + " |")
    return "\n".join(rows)


HEADER = (
    "| Round | Commit | Model | Effort | Evidence | Overall | "
    + " | ".join(c.replace("_", " ").capitalize() for c in CATEGORIES)
    + " |\n|"
    + "---|" * (6 + len(CATEGORIES))
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="The judge set")
    args = parser.parse_args()
    root = args.root.resolve()
    manifest = json.loads((root / "manifest.json").read_text())
    runs = {}
    if (root / "judge.json").is_file():
        runs = json.loads((root / "judge.json").read_text())
    named = root / "out.txt"
    if named.is_file():
        answer = read_answer([root / "out-last.txt", named], "scores")
        judge = runs.get("named") or header(named)
        answer["judge"] = {**judge, "commit": manifest["commit"]}
        (root / "out.json").write_text(json.dumps(answer, indent=2) + "\n")
        print(root / "out.json")
        print(HEADER)
        print(table_row(answer, manifest, judge, root.name))
    blind = beside(root, "blind-out.txt")
    if blind.is_file():
        key = json.loads(beside(root, "blind-key.json").read_text())
        answer = read_answer([beside(root, "blind-last.txt"), blind], "pairs")
        result = summary(unblind(answer, key))
        judge = {**(runs.get("blind") or header(blind)), "commit": manifest["commit"]}
        out = beside(root, "blind.json")
        out.write_text(
            json.dumps(
                {"judge": judge, "unblinded": result, "answer": answer}, indent=2
            )
            + "\n"
        )
        print(out)
        print(
            f"{'axis':18} {'FC mean':>8} {'FC min':>7} {'GASP mean':>10} {'GASP min':>9}"
        )
        for axis in AXES:
            fc, ref = result["fc"][axis], result["gasp"][axis]
            print(
                f"{axis:18} {fc['mean']!s:>8} {fc['min']!s:>7} "
                f"{ref['mean']!s:>10} {ref['min']!s:>9}"
            )
    if not named.is_file() and not blind.is_file():
        sys.exit(f"No judge output for {root}")


if __name__ == "__main__":
    main()
