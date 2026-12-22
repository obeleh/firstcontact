# Level Editor Evaluation & Workflow (Issue #27)

## Open-Source Editor Evaluation

Before building a custom workflow, we evaluated existing open-source level editors against First Contact's requirements: noncommercial licensing compatibility, active maintenance, export into First Contact's shared client/server `#34` schema v2 `.map.json`, and instant playtesting.

| Option | License | Maintenance | Export to `.map.json` | Shared Client/Server Collision Fit | Verdict |
| --- | --- | --- | --- | --- | --- |
| **TrenchBroom** | GPL-3.0 | Active (C++/Qt) | Quake `.map` brush export requires brush-plane → cuboid/mesh conversion | Good for architectural blockouts; does not natively know First Contact's `#34` closed solid/scenery vocabulary or spawn clearance rules | Useful external blockout option via `fc-map-convert`, not a drop-in single-click playtester |
| **Blender** | GPL-3.0 | Very active (C/C++/Python) | Native `.glb` visual export + custom Python exporter for `.map.json` | Great for detailed visual scenes (`visual_scene`), heavy UI and slow iteration loop for tactical cover & spawn tweaks | Best for full visual `.glb` art passes, overkill for rapid cover/spawn playtesting |
| **Godot Editor** | MIT | Very active (C++) | `.tscn` requires custom exporter & separate runtime | Completely separate physics/rendering stack; exported geometry must still be validated in First Contact | High maintenance cost for a non-Godot Bevy/Avian game |
| **Built-in First Contact Level Editor (`F6`)** | Matches repo | Zero external deps; maintained in-tree | Direct native read/write of `#34` schema v2 `.map.json` | **100% exact**: edits the live `MapFile` and rebuilds `Range` (`Avian3d` colliders) directly, guaranteeing client and headless server share the exact same revision & collision geometry | **Selected for rapid layout, asset/spawn placement, and instant playtesting** |

## Decision

1. **Built-in In-Game Level Editor (`F6`, `src/level_editor.rs`)** is the primary tool for laying out tactical cover solids, placing foliage/vehicle scenery, adjusting spawn points, saving `.map.json` atomically, and toggling straight into live playtest mode (`F6`) inside the real First Contact simulation.
2. **External editors (Blender / TrenchBroom)** remain supported through `fc-map-convert` for complex `.glb` visual meshes and imported maps.

## Usage

1. Launch First Contact offline on any map (`cargo run -- --map range` / `--map embassy` / `--map castle`).
2. Press **`F6`** to open the **Level Editor** overlay (cursor unlocks automatically).
3. Aim at the desired ground location and click:
   - **Geometry**: `+ Wall`, `+ Brick`, `+ Wood`, `+ Metal`, `+ Stair`, `+ Platform`
   - **Assets**: `+ Pine`, `+ Shrub`, `+ Camo Net`, `+ Car`, `+ Tank`
   - **Spawns**: `Set Spawn` (places/updates a validated spawn at the aimed point using your current yaw)
   - **Workflow**: `Undo`, `Save .map.json`, `Reload`, or **`Playtest (F6)`** to close the panel and immediately walk, ADS, and shoot the updated cover.
4. Any saved `.map.json` passes `#34` validation and loads identically on both the desktop client and the headless server (`first-contact --server --map <id>`).
