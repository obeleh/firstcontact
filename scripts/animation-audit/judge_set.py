# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Capture the whole judge set from one build: the still and motion sheets,
the unbroken takes, the remote weapon actions, the supplementary takes, the
GASP side-by-sides, the A/B against a baseline, the blind packet and the
named prompt. Never runs a judge; scripts/animation-audit/judge.py does."""

import argparse
import hashlib
import json
import os
import random
import re
import subprocess as sp
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw, ImageStat

sys.dont_write_bytecode = True
import compare
import supplement
from blind import check_local, check_sealed, key_file, packet
from compare import ROOT, SLOT, capture, controls, revision, settings
from results import last_object
from sequence import ACTIONS, ACTORS, JUDGE, VIEWS, encode, record


def still(turns, distance, pitch, *, first=0, count=1, height=1.8, **extra):
    # Even single stills need FC_SHOT_FRAMES to enable the manual clock.
    env = controls(turns, distance, pitch, 1, first, **extra)
    env.update(
        FC_SHOT_SETTLE="300",
        FC_PARADE_COUNT=str(count),
        FC_SHOT_GAIT=f"0,{height},0,{distance}",
        FC_PARADE_X="0",
    )
    return env


def motion(turn, distance, frames, *, speed=0, pitch=-6, first=0, x=0, **extra):
    env = controls(str(turn), distance, pitch, frames, first, **extra)
    env.update(
        FC_SHOT_GAIT=f"{speed},1.75,0,{distance}",
        FC_PARADE_X=str(x),
        FC_PARADE_MOVE="1",
    )
    return env


def face(shape):
    return still("180;150", 0.9, 0, first=2, FC_FACE=shape)


# Keep repeated final angles for matching the old tile numbers.
BODY = (0.25, 0.1, 0.75, 0.95)
CROUCH = (0.25, 0.2, 0.75, 0.95)
PRONE = (0.15, 0.3, 0.85, 0.85)
GLASS = (0.25, 0.05, 0.75, 0.9)
FACE = (0.3, 0.1, 0.7, 0.8)
STAGGER = (0.2, 0.05, 0.8, 0.95)
ANGLES = "180;135;90;0;0"
BINOS = {"FC_SHOT_BINOCULARS": "1", "FC_PARADE_ADS": "1"}
HITS = {"FC_SHOT_HITBOXES": "1"}
TRACK = {"FC_PARADE_TRACK": "1"}
GHOST = {"FC_PARADE_REFERENCE": "m_turn_left_90"}
FALL = {"x": -0.9, "pitch": -12, "FC_PARADE_DEATH": "80"}

# Output stem -> tile height and (crop, controls) per row.
STILLS = {
    "variants": (
        420,
        [
            *((BODY, still(ANGLES, 2.6, -6, first=i)) for i in range(3)),
            ((0.1, 0.2, 0.9, 0.8), still("160;160", 8, -4, count=3)),
        ],
    ),
    "stances": (
        420,
        [
            (CROUCH, still("90;135;180;0;0", 2.4, -15, height=1.25)),
            (PRONE, still("90;135;180;0;0", 2.6, -25, height=0.5)),
        ],
    ),
    "hitboxes-crouch-prone": (
        420,
        [
            (CROUCH, still("90;135;180;180", 2.4, -12, height=1.25, **HITS)),
            (PRONE, still("90;90", 2.6, -20, height=0.5, **HITS)),
        ],
    ),
    "binoculars": (
        420,
        [
            (GLASS, still("180;135;90;90", 1.8, -3, FC_SHOT_BINOCULARS="1")),
            (GLASS, still("180;135;90;90", 1.8, -3, **BINOS)),
            (GLASS, still("135;135", 1.8, -3, **BINOS, **HITS)),
        ],
    ),
    "ghillie-head": (560, [((0.2, 0, 0.8, 0.9), still(ANGLES, 1.2, -2, first=1))]),
    "prone-boots": (
        560,
        [((0.1, 0.1, 0.9, 0.95), still("20;340;340", 1.6, -35, height=0.4))],
    ),
    "helmet-back": (560, [((0.2, 0, 0.8, 0.8), still("300;320;320", 1.3, 0, **BINOS))]),
    "wrist": (560, [((0.2, 0.05, 0.8, 0.9), still("90;135;135", 1.2, -4))]),
    "face-in-game": (
        560,
        [
            (FACE, still("180;150;150", 0.9, 0, first=2)),
            (FACE, still("180;150", 0.9, 0, first=2, FC_PARADE_FLINCH="head,0")),
            (FACE, still("180;180", 0.9, 0)),
        ],
    ),
    "face-shapes": (
        560,
        [
            (FACE, face("jawOpen=0.6")),
            (
                FACE,
                face(
                    "mouthSmileLeft=0.7,mouthSmileRight=0.7,cheekSquintLeft=0.4,cheekSquintRight=0.4"
                ),
            ),
            (
                FACE,
                face(
                    "browDownLeft=0.8,browDownRight=0.8,eyeSquintLeft=0.6,eyeSquintRight=0.6,"
                    "mouthStretchLeft=0.5,mouthStretchRight=0.5,jawOpen=0.25"
                ),
            ),
            (FACE, still("180;150", 0.9, 0, FC_FACE="jawOpen=0.5")),
        ],
    ),
    "stagger": (
        420,
        [
            (STAGGER, still("90;135", 2.6, -8, FC_PARADE_FLINCH="chest,270")),
            (STAGGER, still("180;225", 2.6, -8, FC_PARADE_FLINCH="chest,90")),
        ],
    ),
    "ready-stance": (
        560,
        [((0.1, 0.15, 0.9, 0.9), still("90;150;150", 3.2, -8, count=3))],
    ),
    "sixteen": (900, [((0, 0, 1, 1), still("150;150", 12, -4, count=16))]),
    "antenna": (
        640,
        [((0.15, 0, 0.85, 0.8), still("0;300;300", 1.5, 2, FC_SHOT_BINOCULARS="1"))],
    ),
}

# Output stem -> controls, sampling interval, columns, crop. The crossings
# and falls keep the whole path: a central crop loses the start of the
# crossing and the end of the falls.
WIDE = (0.2, 0.15, 0.8, 0.95)
CROSSING = (0, 0.139, 0.738, 1)
FALLING = (0, 0.09, 0.6875, 1)
MOTION = {
    "face-motion": (motion(180, 0.9, 120, first=2), 4, 6, (0.38, 0.3, 0.62, 0.74)),
    "walk-motion": (motion(270, 3.5, 60, speed=1.4), 4, 5, CROSSING),
    "run-motion": (motion(270, 4.5, 45, speed=3.5), 3, 5, CROSSING),
    "walk-front-motion": (motion(180, 4, 40, speed=1.4, **TRACK), 4, 5, WIDE),
    "death-front": (
        motion(150, 3.2, 90, FC_PARADE_FALL="chest,0", **FALL),
        6,
        5,
        FALLING,
    ),
    "death-back": (
        motion(150, 3.2, 90, FC_PARADE_FALL="chest,180", **FALL),
        6,
        5,
        (0, 0.09, 0.8125, 1),
    ),
    "death-side": (
        motion(90, 3.2, 90, x=-1.3, FC_PARADE_DEATH="80", FC_PARADE_FALL="chest,90"),
        6,
        5,
        FALLING,
    ),
    "ghillie-run": (motion(270, 2.6, 50, speed=3.5, first=1, **TRACK), 3, 5, WIDE),
    "ghillie-wind": (motion(150, 1.4, 40, first=1), 3, 5, (0.3, 0, 0.7, 0.75)),
    "ghillie-approach": (motion(180, 5, 60, first=1, speed=1.4, **TRACK), 4, 5, WIDE),
    "turn-ghost": (motion(90, 3.5, 75, x=0.65, **GHOST), 4, 5, WIDE),
    "turn-in-place": (motion(180, 3, 45, FC_PARADE_SPIN="70"), 3, 5, WIDE),
    "aim-sweep": (
        motion(150, 3, 60, FC_PARADE_SPIN="40", FC_PARADE_ADS="1"),
        4,
        5,
        WIDE,
    ),
    "walk-feet": (
        motion(270, 2, 40, speed=1.4, pitch=-13, x=-0.7, **TRACK),
        2,
        5,
        (0.2, 0.72, 0.5, 1),
    ),
    "turn-feet": (
        motion(180, 2.2, 60, pitch=-14, x=-0.7, **TRACK, **GHOST),
        3,
        5,
        (0.1, 0.3, 0.55, 1),
    ),
    "start-turn-stop": (
        motion(240, 4, 150, FC_PARADE_PLAN="0.5:0:0;0.9:0:100;1.6:1.4:0;1.5:0:0"),
        5,
        6,
        WIDE,
    ),
}


def frames(raw, env):
    n = int(env["FC_SHOT_FRAMES"])
    last = int(env["FC_SHOT_SETTLE"])
    names = [f"shot-0-{i:04}.png" for i in range(last - n + 1, last)]
    names.extend(
        f"shot-{i}.png" for i, _ in enumerate(env["FC_PARADE_TURN"].split(";"))
    )
    if set(raw.glob("shot-*.png")) != {raw / name for name in names}:
        raise ValueError(
            f"{raw.name} expected {len(names)} frames including final still"
        )
    return [raw / name for name in names]


def tile(path, box, height=None):
    with Image.open(path) as im:
        if im.size != (2560, 1440):
            raise ValueError(f"Unexpected size {im.size} for {path}")
        crop = im.crop(tuple(int(k * s) for k, s in zip(box, im.size * 2, strict=True)))
    aspect = crop.width / crop.height
    return crop.resize(
        (int(height * aspect), height) if height else (480, int(480 / aspect))
    )


def sheet(rows, path):
    width = max(sum(t.width for t in row) for row in rows)
    height = rows[0][0].height
    page = Image.new("RGB", (width, height * len(rows)))
    for i, row in enumerate(rows):
        x = 0
        for t in row:
            page.paste(t, (x, i * height))
            x += t.width
    page.save(path)


def render(out, game, cfg, name):
    start = time.monotonic()
    rows = []
    moving = name in MOTION
    if moving:
        env, every, cols, box = MOTION[name]
        sources = [(box, env)]
    else:
        height, sources = STILLS[name]
    for j, (box, env) in enumerate(sources):
        label = f"{name}-{j + 1}"
        with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as scratch:
            raw = Path(scratch) / label
            try:
                capture(raw, ROOT, game, cfg, env)
            finally:
                log = raw / "game.log"
                if log.exists():
                    (out / "logs" / f"{label}.log").write_bytes(log.read_bytes())
            images = frames(raw, env)
            if moving:
                tiles = []
                for i in range(0, len(images), every):
                    t = tile(images[i], box)
                    ImageDraw.Draw(t).text((8, 8), f"{i / 30:.2f} s", fill="yellow")
                    tiles.append(t)
                rows = [tiles[i : i + cols] for i in range(0, len(tiles), cols)]
                timeline = [
                    {"frame": 151 + i, "image": p.name} for i, p in enumerate(images)
                ]
                encode(raw, timeline, out / "motion" / f"{name}.mp4")
            else:
                rows.append([tile(p, box, height) for p in images])
            if j == len(sources) - 1:
                sheet(rows, out / f"{name}.png")
    elapsed = round(time.monotonic() - start, 2)
    print(f"{name}.png {elapsed}s", flush=True)
    return elapsed


def run_sequence(out, game):
    start = time.monotonic()
    record(out / "sequence", game, {"": JUDGE}, ACTORS, VIEWS)
    return round(time.monotonic() - start, 2)


def run_actions(out, game):
    start = time.monotonic()
    record(out / "actions", game, ACTIONS, ["rifleman"], VIEWS)
    return round(time.monotonic() - start, 2)


def run_supplement(out, game, cfg, name):
    start = time.monotonic()
    supplement.record(out, game, cfg, name)
    return round(time.monotonic() - start, 2)


def run_ab(out, game, cfg, baseline):
    """The baseline build beside this one at the same inputs: the judge
    set's motion sheets, the sight raise and the face sheet. The baseline
    renders on this build's map data; the manifest keeps its own digest."""
    start = time.monotonic()
    folder = out / "ab"
    folder.mkdir()
    hashes = [baseline, revision("HEAD")]
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as work:
        tree = Path(work) / "baseline"
        app = tree / compare.build(baseline, tree)
        manifest = {
            "settings": cfg,
            "inputs": {},
            "builds": {
                label: {"sha": sha, "executable_sha256": compare.fingerprint(Path(b))}
                for label, sha, b in zip(compare.LABELS, hashes, [app, game])
            },
        }
        compare.run(
            [tree, ROOT],
            [app, game],
            hashes,
            cfg,
            folder,
            manifest,
            list(compare.JUDGE_AB),
            "rifleman",
            "side",
            candidate_maps=True,
        )
    return round(time.monotonic() - start, 2)


# Evidence groups, in the order the score table lists them. gasp and blind
# are derived from the others.
GROUPS = ("sheets", "sequence", "actions", "supplement", "gasp", "ab", "blind")
CAPTURED = ("sheets", "sequence", "actions", "supplement", "ab")
DERIVED = {
    "reload-standing": "actions",
    "pin-pull": "actions",
    "grenade": "actions",
    "grenade-side": "actions",
    "death-standing": "sheets",
}
GASP_NEEDS = {
    "walk": "supplement",
    "start": "sheets",
    "stop": "sheets",
    "turn": "sheets",
    "pivot": "supplement",
}


def evidence(captured):
    """Every group the captured groups produce."""
    groups = set(captured)
    if {"sheets", "supplement"} <= groups:
        groups.add("gasp")
    if {"sheets", "sequence"} <= groups:
        groups.add("blind")
    return [g for g in GROUPS if g in groups]


def expected_images(out, groups):
    """Every sheet the groups must have produced, relative to out."""
    files = set()
    if "sheets" in groups:
        files |= {f"{k}.png" for k in (*STILLS, *MOTION)}
    for group, count in (("sequence", 9), ("actions", 12)):
        if group in groups:
            names = json.loads((out / group / "manifest.json").read_text())["inputs"]
            if len(names) != count:
                raise ValueError(f"{group} has {len(names)} takes, expected {count}")
            files |= {f"{group}/{name}/events.jpg" for name in names}
    if "supplement" in groups:
        files |= {f"{k}.jpg" for k in supplement.CASES}
    files |= {f"{k}.jpg" for k, g in DERIVED.items() if g in groups}
    if "gasp" in groups:
        files |= {f"gasp-{k}.jpg" for k in GASP_NEEDS}
    if "blind" in groups:
        key = json.loads(key_file(out).read_text())
        files |= {f"blind/{pair}-{side}.jpg" for pair in key for side in "AB"}
    if "ab" in groups:
        files.add("ab/faces.png")
        events = json.loads((out / "ab/manifest.json").read_text())
        for case in (*compare.SHEETS, "raise"):
            for e in events[case]["events"]:
                files |= {
                    f"ab/{case}/{e['name']}{s}.png" for s in ("", "-1x", "-quarter")
                }
    return files


def inventory(out, groups):
    """Check that exactly the expected sheets exist and none is black or
    flat. Returns their sizes and brightness for the manifest."""
    found = {
        p.relative_to(out).as_posix()
        for p in out.rglob("*")
        if p.suffix.lower() in (".png", ".jpg", ".jpeg", ".webp") and p.is_file()
    }
    wanted = expected_images(out, groups)
    if found != wanted:
        raise ValueError(
            f"Sheet mismatch. Missing {sorted(wanted - found)}, extra {sorted(found - wanted)}"
        )
    if list(out.rglob("shot-*.png")):
        raise ValueError("Raw frames remain in the set")
    items = []
    for path in sorted(found):
        with Image.open(out / path) as im:
            im.load()
            size = im.size
            im.thumbnail((300, 300))
            stat = ImageStat.Stat(im.convert("L"))
        if stat.mean[0] <= 6 or stat.stddev[0] <= 3:
            raise ValueError(f"Black or flat sheet {path}")
        items.append(
            {
                "path": path,
                "size": size,
                "mean": round(stat.mean[0], 1),
                "sd": round(stat.stddev[0], 1),
            }
        )
    return items


LIMIT = re.compile(r"^#(\d+)\s+(\S.*)$")


def read_limits(path, extra):
    """Accepted limits as (issue, text) from the file and --limit values."""
    lines = path.read_text().splitlines() if path else []
    limits = []
    for line in [*lines, *extra]:
        line = line.strip()
        if not line or line == "#" or line.startswith("# "):
            continue
        match = LIMIT.match(line)
        if not match:
            raise ValueError(f"Expected '#<issue> <text>', got {line!r}")
        limits.append((int(match[1]), match[2]))
    return limits


def blocks(template):
    """Split judge.md into its body and its named optional blocks."""
    found = dict(
        re.findall(r"<!-- block ([\w-]+) -->\n(.*?)<!-- end -->\n?", template, re.S)
    )
    body = re.sub(
        r"<!-- block [\w-]+ -->\n.*?<!-- end -->\n?", "", template, flags=re.S
    )
    return body, {k: v.strip() for k, v in found.items()}


def bullets(items):
    return "\n".join(f"- {item}" for item in items)


INVENTORY = [
    ("Named sheets", lambda p: "/" not in p),
    ("Unbroken takes", lambda p: p.startswith("sequence/")),
    ("Remote weapon actions", lambda p: p.startswith("actions/")),
    ("Baseline comparison", lambda p: p.startswith("ab/")),
    (
        "Blind packet, for the separate first pass only",
        lambda p: p.startswith("blind/"),
    ),
]


def write_prompt(out, manifest):
    """prompt.md: judge.md with the rubric, the set's facts and the PM's
    inputs filled in, then the image inventory."""
    here = Path(__file__).resolve().parent
    body, optional = blocks(here.joinpath("judge.md").read_text())
    rubric = here.joinpath("rubric.md").read_text()
    rubric = re.sub(r"<!-- The blind pass stops here.*?-->\n", "", rubric)
    inputs = manifest["prompt"]
    fill = {
        "ROOT": str(out),
        "REFS": manifest["refs"],
        "COMMIT": manifest["commit"],
        "RUBRIC": rubric.strip(),
        "CHANGES": inputs["changes"].strip()
        or "- No change list was given. Judge the build as found.",
        "LIMITS": bullets(f"#{n} {text}" for n, text in inputs["limits"]) or "- None.",
        "NEW_EVIDENCE": "",
        "AB": "",
        "NOTES": "",
        "PREVIOUS": "There is no previous round to reconcile.",
        "PREVIOUS_SCORE": "",
    }
    if inputs["new_evidence"]:
        fill["NEW_EVIDENCE"] = optional["new-evidence"].replace(
            "@GROUPS@", ", ".join(inputs["new_evidence"])
        )
    if manifest.get("baseline"):
        traced = manifest.get("baseline_traced", True)
        fill["AB"] = (
            optional["ab"]
            .replace("@BASELINE@", manifest["baseline"][:10])
            .replace(
                "@AB_TRACES@",
                "Both builds are traced."
                if traced
                else "Only the candidate has traces, so the event markers and times come from it.",
            )
        )
    if inputs["notes"]:
        fill["NOTES"] = (
            "## Local reading\n\nUse these local files as needed:\n\n"
            + bullets(f"`{n}`" for n in inputs["notes"])
        )
    previous = inputs.get("previous")
    if previous:
        fill["PREVIOUS"] = optional["previous"].replace(
            "@DEFECTS@", str(previous["defects"])
        )
        commit = previous.get("commit")
        fill["PREVIOUS_SCORE"] = (
            f"The previous round scored {previous['overall']} overall"
            + (f" on `{commit[:10]}`." if commit else ".")
        )
    paths = [item["path"] for item in manifest.get("inventory", [])]
    listing = ["## Image inventory", "", "Paths are relative to the packet root."]
    for title, keep in INVENTORY:
        chosen = [p for p in paths if keep(p)]
        if chosen:
            listing += ["", f"### {title}", "", *(f"- `{p}`" for p in chosen)]
    fill["INVENTORY"] = "\n".join(listing)
    prompt = body
    for key, value in fill.items():
        prompt = prompt.replace(f"@{key}@", value)
    prompt = re.sub(r"\n{3,}", "\n\n", prompt)
    leftover = re.findall(r"@[A-Z_]+@", prompt)
    if leftover:
        raise ValueError(f"Unfilled placeholders {leftover}")
    (out / "prompt.md").write_text(prompt)


def prompt_inputs(args, parser):
    """The PM's inputs to the named prompt, and the previous round's answer."""
    limits = read_limits(args.limits, args.limit)
    changes = args.changes.read_text() if args.changes else ""
    previous = answer = None
    if args.previous:
        try:
            answer = last_object(args.previous.read_text(errors="replace"), "scores")
        except ValueError as e:
            parser.error(f"{args.previous}: {e}")
        previous = {
            "source": str(args.previous.resolve()),
            "overall": answer.get("overall"),
            "commit": answer.get("commit") or (answer.get("judge") or {}).get("commit"),
            "defects": len(answer.get("defects", [])),
        }
    notes = [str(p.resolve()) for p in args.notes]
    for note in args.notes:
        if not note.is_file():
            parser.error(f"Missing note {note}")
    bad = set(args.new_evidence) - set(GROUPS)
    if bad:
        parser.error(f"Unknown evidence groups {sorted(bad)}; choose from {GROUPS}")
    inputs = {
        "limits": limits,
        "changes": changes,
        "previous": previous,
        "notes": notes,
        "new_evidence": list(dict.fromkeys(args.new_evidence)),
    }
    return inputs, answer


def finish_prompt(out, manifest, previous):
    """Copy the previous answer into the packet as previous-out.json, write
    the prompt and check that nothing in the packet unblinds the blind pass."""
    if previous is not None:
        (out / "previous-out.json").write_text(json.dumps(previous, indent=2) + "\n")
    write_prompt(out, manifest)
    check_sealed(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path, help="New folder in local ignored scratch")
    parser.add_argument(
        "--refs",
        type=Path,
        default=ROOT / "tmp/gasp-ref",
        help="Local GASP footage: gasp.mp4, pivot.png, coat.png and traverse.png",
    )
    parser.add_argument(
        "--actions-only",
        action="store_true",
        help="Only the twelve row 4.4 observer takes",
    )
    parser.add_argument(
        "--only",
        choices=CAPTURED,
        action="append",
        default=[],
        help="Capture only these groups. The set is partial and cannot be judged.",
    )
    parser.add_argument(
        "--baseline", help="Also compare with this commit at the same inputs (ab/)"
    )
    parser.add_argument(
        "--previous",
        type=Path,
        help="The previous round's out.json or judge log, for reconciliation",
    )
    parser.add_argument(
        "--changes",
        type=Path,
        help="Markdown bullets: the changes since the previous round to verify",
    )
    parser.add_argument(
        "--limits",
        type=Path,
        default=Path(__file__).with_name("accepted-limits.txt"),
        help="Accepted limits, one '#<issue> <text>' per line",
    )
    parser.add_argument(
        "--limit", action="append", default=[], help="One more '#<issue> <text>'"
    )
    parser.add_argument(
        "--new-evidence",
        action="append",
        default=[],
        help="A group scored as a separate row this round, e.g. supplement",
    )
    parser.add_argument(
        "--notes", type=Path, action="append", default=[], help="Local reading"
    )
    parser.add_argument(
        "--prompt-only",
        action="store_true",
        help="Rewrite prompt.md of an existing set with new prompt inputs",
    )
    args = parser.parse_args()
    out, refs = args.out.resolve(), args.refs.resolve()
    os.chdir(ROOT)
    inputs, previous = prompt_inputs(args, parser)
    if args.prompt_only:
        manifest = json.loads((out / "manifest.json").read_text())
        manifest["prompt"] = inputs
        finish_prompt(out, manifest, previous)
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2))
        print(out / "prompt.md")
        return
    captured = list(args.only or CAPTURED)
    if not args.baseline:
        if "ab" in args.only:
            parser.error("--only ab needs --baseline")
        captured = [g for g in captured if g != "ab"]
    groups = evidence(captured)
    cfg = settings()
    required = [SLOT]
    if not args.actions_only and {"gasp", "blind"} & set(groups):
        required.extend(
            refs / f for f in ("pivot.png", "coat.png", "traverse.png", "gasp.mp4")
        )
    for path in required:
        if not path.is_file():
            parser.error(f"Missing local dependency {path}")
    check_local(out)
    if out.exists():
        parser.error(f"Choose a fresh output folder, {out} exists")
    if key_file(out).exists():
        parser.error(f"A blind key for this name exists: {key_file(out)}")
    baseline = revision(args.baseline) if args.baseline else None
    (ROOT / "tmp").mkdir(exist_ok=True)
    start = time.monotonic()
    commit = revision("HEAD")
    if sp.run(["git", "diff", "--quiet", "HEAD", "--"], check=False).returncode:
        parser.error("Capture from a clean checkout of the candidate commit")
    sp.run(
        [
            "cargo",
            "build",
            "--locked",
            "--release",
            "--bin",
            "first-contact",
            "--target-dir",
            ROOT / "target",
        ],
        env={**os.environ, "FC_ANIMATION_TRACE": "1"},
        check=True,
    )
    game = sp.check_output(
        ["scripts/background-app.sh", ROOT / "target/release/first-contact"], text=True
    ).strip()
    if args.actions_only:
        run_actions(out, game)
        print(out / "actions/index.html")
        return
    with Path(game).open("rb") as binary:
        digest = hashlib.file_digest(binary, "sha256").hexdigest()
    timings = {"build": round(time.monotonic() - start, 2)}
    out.mkdir(parents=True)
    (out / "motion").mkdir()
    (out / "logs").mkdir()
    manifest = {
        "commit": commit,
        "binary": digest,
        "refs": str(refs),
        "baseline": baseline,
        "evidence": groups,
        "partial": sorted(set(CAPTURED) - set(captured) - {"ab"}) or False,
        "prompt": inputs,
        "stills": STILLS,
        "motion": MOTION,
        "supplement": supplement.CASES,
        "seconds": timings,
    }
    if baseline:
        tree = sp.run(
            ["git", "cat-file", "-e", f"{baseline}:src/trace.rs"], check=False
        )
        manifest["baseline_traced"] = tree.returncode == 0

    def save():
        (out / "manifest.json").write_text(json.dumps(manifest, indent=2))

    save()
    # Reserve no slots during CPU work. Each game process acquires its own.
    begin = time.monotonic()
    with ThreadPoolExecutor(max_workers=6) as pool:
        jobs = {}
        if "ab" in captured:
            jobs["ab"] = pool.submit(run_ab, out, game, cfg, baseline)
        if "sequence" in captured:
            jobs["sequence"] = pool.submit(run_sequence, out, game)
        if "actions" in captured:
            jobs["actions"] = pool.submit(run_actions, out, game)
        sheets = [*STILLS, *MOTION] if "sheets" in captured else []
        extra = list(supplement.CASES) if "supplement" in captured else []
        for name in sheets:
            jobs[f"sheets/{name}"] = pool.submit(render, out, game, cfg, name)
        for name in extra:
            jobs[f"supplement/{name}"] = pool.submit(
                run_supplement, out, game, cfg, name
            )
        errors = []
        for name, job in jobs.items():
            try:
                timings[name] = job.result()
            except Exception as e:  # Report every failed take, then stop.
                errors.append(f"{name}: {e!r}")
    timings["capture_wall"] = round(time.monotonic() - begin, 2)
    save()
    if errors:
        raise RuntimeError("Failed captures:\n" + "\n".join(errors))
    for folder in ("sequence", "actions"):
        if folder in captured:
            run = json.loads((out / folder / "manifest.json").read_text())
            if run["commit"] != commit or run["binary"] != digest:
                raise RuntimeError(f"Mismatched {folder} recording")
    with Path(game).open("rb") as binary:
        if (
            revision("HEAD") != commit
            or settings() != cfg
            or hashlib.file_digest(binary, "sha256").hexdigest() != digest
        ):
            raise RuntimeError("Revision, game or settings changed during recording")
    begin = time.monotonic()
    supplement.sheets(out, extra)
    if "gasp" in groups:
        supplement.gasp(out, refs)
    timings["sheets_from_films"] = round(time.monotonic() - begin, 2)
    if "blind" in groups:
        begin = time.monotonic()
        packet(out, refs, "blind", random.SystemRandom())
        timings["blind"] = round(time.monotonic() - begin, 2)
    manifest["inventory"] = inventory(out, groups)
    finish_prompt(out, manifest, previous)
    timings["total"] = round(time.monotonic() - start, 2)
    save()
    print(out / "prompt.md", timings["total"], "seconds")
    if manifest["partial"]:
        print(
            "Partial set without", ", ".join(manifest["partial"]), "- not for judging"
        )


if __name__ == "__main__":
    main()
