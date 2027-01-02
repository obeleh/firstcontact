"""Numerical alignment checks for event-centred exports."""

import copy
import math
import subprocess as sp
import tempfile
import unittest
from pathlib import Path

from metrics import analyze, events
from PIL import Image
from review import compare, project, synchronized
from test_audit import row


def take():
    rows = [row(), row(1, ads=0.25), row(2, ads=0.6)]
    for r in rows:
        r.update(intent={"FC_SHOT_GAIT": "0,1.75,0,3"}, camera={"fov": 1.05})
    analyze(rows)
    return rows


class Review(unittest.TestCase):
    def test_side_camera_projection_includes_translation_and_fov(self):
        h = math.sqrt(0.5)
        r = {
            "camera": {"pose": [[2, 1, 0], [0, h, 0, h]], "fov": math.pi / 2},
            "frame": 1,
        }
        x, y, k = project(r, [0, 2, -1])
        self.assertAlmostEqual(x, 1640)
        self.assertAlmostEqual(y, 360)
        self.assertAlmostEqual(k, 360)
        with self.assertRaises(ValueError):
            project(r, [3, 0, 0])

    def test_refuse_shifted_clock_camera_or_speed(self):
        a = take()
        for key in ["image", "pose_frame", "tick", "intent", "camera", "input"]:
            b = copy.deepcopy(a)
            b[1][key] = None
            with self.assertRaisesRegex(ValueError, key):
                synchronized([a, b])
        with self.assertRaises(ValueError):
            synchronized([None, None])

    def test_detect_edges_once_and_keep_release_on_each_original_clock(self):
        rows = [row(i, speed=v) for i, v in enumerate([2, 1, -1, -2])]
        for i, r in enumerate(rows):
            r["input"].update(reload=float(i >= 1), flinch=None if i < 3 else 0.0)
            r["input"]["feet"][1] = [0, 0.02, 0.32, 0.33][i]
            r["handling"] = {"held": i < 2}
        self.assertEqual(
            list(events(rows)),
            [(1, "reload"), (2, "reversal"), (2, "stair"), (2, "throw"), (3, "hit")],
        )
        rows[2]["handling"]["held"] = True
        self.assertEqual([i for i, e in events(rows) if e == "throw"], [3])

    def test_missing_transition_is_not_hidden_by_other_side(self):
        before, after = take(), take()
        after[1]["metrics"]["events"].clear()
        with self.assertRaisesRegex(ValueError, "Missing transitions.*raise"):
            compare(None, [], [], [before, after], {"raise"})

    def test_raise_at_clip_edge_retains_both_sides_and_every_sample(self):
        rows = take()
        with tempfile.TemporaryDirectory(dir="tmp") as name:
            folder = Path(name)
            sides = [folder / "base", folder / "candidate"]
            for i, side in enumerate(sides):
                side.mkdir()
                for j, r in enumerate(rows):
                    # Deliberately encode different per-frame values into
                    # the two halves. Validate decode order and presentation rate.
                    Image.new("RGB", (2560, 1440), (j * 70 + 15 + i * 40,) * 3).save(
                        side / r["image"]
                    )
            result = compare(folder, sides, ["A", "B"], [rows, rows])
            self.assertEqual(
                result["events"],
                [
                    {
                        "name": "0152-raise",
                        "start": 151,
                        "end": 153,
                        "seconds": 1 / 30,
                        "observed": ["baseline", "candidate"],
                    }
                ],
            )
            for speed, rate in [("1x", "30/1"), ("quarter", "15/2"), ("step", "1/1")]:
                video = folder / f"0152-raise-{speed}.mp4"
                actual = sp.check_output(
                    [
                        "ffprobe",
                        "-v",
                        "error",
                        "-select_streams",
                        "v:0",
                        "-show_entries",
                        "stream=avg_frame_rate",
                        "-of",
                        "csv=p=0",
                        video,
                    ],
                    text=True,
                )
                self.assertEqual(actual.strip(), rate)
                raw = sp.check_output(
                    [
                        "ffmpeg",
                        "-v",
                        "error",
                        "-i",
                        video,
                        "-vf",
                        "crop=1920:400:0:100,scale=2:1:flags=neighbor",
                        "-pix_fmt",
                        "gray",
                        "-f",
                        "rawvideo",
                        "pipe:1",
                    ]
                )
                self.assertEqual(len(raw), 6)
                for pixel, expected in zip(
                    raw, [15, 55, 85, 125, 155, 195], strict=True
                ):
                    self.assertLess(abs(pixel - expected), 10)


if __name__ == "__main__":
    unittest.main()
