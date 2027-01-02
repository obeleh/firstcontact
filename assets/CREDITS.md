Poly Haven 1K diffuse maps, unmodified except filenames. [CC0](https://polyhaven.com/license) permits modification and redistribution without attribution.

- fc-ground.jpg — [Grass Path 2](https://polyhaven.com/a/grass_path_2), Rob Tuytel
- fc-track.jpg — [Rocky Terrain 02](https://polyhaven.com/a/rocky_terrain_02), Amal Kumar
- sand.jpg — [Gravelly Sand](https://polyhaven.com/a/gravelly_sand), Dario Barresi (Oasis dunes, #734)

[Semi-Auto Rifle Shot (Open Field/Mixed)](https://freesound.org/people/EvanBoyerman/sounds/378204/) by EvanBoyerman, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). The high-quality stereo preview was trimmed, faded, reduced by 7 dB and encoded as shot.ogg. Playback speed varies slightly. Modification and redistribution are permitted with attribution. Include this credit with distributed builds.

The six impact cues (metal, wood, stone, dirt, grit and body) are original synthesized noise bursts, resonances and debris transients.

Footsteps were excerpted, filtered, faded and level adjusted from these [CC0](https://creativecommons.org/publicdomain/zero/1.0/) recordings. Modification and redistribution are permitted without attribution.

- [Hiking Boot Footsteps on Gravel](https://freesound.org/people/Fission9/sounds/521588/) by Fission9, split into gravel0–3.ogg
- [Hiking Boot Footsteps on Stone](https://freesound.org/people/Fission9/sounds/521590/) by Fission9, split into stone0–3.ogg for cobbles and stone stairs
- Grassy Footstep [1](https://freesound.org/people/OwlStorm/sounds/151230/), [2](https://freesound.org/people/OwlStorm/sounds/151229/), [3](https://freesound.org/people/OwlStorm/sounds/151228/) and [4](https://freesound.org/people/OwlStorm/sounds/151235/) by Ashe Kirk (OwlStorm), grass0–3.ogg

Additional Poly Haven assets under the same CC0 terms (use, modification and redistribution permitted, attribution optional). Selected model variants are simplified with gltfpack and repositioned for instancing.

- [Fir Tree 01](https://polyhaven.com/a/fir_tree_01) and [Grass Medium 01](https://polyhaven.com/a/grass_medium_01) — Rob Tuytel and Rico Cilliers
- [Rock 07](https://polyhaven.com/a/rock_07) — Jenelle van Heerden. `temple-rock.glb` is the same scan with its albedo regraded to lichened grey-green granite by `scripts/make-temple-rock.py`.
- [Red Brick 03](https://polyhaven.com/a/red_brick_03) — Rob Tuytel
- [Weathered Brown Planks](https://polyhaven.com/a/weathered_brown_planks) — Dimitrios Savva and Rico Cilliers
- [Shrub 01](https://polyhaven.com/a/shrub_01) — Rico Cilliers
- [Dead Tree Trunk 02](https://polyhaven.com/a/dead_tree_trunk_02) — Jenelle van Heerden and Rico Cilliers. The Country's broken creek log is two bent halves of this scan with moss, grain and cracks baked in by `server-maps/scripts/country_log.py`.


## Original First Contact assets

The modular rifle, magazine, gloves, sleeves, uniform and equipment in `kit/` and procedural cloud texture `sky.jpg` were generated for this project without third-party source art.
The rocket launcher, its round and the rocket in `kit/rocket-launcher.glb` are original models with baked textures, made by `scripts/make-rocket-launcher.py` without third-party source art.

The suppressed M4A1 in `kit/rifle-sopmod.glb` and `kit/magazine-sopmod.glb` and the M18 pistol in `kit/pistol-m18.glb` and `kit/magazine-m18.glb` have baked textures made by `scripts/make-sopmod-rifle.py` and `scripts/make-m18-pistol.py` without third-party source art. The rifle's carry handle and front sight are the M16A4's from `kit/rifle-charcoal.glb`.
The shared uniform texture `kit/field-ripstop.png` is the original ripstop weave embedded in `kit/sleeve-view.glb`.

The field gloves use reduced geometry and the three original weave textures from `kit/hands-view.glb`. The uniform bindings, pouches and boots reuse the glove fabric. `scripts/make-pistol-hands.py` shapes the same gloves round the pistol in `kit/hands-pistol.glb`.

## Reload and crawl recordings

Both recordings use [CC0](https://creativecommons.org/publicdomain/zero/1.0/), allowing modification and redistribution without attribution.

- [Assault Rifle Reload](https://freesound.org/people/qubodup/sounds/815879/) by qubodup, split into magazine removal, insertion and bolt cues with reduced gain.
- [Crawling 1](https://freesound.org/people/heavenly-roads/sounds/510214/) by heavenly-roads, high-pass filtered, level adjusted and faded for looping. The two short crawl cues are excerpts from the same recording for nearby listeners.

## Woodland and stance update

The following [Poly Haven CC0 assets](https://polyhaven.com/license) were packed as GLB files with 1K textures. Modification and redistribution are permitted without attribution.

- [Shrub 02](https://polyhaven.com/a/shrub_02), [Shrub 03](https://polyhaven.com/a/shrub_03) and [Shrub 04](https://polyhaven.com/a/shrub_04) by Rico Cilliers
- [Fern 02](https://polyhaven.com/a/fern_02) by Rob Tuytel and Rico Cilliers

WhiteFire43's [Clothing Ruffle 03-1](https://freesound.org/people/WhiteFire43/sounds/641381/) and [03-2](https://freesound.org/people/WhiteFire43/sounds/641380/) were excerpted, filtered and level adjusted for crouch, stand, prone and rise. [CC0](https://creativecommons.org/publicdomain/zero/1.0/) permits modification and redistribution without attribution.

## Soldier head

[Infinite, 3D Head Scan by Lee Perry-Smith](https://github.com/mrdoob/three.js/tree/dev/examples/models/gltf/LeePerrySmith), based on work at [Triplegangers](https://www.triplegangers.com/). The [source license](https://github.com/mrdoob/three.js/blob/dev/examples/models/gltf/LeePerrySmith/LeePerrySmith_License.txt) is [Creative Commons Attribution 3.0 Unported](https://creativecommons.org/licenses/by/3.0/). Modification and redistribution are permitted with attribution. Keep these credits with the game and any redistribution of the adapted model.

The head is independently posed in the second scene of `kit/torso.glb` with vertex shading for the jaw and brow. The head was cropped at the neck, scaled, rotated and fitted into the uniform in `kit/torso.glb` with its color and tangent-space normal textures. The collar, headset, glasses, chin strap and helmet are original additions. The helmeted soldier uses a separate OpenAI ImageGen adaptation of the credited face color texture with stubble and a cheek scar, remapped to the scan. We painted his clipped back-and-sides into that texture. The veteran uses a separate OpenAI ImageGen adaptation of the credited color texture, based on the earlier veteran skin and a character reference generated from in-game views. Its UVs and vertex shading were adjusted for the open eyes, brow, nose and silver moustache. We replaced the folded normals round its eyes with those of a relaxed copy of the surface and averaged the normals across its UV seams. `scripts/give-veteran-eyeballs.py` set two original eyeballs behind his lids, with irises taken from the credited color texture, sank the painted eyes behind them and wrapped the lids round them. We painted short grey hair from the crop texture onto the scalp along the crop's edge, toned down the crop texture's brightest strands, and recoloured and shortened its strand cards. We kept his blink in the lids, off the brows, and closed his squeezed lids in front of each other. We arched his upper lids over the irises. We lowered the crop's edge onto the scalp and painted thinning grey hair for about 2 cm beyond it at the temples and sides. The tapered crew cut follows the scan and uses the original ImageGen hair texture. The fitted earpieces, radio lead and stitched collar webbing are original geometry.

The second scene in `fir.glb` uses a further simplified version of the same CC0 Fir Tree 01 model for distant woods. Both scenes share the original material textures. Their JPEGs are saved again at quality 90, and the unused second trunk texture set is left out.

`kit/fir-octa.png` is an orthographic bake of that CC0 second scene, omitting the loose dead-branch cards as in the live model. Each 128 × 256 tile covers 10 × 20 model units around (0, 9.5, 0). The 16 × 16 full-sphere octahedral grid uses X across and Z down, with Y up, as decoded by `fir_view` in `src/scene.rs`. The bake uses the original base colours at 2× resolution, then box filtering and a 128-colour RGBA palette.

The close fir uses the original CC0 Poly Haven Fir Tree 01 branch geometry. Trimming the transparent corners of the needle planes reduces the area shaded in the close model’s shadow passes. Both detail levels use its diffuse texture with the twig opacity mask. Distant trees omit the branch mesh. Neither detail level draws the dead-branch cards, which hung loose beside the bare lower trunk. The local wound sound layers the original synthesized body impact with a decaying bass pulse and filtered noise.

### Embassy architectural finishes

The embedded limestone finish and wall tiles combine an OpenAI ImageGen ashlar pattern with grain from the CC0 Old Sandstone 02 texture credited below. The courtyard tile uses the corrected Large Red Bricks texture.

Poly Haven CC0, 1K diffuse maps

- [Asphalt 02](https://polyhaven.com/a/asphalt_02) by Rob Tuytel
- [Clay Plaster](https://polyhaven.com/a/clay_plaster) by Amal Kumar
- [Marble Tiles](https://polyhaven.com/a/marble_tiles) by Charlotte Baglioni
- [Old Sandstone 02](https://polyhaven.com/a/old_sandstone_02) by Dimitrios Savva
- [Large Red Bricks](https://polyhaven.com/a/large_red_bricks) by Rob Tuytel (2K, color corrected to reduce horizontal bands while retaining the original depth alignment)
- [Brick Wall 006](https://polyhaven.com/a/brick_wall_006) by Jan Burghardt and [Red Brick](https://polyhaven.com/a/red_brick) by Rob Tuytel (2K, recoloured brick by brick with `scripts/make-embassy-bricks.py` into `embassy-joes-brick.jpg` and `embassy-fire-brick.jpg`, with their 1K displacement as `embassy-joes-brick-depth.png` and `embassy-fire-brick-depth.png`)
- [Red Brick 03](https://polyhaven.com/a/red_brick_03) by Rob Tuytel (2K)
- [Wood Plank Wall](https://polyhaven.com/a/wood_plank_wall) by Dimitrios Savva (2K)
- [Cracked Concrete Wall](https://polyhaven.com/a/cracked_concrete_wall) by Dimitrios Savva, Rico Cilliers (2K)
- [Concrete Pavement 02](https://polyhaven.com/a/concrete_pavement_02) by Charlotte Baglioni (1K)
- [Grey Roof Tiles](https://polyhaven.com/a/grey_roof_tiles) by Rob Tuytel (1K)
- [Cobblestone Square](https://polyhaven.com/a/cobblestone_square) by Rob Tuytel (1K)
- [Painted Metal Shutter](https://polyhaven.com/a/painted_metal_shutter) by Dario Barresi, Rico Cilliers, Charlotte Baglioni (1K)

The parallax depth maps come from the 1K displacement maps of the same Poly Haven CC0 sets ([licence](https://polyhaven.com/license): use, modification and redistribution permitted, attribution optional). Each was converted to 8-bit greyscale, inverted so that white is deepest, and stretched to the full range: `cobblestone_square-depth.png`, `red_brick_03-depth.png`, `large_red_bricks-depth.png`, `old_sandstone_02-depth.png`, `concrete_pavement_02-depth.png`, `grey_roof_tiles-depth.png`, `wood_plank_wall-depth.png`, `cracked_concrete_wall-depth.png` and `painted_metal_shutter-depth.png`. The same conversion of [Weathered Brown Planks](https://polyhaven.com/a/weathered_brown_planks) gives `wood-depth.png`, of [Grass Path 2](https://polyhaven.com/a/grass_path_2) `fc-ground-depth.png` and of [Rocky Terrain 02](https://polyhaven.com/a/rocky_terrain_02) `fc-track-depth.png`. `brick.jpg` is the 1K diffuse of Red Brick 03 and shares `red_brick_03-depth.png`.

The Embassy mix in shot-embassy.ogg uses the same credited rifle recording as shot.ogg, with the reverberant tail attenuated and faded earlier.

The M24 and M82A1 reports use the same credited CC BY 3.0 recording as `shot.ogg`. The script `scripts/make-sniper-sounds.py` slows the recording and adds bass and echoes.

The M4 and MK12 reports, the hall and distance layers, both near-miss snaps, the dry trigger and weapon draw, and the pistol and sniper magazine and lock sounds were generated with OpenAI Sound for First Contact. Individual effects were isolated, filtered, levelled and converted to mono. No third-party recordings were used in these assets.

The suppressed M4A1's and the M18's reports shot-sopmod.ogg and shot-m18.ogg are made from the same shot.ogg by `scripts/make-sopmod-and-pistol-sounds.py`: the first filtered to a short, dull thump with the credited reload bolt cue under it, the second higher and shorter.

The street, room, woodland wind, desert, running water, bird, rustle, rain and alternate thunder effects were generated with OpenAI Sound for First Contact. The street loop layers distant traffic with light wind in leaves. The indoor room uses separate filtered traffic. The loops are crossfaded and filtered, including the sheltered rain mix. The original tree creak and first thunder take are synthesized effects.

The first hit confirmation combines filtered wound and clothing recordings credited above. The other two confirmations and the lighter limb wound use original padded impact effects generated with OpenAI Sound for First Contact. The countdown tick is synthesized. The two round results use original OpenAI Sound stingers mixed with a low pop for a win and a muted contact for a loss.

The hitmarker cues `hit.ogg` and `hit-kill.ogg` were synthesized for First Contact from damped oscillators and a short noise burst by `scripts/make-hit-sounds.py`. They contain no third-party recordings.

The glass chip, two glass shatters, door and gate sounds, and the rail, door, trunk and water impact variants are original OpenAI Sound effects edited, trimmed and levelled for First Contact. The water strike layers a short splash with a droplet.

The sprint breathing loop `breath.ogg` is cut from mikeask's [breathing tired](https://opengameart.org/content/breathing-tired) on OpenGameArt, a person catching their breath after running. `scripts/make-breath-sound.py` trims two breaths, removes hiss and the voiced hum at the end of each exhale, and sets the level. [CC0](https://creativecommons.org/publicdomain/zero/1.0/) permits modification and redistribution without attribution.

- `privet.glb` — Original First Contact procedural wild privet. Solid-color folded leaf geometry and tapered branches, no third-party textures.
- `privet-far.glb` — Reduced distant mesh derived from the same original privet, with simplified branches and larger leaf clusters.
- `privet-distant.glb` — First Contact's own `privet-far.glb` with eight larger folded leaf clusters per branch for distant shrubs.
- `bamboo.png` and `bamboo-leaf.png` — Original First Contact procedural bamboo culm and leaf-spray textures for Temple (#767), drawn by `scripts/make-bamboo-textures.py`. No third-party source art.

The skinned soldier body `kit/soldier.glb` (jacket, trousers, gloves and neck
on one 58-bone skeleton) is fitted by `scripts/make-skinned-soldier.py` from the
[MakeHuman](https://github.com/makehumancommunity/makehuman) base mesh, its
default skeleton, weights and macro targets, at the commit pinned in the script.
MakeHuman's bundled assets are [CC0](https://creativecommons.org/publicdomain/zero/1.0/)
(`LICENSE.ASSETS.md` in that repository), which permits modification and
redistribution without attribution. The cloth shaping, folds and fit to First
Contact's proportions are original.
The rigid jacket in `kit/torso.glb` was trimmed to its collar so the skinned
jacket and trousers show. See `scripts/ARCHIVED.md` in the source tree for
the baked jacket and head edits.

The soldiers’ heel strike, toe-off, pelvis and shoulder motion use measurements
from subject 16 of the [CMU Graphics Lab Motion Capture Database](http://mocap.cs.cmu.edu/).
NSF grant EIA-0196217 supported data collection. The database is free to use.
Only fitted values ship with the game. See `scripts/cmu-gait-reference.py`
for the gait measurements.

The weighted jacket and trouser meshes (near and far), twill and brushed-metal
maps are original procedural assets. Rebuild them with the command in
`scripts/bake_uniform.py`. Hair cards and loose webbing are generated in
`src/garment.rs` and use no external source art.

The articulated boot scene, pack, headset fittings and wraparound frames
are original edits to the existing field kit. The rear pouch uses the
same field ripstop as the carrier.

The helmet fittings, carrier, gaiter, knee protection and sight controls are
original geometry added to the existing First Contact kit. The carrier reuses
the field fabric. Short-range ambient occlusion was baked into vertex colours
on the kit and modular rifles with Trimesh and Embree. No external model or
texture is included in this pass.

### Embassy interior and fountain
`gallery.jpg` (original paintings of the US Capitol, Independence Hall and
the Brooklyn Bridge), `damask.jpg` (rug) and `caustics.jpg` (pool
surface) were generated for First Contact using OpenAI image generation,
December 2026. Bundled with the game, no third-party art used as input.

The storefront interiors, loaves, vehicles, playground, gate and circular
basin in `embassy-*.glb` are original First Contact meshes. Their colours
and materials are procedural. The 24 original book covers inside
`embassy-folio.glb` were generated with OpenAI image generation in
December 2026. The photographs in #742 were visual references only.
`scripts/round-basin-normals.py` shades the basin's ring of stones as one
continuous curve.
`scripts/smooth-playground-hubs.py` rounds the playground's
noughts-and-crosses axles and hubs, and `scripts/round-carousel-bars.py`
bends the carousel's grab bars round. `scripts/remove-playground-wheels.py`
takes the play steering wheels off the climbing frame.
`scripts/move-embassy-gate-posts.py` stands the garden gate's posts at the
gate.
`scripts/smooth-fire-engine-collars.py` rounds the fire engine's pump
outlet collars, and `scripts/neutralise-fire-engine-glass.py` gives its cab
glass a neutral tint and silvers its mirrors. `scripts/close-bread-pinholes.py` irons out the crumpled
score ends of the bakery loaves in `embassy-bread.glb`.
`scripts/space-trattoria-sconces.py` spaces the dining-room wall sconces
between the paintings in `embassy-trattoria.glb`.
`scripts/upholster-vehicle-seats.py` rebuilds the seats and dashboards of
the sedan and bus as rounded, bolstered cushions, gives the sedan a
steering wheel, dials, vents and a radio, fairs its rear pillar feet into
the deck and retints its window glass.
Their seat cloth, dash vinyl and bus moquette textures are generated by that
script, are original to this project and are embedded in the models.

The Main Street sedan and van (`embassy-sedan.glb`,
`embassy-van.glb`) are repaints of the original garage
saloon and parcel van by `scripts/make-street-cars.py`. The same script draws
the number plates on both vans and the fire engine (`embassy-parcel-van.glb`
and `embassy-fire-engine.glb` included) in original stroke lettering, and `scripts/clear-van-parcels.py`
keeps both vans' parcels clear of the cargo bay rails. The transit bus in
`embassy-bus.glb` is original procedural geometry from
`scripts/make-embassy-bus.py`, including its seats, poles and saloon lining.

The recovery truck and armoured SUV in `embassy-recovery-truck.glb` and
`embassy-escort-suv.glb`, the electric delivery truck in
`embassy-distillery-truck.glb`, the park pieces in `embassy-park.glb`, the
distillery's saw-tooth roof in `embassy-distillery-roof.glb` and the shop signs
in `embassy-pizzeria-sign.glb` and `embassy-shop-signs.glb` are original First
Contact geometry with procedural colours, generated by
`scripts/make-embassy-vehicles.py`, `scripts/make-embassy-distillery-truck.py`,
`scripts/make-embassy-park.py`, `scripts/make-embassy-distillery-roof.py`,
`scripts/make-embassy-pizzeria-sign.py` and
`scripts/make-embassy-shop-signs.py`. The armoured SUV has a script of its own,
`scripts/make-embassy-escort-suv.py`. Photographs of a 1963 wrecker, of an
electric city truck and of an armoured 2025 SUV were visual references only;
the vehicles carry no maker's names or badges.

The long bench with its flower box beside the school,
`embassy-long-bench.glb`, is original First Contact geometry with a procedural
timber texture, generated by `scripts/make-embassy-long-bench.py`. A photograph
of a curved street bench by West 8 was a visual reference only.

The school across the lane, `embassy-school.glb`, is original First Contact
geometry with procedural colours from `scripts/make-embassy-school.py`. A
[photograph of the former Lewiston High School](https://commons.wikimedia.org/wiki/File:Lewiston_Municipal_Building_-_fmr_Lewiston_High_School_(aka_%22The_Red_Brick_Schoolhouse%22)_-_Lewiston,_New_York_-_20200730.jpg)
on Wikimedia Commons was a visual reference only; no part of it is in the game.

The parcels behind the delivery van, `embassy-parcel-stack.glb`, and the back
street's dumpsters, `embassy-dumpsters.glb`, are original First Contact geometry
with procedural colours from `scripts/make-embassy-parcel-stack.py` and
`scripts/make-embassy-dumpsters.py`. Their lettering uses Blender's built-in font.
The same script makes `embassy-dumpster-pair.glb` with `--pair`. The street's gutter,
weeds, litter and pallets in `embassy-back-street.glb` are original First Contact
geometry from `scripts/make-embassy-back-street.py`.

The city beyond the Embassy's walls, `embassy-city.glb`, is original First Contact
geometry with procedural colours from `scripts/make-embassy-city.py`. An aerial
photograph of row houses below a downtown skyline was a visual reference only; no
part of it is in the game.

The railway bank and tunnel, `embassy-railway.glb`, the waiting train,
`embassy-train.glb`, the station, `embassy-station.glb`, the hospital beyond
the tunnel, `embassy-hospital.glb`, and the offices behind the Back Street,
`embassy-office.glb`, are original First Contact geometry with
procedural colours from `scripts/make-embassy-railway.py`. Their lettering uses
Blender's built-in font. Photographs of the station at Weert, of a hospital
in Eindhoven, of brick and glass office buildings, of a railway embankment and of a
road tunnel were visual references only; no part of them is
in the game, and the train, hospital, offices and signs carry no real operator's or maker's
names or badges.

The oil drums behind the garage, `embassy-oil-drums.glb`, the red ivy behind the
gardens, `embassy-ivy.glb`, and the fermenting hall in the distillery,
`embassy-distillery-hall.glb`, are original First Contact geometry with
procedural colours from `scripts/make-embassy-oil-drums.py`,
`scripts/make-embassy-ivy.py` and `scripts/make-distillery-hall.py`.

The fittings of the bookstore (`embassy-folio.glb`), the bakery
(`embassy-bakery.glb`), Brew & Chew (`embassy-brew-shop.glb` and
`embassy-brew-sign.glb`), Scoop & Swirl (`embassy-ice-cream-shop.glb` and
`embassy-ice-cream-sign.glb`) and Outdoor Life (`embassy-outfitter.glb`), the
poster column (`embassy-advert-column.glb`), the lanterns on the compound's
corner pillars (`embassy-corner-lantern.glb`), the traffic-signal cabinet
(`embassy-utility-box.glb`) and the worn lawn of the playground
(`embassy-park-wear.glb`) are original First Contact geometry. Their textures,
menus, labels and posters are drawn by `scripts/make-embassy-bookstore.py`,
`scripts/make-embassy-bakery.py`, `scripts/make-embassy-brew-shop.py`,
`scripts/make-embassy-brew-sign.py`, `scripts/make-embassy-ice-cream-shop.py`,
`scripts/make-embassy-ice-cream-sign.py`, `scripts/make-embassy-outfitter.py`,
`scripts/make-embassy-advert-column.py`, `scripts/make-embassy-corner-lantern.py`,
`scripts/make-embassy-utility-box.py` and `scripts/make-embassy-park-wear.py`.
The bookstore keeps the 24 covers named above; the cover of "Recon" is an
original drawing by `scripts/recon_cover.py`, in the mood of the project's own
website picture. The fire station's arch and door (`embassy-fire-arch.glb`,
`embassy-fire-door.glb`) and the doorsteps of the distillery's passage
(`embassy-distillery-thresholds.glb`) are original too, from
`scripts/make-embassy-fire-port.py` and
`scripts/make-embassy-distillery-thresholds.py`.
The Embassy's staircase (`embassy-staircase.glb`) and the dressed stone on its
corners and ledges and round the distillery's passage
(`embassy-stonework.glb`) are original, from
`scripts/make-embassy-staircase.py` and `scripts/make-embassy-stonework.py`. The limestone
threshold round the forecourt's cobbles (`embassy-lawn-edge.glb`) is
original too, from `scripts/make-embassy-lawn-edge.py`. So are the uncut grass
and the fallen leaves on the lawns in the same file.
The marble floor from the gate to the door (`embassy-marble-walk.glb`) is laid by
`scripts/make-embassy-marble-walk.py` from [Marble016](https://ambientcg.com/view?id=Marble016)
and [Marble012](https://ambientcg.com/view?id=Marble012) by ambientCG (CC0), graded darker and lighter.
The floor of the station square's fountain (`embassy-plaza-fountain.glb`) is
original, from `scripts/make-embassy-plaza-fountain.py`; the game draws its water.

The spruce by the garage (`embassy-conifer.glb`) is original, from
`scripts/make-embassy-conifer.py`. Photographs of shops, a tiled
floor and a signal cabinet were visual references only; no part of them, and no
maker's name, is in the game.

The bird mural on Joe's Garage, `embassy-bird-mural.jpg`, is an original First
Contact drawing from `scripts/make-embassy-bird-mural.py`. Its brickwork and
`embassy-bird-mural-normal.png` come from the Large Red Bricks set above. A
photograph of a street mural was a visual reference for the style only; no part
of it is in the game.

The signs' and vehicles' lettering is outlines from these SIL Open Font License 1.1 fonts:
[Lobster](https://fonts.google.com/specimen/Lobster) by Impallari Type (the
vehicles' brush lettering, Luigi's and Joe's Garage),
[Playfair Display SC](https://fonts.google.com/specimen/Playfair+Display+SC) by
Claus Eggers Sørensen (the delivery truck, Sue Yoo & Associates and Folio),
[Alfa Slab One](https://fonts.google.com/specimen/Alfa+Slab+One) by JM Solé
(Outdoor Life, Joe's Garage and the bakery's fascia) and
[Pacifico](https://fonts.google.com/specimen/Pacifico) by Vernon Adams (Loaf at
First Sight). The signs of Brew & Chew and Scoop & Swirl use Alfa Slab One and Lobster. The printed
labels, menus and posters also use [Inter](https://rsms.me/inter/) by Rasmus
Andersson, under the same licence. The block lettering is Bfont, which ships with Blender.

The whisky bond's painted sign in `embassy-distillery.glb`, and the still,
casks and bottle crates in `embassy-distillery-hall.glb`, are original First
Contact geometry, generated by `scripts/make-distillery.py` and
`scripts/make-distillery-hall.py` with procedural colours and wood grain. The
sign's lettering is drawn from the Hershey Times Roman font already bundled for
shop fascias.

The Embassy's newer streets are original as well, each generated by its own
script: the town houses (`embassy-houses.glb`) and the parking garage
(`embassy-garage.glb`) by `scripts/make-embassy-railway.py`, the avenue's
planters, benches and lanterns (`embassy-avenue.glb`) by
`scripts/make-embassy-avenue.py`, the stone planter (`embassy-corner-planter.glb`)
by `scripts/make-embassy-corner-planter.py`, the round bench
(`embassy-tree-bench.glb`) by `scripts/make-embassy-tree-bench.py`, the kerbs
(`embassy-street-stone.glb`) by `scripts/make-embassy-street-stone.py`, Folio's
awning (`embassy-folio-awning.glb`) by `scripts/make-embassy-awning.py` and the
badge of Outdoor Life (`embassy-outdoor-sign.glb`) by
`scripts/make-embassy-shop-signs.py`. The cars parked in the garage
(`embassy-parked-cars.glb`) and along the avenue (`embassy-avenue-cars.glb`) are
lightened copies of the saloon and the SUV credited above, made by
`scripts/make-parked-cars.py` and `scripts/make-avenue-cars.py`.

The inside of the fire station (`embassy-fire-station.glb`) is original, from
`scripts/make-embassy-fire-station.py`; its company, crew names and shield are
invented. Its lettering uses Inter and Alfa Slab One (SIL Open Font License).

The inside of Joe's Garage (`embassy-workshop.glb`), the red coupe on its
lift (`embassy-classic-car.glb`) and the yellow car on Main Street (`embassy-taxi.glb`) are
original, from `scripts/make-embassy-workshop.py`,
`scripts/make-embassy-classic-car.py` and `scripts/make-embassy-taxi.py`. The
cars show no real make, and the pictures, posters and labels are drawn there.

The Plum store (`embassy-plum-store.glb`) is original, from
`scripts/make-embassy-plum-store.py`: a made-up brand whose name, mark, devices
and pictures are drawn there. The crowd barrier and the marathon notice
(`embassy-crowd-barrier.glb`, `embassy-marathon-sign.glb`) are original too, from
`scripts/make-embassy-road-closure.py`. Their lettering is Inter. The beep of the
store's anti-theft gates (`gate-alarm.ogg`) is synthesised by
`scripts/make-gate-alarm-sound.py`.

### Temple pavilion

The ceramic tiles, cedar rafters, brackets and bronze finial in
`temple-roof.glb` are original First Contact geometry. The glaze, moss
and timber colours are procedural, with baked ambient occlusion.

### Temple pagodas

`temple-pagoda-5.glb` and `temple-pagoda-3.glb` are original First Contact
geometry generated by `scripts/make-pagoda-models.py`: granite podium,
vermilion frame, plaster panels, brackets, tile roofs, bells and bronze
spire, coloured per vertex.

## Hard-floor footsteps

The four takes each of `pavement*.ogg`, `tile*.ogg` and `steel*.ogg` are original Foley generated with OpenAI Sound for First Contact. Individual boot contacts were trimmed, filtered and levelled for mono playback. No third-party recordings were used.

## Creek and timber footsteps

The four splash steps and the two `plunge*.ogg` jump landings use individual splashes generated with OpenAI Sound and edited for mono playback. The four `boards*.ogg` footsteps are original Foley generated with OpenAI Sound for First Contact. Each combines separate boot and sole contacts on wooden floorboards, edited, filtered and levelled for individual footfalls. No third-party recordings were used.

## Temple and Waldau footsteps

The four `leaves*.ogg` steps and the heel contacts for `stairs*.ogg` are original Foley generated with OpenAI Sound for First Contact. The leaves were filtered and softened to suggest moss underfoot. Each stair step combines two of the heel contacts with a trimmed, filtered and retimed sole impact from Fission9’s CC0 stone recording credited above.

## Oasis, Waldau and Temple surface details

Original procedural artwork created for First Contact. Run the scripts from the repository root with Pillow.

- `scripts/make-garden-textures.py` draws `cherry-spray.png`, `cherry-trail.png`, `geranium.png` and `reed-bed.png`.
- `scripts/make-window-textures.py` paints `limewash.png` and `shopfront.png`.
- `scripts/make-ripple-normals.py` generates `dune-normal.png` and `pool-normal.png` as linear tangent-space normals.
- `scripts/make-log-textures.py` generates the firewood stack face `log-ends.png`, the coursed rubble walling `rubble.png`, the two closed casements in `casement.png`, their normal maps `log-ends-normal.png` and `rubble-normal.png` and the stack face's parallax depth map `log-ends-depth.png` with NumPy and Pillow.
- `scripts/make-map-surfaces.py` generates `cedar-post.png`, `pantile.png` and `pantile-normal.png` with NumPy and Pillow.
- `scripts/make-gravel-texture.py` draws the Embassy warehouse's roof ballast, `gravel.png`, and its parallax depth map `gravel-depth.png` in pure Python.
- `scripts/make-stucco-texture.py` draws the Embassy terrace render, `embassy-stucco.png`, and its parallax depth map `embassy-stucco-depth.png` with NumPy and Pillow.
- `scripts/make-lawn-texture.py` draws the Embassy's mown turf, `embassy-lawn.jpg`, with NumPy and Pillow.
- `scripts/make-date-leaf.py` draws the individual leaflets and midrib in `date-leaf.png` with Pillow.

## Shop lettering

The serif, sans and script faces on the Embassy shop fascias (`src/fonts/*.jhf`) are Hershey font data, drawn as antialiased strokes by `src/lettering.rs`. The data may be used, modified and redistributed with this acknowledgement:

The Hershey Fonts were originally created by Dr. A. V. Hershey while working at the U. S. National Bureau of Standards.

The format of the Font data in this distribution was originally created by James Hurt, Cognition, Inc., 900 Technology Park Drive, Billerica, MA 01821.

The grenade contacts, pin, spoon, launcher report, rocket sounds, smoke ignition and hiss are original OpenAI Sound effects edited for First Contact. The 40 mm launcher uses a pitched and filtered tube report. The rocket pass blends air and motor noise. The original hard landing combines two Sound effects. The steel and wood contacts layer it with metal and timber impacts, and the soil contact uses a short filtered pop.

The frag detonation in `frag-blast.ogg` was generated with OpenAI Sound for First Contact, trimmed and mixed to mono for directional playback. The room variant adds short reflections to this recording.

## Embassy plaster and hall floor

`embassy-lime.jpg` is an original lime plaster texture generated for First Contact with OpenAI ImageGen. The honed stone colour, normal and roughness maps and the hall lighting probe are generated by the client from procedural noise and scene data.

`embassy-portico.glb` contains original procedural stonework and bronze lanterns from `scripts/make-embassy-portico.py`. The embedded limestone texture was generated for First Contact with OpenAI ImageGen. Run the script with Python 3.10+ from the repository root to reuse the embedded texture, or pass a replacement JPEG path.

`embassy-interior.glb` contains original wallpaper and panelling from `scripts/make-embassy-interior.py`. The damask pattern is drawn by the script.

## Soldier faces, speech and motion

The soldiers’ face shapes use the [MakeHuman faceunits01 targets](https://github.com/makehumancommunity/extra-targets)
by Mika Suominen and the MakeHuman base mesh under [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).
The body credits and CC0 terms above also apply to the base mesh.

The following work is covered by the MIT License reproduced below.

- [ICT-FaceKit](https://github.com/ICT-VGL/ICT-FaceKit) — The mouth socket, gums, tongue, teeth and jaw motion in `kit/torso.glb` derive from the ICT Face Model Light neutral and jawOpen meshes.
  Copyright (c) 2020 USC Institute for Creative Technologies
- [TalkingHead](https://github.com/met4citizen/TalkingHead) — `src/face_speech.rs` ports the English lip-sync rules, viseme timing, ramps, strengths and ARKit weights.
  Copyright (c) 2023-2024 Mika Suominen
- [Microsoft Rocketbox](https://github.com/microsoft/Microsoft-Rocketbox) — Measurements informed the seat weights in `kit/soldier.glb` and the gait, turn and idle settings in `characters/*.json`. The reference clips and parade ghost paths are development fixtures.
  Copyright (c) 2020 Microsoft

### MIT License

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Loading screen

`loading/startup.png` is an original painting generated for First Contact with OpenAI ImageGen (through Codex), in the style of the lobby website header. The prompt is kept next to it in `loading/startup-prompt.txt`.
