"""Numerical checks for the live joint gate and the silhouette comparison."""

import unittest
from unittest.mock import Mock

import numpy as np

from agreement import JOINTS, KIT, Model, measure, residuals, summarize, windows
from silhouette import rotation, transform


class Agreement(unittest.TestCase):
    def test_strict_limit_and_null_dead_frame(self):
        target = {k: [[0, 0, 0], None] for k in JOINTS}
        model = Mock()
        mask = np.ones((3, 3), np.uint8)
        model.masks.return_value = (mask, mask, ["arm"], ["UpperArm.L"])
        row = dict(
            alive=True,
            frame=151,
            rewind=target,
            pre=target,
            post=target.copy(),
            agreement=dict(eased=target, before_hit=target, grip=target),
        )
        for x, ok in [(0.00999, True), (0.01, False)]:
            row["post"]["elbow.L"] = [[x, 0, 0], None]
            m = measure(row, model)
            self.assertEqual(m["passes"], ok)
            self.assertAlmostEqual(m["stages"]["sleeve"]["elbow.L"], x * 1000)
        del row["post"]["ankle.L"]
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            measure(row, model)
        self.assertIsNone(measure(dict(alive=False, rewind=None), model))
        summary = summarize(
            [dict(residual=None), dict(residual=m, frame=151, take="side")]
        )
        self.assertEqual((summary["live"], summary["passes"]), (1, 0))
        self.assertEqual(summary["arms"]["part"], "elbow.L")
        self.assertEqual(summary["legs"]["passes"], 1)
        self.assertEqual(summarize([dict(residual=None)]), {"frames": 1, "live": 0})

    def test_distances_include_negative_space_and_both_directions(self):
        a = np.zeros((30, 30), np.uint8)
        a[5:25, 5:25] = 1
        b = a.copy()
        b[10:19, 10:19] = 0
        b[15, 25:28] = 1
        r = residuals(a, b, ["glove"], ["Forearm.L"])
        self.assertEqual(r["outside"]["mm"], 10)
        self.assertEqual(r["excess"]["mm"], 6)
        self.assertAlmostEqual(r["iou"], 319 / 403)
        self.assertEqual(residuals(a, a, ["a"], ["b"])["iou"], 1)

    def test_kit_bind_and_camera_rotation(self):
        model = Model(KIT)
        self.assertEqual(len(model.names), 58)
        for pos, tri, joints, weights, _ in model.parts.values():
            self.assertLess(joints.max(), len(model.names))
            self.assertLess(tri.max(), len(pos))
            np.testing.assert_allclose(weights.sum(1), 1, atol=1e-6)
        turn = [0, 0.6, 0, 0.8]
        point = np.array([[0, 0, -1]])
        np.testing.assert_allclose(
            transform(point, [[0, 0, 0], turn]), [[-0.96, 0, -0.28]]
        )
        np.testing.assert_allclose(
            point @ rotation(turn).T @ rotation(turn), point, atol=1e-7
        )

    def test_step_lead_in_is_distinct_from_event_marker(self):
        self.assertEqual(
            dict(windows([1, 2, 3], {"idle": 0, "raise": 2})),
            {"idle": [1, 2], "raise": [3]},
        )
        with self.assertRaises(ValueError):
            list(windows([1, 2, 3], {"idle": 1}))


if __name__ == "__main__":
    unittest.main()
