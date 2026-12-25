# Converted map impact checks · #221 · 25 December 2026

## Stored packages

Verified these SHA-256 values on the VPS after staging Docks. The running
server accepted Docks at 21:43:51 UTC. The active match stayed on its own
map. All joins and firing checks below used separate local servers with
the same files and the surface rules in this change, based on 9bed7d6.

| Map | JSON revision | GLB companion |
|---|---|---|
| Castle | d0b7642ca5abb4b098ed3945e2e1d82064117c6efb6bdf12a25c59b405d60fe4 | a3bc19c516a6a415f03e3315a447bc3fb85b56970c8c490faaa47cf18af88a9d |
| River | 6fa4dcf5f9225e303f385d6bbe01d8893d04b3487325a324680076fa277adbae | dc9d3963393995405a667a4c47c028db187ed19652b5048ffa63b9fc3db2960b |
| Docks | a93927aac7ce9c3491ec07ed5e067edc86fadf984e56cf3b818a77b967fe4eb0 | 9ec616daf331197bb61cb2664277ad2eb8a7f32ad9b50ab2b4c87f433f63a78d |
| Wilderness | d869581c1da770e6797f50bbd9f53f05aee30ac5bb8e9b2efd7f075537a69fb2 | 309b9d0cfe0dc8e45552684d5a8b09e98df8af5eb12fb3eb67c524188f674b23 |

Castle, River and Wilderness have no per-triangle tags. Both client and
server repair these on load from the scene. The rule takes effect on a
matching build without changing their packages. Docks has explicit tags,
which the loader preserves. Starting with revision
`3e6b99f20b192dece3601b10d9dfb6e5b11497172a6ccd92be7e607f8655551d`,
only 1,201 of 23,494 tag values changed from 0 (stone) to 4 (metal).
Checked the palette, vertices, triangle indices, scene and every other
layout field for equality. The earlier 48-door trial was local only.

## From visible surface to collision

Matched scene and collision triangles by the three sorted float32
positions. Inspected texture regions and the UVs of matching faces. A
mixed texture qualifies only when all three corners lie inside the same
verified patch. The converted mesh uses the same patches as legacy repair.
A name override still takes priority at conversion.

| Map | Selected triangles, including the earlier plank and door fixes | Names still needing review |
|---|---|---|
| Castle | 1,044 wood and 475 metal | 10 |
| River | 424 wood and 170 metal | 8 |
| Docks | 1,201 metal | 15 |
| Wilderness | No changed faces | 0 |

The counts in the last column are distinct scene material names with no
full-name classification, excluding pass-through cards. A partly mapped
atlas still counts once. No two scene matches disagreed on a selected face.

- Castle and River share planks, crates, inset wood, kitchen units and
  metal appliances. Castle also has ribbed metal siding, barrel ends
  and wall panelling. The plaster on the same atlas stays stone.
- Docks has 48 steel door triangles (14506–14553), 28 shutter triangles,
  777 bollard and roller-door triangles, 270 cargo-wall triangles, 54
  overhead track triangles, 16 duct triangles and 8 filing-cabinet triangles.
  Cargo walls on the next UV tile qualify separately. A face between two
  tiles can span asphalt and keeps its tag.
- Unknown solid areas retain the stored tag on Docks or fall back to stone
  on legacy maps. These include mixed vehicle paint, glass and tyres,
  cloth and fittings, lighting and office props, weathered slats of uncertain
  material, and seams between sink, worktop and cabinets. Docks also has
  an alpha texture without a collision match. Do not mark whole atlases
  as metal or wood.

## Joined-world checks

Joined each map with an empty cache, then joined again with the same cache.
Both runs verified the downloaded layout and scene against the hashes
above. The second runs used the cache. For each of the 3,314 faces, cast
toward it along the normal from both sides, resolve the surface index to
a name and check the cue path and source position for two listeners.

At 0.5 mm from each centroid, 3,307 faces were clear on the first attempt.
Four Castle drum faces (2848, 2849, 2852 and 2853) touched ground triangle
15043 within 0.41–0.50 mm. The ground side correctly returned dirt. A
0.1 mm offset isolated the metal on all four. A coplanar worktop covered
the centre of three sink rims (Castle 22255, River 6269 and 6383). Moving
the test point to barycentric weights 0.8, 0.1, 0.1 on those same faces
reached metal in both directions. All 3,314 checks passed with those
points on both joins. Overlapping geometry is unchanged.

## Multiplayer listening

Two network clients joined each server. A test-only position control
placed the shooter and a nearby listener. The shooter aimed and fired
using the normal simulated inputs. Captured the landed events and the
voices produced by the client simulation after prediction, cue selection,
occlusion and stereo decoding. Listened to the two outputs separately
with the playback gain, speed and relative start times applied, isolating
impacts from gunfire. The table gives measured world contacts in metres.

| Map and surface | Contact (X, Y, Z) | Expected | Heard by shooter and nearby listener |
|---|---|---|---|
| Castle wall | -91.947, 35.144, -2.760 | stone.ogg | hard stone crack |
| Castle boards | -20.682, 37.022, 81.089 | wood.ogg | woody knock at entry and a second contact 0.25 m behind |
| Castle I-beam | 34.579, 35.728, -11.218 | metal.ogg | low metallic ring |
| Castle truck window | -32.933, 28.876, -57.584 | glass.ogg | glass tinkle |
| Castle grass | 79.748, 18.297, 94.743 | dirt.ogg, gain 0.44 | soft thud |
| Castle window trim | -70.647, 31.675, 28.749 | wood.ogg then stone.ogg | knock followed by a hard crack |
| Castle panel | -8.847, 30.539, 52.350 | wood.ogg | wood |
| Castle plaster | -8.647, 31.508, 58.281 | stone.ogg | stone |
| Wilderness ground | -174.167, 49.002, 190.296 | dirt.ogg, gain 0.56 | earth thud |
| River inset | -71.118, 13.389, -15.472 | wood.ogg then stone.ogg | wood, then stone at -73.040, 11.764, -30.070 |
| River inset | -70.651, 14.022, -15.472 | wood.ogg then dirt.ogg | wood, then earth at -70.651, 10.133, -50.562 |
| Docks door | -40.941, 54.947, 160.321 | metal.ogg | metal |
| Docks shutter | -86.801, 55.507, 167.753 | metal.ogg | metal |

Across 53 rounds (26 Castle, 7 River, 19 Docks and 1 Wilderness), each
listener received one voice per contact, 64 each, including 11 entry
and final-hit pairs. Compared counts, clip name and position within
the prediction tolerance. All 49 predicted rounds matched. Four were
deferred to the server. No corrections, missing or extra cues. Excluded
unreachable targets and two trigger pulls on an empty magazine, then
repeated those two with ammunition. The protocol carries only the first
pierced entry and final contact. It cannot describe every intermediate
panel on a shot through several layers.

The automated checks cover atlas boundaries in `surface_class.rs`,
material-to-clip mapping in `client.rs` and duplicate suppression in
`impact_prediction.rs`. Private scene files stay outside Git.
