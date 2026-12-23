# Load testing

`scripts/load_test.py` checks that a full dedicated server keeps its 64 Hz tick. It starts a server, then joins generated players to it with `first-contact --load-test`. The players move, fire bursts, reload, die and respawn. The script runs 1, 10 and 20 players over two links:

- **clean**: loopback, no impairment.
- **impaired**: 100 ms added round trip, up to 20 ms jitter each way and 2% UDP loss each way.

Each run prints one row of the report and checks the pass rules.

## Running it

```sh
cargo build --release
python3 scripts/load_test.py
```

The full matrix takes about four minutes. To run part of it:

```sh
python3 scripts/load_test.py --clients 20 --link impaired --seconds 60
python3 scripts/load_test.py --json        # one JSON object per run
python3 scripts/load_test.py --full-snapshots   # server sends every snapshot whole
```

`--full-snapshots` starts the server with `FC_SNAPSHOT_DELTAS=off`. Compare a run with and without it to see what snapshot deltas save.

The script uses `target/release/first-contact` unless you pass `--binary`. It needs a client build, because the generator uses the game's own client prediction. Runs repeat: the same `--seed` gives the same movement, the same aim and the same dropped datagrams.

The server and the generator share the machine. Run the test on an otherwise idle machine, and treat one slow run as noise until it repeats.

## Pass rules

A run passes when all of these hold:

- The server ticks at 60 Hz or more on average.
- The 99th-percentile tick spends 10 ms or less working. That is two thirds of the 15.6 ms tick budget.
- The generator kept pace. A generator that falls behind sends less than a real player would, so its result understates the load.
- No generated player lost its connection.

The script exits with status 1 when any run fails.

## The report

| Column | Meaning |
|---|---|
| tick Hz | Ticks the server ran per second while every player was connected |
| p99 ms | Upper bound of the histogram bucket that holds the 99th-percentile tick work time |
| max ms | Longest tick in the run |
| late | Ticks that started after their deadline |
| missed | Ticks the server skipped because it fell too far behind |
| udp | Players whose snapshots arrive over UDP |
| down / up kB/s/client | Game bytes the server sent to, and received from, each player |
| snap avg / p99 / max B | Encoded snapshot frame size. 1200 bytes is the UDP budget |
| udp % | Snapshots sent over UDP. The rest go over TCP: every 16th tick, and ticks that carry events |
| fallback % | Snapshots meant for UDP that went over TCP because they exceeded 1200 bytes |
| delta % | Snapshots sent as a patch against one the player acknowledged |
| delta miss | Patches a player dropped because its baseline was gone or the check failed |
| snaps | Prediction corrections over 5 cm while the player stayed alive |
| max corr m | Largest of those corrections |
| placed | Jumps over 2 m: the server placed the player on join or at a match start |
| gen kept pace | Whether the generator ran its 64 Hz loop on time |

## Server metrics

The server writes these metrics to `FC_METRICS_FILE` every 5 seconds, in Prometheus text format. Production servers write them too.

| Metric | Type | Meaning |
|---|---|---|
| `firstcontact_server_tick_seconds` | histogram | Time each tick spent working, not sleeping |
| `firstcontact_server_tick_max_seconds` | gauge | Longest tick in the last 5 seconds |
| `firstcontact_server_missed_ticks_total` | counter | Ticks skipped because the loop fell behind |
| `firstcontact_server_sent_bytes_total{transport}` | counter | Game bytes sent, `tcp` or `udp` |
| `firstcontact_server_received_bytes_total{transport}` | counter | Game bytes received, `tcp` or `udp` |
| `firstcontact_server_snapshots_total{route}` | counter | Snapshot frames by route: `udp`, `tcp` or `tcp_fallback` |
| `firstcontact_server_snapshot_route_bytes_total{route}` | counter | Encoded snapshot bytes by route |
| `firstcontact_server_snapshot_bytes` | histogram | Encoded size of each snapshot frame |
| `firstcontact_server_snapshot_max_bytes` | gauge | Largest snapshot frame since the server started |
| `firstcontact_server_snapshot_deltas_total` | counter | Snapshots sent as a patch |

They come after the existing players, bots, UDP peers, ticks and late-tick metrics.

## Snapshot deltas

Each input batch tells the server the newest snapshot the client decoded. The server keeps the snapshots it sent in the last second. When the client's acknowledged snapshot is among them, the server XORs the new snapshot's bytes against it and sends only the changed bytes behind bitmasks (`src/delta.rs`). It sends the whole snapshot instead when the patch would not be clearly smaller.

The client rebuilds the exact bytes and checks them against a checksum in the frame. A lost or reordered patch costs only that frame: every patch names its baseline, and the baseline advances only when the client acknowledges a newer snapshot. A player who has just joined has nothing acknowledged, so it gets whole snapshots first. The session key travels in every patch, so a forged datagram cannot borrow it from the baseline.

Results at 20 players, 30 s runs:

| link | snapshots | avg B | max B | down kB/s/client | TCP fallback |
|---|---|---|---|---|---|
| clean | whole | 776 | 1036 | 54.0 | 0% |
| clean | deltas | 301 | 987 | 23.6 | 0% |
| impaired | whole | 784 | 1074 | 56.4 | 0% |
| impaired | deltas | 512 | 972 | 39.2 | 0% |

The impaired link saves less because its baseline is about one round trip (100 ms) old, so more bytes have changed.

## The generator alone

`first-contact --load-test <host:port>` joins players to any server and prints one JSON summary line when it finishes:

```sh
first-contact --load-test 127.0.0.1:4762 --clients 20 --seconds 30 --latency 100 --jitter 20 --loss 2 --seed 1
```

With any impairment option, it starts a relay on a free local port. The relay forwards TCP after half the added latency each way, in order. It delays each UDP datagram by half the latency plus random jitter, so datagrams can arrive out of order, and it drops the given percentage. Point it only at servers you run: every generated player takes a seat.
