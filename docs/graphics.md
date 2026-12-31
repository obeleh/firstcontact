# Graphics presets

Choose a preset under **Settings → Graphics preset**, or set `graphics = High`, `Native` or `Performance` in `settings.cfg`. High is the default. Menus and the HUD always draw at full window resolution. The presets change only the 3D world.

High is lighter on Apple silicon Macs than on other machines. It keeps 1440p at full resolution and gives up shadow detail, ambient-occlusion quality and haze samples to hold 150 FPS on an M5 Pro. The table shows the two versions of High side by side.

## What each preset turns on

The table assumes the default value of every setting that has its own option: ambient occlusion and light shafts on Auto, MSAA, PCSS off and classic lighting.

| Feature | Performance | High (Apple silicon) | High (other machines) | Native |
|---|---|---|---|---|
| 3D resolution | Up to 2.3 megapixels, about 2024×1138 on a 1440p window | Up to 4.6 megapixels, so 1440p is drawn at full size | Up to 4.6 megapixels | Full window resolution |
| Sun shadow map | 2048 px | 2048 px | 4096 px | 4096 px |
| Shadow cascades and range | 4, 140 m | 3, 140 m | 4, 140 m | 4, 140 m |
| When frames run long | Shadow map halved, 3 cascades, 90 m | 3 cascades, 90 m, map kept at 2048 px | Shadow map halved, 3 cascades, 90 m | Never reduced |
| PCSS soft shadows (`pcss = true`) | Not available | Not available | Available | Available |
| Ambient occlusion | Off | Low quality, half resolution | Full quality | Full quality |
| SMAA alongside MSAA, when ambient occlusion is on | Medium | High | High | High |
| Depth prepass for objects under 24 px | Drawn | Skipped, with MSAA and ambient occlusion on Auto | Drawn | Drawn |
| Light shafts and haze | Off | 4 steps, 32 with a low sun | 12 steps, 32 with a low sun | 32 steps |
| Smoke | Default sampling | 16 fixed samples, so players in a cloud are not outlined | Default sampling | Default sampling |
| Parallax relief on surfaces | Off | On | On | On |
| Close grass patches | Off | On | On | On |
| Grenade debris, chips and dust | 12 and 4 | 30 and 8 | 30 and 8 | 30 and 8 |
| Sky light and reflections | Off, flat ambient light | On | On | On |
| Bounced light | Off | One sample at the eye | One sample at the eye | Sampled per pixel |
| Muzzle-flash shadows | On | Off in bright daylight, on at night or with night vision | On | On |
| Distant hedges | Full hedge material | Single-pass material without prepass normals or ambient occlusion | Full hedge material | Full hedge material |

Some settings override a preset:

- Setting ambient occlusion to On turns it on in Performance as well, at low quality and half resolution.
- Light shafts on Low use 16 steps and on High use 32, on every preset.
- `lighting = enhanced` adds HDR colour, bloom and sky reflections. On every preset, Performance included, it also samples bounced light per pixel and keeps muzzle-flash shadows on.
- Dynamic resolution scales the 3D resolution down further from the preset's limit.

Every preset uses the same far shadow cascade, which is drawn over several frames, as well as automatic levels of detail for meshes, the daylight cut-off for lamps and the packed mesh normals.

## Cost of enhanced lighting

Measured on main at a258bba, Embassy, High on an M5 Pro, 2560×1440, with six bots and four interleaved rounds per mode:

| View | Classic FPS | Enhanced FPS | Change |
|---|---:|---:|---:|
| Street | 139 | 111 | −20% |
| Gate | 156 | 119 | −24% |
| Taxi | 152 | 124 | −19% |

That is about 1.5 to 2.0 ms a frame. With enhanced lighting, the 1% low frame rate in every view fell below the 110 FPS floor. Other apps kept the GPU 24–42% busy throughout, which slows both modes alike. Compare the change between the modes, not the absolute FPS.

By day the two modes look almost the same. At sunset enhanced lighting darkens shadows considerably, which makes soldiers in shade harder to see. At night lamps light the walls around them and the image is slightly brighter.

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
