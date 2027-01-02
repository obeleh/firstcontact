# Graphics presets

Choose a preset under **Settings → Graphics preset**, or set `preset = Performance`, `Balanced` or `High` in `settings.cfg`. Balanced is the default. Menus and the HUD always draw at full window resolution. The presets change only the 3D world, and they are the same on every machine.

- **Performance** turns off everything that costs GPU time without helping a player see an enemy.
- **Balanced** keeps the features that make the scene readable, such as ambient occlusion, parallax and sky light, and leaves out the expensive atmosphere: light shafts, HDR and bloom.
- **High** turns on every feature, including HDR and bloom. HDR changes the render path, so a switch to or from High takes full effect after a restart.

## What each preset turns on

The table assumes the default value of every setting that has its own option: ambient occlusion and light shafts on Auto, MSAA and PCSS off.

| Feature | Performance | Balanced (default) | High |
|---|---|---|---|
| 3D resolution | Up to 2.3 megapixels, about 2024×1138 on a 1440p window | Up to 4.6 megapixels, so 1440p is drawn at full size | Full window resolution |
| Sun shadow map | 2048 px | 2048 px | 4096 px |
| Shadow cascades and range | 3, 140 m | 3, 140 m | 4, 140 m |
| When frames run long | Range cut to 90 m | Range cut to 90 m | Never reduced |
| PCSS soft shadows (`pcss = true`) | Not available | Not available | Available, off by default |
| Ambient occlusion | Off | Low quality, half resolution | Full quality |
| Anti-aliasing | 4× MSAA | SMAA High, which replaces MSAA while ambient occlusion is on | SMAA High, which replaces MSAA while ambient occlusion is on |
| Depth prepass for objects under 24 px | Skipped, with MSAA and ambient occlusion on Auto | Skipped, with MSAA and ambient occlusion on Auto | Drawn |
| Light shafts and haze | Off | Off | 32 steps |
| Smoke | A fixed sample every 0.4 m, so players in a cloud are not outlined | The same | The same |
| Parallax relief on surfaces | Off | On | On |
| Close grass patches | On | On | On |
| Grenade debris, chips and dust | 12 and 4 | 30 and 8 | 30 and 8 |
| Sky light | Off, flat ambient light | On | On, with sky reflections |
| Bounced light | Off | One sample at the eye | Sampled per pixel |
| HDR colour and bloom | Off | Off | On |
| Muzzle-flash shadows | Off | Off in bright daylight, on at night or with night vision | On |
| Distant hedges | Single-pass material without prepass normals or ambient occlusion, with MSAA and ambient occlusion on Auto | Same as Performance | Full hedge material |

MSAA and SMAA never run together. With MSAA selected, turning on ambient occlusion switches the world camera from MSAA to SMAA, because ambient occlusion needs a normal prepass. With TAA selected, neither runs.

Close grass is on in every preset, so a player on Performance cannot see through grass that hides them on another preset.

## Options in settings.cfg

These options have no preset of their own. Set them in `settings.cfg` while the game is closed, then start it.

- **Anti-aliasing**: the setting is MSAA 4× by default (see the table for when SMAA replaces it). If foliage, railings or distant walls shimmer as you move, set `anti_aliasing = taa`. Temporal anti-aliasing calms the shimmer but softens the image a little and can leave faint trails behind fast movement.
- **Soft sun shadows**: sun shadows use a fixed filter by default. To try variable shadow softness, set `pcss = true`. PCSS works only on the High preset, which has full shadow resolution, and can introduce grain along shadow edges with MSAA.
- **Occlusion culling**: in built-up areas, `occlusion_culling = true` makes the graphics card skip scenery hidden behind walls, buildings and terrain. It is off by default because Bevy still calls it experimental. If an object goes missing while it should be visible, set it back to `false` and report where it happened.

The High preset adds HDR colour and bloom. Shaded areas and interiors pick up light bounced from their surroundings, surfaces reflect the sky and bright spots glow slightly. The bounced light appears a few seconds after a map loads. HDR takes effect after a restart and lowers the frame rate by about a fifth on an M5 Pro at 1440p (see [Cost of HDR](#cost-of-hdr)).

## Settings that override a preset

Some settings override a preset:

- Setting ambient occlusion to On turns it on in Performance as well, at low quality and half resolution, with SMAA Medium.
- Light shafts on Low use 16 steps and on High use 32, on every preset.
- Dynamic resolution scales the 3D resolution down further from the preset's limit.

Every preset uses the same far shadow cascade, which is drawn over several frames, as well as automatic levels of detail for meshes, the daylight cut-off for lamps and the packed mesh normals.

## Settings from older versions

Older versions had the presets Performance, High and Native, saved as `graphics = …`, plus a separate `lighting = enhanced` setting. The game reads the old key once and saves the new one:

| Saved before | Loads as |
|---|---|
| `graphics = Performance` | Performance |
| `graphics = High` | Balanced |
| `graphics = Native` | High |

`lighting` is no longer read. HDR and bloom come with High. For a test run, `FC_LIGHTING=classic` or `FC_LIGHTING=enhanced` in the environment still overrides the preset's lighting.

## Frame rate by preset

These runs all start from the same pose on the Embassy street, `-26,0,6.8,-61.9,-8` (x, y, z, yaw, pitch), measured on an Apple M5 Pro. The setup is a 2560×1440 window, MSAA, unlimited FPS, dynamic resolution off, offline with six bots. There were seven runs of each preset in two interleaved series, one in each order.

| Preset | 3D resolution | Median FPS | Range over 7 runs | Change from Balanced | 1% low FPS |
|---|---|---:|---:|---:|---:|
| Performance | 2024×1138 | 191 | 186–195 | +20% | 106 |
| Balanced | 2560×1440 | 159 | 129–174 | — | 89 |
| High | 2560×1440 | 80 | 71–95 | −50% | 68 |

At 1440p, Balanced and High render the same number of pixels. Every frame of difference comes from High's 4096 px shadows with a fourth cascade, full ambient occlusion, 32 light-shaft steps, bounced light sampled per pixel, HDR with bloom and sky reflections, and a shadow budget that never shrinks. HDR alone costs about a fifth of the frame rate (see below).

Other apps kept the GPU 28–40% busy during the runs. Balanced varied most between runs, so treat differences under about 15% as noise.

To repeat the measurement, close other game clients and builds. Then package one release build under three names. [`scripts/preset-bench.py`](../scripts/preset-bench.py) writes the preset for each name to `settings.cfg` before every launch and restores the file afterwards:

```sh
cargo build --locked --release --bin first-contact
for name in performance balanced high; do scripts/fps-bench.py package "$name"; done
scripts/preset-bench.py --views street run presets performance balanced high \
    --lap=-26,0,6.8,-61.9,-8 --rounds 4
scripts/fps-bench.py --views street compare presets
```

## Cost of HDR

Measured before the presets were reorganized, on main at a258bba, Embassy, the old High preset on an M5 Pro, 2560×1440, with six bots and four interleaved rounds per mode. The comparison used the old `lighting = enhanced` setting, which is what High now turns on:

| View | Without HDR | With HDR | Change |
|---|---:|---:|---:|
| Street | 139 | 111 | −20% |
| Gate | 156 | 119 | −24% |
| Taxi | 152 | 124 | −19% |

That is about 1.5 to 2.0 ms a frame. With HDR, the 1% low frame rate in every view fell below 110 FPS. Other apps kept the GPU 24–42% busy throughout, which slows both modes alike. Compare the change between the modes, not the absolute FPS.

By day the two look almost the same. At sunset HDR darkens shadows considerably, which makes soldiers in shade harder to see. At night lamps light the walls around them and the image is slightly brighter.

## In the code

- Resolution limits: `world_size` in [`src/scene.rs`](../src/scene.rs).
- Shadows: `shadow_map_size`, `ShadowBudget`, `shadow_filter` and `cascade_config` in [`src/scene.rs`](../src/scene.rs).
- Ambient occlusion and SMAA: [`src/ambient_occlusion.rs`](../src/ambient_occlusion.rs).
- Light shafts and smoke: [`src/shafts.rs`](../src/shafts.rs).
- Sky light and bounced light: [`src/indirect.rs`](../src/indirect.rs).
- Prepass skipping: [`src/thin_prepass.rs`](../src/thin_prepass.rs).
- Parallax, grass, grenade debris, muzzle flashes and hedges: [`src/parallax.rs`](../src/parallax.rs), [`src/meadow.rs`](../src/meadow.rs), [`src/frag.rs`](../src/frag.rs), [`src/muzzle_flash.rs`](../src/muzzle_flash.rs) and [`src/foliage.rs`](../src/foliage.rs).
- The descriptions in the settings menu: [`src/settings.rs`](../src/settings.rs).

Update this table when you change what a preset turns on.
