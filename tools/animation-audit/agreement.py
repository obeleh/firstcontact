# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy", "opencv-python-headless", "pillow>=10.4"]
# ///
"""Measure row 2.12 from a sequence recorded with --agreement."""

import argparse
import json
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

sys.dont_write_bytecode = True

from metrics import distances
from review import project
from silhouette import Model, residuals

KIT = Path(__file__).resolve().parents[2] / "assets/kit"
LEGS = [k + "." + s for s in "LR" for k in ("hip", "knee", "ankle")]
ARMS = [k + "." + s for s in "LR" for k in ("shoulder", "elbow", "wrist")]
JOINTS = LEGS + ARMS
LIMIT = 10.0


def measure(row, model):
    d = row.get("agreement")
    if not row["alive"]:
        if d or row["rewind"]:
            raise ValueError("Dead actor has a rewind target")
        return None
    if not d or not row["post"] or not d["before_hit"]:
        raise ValueError(f"Missing --agreement capture at #{row['frame']}")
    joint = distances(row["rewind"], row["post"])
    if not set(JOINTS).issubset(joint):
        raise ValueError(f"Incomplete limb sample at #{row['frame']}")
    # These are distances between stages. The displacements need not align.
    return {
        "joint": joint,
        "passes": all(joint[k] < LIMIT for k in JOINTS),
        "stages": {
            "aim": distances(row["rewind"], d["eased"]),
            "presentation": distances(d["eased"], d["before_hit"]),
            "kit": distances(d["before_hit"], row["pre"]),
            "solve": distances(row["pre"], d["grip"]),
            "sleeve": distances(d["grip"], row["post"]),
        },
        "silhouette": residuals(*model.masks(row)),
    }


def summarize(rows):
    live = [r for r in rows if r["residual"]]
    result = {"frames": len(rows), "live": len(live)}
    if not live:
        return result

    def peak(values):
        mm, part, frame, take = max(values)
        return dict(mm=mm, part=part, frame=frame, take=take)

    result["passes"] = sum(r["residual"]["passes"] for r in live)
    for name, keys in [("legs", LEGS), ("arms", ARMS)]:
        result[name] = peak(
            (r["residual"]["joint"][k], k, r["frame"], r["take"])
            for r in live
            for k in keys
        )
        result[name]["passes"] = sum(
            all(r["residual"]["joint"][k] < LIMIT for k in keys) for r in live
        )
    for name in ("outside", "excess"):
        result[name] = peak(
            (gap["mm"], gap["part"], r["frame"], r["take"])
            for r in live
            for gap in [r["residual"]["silhouette"][name]]
        )
    result["min_iou"] = min(r["residual"]["silhouette"]["iou"] for r in live)
    return result


def inspect(take, model):
    rows = []
    with (take / "trace.jsonl").open() as source:
        for i, line in enumerate(source):
            r = json.loads(line)
            if (
                r["index"] != i
                or r["frame"] != r["pose_frame"]
                or r["frame"] != i + 151
            ):
                raise ValueError(f"Broken trace in {take} at index {i}")
            rows.append(
                dict(
                    take=take.name,
                    index=i,
                    frame=r["frame"],
                    tick=r["tick"],
                    solved=r["solved"],
                    residual=measure(r, model),
                )
            )
    if not rows or len(rows) != r["frames"]:
        raise ValueError(f"Incomplete take in {take}")
    (take / "agreement.jsonl").write_text(
        "".join(
            json.dumps(r, allow_nan=False, separators=(",", ":")) + "\n" for r in rows
        )
    )
    return rows


def windows(rows, starts):
    edges = [*starts.values(), len(rows)]
    if not starts or edges[0] != 0 or any(a >= b for a, b in zip(edges, edges[1:])):
        raise ValueError("Invalid take intervals")
    for i, name in enumerate(starts):
        yield name, rows[edges[i] : edges[i + 1]]


def mask_panel(model, row, size):
    a, b, _, _ = model.masks(row)
    rgb = np.zeros((*a.shape, 3), dtype=np.uint8)
    rgb[:] = [19, 28, 36]
    rgb[a > 0] = [66, 221, 193]
    rgb[b > 0] = [255, 158, 69]
    rgb[(a > 0) & (b > 0)] = [200, 210, 221]
    panel = Image.fromarray(rgb)
    panel.thumbnail((size, size), Image.Resampling.LANCZOS)
    return panel


def sheet(folder, model, name, summary):
    """One row per distinct peak. Preserve adjacent frames and a fixed crop."""
    groups = {}
    for key in ("legs", "arms", "outside", "excess"):
        peak = summary[key]
        groups.setdefault((peak["take"], peak["frame"]), []).append(
            f"{key} {peak['part']} {peak['mm']:.1f} mm"
        )
    size = 374
    image = Image.new("RGB", (4 * size, 56 + len(groups) * (size + 44)), "#101820")
    draw = ImageDraw.Draw(image)
    font = ImageFont.load_default(size=20)
    draw.text((12, 14), name + "    |    drawn skin", "#42ddc1", font)
    draw.text((440, 14), "rewind capsules", "#ff9e45", font)
    draw.text(
        (670, 14),
        "grey overlap    |    camera-axis projection at right",
        "#c8d2dd",
        font,
    )
    for n, ((take, frame), labels) in enumerate(groups.items()):
        y = 56 + n * (size + 44)
        draw.text(
            (12, y), f"{take}  #{frame}    " + "    /    ".join(labels), "white", font
        )
        path = folder / take
        with (path / "trace.jsonl").open() as source:
            r = next(r for r in map(json.loads, source) if r["frame"] == frame)
        panel = mask_panel(model, r, size)
        image.paste(
            panel,
            (3 * size + (size - panel.width) // 2, y + 34 + (size - panel.height) // 2),
        )
        points = np.array([project(r, p[0]) for p in r["post"].values()])
        low, high = points[:, :2].min(axis=0), points[:, :2].max(axis=0)
        side = min(1440, round(max(high - low) + 0.94 * points[:, 2].max()))
        x0, y0 = np.clip(
            np.round((low + high - side) / 2), 0, [2560 - side, 1440 - side]
        ).astype(int)
        movie = cv2.VideoCapture(str(path / "take.mp4"))
        start = max(0, min(r["index"] - 1, r["frames"] - 3))
        try:
            if not movie.set(cv2.CAP_PROP_POS_FRAMES, start):
                raise ValueError(f"Cannot seek {path}")
            for idx in range(start, min(r["frames"], start + 3)):
                ok, pixels = movie.read()
                if not ok or pixels.shape[:2] != (1440, 2560):
                    raise ValueError(f"Missing video frame {idx}")
                crop = pixels[y0 : y0 + side, x0 : x0 + side, ::-1]
                tile = Image.fromarray(crop).resize(
                    (size, size), Image.Resampling.LANCZOS
                )
                offset = idx - r["index"]
                x = (idx - start) * size
                if not offset:
                    pen = ImageDraw.Draw(tile)
                    pen.rectangle(
                        (0, 0, size - 1, size - 1), outline="#42ddc1", width=3
                    )
                    for key in JOINTS:
                        a, b = [
                            project(r, r[k][key][0])[:2] for k in ("rewind", "post")
                        ]
                        a, b = (
                            tuple((np.array(p) - [x0, y0]) * size / side)
                            for p in (a, b)
                        )
                        pen.line([a, b], "#ffffff", 2)
                        pen.circle(a, 4, "#ff9e45")
                        pen.circle(b, 3, "#42ddc1")
                image.paste(tile, (x, y + 34))
                draw.text(
                    (x + 8, y + 40),
                    f"#{frame + offset}",
                    "white",
                    font,
                    stroke_width=2,
                    stroke_fill="#111111",
                )
        finally:
            movie.release()
    image.save(folder / (name + "-agreement.jpg"), quality=95, subsampling=0)


def report(folder, model, takes):
    groups = {}
    for take, rows in takes.items():
        starts = json.loads((take / "measurements.json").read_text())["windows"]
        for name, part in windows(rows, starts):
            groups.setdefault(name, []).extend(part)
    summary = {k: summarize(rows) for k, rows in groups.items()}
    for name, result in summary.items():
        if result["live"]:
            sheet(folder, model, name, result)
    (folder / "agreement.json").write_text(
        json.dumps(summary, indent=2, allow_nan=False)
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--kit", type=Path, default=KIT)
    args = parser.parse_args()
    cv2.setNumThreads(1)
    model = Model(args.kit)
    manifest = json.loads((args.folder / "manifest.json").read_text())
    takes = {}
    for name in manifest["inputs"]:
        take = args.folder / name
        print(take, flush=True)
        takes[take] = inspect(take, model)
    report(args.folder, model, takes)


if __name__ == "__main__":
    main()
