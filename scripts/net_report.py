"""Summarize one client trace and print the largest movement correction in context."""
import json
import math
import os
from pathlib import Path
import sys

root = Path(os.environ.get("FIRST_CONTACT_NET_LOG", Path.home() / "Library/Logs/FirstContact"))
path = Path(sys.argv[1]) if len(sys.argv) > 1 else root
if path.is_dir():
    path = max(path.glob("fc-net-*.jsonl"), default=None)
if not path:
    sys.exit("No First Contact traces found")
with path.open() as stream:
    rows = [json.loads(line) for line in stream if line.endswith("\n")]
if not rows:
    sys.exit("No complete samples yet")
print(path.name, len(rows), "ticks,", rows[-1]["dropped"], "dropped samples")
# The first authoritative tick contains spawn placement. Omit life transitions too.
valid = [r for r in rows if r["alive"] and not r["life_change"]
         and r["server_tick"] > r["tick_delta"]]
moving = [r for r in valid if r["moving"]]
print(len(moving), "movement ticks,", sum(r["reset"] for r in valid), "camera resets")


def stats(samples, field):
    values = sorted(r[field] for r in samples if r[field] is not None)
    if values:
        print(f'{field:20} n={len(values):5} p95={values[math.ceil(.95*len(values))-1]:8.2f}'
              f' p99={values[math.ceil(.99*len(values))-1]:8.2f} max={values[-1]:8.2f}')


for field in ("input_ack_ms", "step_ms"):
    stats(valid, field)
stats([r for r in valid if r["frames"]], "max_frame_ms")
stats([r for r in valid if r["tick_delta"]], "since_snapshot_ms")
for field in ("correction_mm", "applied_mm"):
    stats(valid, field)
    if moving:
        print("  moving", end=" ")
        stats(moving, field)
if valid:
    peak = max(valid, key=lambda r: r["correction_mm"])
    if peak["correction_mm"] > 0:
        i = rows.index(peak)
        window = [r for r in rows[:i + 1] if peak["ms"] - r["ms"] <= 500]
        print("Previous 500 ms including largest correction")
        print("max fixed step ms", round(max(r["step_ms"] for r in window), 2),
              "max frame ms", round(max(r["max_frame_ms"] for r in window), 2),
              "max pending", max(r["pending"] for r in window))
        print("Largest correction and surrounding ticks")
        for r in rows[max(0, i-2):i+3]:
            print(json.dumps(r, separators=(",", ":")))
