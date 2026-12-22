"""Summarize one client trace and print the largest movement correction in context."""
import json
import math
import os
from pathlib import Path
import sys

root = Path(os.environ.get("FIRST_CONTACT_NET_LOG", Path.home() / "Library/Logs/FirstContact"))
path = Path(sys.argv[1]) if len(sys.argv) > 1 else root
if path.is_dir():
    path = max(path.glob("fc-net-*ms.jsonl"), default=None)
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

# Compare monotonic intervals on each machine. Clocks need not agree.
if len(sys.argv) > 2:
    source = Path(sys.argv[2])
    files = sorted(source.glob("fc-net-*-server.jsonl")) if source.is_dir() else [source]
    peer = rows[-1].get("peer")
    if not peer:
        sys.exit("Use a client trace with a session peer number")
    sent = {}
    for file in files:
        with file.open() as stream:
            for line in stream:
                if not line.endswith("\n"):
                    continue
                sample = json.loads(line)
                if sample["peer"] == peer:
                    tick = sample["server_tick"]
                    if tick in sent:
                        sys.exit("Duplicate server tick. Use files from one server run.")
                    sent[tick] = sample

    def matches(r):
        return (r["tick_delta"] and r.get("peer") == peer
                and sent.get(r["server_tick"], {}).get("ack") == r["ack"])

    paired = [r for r in valid if matches(r)]
    if not paired:
        sys.exit("No matching peer, tick and acknowledgement in supplied logs")
    first = paired[0]["server_tick"]
    last = paired[-1]["server_tick"]
    server = [sent[t] for t in sorted(sent) if first <= t <= last]
    print(f"Matched {len(paired)} client updates for peer {peer}, server ticks {first}–{last}")
    print("Server trace gaps", last-first+1-len(server), "cumulative drops", server[-1]["dropped"])
    for field in ("tick_us", "late_us", "send_us", "queued", "new_inputs"):
        stats(server, field)
    print("Server waits", sum(r["waiting"] for r in server),
          "extra steps", sum(r["catch_up"] for r in server),
          "skipped inputs", sum(r["skipped"] for r in server),
          "reschedules", sum(r["rescheduled"] for r in server))
    for label, field in (("Largest matched correction", "correction_mm"),
                         ("Longest matched snapshot gap", "since_snapshot_ms")):
        event = max(paired, key=lambda r: r[field])
        if not event[field]:
            continue
        tick = event["server_tick"]
        prev = tick - event["tick_delta"]
        print(label, round(event[field], 2), "at tick", tick)
        if prev in sent:
            print("Client gap ms", round(event["since_snapshot_ms"], 2),
                  "server send interval ms", (sent[tick]["send_at_us"]-sent[prev]["send_at_us"])/1000)
        window = [sent[t] for t in range(max(first, tick-31), tick+1) if t in sent]
        print("Up to 32 server ticks through event, peak tick ms",
              max(r["tick_us"] for r in window)/1000,
              "max queue", max(r["queued"] for r in window),
              "waits", sum(r["waiting"] for r in window),
              "skipped", sum(r["skipped"] for r in window))
        print(json.dumps(sent[tick], separators=(",", ":")))
