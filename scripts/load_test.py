#!/usr/bin/env python3
"""Repeatable multiplayer load test (#159).

Starts a dedicated server, joins 1, 10 and 20 generated players with
`first-contact --load-test` over a clean and an impaired link, samples the
server's metrics file and prints one report row per run. Exits non-zero when a
run misses the pass rules (see docs/load-testing.md).

    cargo build --release
    python3 scripts/load_test.py                    # full matrix, 30 s per run
    python3 scripts/load_test.py --clients 20 --seconds 60 --link impaired
"""

import argparse
import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINKS = {
    "clean": [],
    # A distant player on a poor connection: 100 ms RTT, up to 20 ms jitter, 2% UDP loss.
    "impaired": ["--latency", "100", "--jitter", "20", "--loss", "2"],
}
MIN_TICK_HZ = 60.0
MAX_P99_MS = 10.0
METRIC = re.compile(r'^(\w+)(?:\{(\w+)="([^"]*)"\})? (\S+)$')


def parse_metrics(text):
    """Prometheus text to {(name, label value or None): float}."""
    values = {}
    for line in text.splitlines():
        m = METRIC.match(line)
        if m:
            values[(m[1], m[3])] = float(m[4])
    return values


def histogram(values, name):
    """[(upper bound, cumulative count)] sorted by bound, +Inf last."""
    rows = [
        (float(label), count)
        for (metric, label), count in values.items()
        if metric == f"{name}_bucket" and label is not None
    ]
    return sorted(rows)


def quantile(before, after, name, q):
    """Upper bound of the bucket holding quantile q of ticks between two samples."""
    start = dict(histogram(before, name))
    rows = [(bound, n - start.get(bound, 0)) for bound, n in histogram(after, name)]
    total = rows[-1][1] if rows else 0
    if total == 0:
        return None
    return next(bound for bound, n in rows if n >= q * total)


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_for_port(port, server, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if server.poll() is not None:
            raise RuntimeError(f"server exited with {server.returncode}")
        try:
            socket.create_connection(("127.0.0.1", port), timeout=0.5).close()
            return
        except OSError:
            time.sleep(0.2)
    raise RuntimeError("server did not open its port")


def run(binary, clients, link, seconds, seed, scratch, full_snapshots=False):
    port = free_port()
    metrics_path = scratch / f"metrics-{clients}-{link}-{port}.prom"
    env = dict(os.environ, FC_METRICS_FILE=str(metrics_path))
    for key in ("FC_JOIN_KEY", "FC_MAP_STATE_FILE", "FC_BOT_COUNT_FILE", "FC_SNAPSHOT_DELTAS"):
        env.pop(key, None)
    if full_snapshots:
        env["FC_SNAPSHOT_DELTAS"] = "off"
    server_log = open(scratch / f"server-{clients}-{link}.log", "w")
    server = subprocess.Popen(
        [binary, "--server", f"127.0.0.1:{port}"],
        cwd=ROOT,
        env=env,
        stdout=server_log,
        stderr=subprocess.STDOUT,
    )
    samples = []  # (file mtime, metrics) on every rewrite
    try:
        wait_for_port(port, server)
        generator = subprocess.Popen(
            [binary, "--load-test", f"127.0.0.1:{port}", "--clients", str(clients),
             "--seconds", str(seconds), "--seed", str(seed), *LINKS[link]],
            cwd=ROOT,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            text=True,
        )
        last_mtime = None
        while generator.poll() is None:
            try:
                mtime = metrics_path.stat().st_mtime
                if mtime != last_mtime:
                    last_mtime = mtime
                    samples.append((mtime, parse_metrics(metrics_path.read_text())))
            except FileNotFoundError:
                pass
            time.sleep(0.25)
        out = generator.communicate()[0].strip().splitlines()
        if generator.returncode != 0 or not out:
            raise RuntimeError(f"generator exited with {generator.returncode}")
        summary = json.loads(out[-1])
    finally:
        server.terminate()
        try:
            server.wait(timeout=10)
        except subprocess.TimeoutExpired:
            server.kill()
        server_log.close()
    return report(clients, link, seconds, samples, summary)


def report(clients, link, seconds, samples, gen):
    # Measure only while every generated player was connected.
    full = [s for s in samples if s[1].get(("firstcontact_server_players", None)) == clients]
    row = {"clients": clients, "link": link, "errors": list(gen["errors"])}
    if len(full) < 2:
        row["errors"].append(
            f"only {len(full)} metrics samples with all {clients} players connected; run longer"
        )
        return row
    (t0, a), (t1, b) = full[0], full[-1]
    dt = t1 - t0
    delta = lambda name, label=None: b.get((name, label), 0) - a.get((name, label), 0)
    sent = delta("firstcontact_server_sent_bytes_total", "tcp") + delta(
        "firstcontact_server_sent_bytes_total", "udp"
    )
    received = delta("firstcontact_server_received_bytes_total", "tcp") + delta(
        "firstcontact_server_received_bytes_total", "udp"
    )
    p99 = quantile(a, b, "firstcontact_server_tick_seconds", 0.99)
    frames = {
        route: delta("firstcontact_server_snapshots_total", route)
        for route in ("udp", "tcp", "tcp_fallback")
    }
    frame_count = sum(frames.values())
    snapshot_p99 = quantile(a, b, "firstcontact_server_snapshot_bytes", 0.99)
    expected_updates = clients * seconds * 64
    row.update(
        window_s=round(dt, 1),
        tick_hz=round(delta("firstcontact_server_ticks_total") / dt, 1),
        p99_ms=None if p99 is None else round(p99 * 1000, 2),
        max_ms=round(
            1000 * max(s.get(("firstcontact_server_tick_max_seconds", None), 0) for _, s in full[1:]), 2
        ),
        late=int(delta("firstcontact_server_late_ticks_total")),
        missed=int(delta("firstcontact_server_missed_ticks_total")),
        udp_peers=int(b.get(("firstcontact_server_udp_peers", None), 0)),
        down_kbps=round(sent / dt / clients / 1000, 2),
        up_kbps=round(received / dt / clients / 1000, 2),
        snapshot_avg=round(delta("firstcontact_server_snapshot_bytes_sum") / frame_count) if frame_count else None,
        snapshot_p99=None if snapshot_p99 is None else int(snapshot_p99),
        snapshot_max=int(b.get(("firstcontact_server_snapshot_max_bytes", None), 0)),
        udp_share=round(100 * frames["udp"] / frame_count, 1) if frame_count else None,
        fallback_share=round(100 * frames["tcp_fallback"] / frame_count, 2) if frame_count else None,
        delta_share=round(100 * delta("firstcontact_server_snapshot_deltas_total") / frame_count, 1)
        if frame_count
        else None,
        delta_misses=gen.get("delta_misses", 0),
        snaps=gen["snaps"],
        placements=gen["placements"],
        max_correction_m=round(gen["max_correction_m"], 3),
        deaths=gen["deaths"],
        respawns=gen["respawns"],
        behind=gen["behind"],
        kept_pace=gen["behind"] <= 0.01 * gen["updates"] and gen["updates"] >= 0.95 * expected_updates,
    )
    return row


def verdict(row):
    problems = list(row["errors"])
    if "tick_hz" in row:
        if row["tick_hz"] < MIN_TICK_HZ:
            problems.append(f"tick rate {row['tick_hz']} Hz < {MIN_TICK_HZ}")
        if row["p99_ms"] is None or row["p99_ms"] > MAX_P99_MS:
            problems.append(f"p99 tick {row['p99_ms']} ms > {MAX_P99_MS}")
        if not row["kept_pace"]:
            problems.append("the generator fell behind; the result understates the load")
    return problems


COLUMNS = [
    ("clients", "clients"), ("link", "link"), ("tick_hz", "tick Hz"), ("p99_ms", "p99 ms"),
    ("max_ms", "max ms"), ("late", "late"), ("missed", "missed"), ("udp_peers", "udp"),
    ("down_kbps", "down kB/s/client"),
    ("snapshot_avg", "snap avg B"), ("snapshot_p99", "snap p99 B"), ("snapshot_max", "snap max B"),
    ("udp_share", "udp %"), ("fallback_share", "fallback %"), ("delta_share", "delta %"),
    ("delta_misses", "delta miss"), ("up_kbps", "up kB/s/client"), ("snaps", "snaps"),
    ("max_correction_m", "max corr m"),
    ("placements", "placed"), ("deaths", "deaths"), ("respawns", "respawns"),
    ("kept_pace", "gen kept pace"),
]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", default=str(ROOT / "target/release/first-contact"),
                        help="a client build of first-contact (default: target/release/first-contact)")
    parser.add_argument("--clients", type=int, nargs="+", default=[1, 10, 20])
    parser.add_argument("--link", choices=sorted(LINKS), nargs="+", default=["clean", "impaired"])
    parser.add_argument("--seconds", type=float, default=30.0, help="generator run time per run")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--json", action="store_true", help="print one JSON object per run")
    parser.add_argument("--full-snapshots", action="store_true",
                        help="run the server with FC_SNAPSHOT_DELTAS=off, to compare against deltas")
    args = parser.parse_args()
    if not Path(args.binary).exists():
        sys.exit(f"{args.binary} not found; run `cargo build --release` first")
    if args.seconds < 15:
        sys.exit("--seconds must be at least 15: the server writes metrics every 5 s")

    rows, failed = [], False
    with tempfile.TemporaryDirectory(prefix="fc-load-") as scratch:
        for link in args.link:
            for clients in args.clients:
                print(f"running {clients} client(s), {link} link, {args.seconds:g} s ...", file=sys.stderr)
                try:
                    row = run(args.binary, clients, link, args.seconds, args.seed, Path(scratch),
                              args.full_snapshots)
                except RuntimeError as e:
                    row = {"clients": clients, "link": link, "errors": [str(e)]}
                row["problems"] = verdict(row)
                failed |= bool(row["problems"])
                rows.append(row)
                if args.json:
                    print(json.dumps(row), flush=True)

    if not args.json:
        table = [[h for _, h in COLUMNS]] + [
            [str(row.get(k, "-")) for k, _ in COLUMNS] for row in rows
        ]
        widths = [max(len(r[i]) for r in table) for i in range(len(COLUMNS))]
        for r in table:
            print("  ".join(c.rjust(w) for c, w in zip(r, widths)))
        for row in rows:
            for p in row["problems"]:
                print(f"FAIL {row['clients']} client(s), {row['link']}: {p}")
        print(f"\npass rules: tick rate >= {MIN_TICK_HZ:g} Hz, p99 tick work <= {MAX_P99_MS:g} ms, "
              "generator kept pace, no client errors")
        print("FAILED" if failed else "PASSED")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
