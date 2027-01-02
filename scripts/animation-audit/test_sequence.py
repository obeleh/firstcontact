"""Focused regressions for the fixed-clock take exporter."""

import json
import subprocess as sp
import tempfile
import unittest
from pathlib import Path

from PIL import Image
from sequence import (
    ACTIONS,
    ACTORS,
    ADVERSARIAL,
    JUDGE,
    VIEWS,
    action_marks,
    compare_variants,
    encode,
    inputs,
    summarize,
    peaks,
    terrain_case,
    verify,
)


class Sequence(unittest.TestCase):
    def test_remote_actions_use_the_working_side_and_complete_the_exchange(self):
        for name, case in ACTIONS.items():
            for view in VIEWS:
                env = inputs(case, "rifleman", view)
                self.assertEqual(json.loads(env["FC_PARADE_SEQUENCE"]), case["track"])
                self.assertEqual(int(env["FC_SHOT_SETTLE"]), 150 + case["frames"])
                if view == "side":
                    self.assertEqual(
                        env["FC_PARADE_TURN"],
                        "270" if name in ("bolt", "throw") else "90",
                    )
        rows = [
            {
                "handling": {"reload": 0.0},
                "input": {"ammo": 1, "shot": False, "reload": 0.0},
            }
            for _ in range(103)
        ]
        rows[8]["input"].update(shot=True, ammo=0)
        rows[22]["input"].update(ammo=0, reload=1.48)
        rows[-1]["input"]["ammo"] = 20
        track = ACTIONS["magazine"]["track"]
        with self.assertRaisesRegex(ValueError, "Missing drawn reload"):
            action_marks(rows, track)
        for i in range(45):
            rows[22 + i]["handling"]["reload"] = i / 45
        marks = action_marks(rows, track)
        self.assertEqual(marks["drop"], 37)  # 15/45, just past separation at 0.32
        self.assertLess(marks["drop"], marks["draw"])
        self.assertLess(marks["clear"], marks["seat"])
        with self.assertRaisesRegex(ValueError, "Incomplete magazine"):
            action_marks(rows, ACTIONS["reload"]["track"])

    def test_throw_requires_release_and_recovery(self):
        track = ACTIONS["throw"]["track"]
        rows = [
            {"handling": {"held": False, "through": 0.0, "charge": 0.0}}
            for _ in range(205)
        ]
        rows[98]["handling"].update(held=True, charge=1.0)
        with self.assertRaisesRegex(ValueError, "Missing drawn through"):
            action_marks(rows, track)
        rows[120]["handling"]["through"] = 0.4
        rows[142]["handling"]["through"] = 0.6
        with self.assertRaisesRegex(ValueError, "before forward reach"):
            action_marks(rows, track)
        for h in rows[99:120]:
            h["handling"]["held"] = True
        marks = action_marks(rows, track)
        self.assertEqual(
            (marks["trigger"], marks["release"], marks["reach"]), (99, 120, 120)
        )
        rows[120]["handling"]["held"] = True
        with self.assertRaisesRegex(ValueError, "still held"):
            action_marks(rows, track)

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

    def test_terrain_needs_diagonal_travel_and_real_risers_without_action_plan(self):
        case = terrain_case("stairs")
        controls = inputs(case, "rifleman", "side")
        self.assertNotIn("FC_PARADE_SEQUENCE", controls)
        self.assertEqual(controls["FC_PARADE_GROUND"], "1")
        rows = [
            dict(
                post=True,
                frame=i + 151,
                pose_frame=i + 151,
                tick=2 * i,
                fps=30,
                input={"feet": [i / 50, i / 100, i / 60]},
            )
            for i in range(case["frames"])
        ]
        with self.assertRaisesRegex(ValueError, "riser"):
            verify(rows, case)
        for i, row in enumerate(rows):
            row["input"]["feet"][1] = (i // 12) * 0.3
        verify(rows, case)
        for row in rows:
            row["input"]["feet"][2] = 0
        with self.assertRaisesRegex(ValueError, "diagonal"):
            verify(rows, case)

    def test_skate_survives_take_and_window_aggregation(self):
        metrics = dict.fromkeys(
            ("step", "spike", "bend_rate", "bend", "stages", "slip", "contacts"), {}
        )
        metrics.update(skate={"R": 34.67}, gaze=[None, None])
        row = dict(
            frame=188,
            index=37,
            metrics=metrics,
            input={"recoil": 0},
            contacts={"residuals": None},
        )
        result = peaks([row])
        self.assertNotIn("slip", result)
        self.assertEqual(
            result["skate"], dict(value=34.67, joint="R", frame=188, index=37)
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
