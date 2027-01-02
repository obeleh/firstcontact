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
import judge as runner
import judge_set as judge
import results
import supplement
import watch_capture
from PIL import Image


def manifest(**extra):
    """A judge set's manifest as write_prompt reads it."""
    prompt = {
        "limits": [],
        "changes": "",
        "previous": None,
        "notes": [],
        "new_evidence": [],
    }
    prompt.update(extra.pop("prompt", {}))
    return {"commit": "c" * 40, "refs": "references", "prompt": prompt, **extra}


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
        judge.write_prompt(self.root, manifest())
        self.assertIn("actions/index.html", (self.root / "prompt.md").read_text())

    def test_prompt_describes_every_sheet_and_manual_clock(self):
        judge.write_prompt(self.root, manifest(baseline="b" * 40))
        text = (self.root / "prompt.md").read_text()
        self.assertNotRegex(text, r"@[A-Z_]+@")
        self.assertIn("Plausibility is a hard gate", text)
        self.assertIn("military_posture — robust", text)
        self.assertNotIn("blind pass stops here", text)
        listed = set(re.findall(r"([\w-]+)\.png", text))
        self.assertEqual(
            listed - {"pivot", "coat", "traverse", "faces"},
            judge.STILLS.keys() | judge.MOTION.keys(),
        )
        self.assertEqual(
            set(re.findall(r"([\w-]+)\.jpg", text)) - {"events"},
            supplement.CASES.keys()
            | judge.DERIVED.keys()
            | {f"gasp-{k}" for k in judge.GASP_NEEDS},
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
        self.assertEqual(
            blind.key_file(self.root),
            self.root.parent / f"{self.root.name}-blind-key.json",
        )
        self.addCleanup(blind.key_file(self.root).unlink)
        self.assertEqual(list(self.root.rglob("*key*")), [])
        blind.check_sealed(self.root)
        key = json.loads(blind.key_file(self.root).read_text())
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

    def test_a_key_or_blind_answer_inside_the_named_packet_fails_the_seal(self):
        (self.root / "blind").mkdir()
        (self.root / "blind" / "scores.json").write_text("{}")
        blind.check_sealed(self.root)
        for leak in ("blind-key.json", "blind/second-key.json", "blind-out.txt"):
            path = self.root / leak
            path.write_text("{}")
            with self.assertRaisesRegex(ValueError, "Move these out"):
                blind.check_sealed(self.root)
            path.unlink()

    def test_prompt_fills_limits_previous_round_changes_and_baseline_only_when_given(
        self,
    ):
        judge.write_prompt(self.root, manifest())
        plain = (self.root / "prompt.md").read_text()
        self.assertIn("No change list was given", plain)
        self.assertIn("There is no previous round", plain)
        self.assertNotIn("ab/index.html", plain)
        self.assertNotIn("New evidence", plain)
        judge.write_prompt(
            self.root,
            manifest(
                baseline="b" * 40,
                baseline_traced=False,
                inventory=[{"path": "ab/faces.png"}, {"path": "variants.png"}],
                prompt={
                    "limits": [(1109, "Fast prone"), (1110, "Stair snap")],
                    "changes": "- Veteran lids revised.",
                    "previous": {"overall": 6.0, "commit": "a" * 40, "defects": 54},
                    "new_evidence": ["supplement"],
                    "notes": ["/local/rocketbox-techniques.md"],
                },
            ),
        )
        text = (self.root / "prompt.md").read_text()
        self.assertNotRegex(text, r"@[A-Z_]+@")
        for expected in (
            "- #1109 Fast prone",
            "- #1110 Stair snap",
            "- Veteran lids revised.",
            "scored 6.0 overall on `aaaaaaaaaa`",
            "previous-out.json",
            "with 54 defects",
            "baseline `bbbbbbbbbb`",
            "Only the candidate has traces",
            "new in this judge set: supplement",
            "`/local/rocketbox-techniques.md`",
            "### Baseline comparison\n\n- `ab/faces.png`",
            "### Named sheets\n\n- `variants.png`",
        ):
            self.assertIn(expected, text)

    def test_limits_come_from_the_file_and_arguments(self):
        path = self.root / "limits.txt"
        path.write_text("# comment\n\n#1109 Fast prone\n")
        self.assertEqual(
            judge.read_limits(path, ["#1200 Another"]),
            [(1109, "Fast prone"), (1200, "Another")],
        )
        with self.assertRaisesRegex(ValueError, "#<issue>"):
            judge.read_limits(path, ["1200 no hash"])
        committed = judge.read_limits(
            judge.Path(judge.__file__).with_name("accepted-limits.txt"), []
        )
        self.assertEqual(len({n for n, _ in committed}), len(committed))

    def test_inventory_requires_exactly_the_expected_non_blank_sheets(self):
        rng = random.Random(1)
        for name in supplement.CASES:
            page = Image.new("L", (64, 48))
            page.putdata([rng.randrange(40, 220) for _ in range(64 * 48)])
            page.save(self.root / f"{name}.jpg")
        items = judge.inventory(self.root, ["supplement"])
        self.assertEqual(len(items), len(supplement.CASES))
        Image.new("RGB", (8, 8), "white").save(self.root / "stray.png")
        with self.assertRaisesRegex(ValueError, "extra.*stray.png"):
            judge.inventory(self.root, ["supplement"])
        (self.root / "stray.png").unlink()
        Image.new("RGB", (64, 48), "black").save(self.root / "m18.jpg")
        with self.assertRaisesRegex(ValueError, "Black or flat sheet m18.jpg"):
            judge.inventory(self.root, ["supplement"])
        self.assertEqual(
            judge.evidence(["sheets", "supplement"]), ["sheets", "supplement", "gasp"]
        )
        self.assertEqual(
            judge.evidence(["sheets", "sequence"]), ["sheets", "sequence", "blind"]
        )

    def test_prone_return_check_needs_the_drop_and_the_return(self):
        env = supplement.CASES["prone-return"]
        self.assertEqual(env["FC_PARADE_STANCE"], "0.2:stand;2.15:prone;2:stand")
        n = int(env["FC_SHOT_FRAMES"])
        rows = [
            {
                "fps": 30,
                "frame": 151 + i,
                "pose_frame": 151 + i,
                "tick": 2 * i,
                "input": {"height": 0.68 if 10 <= i < 80 else 1.75},
            }
            for i in range(n)
        ]
        supplement.check_take("prone-return", {1: rows}, env)
        for r in rows[80:]:
            r["input"]["height"] = 0.68
        with self.assertRaisesRegex(ValueError, "missing drop or return"):
            supplement.check_take("prone-return", {1: rows}, env)
        rows[5]["tick"] = rows[4]["tick"] + 5
        with self.assertRaisesRegex(ValueError, "tick gap"):
            supplement.check_take("prone-return", {1: rows}, env)


class Results(unittest.TestCase):
    def test_last_object_skips_the_prompt_and_a_repeated_earlier_answer(self):
        log = (
            'user\nReturn {"scores": ...} as sequence/{a,b}.\n'
            + json.dumps({"scores": {"face": 6.6}, "overall": 6.4})
            + "\ncodex\n"
            + json.dumps(
                {"scores": {"face": 4.1}, "overall": 6.0, "nested": {"scores": 1}}
            )
            + "\ntokens used 123\n"
            + json.dumps({"unrelated": True})
        )
        answer = results.last_object(log, "scores")
        self.assertEqual((answer["overall"], answer["scores"]["face"]), (6.0, 4.1))
        with self.assertRaisesRegex(ValueError, "pairs"):
            results.last_object(log, "pairs")

    def test_unblind_maps_sides_with_the_key(self):
        def cell(**scores):
            return {"scores": dict.fromkeys(results.AXES) | scores}

        answer = {
            "pairs": {
                "01-pivot": {
                    "A": cell(contact=5, weight=6),
                    "B": cell(contact=9, weight=9),
                },
                "02-traverse": {
                    "A": cell(contact=8),
                    "B": cell(contact=3, weight=None),
                },
            }
        }
        key = {"01-pivot": {"candidate": "A"}, "02-traverse": {"candidate": "B"}}
        found = results.summary(results.unblind(answer, key))
        self.assertEqual(found["fc"]["contact"], {"mean": 4, "min": 3, "n": 2})
        self.assertEqual(found["gasp"]["contact"], {"mean": 8.5, "min": 8, "n": 2})
        self.assertEqual(found["fc"]["weight"], {"mean": 6, "min": 6, "n": 1})
        self.assertEqual(found["fc"]["expression"], {"mean": None, "min": None, "n": 0})
        with self.assertRaisesRegex(ValueError, "do not match the key"):
            results.unblind(answer, {"01-pivot": {"candidate": "A"}})

    def test_score_row_records_model_effort_commit_and_evidence(self):
        answer = {
            "scores": {c: 5 for c in results.CATEGORIES},
            "overall": 6.0,
            "new_evidence": {"supplement": {"scores": {"face": 4}, "overall": 5.5}},
        }
        row = results.table_row(
            answer,
            {"commit": "6de45d9e" + "0" * 32, "evidence": ["sheets", "supplement"]},
            {"model": "m", "effort": "high"},
            "24",
        )
        first, second = row.splitlines()
        self.assertTrue(
            first.startswith(
                "| 24 | 6de45d9e | m | high | sheets, supplement | **6.0** | 5 |"
            )
        )
        self.assertTrue(
            second.startswith("| 24 new | 6de45d9e | m | high | supplement | (5.5) |")
        )
        self.assertEqual(first.count("|"), results.HEADER.splitlines()[0].count("|"))

    def test_runner_pins_effort_and_reads_what_codex_used(self):
        cmd = runner.command(Path("blind"), "prompt", Path("last.txt"), "gpt")
        self.assertIn("model_reasoning_effort=high", cmd)
        self.assertEqual(cmd[cmd.index("-s") + 1], "read-only")
        self.assertEqual(cmd[cmd.index("-C") + 1], "blind")
        self.assertEqual(cmd[-1], "prompt")
        Path("tmp").mkdir(exist_ok=True)
        scratch = tempfile.TemporaryDirectory(dir="tmp")
        self.addCleanup(scratch.cleanup)
        log = Path(scratch.name) / "out.txt"
        log.write_text(
            "OpenAI Codex\n--------\nmodel: gpt-6.3\nreasoning effort: low\n"
        )
        self.assertEqual(results.header(log), {"model": "gpt-6.3", "effort": "low"})


if __name__ == "__main__":
    unittest.main()
