"""Focused regressions for the fixed-clock take exporter."""

import json
import subprocess as sp
import tempfile
import unittest
from pathlib import Path

from PIL import Image
from sequence import (
    ACTORS,
    ADVERSARIAL,
    JUDGE,
    VIEWS,
    compare_variants,
    encode,
    inputs,
    summarize,
)


class Sequence(unittest.TestCase):
    def test_terminal_still_and_variant_clock(self):
        with tempfile.TemporaryDirectory(dir="tmp") as name:
            folder = Path(name)
            rows = [
                {
                    "frame": 151 + i,
                    "image": image,
                    "tick": 320 + 2 * i,
                    "camera": {},
                    "input": {},
                }
                for i, image in enumerate(
                    ("shot-0-0151.png", "shot-0-0152.png", "shot-0.png")
                )
            ]
            names = []
            for actor in ACTORS:
                names.append(f"{actor}-side")
                take = folder / names[-1]
                take.mkdir()
                (take / "trace.jsonl").write_text(
                    "".join(json.dumps(r) + "\n" for r in rows)
                )
                if actor == "rifleman":
                    for i, r in enumerate(rows):
                        Image.new("RGB", (2560, 1440), (50 + 80 * i,) * 3).save(
                            take / r["image"]
                        )
                    encode(take, rows, take / "take.mp4")
                else:
                    (take / "take.mp4").hardlink_to(folder / "rifleman-side/take.mp4")
            (folder / "manifest.json").write_text(
                json.dumps({"inputs": dict.fromkeys(names)})
            )
            compare_variants(folder)
            gray = sp.check_output(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-i",
                    folder / "side.mp4",
                    "-vf",
                    "scale=3:1",
                    "-pix_fmt",
                    "rgb24",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ]
            )
            self.assertEqual(len(gray), 27)
            for i, v in enumerate(gray[::3]):
                self.assertLess(abs(v - (50 + 80 * (i // 3))), 6)
            rows[1]["tick"] += 1
            (take / "trace.jsonl").write_text(
                "".join(json.dumps(r) + "\n" for r in rows)
            )
            with self.assertRaisesRegex(ValueError, "Unmatched clock"):
                compare_variants(folder)

    def test_peak_keeps_the_worst_take_and_frame(self):
        with tempfile.TemporaryDirectory(dir="tmp") as name:
            folder = Path(name)
            for actor, v in zip(ACTORS, [4, 18, 3], strict=True):
                (folder / actor).mkdir()
                (folder / actor / "measurements.json").write_text(
                    json.dumps(
                        {"steps": {"turn": {"slip": {"value": v, "frame": v + 151}}}}
                    )
                )
            summarize(folder)
            worst = json.loads((folder / "worst.json").read_text())
            self.assertEqual(
                worst["turn"]["slip"], {"value": 18, "frame": 169, "take": "veteran"}
            )

    def test_death_on_recorded_index_across_cameras(self):
        for case in (JUDGE, ADVERSARIAL["weapon"]):
            for view in VIEWS:
                if case is not JUDGE and view == "side":
                    view = "difficult"
                env = inputs(case, "veteran", view)
                first = int(env["FC_SHOT_SETTLE"]) - int(env["FC_SHOT_FRAMES"]) + 1
                dead = int(env["FC_SHOT_SETTLE"]) - int(env["FC_PARADE_DEATH"])
                self.assertEqual(dead - first, case["death"])


if __name__ == "__main__":
    unittest.main()
