# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10.1"]
# ///
"""Consecutive-frame A/B exports. Both sides use one screenshot counter."""

import argparse
import json
import math
import subprocess as sp
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont


def synchronized(tracks):
    a, b = tracks
    if not a or not b:
        if not (a or b):
            raise ValueError("Motion review needs at least one traced revision")
        return "One trace only. Identical scripted requests and checked frame names."
    for x, y in zip(a, b, strict=True):
        for key in (
            "image",
            "frame",
            "fps",
            "pose_frame",
            "actor",
            "tick",
            "intent",
            "input",
            "camera",
        ):
            if x[key] != y[key]:
                raise ValueError(f"Unmatched {key} at frame {x['frame']}")
    return "Both traces agree on clock, camera and inputs."


def paired(files, hashes, row, focus, observed):
    pair = Image.new("RGB", (1920, 584), "#10161d")
    draw = ImageDraw.Draw(pair)
    font = ImageFont.load_default(size=20)
    for i, (path, label, color) in enumerate(
        zip(files, ("Baseline", "Candidate"), ("#ffbf69", "#68e0bc"), strict=True)
    ):
        with Image.open(path) as raw:
            if raw.size != (2560, 1440):
                raise ValueError(f"{path}: expected a full 1440p frame")
            pair.paste(raw.resize((960, 540), Image.Resampling.LANCZOS), (960 * i, 44))
        draw.text(
            (960 * i + 15, 8), f"{label}   {hashes[i][:10]}", fill=color, font=font
        )
        marker = focus if label.lower() in observed else ""
        draw.text(
            (960 * i + 650, 8),
            f"#{row['frame']}    {row['index'] / row['fps']:.3f} s    {marker}",
            fill="white",
            font=font,
        )
    return pair


def encode(path, frames, fps):
    # No interpolation, time stretching filters or duplicated samples.
    with sp.Popen(
        [
            "ffmpeg",
            "-v",
            "error",
            "-nostdin",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            "1920x584",
            "-framerate",
            str(fps),
            "-i",
            "pipe:0",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "16",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            path,
        ],
        stdin=sp.PIPE,
    ) as proc:
        for image in frames:
            proc.stdin.write(image.tobytes())
        proc.stdin.close()
        if proc.wait():
            raise RuntimeError(f"ffmpeg failed for {path}")


def project(row, point):
    """Project a world-space sample through the recorded 1440p camera."""
    origin, (x, y, z, w) = row["camera"]["pose"]
    dx, dy, dz = (p - o for p, o in zip(point, origin, strict=True))
    # Inverse camera quaternion, applied to the displacement.
    tx, ty, tz = 2 * (z * dy - y * dz), 2 * (x * dz - z * dx), 2 * (y * dx - x * dy)
    depth = -(dz + w * tz + y * tx - x * ty)
    if depth <= 0:
        raise ValueError(f"Subject behind camera at frame {row['frame']}")
    factor = 720 / (depth * math.tan(row["camera"]["fov"] / 2))
    return (
        1280 + factor * (dx + w * tx + z * ty - y * tz),
        720 - factor * (dy + w * ty + x * tz - z * tx),
        factor,
    )


def window(center, count):
    return range(max(0, center - 3), min(count, center + 4))


def contact_sheet(directory, rows, marks, path):
    """Seven consecutive samples per event with a common crop per row."""
    size = 300
    sheet = Image.new("RGB", (7 * size, len(marks) * (size + 36)), "#10161d")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=17)
    for n, (name, center) in enumerate(marks.items()):
        row = rows[center]
        focus = "neck" if name in ("notice", "gaze") else "chest"
        x, y, scale = project(row, row["post"][focus][0])
        span = 0.68 if focus == "neck" else 2.8
        if name in ("raise", "lower", "reload", "fire", "breath", "recoil"):
            span = 1.65
        elif row["alive"] and focus != "neck":
            y += 0.32 * scale
        side = min(1440, round(span * scale))
        x0 = max(0, min(2560 - side, round(x - side / 2)))
        y0 = max(0, min(1440 - side, round(y - side / 2)))
        for i in window(center, len(rows)):
            x, y = (3 + i - center) * size, n * (size + 36)
            with Image.open(directory / rows[i]["image"]) as im:
                if im.size != (2560, 1440):
                    raise ValueError("Expected a 1440p recording")
                tile = im.crop((x0, y0, x0 + side, y0 + side)).resize(
                    (size, size), Image.Resampling.LANCZOS
                )
                sheet.paste(tile, (x, y + 36))
            color = "#68e0bc" if i == center else "#c1cbd2"
            draw.text(
                (x + 8, y + 7),
                f"{name}   #{rows[i]['frame']}   {i / row['fps']:.3f}s",
                fill=color,
                font=font,
            )
            if i == center:
                draw.rectangle(
                    (x, y, x + size - 1, y + size + 35), outline=color, width=3
                )
    sheet.save(path, quality=94, subsampling=0)


def strip(path, directories, indices, center, tracks, labels, observed):
    # Bound both skeletons in the original 1440p images. Hold one crop
    # across the strip so a sliding foot stays legible, even on the stairs.
    rows = tracks[1] or tracks[0]
    points = [
        project(track[i], point)
        for track in tracks
        if track
        for i in indices
        if (track[i].get("camera") or {}).get("pose")
        for point, _ in (track[i]["post"] or {}).values()
    ]
    box = (560, 0, 2000, 1440)
    if points:
        xs, ys, scale = zip(*points)
        span = min(1440, round(max(max(xs) - min(xs), max(ys) - min(ys)) + max(scale)))
        left = max(0, min(2560 - span, round((max(xs) + min(xs) - span) / 2)))
        top = max(0, min(1440 - span, round((max(ys) + min(ys) - span) / 2)))
        box = (left, top, left + span, top + span)
    sheet = Image.new("RGB", (len(indices) * 300, 2 * 336), "#10161d")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=16)
    for col, i in enumerate(indices):
        for side, directory in enumerate(directories):
            with Image.open(directory / rows[i]["image"]) as image:
                tile = image.crop(box).resize((300, 300), Image.Resampling.LANCZOS)
            x, y = col * 300, side * 336
            sheet.paste(tile, (x, y + 36))
            color = ("#ffbf69", "#68e0bc")[side]
            draw.text(
                (x + 8, y + 7),
                f"{labels[side][:8]}   #{rows[i]['frame']}   {i / rows[i]['fps']:.3f} s",
                fill=color,
                font=font,
            )
            if i == center and ("baseline", "candidate")[side] in observed:
                draw.rectangle((x, y, x + 299, y + 335), outline=color, width=3)
                draw.text((x + 243, y + 7), "event", fill=color, font=font)
    sheet.save(path)


def compare(folder: Path, directories, hashes, tracks, required=()):
    match = synchronized(tracks)
    rows = tracks[1] or tracks[0]
    events = {}
    for label, track in zip(("baseline", "candidate"), tracks, strict=True):
        seen = set()
        for i, row in enumerate(track or []):
            for kind in row["metrics"]["events"]:
                events.setdefault((i, kind), []).append(label)
                seen.add(kind)
        missing = set(required) - seen
        if missing:
            raise ValueError(f"Missing transitions on {label}: {sorted(missing)}")
    shot = rows[0]["shot"]
    for d in directories:
        if {
            p.name
            for p in d.glob(f"shot-{shot}*.png")
            if p.stem.split("-")[1] == str(shot)
        } != {r["image"] for r in rows}:
            raise ValueError(f"Incomplete or extra frames in {d}")
    results = []
    for (center, kind), observed in sorted(events.items()):
        start = max(0, center - 36)
        stop = min(len(rows), center + 37)
        name = f"{rows[center]['frame']:04}-{kind}"
        frames = [
            paired(
                [d / rows[i]["image"] for d in directories],
                hashes,
                rows[i],
                kind if i == center else "",
                observed,
            )
            for i in range(start, stop)
        ]
        # The same 0.4 s playback interval samples every twelfth source
        # frame at 1x and every third at 0.25x. Also retain adjacent frames.
        for label, stride, fps in [
            ("1x", 12, rows[center]["fps"]),
            ("quarter", 3, rows[center]["fps"] / 4),
            ("step", 1, 1),
        ]:
            indices = [
                center + j * stride
                for j in range(-3, 4)
                if start <= center + j * stride < stop
            ]
            samples = [frames[i - start] for i in indices]
            suffix = "" if label == "step" else "-" + label
            strip(
                folder / f"{name}{suffix}.png",
                directories,
                indices,
                center,
                tracks,
                hashes,
                observed,
            )
            encode(
                folder / f"{name}-{label}.mp4",
                samples if label == "step" else frames,
                fps,
            )
        results.append(
            {
                "name": name,
                "observed": observed,
                "seconds": center / rows[center]["fps"],
                "start": rows[start]["frame"],
                "end": rows[stop - 1]["frame"],
            }
        )
    return {"sync": match, "traced": [bool(t) for t in tracks], "events": results}


def index(folder, manifest):
    """The review stays usable from file:// with no local web server."""
    page = ["""<!doctype html><html lang="en"><meta charset="utf-8">
<title>First Contact · Build comparison</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
body{max-width:1320px;margin:2em auto;padding:0 3vw;background:#10161d;color:#eef6ff;font:16px system-ui}
header{position:sticky;top:0;background:#10161df5;padding:12px 0;border-bottom:1px solid #394858}
span{margin-right:1em}span:first-child{color:#ffbf69}span:nth-child(2){color:#68e0bc}
p{color:#b4c6d6}img,video{width:100%;display:block}details{margin:8px 0}
a,summary{color:#8acbff;cursor:pointer;margin-right:1em}section{margin:44px 0}
h2{border-top:1px solid #394858;padding-top:1em}h3{margin:28px 0 8px}summary{padding:5px 0}
</style><h1>First Contact / Build comparison</h1><header>"""]
    for side, build in manifest["builds"].items():
        page.append(f"<span>{side.title()} · {build['sha'][:10]}</span>")
    page.append('<a href="manifest.json">Capture details</a></header>')
    page.append(
        "<p>Baseline on the left in films and on top in sheets. Times are seconds into the take.</p>"
    )
    for reason in manifest.get("unavailable", []):
        page.append(f"<p>Unavailable · {reason}</p>")
    for case, info in manifest.items():
        if not isinstance(info, dict) or "events" not in info:
            continue
        count = info.get("matched_frames", 0)
        proof = f"{count} matched frames · " if count else ""
        page.append(f"<section><h2>{case.title()}</h2><p>{proof}{info['sync']}</p>")
        for event in info["events"]:
            name = event["name"]
            frame, kind = name.split("-")
            base = f"{case}/{name}"
            title = "Aim raise" if kind == "raise" else kind.title()
            origin = " + ".join(event["observed"])
            page.append(
                f"<h3>{title} · {event['seconds']:.3f} s · #{int(frame)} · {origin}</h3>"
            )
            for label, recorded in zip(
                ("baseline", "candidate"), info["traced"], strict=True
            ):
                if recorded:
                    page.append(
                        f'<a href="{case}/{label}/index.html#frame={int(frame)}">Inspect {label} at #{int(frame)}</a>'
                    )
            page.append(
                f'<a href="{base}.png"><img loading="lazy" src="{base}.png" alt="{name} · consecutive frames"></a>'
            )
            for speed, title in [
                ("1x", "Real time"),
                ("quarter", "Quarter speed"),
                ("step", "Consecutive frames · 1 fps"),
            ]:
                if speed == "step":
                    span = "adjacent frames"
                    sheet = ""
                else:
                    span = f"frames {event['start']}–{event['end']}"
                    sheet = f'<a href="{base}-{speed}.png"><img loading="lazy" src="{base}-{speed}.png" alt="{title} samples"></a>'
                page.append(
                    f"<details><summary>{title} · {span}</summary>{sheet}"
                    f'<video muted controls loop preload="none" src="{base}-{speed}.mp4"></video></details>'
                )
        page.append("</section>")
    if (folder / "faces.png").exists():
        page.append(
            "<h2>Veteran · matched face views</h2>"
            f"<p>{manifest.get('faces', {}).get('sync', '')}</p>"
            '<a href="faces.png"><img alt="Matched faces" src="faces.png"></a>'
        )
    (folder / "index.html").write_text("\n".join(page + ["</html>"]))


def main():
    parser = argparse.ArgumentParser(
        description="Review two existing 1440p parade captures with v1 traces"
    )
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--actor", type=int, default=1)
    parser.add_argument("--shot", type=int, default=0)
    parser.add_argument(
        "--torsos", nargs=2, type=Path, default=[Path("assets/kit/torso.glb")] * 2
    )
    args = parser.parse_args()
    sys.dont_write_bytecode = True
    from audit import pack

    args.out.mkdir(parents=True)
    sides = [args.baseline, args.candidate]
    labels = ["baseline", "candidate"]
    tracks = [
        pack(
            directory, args.out / label, shot=args.shot, torso=torso, actor=args.actor
        )[args.actor]
        for directory, label, torso in zip(sides, labels, args.torsos, strict=True)
    ]
    info = compare(args.out, sides, labels, tracks)
    (args.out / "events.json").write_text(json.dumps(info, indent=2) + "\n")


if __name__ == "__main__":
    main()
