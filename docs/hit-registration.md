# Hit registration under latency and packet loss

The server decides every hit. A client draws other soldiers a few ticks behind the newest snapshot it received ([`src/playback.rs`](../src/playback.rs)): 2 to 6 ticks, depending on how jittery the link is. A trigger pull then needs half a round trip to reach the server. Until #162 the server flew each bullet against where its targets stood when the bullet arrived. At any real ping, a running target was no longer where the shooter had aimed.

## How the server resolves a shot now

1. With every input that pulls the trigger, the client sends `shown`: the server tick, with its fraction, that playback was drawing on that frame.
2. The server keeps the poses of every soldier for the last 16 ticks (250 ms) in [`src/rewind.rs`](../src/rewind.rs). It stores them as the wire rounds them, so they match exactly what clients receive.
3. Each bullet flies against the soldiers as they stood `tick - shown` ticks ago. The server blends the poses with the same function playback uses to draw them. Walls and the rest of the map are always current, so cover stops a bullet exactly as before.
4. Bounds:
   - A shot never rewinds more than 250 ms, whatever the shooter's ping. Beyond that the shooter must lead the target again.
   - The server never rewinds into the future.
   - The server never rewinds a soldier who died or respawned since the shown tick. Such a soldier is tested where they stand now.
   - Bots act on the live state and never rewind.
5. Every landed shot is logged with its rewind, for example `shot 16 player 1 seq 281 rewind 181 ms hit ...`.

`FC_LAG_COMPENSATION=off` on the server turns the rewind off. Bullets then meet live poses, as before.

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

`net::tests::a_lagged_shooter_hits_the_running_target_it_sees` runs the same check through the real server over loopback. A shooter on a 120 ms link aims at a strafing player and fires. At least 90% of the shots that hit the target on the shooter's screen must hit on the server too.

## Not covered

- Disputed shots are not yet shown to players; that is #163.
- The damage volumes follow the rig, not the animated model; see #164.
- Grenades and 40 mm rounds are physics projectiles and are not rewound.
