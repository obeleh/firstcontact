#!/usr/bin/env python3
"""Regression checks for the frame profiler's offline analysis."""

import runpy
import unittest
from collections import Counter
from pathlib import Path

profile = runpy.run_path(str(Path(__file__).with_name("profile-frames.py")))


class ProfileTest(unittest.TestCase):
    def test_cpu_work_crossing_a_frame_boundary_is_split_once(self):
        frames = [
            {"start_ns": 10_000_000, "end_ns": 20_000_000},
            {"start_ns": 20_000_000, "end_ns": 25_000_000},
        ]
        data = {"labels": ["system draw", "queue_submit"], "threads": [
            {"spans": [(9_000_000, 2_000_000, 0), (19_000_000, 4_000_000, 0)]},
            {"spans": [(20_000_000, 7_000_000, 1)]},
        ]}
        self.assertEqual(profile["cpu_times"](data, frames), [
            {"system draw": 2.0}, {"system draw": 3.0, "queue_submit": 5.0}
        ])

    def test_incomplete_gpu_groups_never_become_zero_or_hide_valid_passes(self):
        gpu = {"supported": True, "skipped": ["ui"], "invalid": ["shadow"],
               "passes": [("fog", 0, 1), ("fog", 1, 3), ("shadow", 4, 5)]}
        row = profile["gpu_times"]({"gpu": gpu})
        self.assertEqual(row, {"fog": 4, "shadow": None, "ui": None})
        self.assertIsNone(profile["gpu_times"]({"gpu": None}))
        self.assertIsNone(profile["gpu_times"]({"gpu": dict(gpu, supported=False)}))
        rows = [Counter(fog=1, shadow=2), row, None]
        stats = profile["rank"](rows, [False, True, True])
        self.assertEqual(stats, [("fog", 2.5, 4, 4, 3, 2), ("shadow", 2, 2, 2, None, 1)])

    def test_queue_markers_join_by_frame_id_and_do_not_wrap_into_warmup(self):
        frames = [{"frame": 32, "waited_for": 29}, {"frame": 33, "waited_for": 32}]
        self.assertEqual(profile["queued_work"](frames, ["slow", "fast"]), [None, "slow"])

    def test_intervals_rank_excess_cost_separately_from_steady_work(self):
        rows = [Counter(draw=5), Counter(draw=5, upload=3), Counter(draw=5, upload=1)]
        missed = [False, True, True]
        self.assertEqual(profile["rank"](rows, missed)[0], ("upload", 4/3, 3, 3, 2, 3))
        self.assertEqual(profile["rank"](rows, missed, "mean")[0][0], "draw")
        self.assertEqual(profile["longest"](missed), 2)
        self.assertIsNone(profile["rank"](rows, [True] * 3)[0][4])


if __name__ == "__main__":
    unittest.main()
