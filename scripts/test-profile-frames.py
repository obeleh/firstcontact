#!/usr/bin/env python3
"""Regression checks for the frame profiler's offline analysis."""

import runpy
import tempfile
import unittest
from collections import Counter
from pathlib import Path

profile = runpy.run_path(str(Path(__file__).with_name("profile-frames.py")))
bench = runpy.run_path(str(Path(__file__).with_name("fps-bench.py")))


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

    def test_the_timeline_charges_overlapping_passes_only_for_moving_the_end_later(self):
        # The main pass waits behind nothing but overlaps two short passes; a
        # gap with nothing running is idle. The rows sum to the span.
        gpu = {"supported": True, "skipped": [], "invalid": [], "passes": [
            ("shadow", 0, 1), ("main", 1, 4), ("ssao", 2, 1), ("ui", 6, 1)]}
        frame = {"gpu": gpu}
        row = profile["gpu_timeline"](frame)
        self.assertEqual(row, {"shadow": 1, "ssao": 2, "main": 2, "(idle)": 1, "ui": 1})
        self.assertEqual(sum(row.values()), profile["gpu_span"](frame))
        skipped = profile["gpu_timeline"]({"gpu": dict(gpu, skipped=["fog"])})
        self.assertIsNone(skipped["fog"])
        self.assertIsNone(profile["gpu_timeline"]({"gpu": None}))

    def test_frame_logs_split_by_recorded_pose_and_old_logs_by_equal_parts(self):
        views = ["street", "gate"]
        times = [1., 2., 3., 4., 5.]
        self.assertEqual(bench["split_views"](times, [(0, 2), (2, 3)], views),
                         {"street": [1., 2.], "gate": [3., 4., 5.]})
        self.assertEqual(bench["split_views"](times, [], views),
                         {"street": [1., 2.], "gate": [3., 4.]})

    def test_the_frame_log_reader_finds_pose_changes_before_the_frame_times(self):
        with tempfile.TemporaryDirectory() as folder:
            log = Path(folder) / "1-a.txt"
            log.write_text("First Contact frame log\n\npose changes (sample pose):\n0 3\n2 4\n"
                           "\nframe times, ms:\n5.000\n6.000\n7.000\n")
            self.assertEqual(bench["read_log"](log), ([5., 6., 7.], [(0, 3), (2, 4)]))
            log.write_text("frame times, ms:\n5.000\n")
            self.assertEqual(bench["read_log"](log), ([5.], []))

    def test_builds_pair_by_round_against_the_first_build(self):
        rows = {1: {"base": 150., "new": 155.}, 2: {"base": 160., "new": 163.}, 3: {"base": 140.}}
        rounds, table, deltas = bench["paired"](rows)
        self.assertEqual(rounds, [1, 2, 3])
        self.assertEqual(table, {"base": [150., 160., 140.], "new": [155., 163., None]})
        self.assertEqual(deltas, {"new": [5., 3., None]})

    def test_missing_numbers_keep_the_column_width(self):
        self.assertEqual(bench["number"](None, "8.2f"), "       —")
        self.assertEqual(bench["number"](None, "+9.1f"), "        —")
        self.assertEqual(bench["number"](1.5, "+8.1f"), "    +1.5")


if __name__ == "__main__":
    unittest.main()
