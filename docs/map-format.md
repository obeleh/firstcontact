# Author a First Contact map

Use the [Embassy map](../assets/maps/embassy.map.json) for a multiplayer district and the [Range map](../assets/maps/range.map.json) for a training layout. You can create a new layout entirely in JSON by replacing a shipped map in a worktree. The game currently recognizes the IDs `embassy`, `range`, and `castle`. Another selectable ID requires game code changes and a client update.

## Start with a playable room

Save this example as `assets/maps/embassy.map.json` in a scratch worktree. It defines a floor, one piece of cover, a plant, a light fixture, and four spawn slots. Add enclosing walls and screen those spawns before using it for a multiplayer match.

```json
{
  "schema": 2,
  "id": "embassy",
  "spawns": [
    {"pos": [-5, 5], "yaw": 0},
    {"pos": [5, 5], "yaw": 0},
    {"pos": [-5, -5], "yaw": 3.1415927},
    {"pos": [5, -5], "yaw": 3.1415927}
  ],
  "solids": [
    {"name": "ground", "pos": [0, -0.5, 0], "size": [18, 1, 18], "rot": [0, 0, 0, 1], "color": 10066064},
    {"name": "stone", "pos": [0, 0.6, 0], "size": [3, 1.2, 0.5], "rot": [0, 0, 0, 1], "color": 11115130}
  ],
  "scenery": [
    {"name": "grass", "pos": [3, 0, -3], "rot": [0, 0, 0, 1], "scale": [1, 1, 1]}
  ],
  "decorations": [
    {"shape": "box", "pos": [0, 1.24, 0], "size": [0.4, 0.08, 0.2], "rot": [0, 0, 0, 1],
     "material": {"color": 16773064, "roughness": 0.45, "metallic": 0, "emissive": [800, 620, 450]}}
  ],
  "lights": [
    {"pos": [0, 1.4, 0], "color": [1, 0.86, 0.72], "intensity": 40000, "range": 6, "radius": 0.15}
  ]
}
```

## Coordinates and geometry

Use metres in `[x, y, z]` order, with Y pointing up. Solid and decoration positions are the centres of their primitives. Sizes are full widths along the primitive's local axes. A box at `y = -0.5` with height 1 has a top face at ground level.

Use a unit quaternion in `[x, y, z, w]` order. `[0, 0, 0, 1]` is upright with no rotation. To rotate around Y by angle θ in radians, use `[0, sin(θ/2), 0, cos(θ/2)]`. Spawn positions use `[x, z]` at ground level. Spawn yaw is in radians, and zero faces negative Z.

| Field | Use |
| --- | --- |
| `schema`, `id` | Schema 2 and the level ID matching the file name. |
| `spawns` | Exactly four entries. Leave standing clearance and verify where a newly spawned player can be seen. |
| `solids` | Rendered cuboids that block movement and shots. Use ordinary names such as `stone`, `wood`, `metal`, `glass`, `brick`, or `ground`. Reserve names such as `board`, `moving plate`, and `trunk` for their existing game behaviours. |
| `scenery` | A bundled `fir`, `shrub`, `grass`, or `rock` with position, rotation and per-axis scale. Add a corresponding solid when the scenery needs physical cover. |
| `baked_light` | Optional [precomputed lighting](#precomputed-lighting) generated for this layout. |
| `texture_variations` | Optional [texture variation](#texture-variation) rules for shared materials. |
| `decals` | Up to 2,048 visual marks on walls, floors or static objects. See [Decals](#decals). |
| `decorations` | A `box`, `sphere`, or `cylinder` with position, rotation, size, and material. Use it for details players can walk or shoot through. Keep furniture that should block players in `solids`. |
| `models` | Bundled renderer models. Accepted names are `privet`, `shrub02`, `shrub03`, `shrub04`, `fern02`, `shrub`, `grass`, and `distant_fir`. Use the same transforms as scenery. Optional `concealment: true` puts a model in the Range concealment display. |
| `lights` | Point lights with position, sRGB color in 0–1, intensity in lumens, range in metres, and source radius in metres. A visible lamp and its light each need an entry. |
| `mist` | Optional [local morning mist](#local-morning-mist) in up to 32 regions. |
| `environment` | Optional per-map overrides for sun, ambient light, and fog. Set `ambient_brightness` for diffuse fill. Nothing nearer than `fog_start` is fogged. In clear air the haze then thickens with distance, turns distant scenery blue first and glows toward the sun, and all but hides what stands at `fog_end`. Under cloud, rain, snow or fog it rises in a straight line from `fog_start` to `fog_end`. |
| `doors` | At most 12 hinged doors. Each has a `hinge` point on the floor, a `yaw` in radians for the shut leaf, a leaf `size` of `[width, height, thickness]`, a `swing` in radians (positive turns towards negative Z at zero yaw), an optional `open: true` to start each round open, an optional `locked: true` for a door nobody can use, and a `color`. See [Doors](#doors). |
| `hideouts`, `stations` | `[x, z]` points for Range bot concealment and training dummies. Dummies face the origin. There are at most four training stations. |
| `fallback_spawns` | At most 8 reserve `[x, z]` respawn pockets. A team respawns there only when none of its own spawns is safe. |
| `player_walls` | At most 64 invisible boxes, each with a centre `pos` and a `size` in metres, that stop players and nothing else. Rounds, grenades and sight lines pass through. Use them to close off scenery that players can see and shoot into. Older clients and servers ignore them. |
| `petals` | At most 64 flowering canopies that drop drifting petals, visual only. Each has the ground point `pos` under the canopy, a `radius` up to 20 m, and the `height` up to 30 m that the petals fall from. Only clients that recognise the field show petals. |

The first five fields through `scenery` are required. Later arrays can be omitted. Colors on solids and decoration materials are decimal RGB integers. For example, `0xffffff` in a design tool becomes `16777215` in JSON. Solid colors can also select textures from the game's palette. A decoration material requires `color`, `roughness`, and `metallic`. The latter two range from 0 to 1. Optional fields include linear RGB `emissive` and a bundled `texture` named `soil`, `marble`, `paving`, or `track`. On textured boxes, `texture_repeats` sets the repetition along each local axis. Soft growth such as bamboo, flowers, or hanging blossom can set `sway` to `stem` (fixed at the bottom of its local height) or `hang` (fixed at the top). A round that passes within about 1.2 m sets it swaying until it settles back. Rounds still pass through it, as through every decoration. The format does not load arbitrary local paths or URLs from a server map.

For a human-sized bush, add this entry to `models` with its base on the ground. At unit scale it spans 2.4 × 2.1 m and stands 1.65 m tall. Use a client and server that recognize `privet`.

```json
{"name":"privet","pos":[12,0,-4],"rot":[0,0,0,1],"scale":[1,1,1],"concealment":true}
```

Meadow grass grows automatically on the Range grass palette, soil heightfields and imported collision triangles tagged `grass`. For imported maps set `collision_mesh.materials` and give each triangle its palette index in `tri_materials`. Mark paths, buildings and water separately. Visual texture names alone do not control growth. A package converted before collision materials existed has an empty `tri_materials`. When it has a visual scene, the server and every client repair it on load with the converter's current rules (#228): they remove triangles of alpha-masked plant textures (keeping the lower trunk of a combined tree), name the rest's material from its texture, and leave triangles without a scene match solid stone. Even a package with populated `tri_materials` can contain old plant or laundry cards (#572). Both loaders remove matched pass-through triangles while preserving existing surface labels on everything else. Masked fences, unknown materials and solid ground labelled `grass` still collide. The client samples the uppermost surface, so areas under roofs and overhangs stay clear. Both plants are visual only.

Keep materials and asset names consistent with the bundled maps. Give adjoining surfaces separate planes or an intentional seam to avoid flicker. Keep scenery roots within the soil bed and view the result from both directions along the intended route.

### Doors

A door is a leaf hung on a vertical hinge. Shut, it runs from `hinge` along the direction `yaw` turns +X towards, for `width` metres. Opening turns it by `swing` about the hinge. The leaf stands 2 cm above the hinge height so it clears the floor. Players use it with **V** when they look at it within 2 m. It takes 0.7 s to swing, blocks movement, sight and bullets wherever it stands, and sounds like wood when hit. A leaf never pushes a soldier: it waits until nobody is in its way. The server owns every door, and each new round starts it as the map says.

This door hangs on the inside face of the Range hut's 0.5 m wall, which runs along Z = -15, behind its 1.5 m doorway from X = 10.25 to 11.75. Shut, it covers the opening. It opens inwards, towards negative Z, and lies flat against the brick beside the jamb, so the doorway stays clear:

```json
{"hinge":[10.22,0,-15.275],"yaw":0,"size":[1.56,2.18,0.05],"swing":1.5707964,"open":true,"color":7031339}
```

Hang a leaf beside the opening rather than inside it, or an open door narrows the doorway.

Leaf width must be 0.3–4 m, height 0.5–5 m, thickness 0.01–0.5 m, and `|swing|` 0.1–π. Bot routes see a door as it stood when the bots first planned through it. A bot opens a shut door it walks into while looking at it, but a route may still avoid a doorway that was shut at the time. Place doors where a closed one does not cut off the only way between spawns.

## Validate and playtest

1. Check JSON syntax with `python3 -m json.tool assets/maps/embassy.map.json > /dev/null`.
2. Run `cargo test --locked --offline`. The map loader validates the shipped maps, and the suite checks Embassy traversal, spawns, fence hits and downloads. A scratch layout may deliberately fail route tests that describe the shipped Embassy.
3. Preview with `cargo run --locked --offline --bin first-contact -- --map embassy`. Walk the layout from each approach. Shoot at cover and through intended gaps. Verify floor transitions, door clearance and lighting from player height.
4. To check a multiplayer map locally, start `cargo run --locked --offline --bin first-contact -- --server 127.0.0.1:4762 --map embassy` and join it with `--connect 127.0.0.1:4762` from a second process. Restart the server after map edits to publish the next revision.

A map transfer is limited to 8 MiB. The loader allows up to 8,192 solids and scenery entries each, 4,096 entries each in models and decorations, and 48 point lights. Coordinates, sizes and materials also have limits. See [the map loader](../src/maps.rs) for the full list and validation errors. The server sends the exact JSON it loaded, and the client caches it by revision. Future map-only changes work with clients that already support the fields and have the bundled assets.

## Local morning mist

Place the base of each region at the water or ground surface. Use overlapping
regions to follow a bend. Density accumulates where regions overlap, so use
lighter patches between crossings. For example, a pocket under a bridge
can use the following map field.

```json
"mist": [
  {"position": [0, 0, 0], "radius": 15, "height": 2.6,
   "density": 0.21, "color": [0.72, 0.78, 0.79]}
]
```

Position is the world-space base centre in metres. Radius ranges from 0.5
to 100 m and height from 0.1 to 10 m. Density is peak extinction per metre
from 0 to 1. Color uses sRGB components from 0 to 1. Regions soften toward
their sides and tops. The shader stops at world geometry.

Map lighting uses 80% strength. With an explicit clock the mist builds from
04:30 to 06:00, stays strongest until 06:35 and fades by 09:30. Changing
the clock eases the transition. Connected clients use the server snapshot
tick for drift across presets. Offline, set `FC_MIST=0` for comparison.
Clients predating this field ignore it. Use matching clients for visibility
comparisons.

## Precomputed lighting

Before publishing a map, use the full game binary on a build machine or server.
This command runs on the CPU without opening a window. The server-only build
can serve the output but does not include the baker.

```sh
first-contact --bake-light assets/maps/embassy.map.json /tmp/embassy.map.json
```

The output must be a new file. Stage it as the layout in the usual package,
keeping the original slug and scene. The command checks the 8 MiB transfer
limit and reloads the result before writing. Keep the unbaked source for edits.

The optional cache contains a grid of directional light samples and a lightmap
atlas. Short rays add contact shadows to the atlas. Each heightfield uses a
384 × 256 chart. Range and Embassy also map the six faces of up to 256 large
static walls at 8 × 8 texels per face. Batched solids, decorations and imported
models receive indirect fill without individual lightmaps.

Changes to bake inputs invalidate the cache. With an absent or stale cache,
or different weather lighting, the game computes the grid in the background
and leaves static charts off. Bake again to update those charts.
Static charts retain their baked brightness during eye adaptation and lightning.
Night vision temporarily disables them. Older clients
ignore the field. The cache is visual only.

## Texture variation

Use at most one rule per bundled texture name. A rule applies across the map to
heightfield terrain, opaque textured decorations and solid surfaces that use the
matching palette or fallback texture. Imported glTF materials, custom surface
tiles, water effects, alpha cards, bamboo culms and the Embassy hall's special
floor keep their own shaders. Omitting the array preserves existing rendering.
Older clients ignore it. No assets, collision or spawn data change.

```json
"texture_variations": [
  {
    "texture": "soil", "seed": 17, "stochastic": true,
    "macro_scale": 12, "macro_strength": 0.16,
    "detail_scale": 5, "detail_strength": 0.35
  },
  { "texture": "granite", "triplanar_scale": 2.5, "wang": true },
  {
    "texture": "brick", "bricks": [4, 8],
    "brick_color": 0.18, "brick_roughness": 0.09, "brick_offset": 0.25
  }
]
```

Choose at most one of these tiling modes per rule.

- **Stochastic** blends randomly shifted samples for organic surfaces. Existing
  automatic stochastic tiling stays on for eligible textures unless another mode
  takes over. `FC_ANTI_TILING=0` disables stochastic sampling.
- **Wang** generates 16 variants from the same repeating image. Adjacent tiles
  share their edge offsets and meet at unshifted corners. Use seamless,
  unstructured textures such as stone. This mode can interrupt straight lines.
- **Bricks** uses mesh UVs. Enter the actual columns and rows in **one texture
  repeat**, before `texture_repeats`. The example assumes four columns and eight
  rows, with mortar at the UV origin and alternate rows shifted half a brick.
  Match the image or the variation will miss the joints. Use 1–256 columns and
  an even 2–256 rows. Color, roughness and offset fade out near the joints.
  Use [decals](#decals) for isolated cracks, stains or repairs.

Combine modes with these layers. Strengths and brick controls range from 0 to 1.
Scales are zero (off) or 0.001–10000. Set both scale and strength for macro and
detail. The optional integer `seed` ranges from 0 to 16777215 and defaults to 0.

- `macro_scale` in metres controls broad changes in brightness and warmth.
- `detail_scale` multiplies UV frequency. Values above 1 bring out fine grain
  from the same texture at close range.
- `triplanar_scale` in metres per repeat blends three world projections on
  steep surfaces. It costs three surface samples per layer and excludes bricks.
  Both triplanar and Wang disable mesh normal and parallax maps because their
  original UVs no longer match. Varied props can also require more draw calls
  than the default instanced path.

## Decals

Add an optional top-level `decals` array. This example paints brown runoff
on the front of the second solid, centred 25 cm above the face centre. It also adds grime to the
floor (solid 0) and the right side of the fourth decoration.

```json
"decals": [
  {"target": {"solid": 1}, "face": "front", "offset": [0, 0.25], "size": [1.4, 2.4],
   "pattern": "runoff", "color": 3745815, "opacity": 0.7},
  {"target": {"solid": 0}, "face": "top", "offset": [0, 0], "size": [2, 1],
   "pattern": "grime", "color": 3745815, "opacity": 0.45},
  {"target": {"decoration": 3}, "face": "right", "offset": [0, 0], "size": [0.4, 0.4],
   "pattern": "grime", "color": 3745815, "opacity": 0.6}
]
```

- `solid` is a zero-based index into `solids`. Update indices if you reorder
  boxes. Collision-only boxes, trunks, moving plates and boards are excluded.
- `decoration` indexes `decorations` from zero. Use static opaque primitives.
  Water, swaying props, plant cutouts and culms are excluded. For curved objects
  the renderer projects onto triangles facing the chosen direction. Use the
  centre of the corresponding bounding box face as the origin.
- Faces follow the target's local axes. `front` is +Z, `back` −Z, `right` +X,
  `left` −X, `top` +Y and `bottom` −Y.
- `offset` is metres right and up when facing the surface from outside.
  Up points towards −Z on top and +Z on the bottom. Keep the centre on the
  face. The renderer crops overhang without stretching the pattern.
- `size` is width and height in metres, each from 0.01 to 32.
- Choose `grime` for a mottled patch or `runoff` for streaks. Both use a
  decimal RGB tint and opacity from 0 to 1. Neither affects shots or movement.

Target the visible surface. For example, where a track decoration covers a
ground solid, place the mark on the track's `top` face. The track will hide
a mark on the ground underneath.

Older clients ignore decals. Imported scenes and glTF models are outside the supported targets.
