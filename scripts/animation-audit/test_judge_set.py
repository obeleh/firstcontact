"""Focused regressions for judge packet assembly. No game or references needed."""

import json
import os
import random
import re
import subprocess as sp
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import blind
import judge_set as judge
import watch_capture
from PIL import Image


class JudgeSet(unittest.TestCase):
    def setUp(self):
        Path("tmp").mkdir(exist_ok=True)
        scratch = tempfile.TemporaryDirectory(dir="tmp")
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve()

    def test_watchdog_only_recovers_after_all_saves_and_window_teardown(self):
        log = self.root / "game.log"

        def stale(text):
            log.write_text(text)
            os.utime(log, (0, 0))

        messages = (
            "Screenshot saved to shot-0-0151.png\nScreenshot saved to shot-0.png\n"
        )
        (self.root / "shot-0-0151.png").touch()
        stale(messages + "Skipped event Destroyed for unknown winit Window Id")
        self.assertFalse(watch_capture.finished(self.root, 1, 2))
        (self.root / "shot-0.png").touch()
        stale(messages)
        self.assertFalse(watch_capture.finished(self.root, 1, 2))
        stale(messages + "Skipped event Destroyed for unknown winit Window Id")
        self.assertTrue(watch_capture.finished(self.root, 1, 2))
        self.assertEqual(
            watch_capture.run(
                [sys.executable, "-c", "import time; time.sleep(20)"],
                self.root,
                1,
                2,
                timeout=5,
            ),
            0,
        )
        self.assertEqual(
            watch_capture.run(
                [sys.executable, "-c", "raise SystemExit(7)"], self.root, 1, 2
            ),
            7,
        )

    def test_named_review_includes_all_twelve_remote_weapon_takes(self):
        with patch.object(judge, "record") as record:
            judge.run_actions(self.root, "game")
            folder, _, groups, actors, views = record.call_args.args
        self.assertEqual(folder, self.root / "actions")
        self.assertEqual(set(groups), {"reload", "magazine", "bolt", "throw"})
        self.assertEqual(actors, ["rifleman"])
        self.assertEqual(set(views), {"close", "side", "gameplay"})
        judge.write_prompt(self.root, self.root)
        self.assertIn("actions/index.html", (self.root / "prompt.md").read_text())

    def test_inventory_and_manual_clock(self):
        judge.write_prompt(self.root, self.root / "references")
        text = (self.root / "prompt.md").read_text()
        self.assertNotIn("@", text)
        self.assertIn("Plausibility is a hard gate", text)
        listed = set(re.findall(r"([\w-]+)\.png", text))
        self.assertEqual(
            listed - {"pivot", "coat", "traverse"},
            judge.STILLS.keys() | judge.MOTION.keys(),
        )
        self.assertEqual((len(judge.STILLS), len(judge.MOTION)), (14, 16))
        for _, sources in judge.STILLS.values():
            for _, env in sources:
                self.assertEqual(env["FC_SHOT_FRAMES"], "1")
                self.assertEqual(
                    len(env["FC_PARADE_TURN"].split(";")), env["FC_SHOT"].count(";")
                )
        for env, every, _, _ in judge.MOTION.values():
            self.assertEqual(
                int(env["FC_SHOT_SETTLE"]) - int(env["FC_SHOT_FRAMES"]), 150
            )
            self.assertGreater(every, 0)

    def test_missing_extra_and_terminal_frames(self):
        env = judge.motion(90, 2, 3)
        paths = [
            self.root / s for s in ("shot-0-0151.png", "shot-0-0152.png", "shot-0.png")
        ]
        for p in paths:
            p.touch()
        self.assertEqual(judge.frames(self.root, env), paths)
        paths[-1].unlink()
        with self.assertRaises(ValueError):
            judge.frames(self.root, env)
        paths[-1].touch()
        (self.root / "shot-1.png").touch()
        with self.assertRaises(ValueError):
            judge.frames(self.root, env)

    def test_crop_and_row_order(self):
        def fake(raw, tree, game, cfg, inputs):
            raw.mkdir()
            for i, colour in enumerate(("red", "blue")):
                Image.new("RGB", (2560, 1440), colour).save(raw / f"shot-{i}.png")

        (self.root / "logs").mkdir()
        with patch.object(judge, "capture", side_effect=fake):
            judge.render(self.root, None, None, "sixteen")
        with Image.open(self.root / "sixteen.png") as page:
            self.assertEqual(page.size, (3200, 900))
            self.assertEqual(page.getpixel((0, 0)), (255, 0, 0))
            self.assertEqual(page.getpixel((1600, 0)), (0, 0, 255))

    def test_blind_packet_is_balanced_and_mapping_is_private(self):
        runs = [dict(blind.assignments(random.Random(i))) for i in range(10)]
        for move in blind.MOVES:
            self.assertEqual({r[move] for r in runs}, {"A", "B"})

        def fake(source, start, duration, dest, reference):
            dest.write_text(json.dumps([source.name, start, duration, reference]))

        with patch.object(blind, "clip", side_effect=fake):
            blind.packet(self.root, self.root, "blind", random.Random(7))
            with self.assertRaises(FileExistsError):
                blind.packet(self.root, self.root, "blind", random.Random(8))
        folder = self.root / "blind"
        key = json.loads((self.root / "blind-key.json").read_text())
        self.assertEqual(sorted(v["candidate"] for v in key.values()), list("AABB"))
        form = (folder / "scores.json").read_text()
        public = form + (folder / "prompt.md").read_text()
        self.assertNotRegex(
            public.lower(), r"gasp|rifleman|veteran|ghillie|candidate|take\.mp4"
        )
        pairs = json.loads(form)["pairs"]
        self.assertEqual(key.keys(), pairs.keys())
        for pair, item in key.items():
            for side in "AB":
                _, _, n, ref = json.loads((folder / f"{pair}-{side}.mp4").read_text())
                self.assertEqual(n / 10, item["duration_s"])
                self.assertEqual(ref, side != item["candidate"])
                cell = pairs[pair][side]
                self.assertEqual(cell["scores"], dict.fromkeys(blind.AXES))
                self.assertEqual(cell["unseen"], [])
                self.assertIsNone(cell["plausibility"])

    def test_short_cut_rejected_and_audio_removed(self):
        source = self.root / "test.mp4"
        sp.run(
            [
                "ffmpeg",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=1920x1080:rate=60:duration=0.3",
                "-f",
                "lavfi",
                "-i",
                "anullsrc",
                "-t",
                "0.3",
                "-metadata",
                "title=source",
                "-c:v",
                "libx264",
                source,
            ],
            check=True,
        )
        dest = self.root / "A.mp4"
        blind.clip(source, 1, 2, dest, True)
        result = json.loads(
            sp.check_output(
                [
                    "ffprobe",
                    "-v",
                    "error",
                    "-of",
                    "json",
                    "-show_streams",
                    "-show_format",
                    dest,
                ]
            )
        )
        [stream] = result["streams"]
        self.assertEqual(
            (stream["codec_type"], stream["nb_frames"], stream["avg_frame_rate"]),
            ("video", "6", "30/1"),
        )
        self.assertNotIn("title", result["format"]["tags"])
        self.assertEqual(stream["sample_aspect_ratio"], "1:1")
        self.assertEqual(stream["color_space"], "bt709")
        with self.assertRaisesRegex(ValueError, "Incomplete clip"):
            blind.clip(source, 1, 3, self.root / "B.mp4", True)


if __name__ == "__main__":
    unittest.main()
