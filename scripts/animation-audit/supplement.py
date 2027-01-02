# /// script
# requires-python = ">=3.11"
# dependencies = ["pillow>=10.1"]
# ///
"""Supplementary takes and derived sheets for the judge set. judge_set.py
records and checks these. Most of the worst defects show in them first:
deaths in other stances, stance changes, stress takes, the ghillie at
speed, the other weapons, speech, a mixed line and the binocular cycle."""

import itertools
import json
import math
import shutil
import subprocess as sp
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont, ImageStat

sys.dont_write_bytecode = True
import sequence as seq
from compare import ROOT, capture, controls, fingerprint

WEATHER = "day,clear,sun50"


def take(
    frames,
    turn=90,
    distance=3.8,
    pitch=-12,
    x=-0.65,
    y=0,
    height=1.75,
    speed=0,
    first=0,
    track=None,
    plan=None,
    death=None,
    **extra,
):
    """One fixed-clock take of a soldier at the origin, seen from the side.
    death counts frames from the hit to the end of the take."""
    env = controls(
        str(turn),
        distance,
        pitch,
        frames,
        first,
        FC_PARADE_X=str(x),
        FC_SHOT_WEATHER=WEATHER,
        **extra,
    )
    env.update(
        FC_SHOT=f"{-1.9 - x},{y},0,0,{pitch}",
        FC_SHOT_GAIT=f"{speed},{height},0,{distance}",
    )
    if track is not None:
        env["FC_PARADE_SEQUENCE"] = json.dumps(track, separators=(",", ":"))
    if plan:
        env.update(FC_PARADE_PLAN=plan, FC_PARADE_TRACK="1")
    elif speed:
        env.update(FC_PARADE_MOVE="1", FC_PARADE_TRACK="1")
    if death is not None:
        env.update(FC_PARADE_DEATH=str(frames - 1 - death), FC_PARADE_FALL="chest,0")
    return env


def gun(action, reload=False, side=False):
    """Aim, one shot and, for the launcher, the reload after it."""
    track = {"action": action, "aim": [10, 41], "fire": [32, 33]}
    if reload:
        track["reload"] = 36
    if side:
        return take(171 if reload else 54, 270, 3.35, -12, -0.67, track=track)
    if reload:
        return take(171, 135, 2.7, -13, -0.55, track=track)
    return take(54, 214 if action == "pistol" else 227, 1.8, -8, -0.37, track=track)


def stairs_death():
    env = seq.inputs(seq.terrain_case("stairs"), "rifleman", "side")
    env.update(
        FC_PARADE_DEATH="98",
        FC_PARADE_FALL="chest,0",
        FC_SHOT_SETTLE="310",
        FC_SHOT_FRAMES="160",
        FC_PARADE_PLAN="0.375:0:0;1.6875:1.4:0;4:0:0",
    )
    return env


def mixed_line():
    env = take(
        151,
        168,
        13,
        -9,
        0,
        track={"aim": [100, 139]},
        plan="0.5:0:0;1.9:1.4:0;3:0:0",
    )
    env.update(FC_PARADE_COUNT="16", FC_SHOT="0,0,13,0,-9")
    return env


MAGAZINE = seq.ACTIONS["magazine"]["track"]
SPEECH = "Contact front, move back"
CASES = {
    # Stand, drop prone at 0.2 s, stand up again at 2.35 s.
    "prone-return": take(
        130, 90, 3.55, -13, -0.55, FC_PARADE_STANCE="0.2:stand;2.15:prone;2:stand"
    ),
    "reload-prone": take(103, 104, 2.2, -32, -0.22, height=0.68, track=MAGAZINE),
    "reload-prone-low": take(
        103,
        260,
        1.65,
        -4,
        -0.56,
        y=-1.06,
        height=0.68,
        track=MAGAZINE,
        FC_PARADE_GROUND="1",
    ),
    "binocular-cycle": take(
        265,
        132,
        2,
        -7,
        -0.4,
        track={"action": "reload", "binoculars": [9, 205], "aim": [48, 137]},
    ),
    "m18": gun("pistol"),
    "sopmod": gun("sopmod"),
    "launcher": gun("rocket", True),
    "launcher-side": gun("rocket", True, True),
    "death-running": take(136, 270, 5, -11, -1, plan="0.9375:3.5:0;4:0:0", death=27),
    "death-crouched": take(120, 105, 4, -15, -0.7, height=1.25, death=15),
    "death-prone": take(120, 90, 4, -19, -0.7, height=0.68, death=15),
    "death-stairs": stairs_death(),
    "death-reload": take(
        146, 125, 4, -13, -0.8, track={"fire": [6, 7], "reload": 16}, death=45
    ),
    "ghillie-walk": take(69, 270, 3.8, -11, -0.65, speed=1.4, first=1),
    "ghillie-run-full": take(65, 270, 4.0, -13, -1.05, speed=3.5, first=1),
    "ghillie-crawl": take(88, 255, 3.5, -21, -0.65, height=0.68, speed=0.55, first=1),
    "mixed-line": mixed_line(),
    **{
        "stress-" + k: seq.inputs(
            case, "rifleman", "difficult" if k == "movement" else "close"
        )
        for k, case in seq.ADVERSARIAL.items()
    },
    "pivot": take(
        106, 270, 5, -10, -0.85, plan="0.25:0:0;1.125:3.23:0;0.6875:0:261.8;1.5:3.23:0"
    ),
    **{
        f"speech-{d}m": take(
            177, 180, d, -16 if d == 1 else -6, 0, first=2, FC_SAY=SPEECH
        )
        for d in (1, 5)
    },
}
MAPS = {"death-stairs": "waldau"}


def require(value, message):
    if not value:
        raise ValueError(message)


def check_take(name, tracks, env):
    """Fail unless the take shows what its sheet claims: a fall after the
    hit, a stair crossed, a blink, a completed exchange and so on."""
    rows = next(iter(tracks.values()))
    inputs = [r["input"] for r in rows]
    n = len(rows)
    require(
        n == int(env["FC_SHOT_FRAMES"])
        and all(
            r["fps"] == 30 and r["pose_frame"] == r["frame"] == 151 + i
            for i, r in enumerate(rows)
        ),
        name + " clock",
    )
    require(
        all(b["tick"] - a["tick"] in (2, 3) for a, b in itertools.pairwise(rows)),
        name + " tick gap",
    )
    if name.startswith("stress-"):
        seq.analyze(rows)
        seq.verify(rows, seq.ADVERSARIAL[name.removeprefix("stress-")])
    elif name.startswith("death-"):
        hit = n - 1 - int(env["FC_PARADE_DEATH"])
        require(
            rows[hit - 1]["alive"] and not any(r["alive"] for r in rows[hit:]),
            name + " fall",
        )
        if name == "death-running":
            require(math.hypot(*inputs[hit - 1]["speed"]) > 3, "running momentum")
        if name == "death-stairs":
            ys = [p["feet"][1] for p in inputs[:hit]]
            require(max(ys) - min(ys) > 0.2, "no stair crossed before hit")
        if name == "death-reload":
            require(inputs[hit - 1]["reload"] > 0, "no interrupted reload")
    elif name.startswith("speech"):
        aperture = [sum(r["lids"]) / 2 for r in rows]
        # ARKit is the final 52 weights. Base shapes precede it.
        jaw = [r["weights"][-52:][17] for r in rows]
        require(max(jaw) - min(jaw) > 0.03, "no visible jaw activation")
        require(max(aperture) - min(aperture) > 3, "missing blink")
    elif name == "mixed-line":
        require(
            set(tracks) == set(range(1, 17))
            and all(
                t[112]["input"]["aim"]
                and math.hypot(*t[45]["input"]["speed"]) > 1
                and math.hypot(*t[91]["input"]["speed"]) < 0.1
                for t in tracks.values()
            ),
            name,
        )
    elif name == "prone-return":
        require(
            inputs[0]["height"] > 1.7
            and inputs[45]["height"] < 0.7
            and inputs[-1]["height"] > 1.7,
            "missing drop or return",
        )
    elif name.startswith("reload-prone"):
        # The prone prop samples magazine_phase directly when the supporting
        # elbow stays planted. The standing hand clock can stay at zero.
        require(all(p["height"] < 0.7 for p in inputs), "prone height")
        require(
            inputs[8]["shot"]
            and inputs[7]["ammo"] == 1
            and inputs[8]["ammo"] == 0
            and inputs[22]["reload"] > 1.4
            and inputs[-1]["reload"] == 0
            and inputs[-1]["ammo"] > 0,
            "prone exchange",
        )
    elif name == "binocular-cycle":
        require(
            inputs[65]["glasses"]
            and inputs[65]["aim"]
            and rows[132]["ads"] >= 0.98
            and rows[201]["ads"] <= 0.02
            and inputs[201]["glasses"]
            and not inputs[201]["aim"]
            and not inputs[-1]["glasses"],
            name,
        )
    elif name in ("m18", "sopmod", "launcher", "launcher-side"):
        require(
            [i for i, p in enumerate(inputs) if p["shot"]] == [32]
            and inputs[32]["aim"]
            and inputs[32]["pistol"] == (name == "m18")
            and inputs[32]["rocket"] == name.startswith("launcher"),
            name,
        )
        if name.startswith("launcher"):
            require(
                inputs[50]["reload"] > 0
                and inputs[-1]["reload"] == 0
                and inputs[-1]["ammo"] > inputs[33]["ammo"],
                name + " reload",
            )


def record(out, game, cfg, name):
    """Capture, check and keep one take in out/supplement/<name>/."""
    folder = out / "supplement" / name
    folder.mkdir(parents=True)
    env = CASES[name]
    slug = MAPS.get(name, "range")
    print("Recording", name, flush=True)
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as work:
        raw = Path(work) / "raw"
        try:
            capture(raw, ROOT, game, cfg, env, slug)
        finally:
            if (raw / "game.log").exists():
                shutil.copyfile(raw / "game.log", folder / "game.log")
        tracks = seq.load(raw, 0, ROOT / "assets/kit/torso.glb")
        check_take(name, tracks, env)
        rows = next(iter(tracks.values()))
        seq.encode(raw, rows, folder / "take.mp4")
        with (folder / "trace.jsonl").open("w") as trace:
            for t in tracks.values():
                for r in t:
                    print(json.dumps(r, separators=(",", ":")), file=trace)
    (folder / "capture.json").write_text(
        json.dumps(
            {
                "inputs": env,
                "map": slug,
                "actors": len(tracks),
                "binary": fingerprint(Path(game)),
            },
            indent=2,
        )
        + "\n"
    )
    print("Verified", name, flush=True)


# All sampling is by decoded frame index, including the final unnumbered
# still. The whole 30 Hz take stays on disk for adjacent-frame review.
def samples(path, indices, box, width, height, fps=30):
    left, top, right, bottom = box
    expr = "+".join(f"eq(n\\,{i})" for i in indices)
    vf = (
        f"fps={fps},select={expr},crop={right - left}:{bottom - top}:{left}:{top},"
        f"scale={width}:{height}:flags=lanczos"
    )
    data = sp.check_output(
        [
            "ffmpeg",
            "-v",
            "error",
            "-xerror",
            "-nostdin",
            "-threads",
            "3",
            "-i",
            path,
            "-vf",
            vf,
            "-fps_mode",
            "passthrough",
            "-pix_fmt",
            "rgb24",
            "-f",
            "rawvideo",
            "-",
        ]
    )
    step = width * height * 3
    require(len(data) == step * len(indices), f"{path} incomplete video")
    tiles = []
    for j, i in enumerate(indices):
        im = Image.frombytes("RGB", (width, height), data[j * step : (j + 1) * step])
        stat = ImageStat.Stat(im.convert("L"))
        require(
            stat.mean[0] > 6 and stat.stddev[0] > 3, f"{path} blank at {i / fps:.3f}"
        )
        tiles.append(im)
    return tiles


def grid(path, tiles, labels, cols, colors=None):
    w, h = tiles[0].size
    rows = math.ceil(len(tiles) / cols)
    page = Image.new("RGB", (cols * (w + 2), rows * (h + 31)), "#101820")
    draw = ImageDraw.Draw(page)
    font = ImageFont.load_default(size=17)
    for i, (im, label) in enumerate(zip(tiles, labels, strict=True)):
        x, y = i % cols * (w + 2), i // cols * (h + 31)
        page.paste(im, (x, y + 29))
        draw.text(
            (x + 8, y + 4), label, font=font, fill=colors[i] if colors else "#ffda95"
        )
    page.save(path, quality=95, subsampling=0)


# Derived sheets that reuse another group's movie.
ALIASES = {
    "reload-standing": "actions/magazine-rifleman-close/take.mp4",
    "pin-pull": "actions/throw-rifleman-close/take.mp4",
    "grenade": "actions/throw-rifleman-close/take.mp4",
    "grenade-side": "actions/throw-rifleman-side/take.mp4",
    "death-standing": "motion/death-front.mp4",
}


def film(out, name):
    if name in ALIASES:
        return out / ALIASES[name]
    if (out / "motion" / f"{name}.mp4").is_file():
        return out / "motion" / f"{name}.mp4"
    return out / "supplement" / name / "take.mp4"


def panel(out, name, source, indices, box, cols=5, width=390):
    indices = sorted(set(indices))
    height = round(width * (box[3] - box[1]) / (box[2] - box[0]))
    tiles = samples(film(out, source), indices, box, width, height)
    labels = [f"{i / 30:.2f} s     f{i}" for i in indices]
    grid(out / f"{name}.jpg", tiles, labels, cols)


def layout(out, name, env):
    """Frames and crop for one supplementary take's sheet: every fifth frame
    plus the moments its check cares about."""
    n = int(env["FC_SHOT_FRAMES"])
    ix = [*range(0, n, 5), n - 1]
    box, cols, width = (240, 0, 1890, 1440), 6, 365
    if name.startswith("speech"):
        trace = out / "supplement" / name / "trace.jsonl"
        lids = [sum(json.loads(r)["lids"]) for r in trace.open()]
        blink = min(range(n), key=lids.__getitem__)
        ix = [*range(0, n, 6), *range(max(0, blink - 4), min(n, blink + 6))]
        far = (1206, 544, 1340, 678)
        box, width = ((986, 224, 1506, 744) if name == "speech-1m" else far), 316
    elif name.startswith("stress-"):
        box = (0, 0, 2080, 1440)
        if name == "stress-weapon":
            ix = [
                *(0, 10, 20, 30, 39, 50, 59, 68, 78, 87, 98),
                *range(109, 131, 3),
                *(138, 146, 155, 164, 165, 170, 180, 190, 202, 207, 208, 210),
                *(215, 220, 230, 245, 268, 293),
            ]
    elif name == "mixed-line":
        ix = [0, 14, 24, 37, 48, 62, 72, 80, 93, 100, 107, 117, 131, 150]
        box, cols, width = (0, 346, 2560, 820), 1, 2240
    elif name == "prone-return":
        ix = [0, *range(5, 23), 35, 56, *range(69, 88), 100, 129]
    elif name.startswith("reload-prone"):
        ix = [0, 8, 18, 22, *range(29, 78, 2), 85, 95, 102]
        box = (330, 330, 1860, 1160)
        if name == "reload-prone-low":
            ix = [0, 8, 22, 30, *range(33, 55), 58, 63, 69, 72, 78, 84, 95, 102]
            box = (840, 424, 1870, 1260)
    elif name == "binocular-cycle":
        ix = [
            *(0, 8),
            *range(9, 115, 5),
            *(121, 128, 136),
            *range(137, 206, 5),
            *range(206, 250, 4),
            *(256, 264),
        ]
        box = (380, 276, 1530, 1326)
    elif name in ("m18", "sopmod"):
        ix = [0, 8, 10, 12, 15, 18, 22, 27, 30, 31, 32, 33, 34, 36, 39, 41, 43, 46]
        ix += [49, 53]
        box, cols, width = (512, 318, 1840, 1260), 5, 430
    elif name.startswith("launcher"):
        ix = [
            *(0, 10, 16, 24, 31, 32, 33, 36),
            *range(39, 70, 3),
            *(74, 80, 87, 94, 101, 108, 115, 122, 129, 135, 138, 141, 144),
            *(146, 148, 150, 152, 156, 162, 165, 170),
        ]
        box = (200, 132, 1920, 1312)
    elif name.startswith("death"):
        hit = n - 1 - int(env["FC_PARADE_DEATH"])
        ix += [hit - 1, hit, hit + 1, hit + 2, hit + 3]
        box = {
            "death-stairs": (470, 300, 1520, 1270),
            "death-prone": (420, 420, 1680, 1032),
        }.get(name, (440, 240, 1800, 1130))
    elif name == "ghillie-crawl":
        box = (460, 414, 1690, 1060)
    elif name.startswith("ghillie-"):
        box = (506, 258, 1710, 1128)
    return ix, box, cols, width


def sheets(out, names):
    """Sheets for the recorded supplementary takes and the derived views."""
    for name in names:
        ix, box, cols, width = layout(out, name, CASES[name])
        panel(out, name, name, ix, box, cols, width)
    made = list(names)
    if (out / ALIASES["reload-standing"]).is_file():
        panel(
            out,
            "reload-standing",
            "reload-standing",
            [0, 8, 22, *range(30, 79, 2), 90, 102],
            (218, 210, 1490, 1360),
        )
        made.append("reload-standing")
    if (out / ALIASES["grenade"]).is_file():
        panel(
            out, "pin-pull", "pin-pull", range(34, 54), (790, 606, 1410, 1126), 5, 420
        )
        marks = film(out, "grenade").with_name("measurements.json")
        release = json.loads(marks.read_text())["events"]["release"]
        around = range(release - 4, release + 5)
        panel(
            out,
            "grenade",
            "grenade",
            [0, 8, 20, *range(26, 59, 2), 70, 88, 98, 99, *range(100, 120, 2)]
            + [*around, 137, 161, 182, 204],
            (130, 0, 1990, 1440),
        )
        panel(
            out,
            "grenade-side",
            "grenade-side",
            [0, 8, 20, 36, 44, 55, 67, 84, 98, *range(99, 119, 2), *around]
            + [131, 145, 167, 186, 204],
            (0, 0, 2110, 1440),
        )
        made += ["pin-pull", "grenade", "grenade-side"]
    if (out / ALIASES["death-standing"]).is_file():
        panel(
            out,
            "death-standing",
            "death-standing",
            [0, 8, 9, 10, 11, 12, 14, *range(16, 87, 4)],
            (0, 0, 2080, 1440),
        )
        made.append("death-standing")
    return made


# Movement, take, first frame, GASP frame and crop for each side-by-side.
# Each pair keeps its own clock, ten samples 0.1 s apart. The trailer has no
# rest-to-walk or full halt: compare the push and the brake.
GASP = {
    "walk": ("ghillie-walk", 10, 71, (624, 200, 1624, 1200)),
    "start": ("start-turn-stop", 38, 45, (856, 268, 1856, 1268)),
    "stop": ("start-turn-stop", 84, 39, (856, 268, 1856, 1268)),
    "turn": ("turn-in-place", 6, 76, (716, 234, 1876, 1394)),
    "pivot": ("pivot", 37, 40, (580, 228, 1490, 1138)),
}


def gasp(out, refs):
    made = []
    for move, (name, first, ref, box) in GASP.items():
        if not film(out, name).is_file():
            continue
        ours = [first + 3 * j for j in range(10)]
        theirs = [3 * (ref + j) for j in range(10)]
        left = samples(film(out, name), ours, box, 394, 394)
        right = samples(refs / "gasp.mp4", theirs, (420, 0, 1500, 1080), 394, 394)
        tiles, labels, colors = [], [], []
        for j in range(10):
            tiles += [left[j], right[j]]
            labels += [f"FC   {move}    {ours[j] / 30:.2f} s"]
            labels += [f"GASP    {theirs[j] / 30:.2f} s"]
            colors += ["#80e5d7", "#ffc475"]
        grid(out / f"gasp-{move}.jpg", tiles, labels, 4, colors)
        made.append(f"gasp-{move}")
    return made
