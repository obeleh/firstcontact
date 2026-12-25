# Converted map impact checks · #221 · 2026-12-24 UTC

First inspected on v0.173.0 (d90619c). Verified all eight hashes again on
25 December on the live server running b7399ee. The table gives SHA-256
values from storage. No live match or package changed.

| Map | JSON revision | GLB companion |
|---|---|---|
| Castle | d0b7642ca5abb4b098ed3945e2e1d82064117c6efb6bdf12a25c59b405d60fe4 | a3bc19c516a6a415f03e3315a447bc3fb85b56970c8c490faaa47cf18af88a9d |
| River | 6fa4dcf5f9225e303f385d6bbe01d8893d04b3487325a324680076fa277adbae | dc9d3963393995405a667a4c47c028db187ed19652b5048ffa63b9fc3db2960b |
| Docks | 3e6b99f20b192dece3601b10d9dfb6e5b11497172a6ccd92be7e607f8655551d | 9ec616daf331197bb61cb2664277ad2eb8a7f32ad9b50ab2b4c87f433f63a78d |
| Wilderness | d869581c1da770e6797f50bbd9f53f05aee30ac5bb8e9b2efd7f075537a69fb2 | 309b9d0cfe0dc8e45552684d5a8b09e98df8af5eb12fb3eb67c524188f674b23 |

Matched sorted float32 corner triples against the visual scene before
foliage filtering. Every distinct collision key had at least one match.
Coincident faces can share a key. A match alone says nothing about which
face is visible from a particular firing position.

| Map | Distinct keys | Unclassified names in [#476](https://github.com/obeleh/firstcontact/pull/476) | Of those, with collision matches |
|---|---:|---:|---:|
| Castle | 22,180 | 13 | 13 |
| River | 7,103 | 8 | 8 |
| Docks | 22,991 | 16 | 14 |
| Wilderness | 5,068 | 0 | 0 |

Docks has 23,494 explicit triangle tags. Neither mp05_dark nor
mp05_alphaset01.rsb matched a collision face. The other three packages
rely on scene repair at load time. Unknown solid names default to stone.

## Mixed textures

- Castle mp06_texset_4.rsb and River mp01_texset_4.rsb share a plank
  strip. At Castle (-60.080, 30.477, -4.052), UV (0.405, 0.446), and
  River (-72.262, 11.854, -16.148), UV (0.438, 0.326), expect wood.
  Both names fall back to stone. Only 183 Castle and 4 River distinct
  keys had all matching faces wholly inside the V interval [0.125, 0.625].
  Check repeating UVs before extending this selection. The sink and
  cabinet regions below it make a whole-texture override unsafe.
- Castle mp06_texset_8.rsb covers both pale plaster at (-8.647, 31.510,
  58.281), UV (0.664, 0.331), and wood paneling at (-8.847, 30.543,
  52.348), UV (0.663, 0.663). Stone fits the former. The latter needs
  wood. Some triangles span strips, so a centroid rule can misclassify hits.
- Docks mp05_tex_set2.rsb packs vehicles and doors together. The four
  metal door panels use U [0.75, 1] and V [0.5, 1]. All 48 triangles
  (zero-based 14506 through 14553 inclusive) carry stone (0). A local
  trial changed only these tags to metal (4) and preserved all 23,494
  indices, the palette and the rest of the map. This also changes
  penetration. Recheck the doors from both sides before publication.
  Leave mixed car paint, glass and tire regions unresolved.
- All other unidentified regions retain their existing fallback or tag.
  No complete atlas was reclassified.

## Collision verification on 25 December

On b7399ee with the atlas changes, I used the stored JSON and GLB
pairs above locally. The converter and legacy repair now check all three
UV corners. Each must lie within one rectangle, including U in [0, 1]
for the plank strip. Repeated and seam-crossing faces keep the fallback.
The remaining parts of each atlas still need review, so the converter
continues to list the texture among its unknown names.

| Package | Selected triangles | Confirmed surface by ray and surface lookup |
|---|---:|---|
| Castle | 117 | 117 wood |
| River | 4 | 4 wood |
| Docks | 48 | 48 metal after local retagging |
| Wilderness | 0 | No changes |

For each selected triangle, start 0.5 mm along its normal from the
centroid and cast 1 mm back towards it. Castle, River and Wilderness
had zero unmatched triangles during legacy repair. Docks already has
explicit tags and skips repair. For Docks I matched the selected scene
triangles by their three positions and applied the new tags only in
memory. The stored revision still says stone. Reconvert and publish a
new Docks package before testing the doors in a live match. Check the
revision on a joining client before recording the listening results.

## Local multiplayer downloads

I started a separate local server for each map and joined from a
background client with an empty map cache. The downloaded
JSON and companion hashes matched the table above for Castle, River and
Wilderness. For Docks, I staged a local JSON with the 48 door tags changed
from 0 to 4, serialized as compact JSON. The joining client cached revision
`dbbb8522c0ac1e06cfe500de5310e38481ba42f44b324cc35ad5af9364ae5f93`
and the original Docks companion.

I then repeated all four joins from a windowless client built with the
atlas changes. In each joined world I cast the same rays and checked
`impact_sound` at the shooter position and a second listener position.
All 121 plank hits selected wood. All 48 door hits selected metal.
Both positions used the hit point as the source in all 169 cases.
These checks cover map transfer, collision and cue selection. They do
not exercise network shot delivery or audible playback.

## Multiplayer listening sheet

These are collision triangle centroids in world metres. Paths are expected
from the material on b2e5d44. Neither listener has been checked by ear.
Confirm the actual hit point because intervening geometry can block a shot.

| Map and surface | X, Y, Z | Expected cue | Shooter / nearby listener |
|---|---|---|---|
| Castle wall | -91.947, 35.146, -2.761 | stone.ogg | pending / pending |
| Castle boards (generic wood) | -20.677, 37.022, 81.080 | wood.ogg | pending / pending |
| Castle I-beam | 34.549, 35.721, -11.291 | metal.ogg | pending / pending |
| Castle truck window | -32.933, 28.878, -57.585 | glass.ogg | pending / pending |
| Castle grass | 168.102, 32.001, -50.012 | dirt.ogg at 0.44 | pending / pending |
| Wilderness ground | -174.167, 49.006, 190.312 | dirt.ogg at 0.56 | pending / pending |
| River plank strip | -72.262, 11.854, -16.148 | wood.ogg after correction | pending / pending |
| Docks door | -40.941, 54.949, 160.322 | metal.ogg after correction | pending / pending |

Use matching builds containing #476. A client built from d90619c maps
glass to stone and classifies Castle doorwindowtrim2 as glass. On b2e5d44
the trim at (-70.647, 31.677, 28.748) should play wood.

The server and joining client repair legacy meshes from the scene.
For landed events, net.rs resolves both hit and entry with Range::surface_name.
The client calls impact_sound at each contact point. A matching confirmed
prediction should not replay the shooter's cue. Test a thin panel in front
of a wall for one entry and one final impact on each client. Also check
two successive panels. The simulation keeps only the first pierced entry
via get_or_insert, so intermediate contacts cannot each produce a separate
entry cue through this event. Record corrections and duplicates separately.

## Earlier local verification on b2e5d44

Applied the candidate JSON Patch in memory to the hash-checked Docks JSON.
Loaded both versions with MapFile::to_range and cast Range::ray along the
inward normal at each triangle centroid. From 0.5 mm away, all 48 hits
resolved to stone before and metal after, including the surface_name lookup.
From 20 mm away, 32 probes reached the target within 1 mm, including both
broad faces of each door. The other 16 encountered adjacent geometry.
For example, probes for 14506 and 14508 struck stone 2.3 and 4.4 mm
before the target. Keep the surrounding stone intact.

The following ten existing tests passed with these filters.

- `cargo test --locked -p fc-client --lib impacts_follow_the_hit_not_the_shooter` (1)
- Client test binary with `impact_prediction::tests` (3)
- `cargo test --locked -p fc-sim --lib map_repair` (3)
- Simulation test binary with `panels_stop thin_plates collision_trimesh_per_triangle` (3)
