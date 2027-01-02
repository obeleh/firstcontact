"""Small numeric regressions. Run via uv run -q python -B tools/animation-audit/test_audit.py."""

import json
import math
import tempfile
import unittest
from pathlib import Path

from lids import aperture
from metrics import analyze, angle, events, load


def pose(x):
    return {"elbow.L": [[x, 0, 0], [0, 0, 0, 1]]}


def row(i=0, x=0, heel=0, speed=0, yaw=0, ads=0, dead=False):
    return {
        "shot": 0,
        "frame": 151 + i,
        "pose_frame": 151 + i,
        "tick": 320 + 2 * i,
        "index": i,
        "frames": 3,
        "fps": 30,
        "actor": 1,
        "version": 1,
        "weights": None,
        "eyes": None,
        "image": f"shot-0-{151 + i:04}.png" if i < 2 else "shot-0.png",
        "alive": not dead,
        "ads": ads,
        "post": pose(x),
        "pre": pose(x),
        "rewind": None,
        "input": {"speed": [speed, 0, 0], "yaw": yaw, "feet": [0, 0, 0]},
        "physics": None,
        "contacts": {
            "feet": [[[x, heel, 0], [x, 1, 0], [x, 1, 0]], None],
            "residuals": None,
        },
    }


class Trace(unittest.TestCase):
    def test_bend_rate_ignores_rigid_turn(self):
        rows = [row(i) for i in range(3)]
        for r, shoulder, hand in zip(
            rows,
            [[-1, 0, 0], [0, 0, -1], [0, 0, -1]],
            [[1, 0, 0], [0, 0, 1], [1, 0, 0]],
            strict=True,
        ):
            for k, p in [("shoulder.L", shoulder), ("wrist.L", hand)]:
                r["post"][k] = [p, [0, 0, 0, 1]]
        analyze(rows)
        self.assertEqual(rows[1]["metrics"]["bend_rate"]["elbow.L"], 0)
        self.assertEqual(rows[2]["metrics"]["bend_rate"]["elbow.L"], 90 * 30)

    def test_bank_probes_follow_surface_and_skip_missing_ground(self):
        rows = [row(i, x=i / 100, heel=0.2) for i in range(3)]
        for r in rows:
            r["contacts"]["ground"] = [[0.2, 0.8, None], None]
        rows[2]["contacts"]["ground"][0][0] = 0.19
        analyze(rows)
        self.assertAlmostEqual(rows[1]["metrics"]["slip"]["heel.L"], 10)
        self.assertNotIn("toe.L", rows[0]["metrics"]["contacts"])
        self.assertFalse(rows[2]["metrics"]["slip"])

    def test_skate_catches_hover_but_excludes_lift_roll_and_high_swing(self):
        def slide(start, end):
            rows = [row(), row(1)]
            for i, heights in enumerate((start, end)):
                rows[i]["contacts"]["feet"][0] = [
                    [i * x, height / 1000, 0]
                    for x, height in zip((0.031, 0.0347, 0.029), heights, strict=True)
                ]
            analyze(rows)
            return rows[1]["metrics"]

        low = [20, 23, 24]
        result = slide(low, low)
        self.assertAlmostEqual(result["skate"]["L"], 34.7)
        self.assertFalse(result["slip"])
        self.assertFalse(slide(low, [23] * 3)["skate"])
        self.assertFalse(slide([40] * 3, low)["skate"])
        self.assertFalse(slide(low, [20, 21, 36])["skate"])

    def test_isolated_step_and_foot_release(self):
        rows = [row(), row(1, 0.02), row(2, 0, 0.03)]
        analyze(rows)
        m = rows[1]["metrics"]
        self.assertAlmostEqual(m["speed"]["elbow.L"], 600)
        self.assertAlmostEqual(m["spike"]["elbow.L"], 20)
        self.assertAlmostEqual(m["slip"]["heel.L"], 20)
        self.assertFalse(rows[2]["metrics"]["slip"])

    def test_handoff_separates_fit_projection_and_simulation(self):
        rows = [row(), row(1, 0.094, dead=True)]
        rows[1]["physics"] = {"pose": pose(0.094), "handoff": [pose(0.1), pose(0.09)]}
        analyze(rows)
        m = rows[1]["metrics"]
        self.assertEqual(m["events"], ["death"])
        for name, value in [("fit", 100), ("project", 10), ("impact", 4)]:
            self.assertAlmostEqual(m["stages"][name]["elbow.L"], value)
        self.assertAlmostEqual(m["stages"]["net"]["elbow.L"], 90)
        self.assertAlmostEqual(m["stages"]["skin"]["elbow.L"], 0)
        self.assertEqual(m["step"]["elbow.L"], 94)

    def test_transitions_wrap_yaw_and_deduplicate(self):
        rows = [
            row(yaw=math.tau),
            row(speed=1),
            row(speed=2, yaw=0.05, ads=0.1),
            row(speed=2, yaw=0.1, ads=0.8),
            row(yaw=0.1, ads=1),
        ]
        self.assertEqual(
            list(events(rows)), [(1, "start"), (2, "turn"), (2, "raise"), (4, "stop")]
        )
        self.assertEqual(angle([0, 0, 0, 1], [0, 0, 0, -1], True), 0)

    def test_lids_mix_both_sides_without_clamping(self):
        self.assertEqual(aperture([[9, 10], [-10, 0], [0, -8]], [1, 0.5]), [-1, 6])
        with self.assertRaises(ValueError):
            aperture([[9, 10], [-10, 0]], [1, 0.5])

    def test_reject_duplicate_missing_image_and_unknown_version(self):
        with tempfile.TemporaryDirectory(dir="tmp") as name:
            path = Path(name)
            rows = [row(i) for i in range(3)]

            def read():
                (path / "trace.jsonl").write_text(
                    "".join(json.dumps(r) + "\n" for r in rows)
                )
                return load(path, 0, None)

            with self.assertRaises(FileNotFoundError):
                read()
            for r in rows:
                (path / r["image"]).touch()
            self.assertEqual(len(read()[1]), 3)
            rows[1]["index"] = 0
            with self.assertRaisesRegex(ValueError, "sequence"):
                read()
            rows[1]["version"] = 2
            with self.assertRaisesRegex(ValueError, "version"):
                read()


if __name__ == "__main__":
    unittest.main()
