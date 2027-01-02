# Bot navigation

Bots plan routes over the walkable ground of any map: the bundled native maps and maps converted
from other formats. The code is in `src/nav.rs` and `src/bot.rs` (#177).

## Weapons

Bots always bring a mix. The server measures once per map how far a soldier sees around its spawns.
Where that is short, as on Embassy, most carry the M4A1, its suppressed version or the M16A4.
The more open the map, the more bring the MK12 and the sniper rifles, which they fire from farther
away. A bot takes another weapon from the mix each time it spawns. With an empty rifle, or a bolt
action at arm's length, it draws the pistol.

## Objectives and squad decisions

During live team rounds the server assigns objective posts in living bot seat order.
A surviving bot takes over a vacant slot. Player binocular marks override automatic
destinations. Bots still fight visible threats and take cover.

- In Capture, up to three bots enter the circle. A fourth joins if the enemy is
  capturing or less than 15 seconds remain. The rest guard approaches.
- In Search & Destroy, one attacker approaches the site, with a second when ahead
  in living players or short on time. After planting, attackers guard and up to two
  defenders move in. Any eligible bot inside for one uninterrupted second can use
  the same plant or defuse action as a player. Freeze time does not count.
- An outnumbered bot without orders can regroup with the nearest ally when separated
  by more than 10 m. Mobile fighters prefer 2 m more distance when behind and
  2 m less when ahead. These decisions use living counts, never hidden enemy locations.
- For eight seconds the team remembers its latest casualty position. Bots prefer
  alternative patrol, flank and objective posts when choosing a new destination.
  Outside the objective, bots also reconsider their current post once when
  a new casualty falls within 3 m of the straight line to it. They keep the
  original post if all approaches pass that close. The memory resets each round.

## What a bot walks to

- **A remembered enemy**: one it saw and lost sight of, or one it heard. When the memory moves more
  than 4 m, the bot plans a new route. For one second after losing visual contact,
  skill 2+ bots can search up to 2 m ahead of the last observed movement. This changes
  only the search destination. A wall, new radio report or sound cancels the estimate.
- **A patrol goal**: when it has no order or known enemy, it explores. See
  [Patrols, spacing and raised positions](#patrols-spacing-and-raised-positions).

A bot that can see its enemy fights as before: it advances, backs off and strafes without a route.
Cover and grenades are also not routed.

### Pace

A bot sprints only while it knows of no enemy within 30 m. Closer to a remembered
enemy it walks with its rifle up, so it is quieter (heard from 12 m, not 25 m) and
ready to fire when the enemy appears. Within 10 m, bots of skill 2 and up shuffle,
which is heard from about a metre. Objective runners walk but never shuffle, and a
dash into cover is still a sprint. A shuffling bot counts as stuck only below a
quarter of its slower pace.

### Looking round corners

On a route, a bot with no known enemy looks where it walks. Within 6 m of a corner
where the route turns more than about 45°, it looks 4 m along the next leg instead:
the angle that opens first as it rounds the corner.

## Patrols, spacing and raised positions

The server keeps one record of map knowledge per team (`src/intel.rs`). It
holds only what the team's own soldiers, humans included, have seen. It never
records an opponent. Bots are re-created on respawn, so this record is how a
team remembers the map between lives.

- **Checked areas:** the map is split into 6 m squares. Every quarter second
  each soldier marks the square they stand in and the squares along five view
  rays, up to 35 m or the first wall. An area nobody has checked for 60 s
  counts as never seen. A new round clears the record.
- **Patrol goals:** a bot compares eight random points 12–36 m away. In modes
  other than team deathmatch, it also compares the spawns. The score favours
  areas nobody has checked recently and short walks. Each teammate, or
  teammate's goal, within 14 m lowers the score. In team deathmatch, spawns
  score lower. Without a team record (offline tools), bots patrol as before:
  short legs in team deathmatch, otherwise from spawn to spawn.
- **Leash:** the second bot of a pair does not follow its leader closely. It
  closes in only when the leader is more than 14 m away or out of sight for
  1.5 s, and stops 6 m from the leader. When it would otherwise stand still
  for 3 s, it moves to another goal within 12 m of the leader. Escorts of
  a human keep the closer 10 m / 5 m distances.
- **Raised positions:** the team looks for raised floors: 1.4 m or more above
  the ground around them, with an open view, preferably behind a parapet.
  Some are found where teammates stood. Others come from random samples of
  the map, checked one at a time with a route search of at most 6,000 cells.
  The team uses only positions a route reaches. It remembers positions and
  goals that no route reaches, and stops trying them.
- **No camping:** at most one bot in three heads for, or holds, a raised
  position. Each position is claimed by one bot. The bot watches for 6–10 s,
  sweeping the open side. Then the team keeps off that position for 40 s,
  and the bot keeps its next goal 15 m away for 30 s. A fight or a hit at the
  position ends the watch at once, and the team stays off it for 60 s.
- **Ladders:** routes never use ladders. A bot strafes past a ladder instead of
  pressing into it. A bot already on a ladder climbs down.
- **Stuck on a ledge:** after three failed routes a bot rests from routing for
  5 s. During that time it may step down a drop of up to 2.6 m, so it does not
  stay trapped on a ledge just above the 1.8 m safe drop. The limit stays
  0.4 m under the server's fall damage height.

To measure patrol spread, run one team of three bots per spawn on each map:

```sh
cargo test --release --no-default-features -p fc-server patrol_spread_on_maps -- --ignored --nocapture
```

Each `SPREAD` line lists the 5 m squares visited, the mean distance to the
nearest teammate, the share of time within 4 m of one, the share of time on
raised ground, the longest time spent within 3 m of one spot (mean and maximum),
the raised positions found that a route reaches, and the watches held. The
variant `stock` patrols without a team record and `intel` uses one.
`FC_SPREAD_MAPS`, `FC_SPREAD_SEEDS` and `FC_SPREAD_SECS` narrow the run.

## Quick tactical comparisons

Rotate through Embassy, Castle, Kestrel Pass, Waldau and The Country in that order.
Start with one 3v3 matchup per map and replay it with the experimental behaviour
on the opposite team. Keep spawn positions, random seeds, skill, aim and reaction
settings fixed within each pair. These ten rounds screen for regressions.
Repeat with fresh seeds across skills before treating a small win difference as a gain.

For routing changes, measure first arrival without opponents separately from
objective entries, survivors and team eliminations under fire. Report timeouts
separately. A nearby wall does not necessarily block the enemy's shot.

## Team grenades

A bot considers a quick frag throw after personally watching an enemy stay
within 1.5 m of one spot for at least 0.75 seconds. It previews a level throw
along its current heading with the normal bounce physics. The predicted blast
must be within 6 m of the sighting and more than 12 m from every friendly,
including the thrower. A team can have one bot frag in flight at a time.

Friendly bots pause steps toward the predicted blast inside the 12 m buffer.
They can move away, and the restriction expires with the fuse. This prediction
assumes the map stays still. A moving door can change the actual bounce.

## Hearing movement

The server emits a cue for each enemy footfall or jump landing. Bots can hear
sprinting up to 25 m away, walking up to 12 m, crouch walking up to 4 m and
jump landings up to 20 m. Solid obstructions halve those distances. Shuffling
reduces footstep range to a tenth. Crawling and airborne movement are silent.

Bots investigate an estimated bearing and distance. Hearing alone never grants
a visual sighting or authorizes a shot.

## Cover

A bot takes cover in four cases: it is hit, it is pinned (see
[Suppression](#suppression)), its magazine is empty, or it has finished a burst. It
looks for cover from its target's eye (#178). The search samples the ground around the bot in rings
0.75 m apart, out to 9 m. At 50 HP or less, or when the team is outnumbered,
the bot searches only the first three rings (2.25 m) to avoid a long exposed run. A sample is cover when all of these hold:

- it has a walkable floor within 1 m of the bot's height and room to stand,
- solid geometry hides a kneeling soldier there from the threat: both edges of the head and the
  middle of the body,
- the bot can walk straight there with 0.15 m to spare on each side, as the navigation grid checks
  shortcuts.

Because the ground itself is sampled, walls at any angle, terrain and the collision meshes of
converted maps all give cover. Foliage that only hides a soldier from sight does not count.

Each site is also checked for a standing soldier:

- **Full cover** hides a standing soldier too. The bot stays on its feet there.
- **Low cover** hides only a kneeling soldier. The bot kneels behind it.

The bot prefers a short walk. Full cover is worth 1.5 m of extra walking and hiding from the
nearest other visible enemy at the chosen stance is worth another 2 m. The bot holds the site for
a second and reloads there if it needs to. Against a target more than 4 m away, a bot
coming back around the side of standing cover leans toward its old firing lane. It edges
out only until it has a clear shot. The original cover deadline still ends the peek.

Outside the cover cycle, a bot facing a visible target beyond 7 m can kneel to reduce
its silhouette. It first checks a lower line to the target’s chest so a low wall does
not block the shot. Jogging bots and assigned objective runners skip this stance change.
A pinned bot kneels at any range.

### Suppression

An enemy round that passes within 1.5 m of a bot's body, or stops within 3 m of it
(for example in the bot's own cover), raises the bot's suppression. A close round
adds more. Suppression fades to about a third 1.6 s after the fire stops. Skill
scales how much a bot feels it: skill 1 feels 115%, skill 5 feels 55%.

- **Aim:** the bot's aim error grows by a factor of 1 + 1.5 × felt suppression.
- **Decisions:** the reaction time before a shot runs up to half as fast.
- **Pinned:** above 0.45 felt suppression, the bot takes cover without being hit.
  It stays down past the usual cover deadline and does not peek until the fire
  slackens below that level.

A near miss tells the bot nothing about the shooter. It hears the gunshot as usual.

## Team tactics

Bots on a team share what they see and split the work of a fight (#179). Human teammates count as
teammates too, but they make no callouts.

- **Callouts:** every tick, each bot passes on the enemies it can see. A teammate who hears a callout
  remembers that enemy at the called position, as if it had heard them. A callout never lets a bot
  see through walls: it aims and fires only at enemies it sees itself. When nobody on the team sees
  the enemy any more, the memory fades after 6 s as usual.
- **Fire support:** after assigning human escorts, the server pairs the remaining bots by living
  seat order. The second bot in each pair holds a clear shot beyond 7 m while the leader moves.
  A nearby bot in front of a teammate engaging the same enemy strafes away from that firing lane.
  A teammate can also anchor while another bot flanks the same target. Once two bots more than
  2.5 m apart have contact with the same enemy, both can hold their angles beyond 7 m.
  Close threats, blocked shots, cover and existing escort orders still take priority. Solo bots
  keep their normal combat movement.
- **Human firing lanes:** even without a shot or target callout, bots steer away from the first
  24 m of a teammate’s sightline. The check accounts for leaning, aim elevation and walls. A bot
  already in the lane tries to step aside. Obstacles and unsafe drops can prevent a clear exit.
- **Spacing:** mobile bots in combat bias their strafe away from teammates within 2.5 m.
  A supporting bot can hold its angle while the mobile teammate creates room.
- **Flanking (skill 2 and up):** when a teammate is fighting an enemy that this bot cannot see, the
  bot does not walk straight at them. It routes to a point 10 m from the enemy, swung 80° round from
  the teammate's line. It compares both wings at full and narrower angles, excluding blocked or
  occupied posts. A clear firing angle on the reported position comes first. Two samples along
  the straight approach favor less exposure when choosing between similar posts. This estimates
  risk before routing and does not check every turn. A report moving over 4 m triggers replanning.
  The teammate holds the enemy's attention from the front while the bot approaches from the side.
  Once the bot reaches the point or sees the enemy, it fights as usual.
- **Covering fire (skill 3 and up):** when a bot loses sight of its target while a teammate is
  flanking that target, it holds its position. For up to 2 s after it last saw the target, it fires
  bursts at the target's last position to keep them pinned down. It does not do this with fewer than
  10 rounds in the magazine.
- **Friendly fire:** a bot does not fire while a teammate's body is within 0.8 m of its line of fire,
  out to 2 m past its target.

## The navigation grid

The grid is generated from the map's collision geometry. No markup is needed.

- **Cells** are 0.4 m squares. Each cell has a floor that a standing soldier fits on. A downward ray
  finds the floor, and the player's own body test checks the room above it. One column can have more
  than one floor, for example a street and a balcony above it.
- **Edges** join neighbouring cells. A soldier walking straight from one cell to the other must not
  touch a wall, and must not:
  - step up more than 0.36 m (the player's step-up limit, which covers stairs and ramps),
  - step down more than 1.8 m (a fall starts to injure at 2 m),
  - cross ground too steep to stand on.

  The check probes for steps the way `Player::slide` does, including the point where the body first
  meets a step between two samples.
- **Narrow passages:** cells with little room around them cost more. Routes keep to the middle of a
  doorway and do not graze corners. A soldier can catch on a grazed corner and stop.
- **Corners:** a route keeps only its corners. When the way is clear with 0.15 m to spare on each
  side, a walker heads straight for a later corner. Before a sharp turn, the walker slows down.

The grid is not built in advance. A search asks only for the cells it expands. All bots on a server
share one grid for the current map, so later routes over known ground cost almost nothing. The grid
is discarded when the map changes.

## Unreachable destinations

A destination with no floor to stand on is rejected at once (`Nowhere`). A search stops in two
cases:

- it runs out of reachable ground (`Unreachable`),
- it reaches 50 000 cells (`TooFar`).

After either result, the grid remembers the explored cells for that destination. A later search
from those cells fails at once.

When a route fails, or a bot stays stuck on a route for half a second (for example behind another
soldier), the bot plans again from where it stands. After three failures in a row it stops routing
for 5 s. While a route is being planned, or when there is none, the bot walks the old way:
straight, turning away from walls and from drops deeper than 1.8 m.

Routes do not jump. On **Castle**, each gate in the curtain wall has a 0.58 m threshold. A soldier
must jump to climb it, so a bot outside the walls cannot walk to the spawns inside. Those searches
end as unreachable or too far, and the bots wander there. Jump edges are possible future work.

## Search cost

Live servers run route planning and A* on two worker threads. Bots keep steering locally
while waiting. The queue holds at most one full server's worth of requests. A full queue
defers submission until the next tick. Changing goals or moving two metres from the
search start cancels pending work. Workers check cancellation between 3,000-probe chunks.

The workers share the last 128 successful routes. Reuse requires the same destination
and a start less than a metre away. For a different start, the worker also checks that
the bot can walk to the first waypoint. Each worker keeps its own grid of collision
results. A map switch, live map edit, settled door change or broken-pane change retires
the old grid and routes. Movement still collides against the live world.

The deterministic offline patrol test below uses a shared budget of 3,000 probes per
tick. A probe is a ray or body test. Expanding a known cell costs one probe. These
numbers measure search cost in isolation, not live server tick latency.

To measure the cost, run:

```sh
cargo test --release --no-default-features -p fc-server route_search_cost -- --ignored --nocapture
```

The test patrols bots from the spawns for 30 s. Measured on a loaded 8-core development machine:

| Map     | Bots | Routes | Probes per tick, max | Probes per tick, mean | ms per tick | ms without routes |
|---------|-----:|-------:|---------------------:|----------------------:|------------:|------------------:|
| Embassy |    1 |      3 |                 3016 |                    56 |        0.04 |              0.01 |
| Embassy |    8 |     18 |                 3272 |                   283 |        0.24 |              0.08 |
| Embassy |   20 |     45 |                 3896 |                   318 |        0.44 |              0.22 |
| Castle  |    1 |      0 |                 3049 |                  1015 |        0.75 |              0.02 |
| Castle  |    8 |      0 |                 3193 |                  2735 |        2.34 |              0.12 |
| Castle  |   20 |      1 |                 3695 |                  2464 |        2.91 |              0.32 |

- **"ms per tick"** covers all bots, their thinking and movement included.
- **Over budget:** a tick can exceed the budget by one cell's probes. Following a route also costs a
  few probes outside the budget, for the shortcut checks.
- **Embassy:** each probe takes about 0.7 µs.
- **Castle:** probes take about 0.9 µs. Its large outdoor ground keeps searches running for most of
  the 30 s.
- **Memory:** the grid of a fully explored large map takes tens of megabytes.
