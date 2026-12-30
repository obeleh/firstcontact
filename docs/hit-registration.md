# Hit registration under latency and packet loss

The server decides every hit. A client draws other soldiers a few ticks behind the newest snapshot it received ([`src/playback.rs`](../src/playback.rs)): 2 to 6 ticks, depending on how jittery the link is. A trigger pull then needs half a round trip to reach the server. Until #162 the server flew each bullet against where its targets stood when the bullet arrived. At any real ping, a running target was no longer where the shooter had aimed.

## How the server resolves a shot now

1. FC41 sends the fractional playback tick and the two snapshot ticks used to draw it. A click saves the displayed frame before the next simulation step. Held fire samples the latest display for subsequent rounds. No target coordinates or hit verdicts come from the client.
2. The server keeps the poses of every soldier for the last 16 ticks (250 ms) in [`src/rewind.rs`](../src/rewind.rs). It stores them as the wire rounds them, so they match exactly what clients receive.
3. The server reproduces interpolation across gaps of up to six ticks or velocity extrapolation up to two ticks past one snapshot. Invalid brackets fall back to bounded time-based rewind. The bullet advances along that delayed timeline. For each clear stretch, test the bullet against moving capsule endpoints at the same fraction of the tick. The eye-to-muzzle check takes no flight time. Penetration uses the remaining tick time. Walls and the rest of the map are always current, so cover stops a bullet exactly as before.
4. Bounds:
   - A shot never rewinds more than 250 ms, whatever the shooter's ping. Beyond that the shooter must lead the target again. `FC_MAX_REWIND_MS` on the server sets another bound, from 0 to 1000 ms. The server rounds it to whole ticks.
   - The server never rewinds into the future.
   - The server never rewinds a soldier who died or respawned since the shown tick. Such a soldier is tested where they stand now.
   - Bots act on the live state and never rewind.
5. Every landed shot is logged with its rewind, for example `shot 16 player 1 seq 281 rewind 181 ms hit ...`.

`FC_LAG_COMPENSATION=off` on the server turns the rewind off. Bullets then meet live poses, as before.

### Cost

For each tick, the server looks up each soldier's recorded pose by id, and it checks a stored tick from which that soldier has been alive and has not teleported. Before the server builds a soldier's damage volumes, it checks the bullet's path for that tick: a soldier whose feet are more than 3 m from the path is skipped. `rewind::tests::time_a_full_firefight` times 32 soldiers who fire across a ring at each other for 10 seconds. On an M-series Mac, a release build took 1.93 ms per tick before these changes and 0.26 ms per tick after them. Every bullet struck the same soldier in both builds.

```sh
cargo test --release -p fc-server rewind::tests::time_a_full_firefight -- --ignored --nocapture
```

The debug geometry overlay now draws hitboxes at the poses playback shows. These are the poses the server rewinds your shots to.

## The audit

`first-contact --hit-audit [--seconds 60]` replays a stationary shooter, sights up, firing every 0.23 s at a target 25 m away. The replay runs frame by frame at 144 fps over a simulated link. The client side draws the target with the real playback and aims at the chest it shows. The server side moves the target and resolves each bullet with the same `History::launch` and `History::fly` calls the game server uses. Every shot gets two verdicts:

- **Seen hits**: the bullet strikes the pose on the shooter's screen.
- **Server hits**: the server scored a hit.

The other columns:

- **Disputed** counts shots seen as hits that the server scored as misses. **Phantom** counts the reverse: hits the shooter never saw, such as a shot through cover.
- **Shown→live** is how far the target on screen was from its live position when the shot reached the server. **Shown→met** is how far it was from the pose the bullet actually met.
- With 5% loss, each snapshot and each input packet is lost independently. A lost input arrives one tick late.

The three target motions:

- **Crossing**: the target runs left and right across the line of fire.
- **Corner peek**: the target runs out from behind a wall and back.
- **Behind cover**: the target runs to and fro behind the wall and is never exposed.

### FC41 comparison

The tables below are the original baseline. Repeating the 60-second audit before and after FC41 on the same machine gave 6,168 rewind-enabled shots per build. Both runs registered all 3,252 on-screen hits and no extra hits. With 5% packet loss, the worst reported difference between displayed and reconstructed feet at launch fell from 3 mm to 0 mm rounded. This measures launch position, not the later intersection point or a change in real match accuracy.

### Crossing target

| Target | RTT | Loss | Rewind | Shots | Seen hits | Server hits | Disputed | Phantom | Shown→live p50 / max | Shown→met max | Rewind p50 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| crossing | 0 ms | 0% | off | 257 | 257 | 257 | 0 (0%) | 0 | 145 / 199 mm | 199 mm | 0 ms |
| crossing | 0 ms | 0% | on | 257 | 257 | 257 | 0 (0%) | 0 | 145 / 199 mm | 0 mm | 40 ms |
| crossing | 20 ms | 0% | off | 257 | 257 | 135 | 121 (47%) | 0 | 224 / 252 mm | 252 mm | 0 ms |
| crossing | 20 ms | 0% | on | 257 | 257 | 257 | 0 (0%) | 0 | 224 / 252 mm | 0 mm | 59 ms |
| crossing | 60 ms | 0% | off | 257 | 257 | 16 | 240 (93%) | 0 | 376 / 421 mm | 421 mm | 0 ms |
| crossing | 60 ms | 0% | on | 257 | 257 | 257 | 0 (0%) | 0 | 376 / 421 mm | 0 mm | 101 ms |
| crossing | 120 ms | 0% | off | 257 | 257 | 9 | 246 (96%) | 0 | 600 / 633 mm | 633 mm | 0 ms |
| crossing | 120 ms | 0% | on | 257 | 257 | 257 | 0 (0%) | 0 | 600 / 633 mm | 0 mm | 160 ms |
| crossing | 0 ms | 5% | off | 257 | 257 | 254 | 3 (1%) | 0 | 165 / 235 mm | 235 mm | 0 ms |
| crossing | 0 ms | 5% | on | 257 | 257 | 257 | 0 (0%) | 0 | 165 / 235 mm | 2 mm | 45 ms |
| crossing | 20 ms | 5% | off | 257 | 257 | 66 | 190 (74%) | 0 | 242 / 328 mm | 328 mm | 0 ms |
| crossing | 20 ms | 5% | on | 257 | 257 | 257 | 0 (0%) | 0 | 242 / 328 mm | 2 mm | 64 ms |
| crossing | 60 ms | 5% | off | 257 | 257 | 15 | 241 (94%) | 0 | 398 / 473 mm | 473 mm | 0 ms |
| crossing | 60 ms | 5% | on | 257 | 257 | 257 | 0 (0%) | 0 | 398 / 473 mm | 0 mm | 105 ms |
| crossing | 120 ms | 5% | off | 257 | 257 | 9 | 246 (96%) | 0 | 620 / 704 mm | 704 mm | 0 ms |
| crossing | 120 ms | 5% | on | 257 | 257 | 257 | 0 (0%) | 0 | 620 / 704 mm | 2 mm | 164 ms |

### Corner peek

| Target | RTT | Loss | Rewind | Shots | Seen hits | Server hits | Disputed | Phantom | Shown→live p50 / max | Shown→met max | Rewind p50 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| corner peek | 0 ms | 0% | off | 257 | 151 | 151 | 0 (0%) | 0 | 139 / 199 mm | 199 mm | 0 ms |
| corner peek | 0 ms | 0% | on | 257 | 151 | 151 | 0 (0%) | 0 | 139 / 199 mm | 0 mm | 40 ms |
| corner peek | 20 ms | 0% | off | 257 | 150 | 84 | 65 (43%) | 0 | 213 / 252 mm | 252 mm | 0 ms |
| corner peek | 20 ms | 0% | on | 257 | 150 | 150 | 0 (0%) | 0 | 213 / 252 mm | 0 mm | 59 ms |
| corner peek | 60 ms | 0% | off | 257 | 149 | 23 | 125 (84%) | 0 | 370 / 421 mm | 421 mm | 0 ms |
| corner peek | 60 ms | 0% | on | 257 | 149 | 149 | 0 (0%) | 0 | 370 / 421 mm | 0 mm | 101 ms |
| corner peek | 120 ms | 0% | off | 257 | 149 | 17 | 130 (87%) | 0 | 587 / 633 mm | 633 mm | 0 ms |
| corner peek | 120 ms | 0% | on | 257 | 149 | 149 | 0 (0%) | 0 | 587 / 633 mm | 0 mm | 160 ms |
| corner peek | 0 ms | 5% | off | 257 | 150 | 147 | 3 (2%) | 0 | 157 / 241 mm | 241 mm | 0 ms |
| corner peek | 0 ms | 5% | on | 257 | 150 | 150 | 0 (0%) | 0 | 157 / 241 mm | 3 mm | 45 ms |
| corner peek | 20 ms | 5% | off | 257 | 150 | 56 | 93 (62%) | 0 | 233 / 328 mm | 328 mm | 0 ms |
| corner peek | 20 ms | 5% | on | 257 | 150 | 150 | 0 (0%) | 0 | 233 / 328 mm | 1 mm | 64 ms |
| corner peek | 60 ms | 5% | off | 257 | 149 | 22 | 126 (85%) | 0 | 386 / 479 mm | 479 mm | 0 ms |
| corner peek | 60 ms | 5% | on | 257 | 149 | 149 | 0 (0%) | 0 | 386 / 479 mm | 3 mm | 105 ms |
| corner peek | 120 ms | 5% | off | 257 | 149 | 16 | 131 (88%) | 0 | 606 / 710 mm | 710 mm | 0 ms |
| corner peek | 120 ms | 5% | on | 257 | 149 | 149 | 0 (0%) | 0 | 606 / 710 mm | 3 mm | 164 ms |

### Behind cover

| Target | RTT | Loss | Rewind | Shots | Seen hits | Server hits | Disputed | Phantom | Shown→live p50 / max | Shown→met max | Rewind p50 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| behind cover | 0 ms | 0% | off | 257 | 0 | 0 | 0 (0%) | 0 | 139 / 199 mm | 199 mm | 0 ms |
| behind cover | 0 ms | 0% | on | 257 | 0 | 0 | 0 (0%) | 0 | 139 / 199 mm | 0 mm | 40 ms |
| behind cover | 20 ms | 0% | off | 257 | 0 | 0 | 0 (0%) | 0 | 211 / 252 mm | 252 mm | 0 ms |
| behind cover | 20 ms | 0% | on | 257 | 0 | 0 | 0 (0%) | 0 | 211 / 252 mm | 0 mm | 59 ms |
| behind cover | 60 ms | 0% | off | 257 | 0 | 0 | 0 (0%) | 0 | 370 / 421 mm | 421 mm | 0 ms |
| behind cover | 60 ms | 0% | on | 257 | 0 | 0 | 0 (0%) | 0 | 370 / 421 mm | 0 mm | 101 ms |
| behind cover | 120 ms | 0% | off | 257 | 0 | 0 | 0 (0%) | 0 | 587 / 633 mm | 633 mm | 0 ms |
| behind cover | 120 ms | 0% | on | 257 | 0 | 0 | 0 (0%) | 0 | 587 / 633 mm | 0 mm | 160 ms |
| behind cover | 0 ms | 5% | off | 257 | 0 | 0 | 0 (0%) | 0 | 156 / 235 mm | 235 mm | 0 ms |
| behind cover | 0 ms | 5% | on | 257 | 0 | 0 | 0 (0%) | 0 | 156 / 235 mm | 2 mm | 45 ms |
| behind cover | 20 ms | 5% | off | 257 | 0 | 0 | 0 (0%) | 0 | 230 / 328 mm | 328 mm | 0 ms |
| behind cover | 20 ms | 5% | on | 257 | 0 | 0 | 0 (0%) | 0 | 230 / 328 mm | 2 mm | 64 ms |
| behind cover | 60 ms | 5% | off | 257 | 0 | 0 | 0 (0%) | 0 | 386 / 473 mm | 473 mm | 0 ms |
| behind cover | 60 ms | 5% | on | 257 | 0 | 0 | 0 (0%) | 0 | 386 / 473 mm | 2 mm | 105 ms |
| behind cover | 120 ms | 5% | off | 257 | 0 | 0 | 0 (0%) | 0 | 605 / 704 mm | 704 mm | 0 ms |
| behind cover | 120 ms | 5% | on | 257 | 0 | 0 | 0 (0%) | 0 | 605 / 704 mm | 3 mm | 164 ms |

### What the audit shows

- **Without rewind**, a crossing target is disputed on 47% of shots at 20 ms RTT, 93% at 60 ms and 96% at 120 ms. By the time the bullet reached the server, the target had moved 0.2 to 0.6 m from where it was on screen.
- **With rewind**, every shot that struck the target on screen also struck it on the server, at every RTT, with and without 5% loss. The bullet met the shown pose to within 3 mm, which is the precision of the wire.
- **Cover**: no bullet reached a target that stood behind the wall, with rewind on or off.
- **Trade-off at a corner**: with rewind, a target that has just stepped back behind the wall can still be hit for up to the shooter's rewind (at most 250 ms). This is the "shot around the corner" every lag-compensated shooter accepts. The 250 ms bound limits it.

### Tests

The tests in `src/hit_audit.rs` assert these properties:

- No disputes or phantom hits with rewind up to 120 ms.
- Disputes without rewind.
- Cover holds.
- The rewind stops at its bound.
- Disputes stay rare under loss.

`net::tests::a_lagged_shooter_hits_the_running_target_it_sees` runs the same check through the real server over loopback. A shooter on a 120 ms link aims at a strafing player and fires. At least 90% of the shots that hit the target on the shooter's screen must hit on the server too. A shot that needed more than the 250 ms bound is not counted as a dispute. The test reads each shot's rewind from its server trace, because a loaded test machine can fall that far behind.

## Server shot traces

A server admin can see why the server scored each shot (#163). When an admin's bullet lands, the server explains it in `src/shot_trace.rs` and sends the result to that admin only. The hit verdict comes from the actual collision. Near-miss distances use the pose at the start of the landing tick and can differ from the closest approach during motion. The server never sends a trace to another player.

Open the admin menu (F5) and press Inspect Last Shot to show the latest trace. The HUD gives:

- the shot's event id and input sequence number
- the tick the trigger was pulled
- the tick of the poses the bullet met, and the rewind in milliseconds
- one verdict:
  - **hit**: the target's name and the region struck
  - **spawn protected**: the bullet struck a target that cannot take damage yet
  - **blocked**: the path runs through a soldier, but a surface stopped the bullet first. The HUD names the surface.
  - **missed by N m**: how far the path passed from the nearest soldier's damage volumes, up to 2 m
  - **no one within 2 m**: and the surface the bullet landed on

The view draws:

- the target's damage volumes in the pose the bullet met
- the bullet path in red
- a white line between the closest points of the path and the target

Compare the drawn pose with the hitboxes playback shows. When the two disagree, the rewind did not reach the pose on your screen.

The traces are a debug tool. A player is not told when the server disagrees with their screen.

`net::tests::an_admin_receives_a_trace_for_each_landed_shot` checks that every trace an admin receives matches one of that admin's landed shots.

## Damage volumes match the drawn soldier

A soldier's model and their damage volumes are built from one posed figure, `injury::Figure` (#164). The figure covers stance, lean, the walking and crawling stride, a reload and climbing a ladder. When an elbow reaches forward in a crawl, a support hand drops to the magazine or the arms reach for a rung, the volumes move with the drawn limb. The server builds each soldier's figure from the same pose it sends to clients (`Pose`, including the seconds left on a reload), so a rewound bullet meets the limbs the shooter saw.

`kit::tests::every_drawn_limb_lies_on_its_damage_volume` checks that every drawn arm and leg lies on its volume in these poses. The `injury::tests` crawl, reload and ladder tests fire at the moved limbs.

## Not covered

- The short flinch of a wounded limb is drawn only, and the damage volumes ignore it.
- Grenades and 40 mm rounds are physics projectiles and are not rewound.
