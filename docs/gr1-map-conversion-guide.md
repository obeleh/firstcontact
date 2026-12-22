# Converting Ghost Recon 1 Maps to First Contact

This manual walks you step by step through converting your own **Ghost Recon 1 (2001)** map files into playable **First Contact** maps using the built-in offline `fc-map-convert` CLI.

> **Licensing & Redistribution Notice:** Keep original Ghost Recon game files (`.map`, `.env`, `.mis`, `.rsb`, `.pob`, `.sht`) and derived proprietary textures/models strictly local and **outside** public Git repositories and releases unless you hold confirmed redistribution rights.

---

## 1. Required & Optional Input Files

Point `fc-map-convert` at files from your local Ghost Recon 1 installation (typically under `Mods/Origmiss/Map/<map_folder>/` and `Mods/Origmiss/Mission/`). All inputs are **read-only** and never modified.

| File | Required? | Where it lives in GR1 | What `fc-map-convert` reads from it | If omitted |
| --- | --- | --- | --- | --- |
| **`<name>.map`** | **Required** (directly or via `.env`) | `Map/<map_folder>/` | Binary `BeginMapv4.0` geometry, vertices, normals, UVs, material list, and `.rsb` texture references. | Conversion fails with a nonzero exit code. |
| **`<name>.env`** | Optional (recommended as `--input`) | `Map/<map_folder>/` | XML `<MapFileName>` (locates the `.map`), `<Fog Near Far Red Green Blue>` (per-map fog/atmosphere), and `<SkyboxFileName>` / `<CMBitmap>` metadata. | Pass `<name>.map` directly to `--input`; default First Contact fog & lighting are used. |
| **`*.rsb`** | Recommended (for textured `.glb` / `--textures-out`) | `Map/<map_folder>/` (same folder as `.map`) | Uncompressed GR1 bitmaps (RGB565, ARGB4444, ARGB1555, BGR888, BGRA8888) decoded to RGBA8 PNG and embedded in `.glb` (or exported via `--textures-out`). Matched **case-insensitively** (`mp06_Bigtree01.rsb` matches `mp06_bigtree01.rsb`). | Missing `.rsb` filenames are reported as warnings; affected surfaces fall back to material diffuse colors. |
| **`<name>.mis`** | Optional (`--mission <PATH>`) | `Mission/` (or same folder as `.map`) | XML `<Zone>` entries (`Map Base 00..03`, `Insertion Zone`, `Map Point`) for up to 4 multiplayer player spawn positions and facings. Auto-detected if `<stem>.mis` sits beside the `.map`. | 4 verified, non-overlapping perimeter spawns are generated automatically on the ground surface. |
| **`<name>.sht`**, **`*.pob`** | Not required | `Map/<map_folder>/` | Reported by `--inspect` if present, not consumed during conversion (collision comes directly from the `.map` geometry). | Ignored cleanly. |

### Example Input Folder Layout

```text
/path/to/your-gr1-map/
├── my_map.env                  # Pass this to --input (or pass my_map.map directly)
├── my_map.map                  # Required binary BeginMapv4.0 map geometry
├── my_map_wall_01.rsb          # Companion textures in the same folder as .map
├── my_map_ground_detail.rsb    # Repeating detail texture (for 2-texture ground)
├── my_map_grounddm.rsb         # Macro ground color/darkmap texture
└── my_map.mis                  # Optional (or pass from Mission/ via --mission)
```

### Software Prerequisites

- A local clone of `firstcontact` with Rust (`cargo`) installed.

---

## 2. Build `fc-map-convert`

Build the standalone, offline converter without GPU or client dependencies:

```sh
cargo build --locked --offline --no-default-features --bin fc-map-convert
```

Verify the binary and inspect all available flags:

```sh
./target/debug/fc-map-convert --help
```

If you also want to playtest locally on your machine, build the game client:

```sh
cargo build --locked --offline --bin first-contact
```

---

## 3. Inspect Your Source Map

Before writing any output, run `--inspect` to verify that `fc-map-convert` recognizes the map header, companions, and textures:

```sh
./target/debug/fc-map-convert \
  --input /path/to/your-gr1-map/my_map.env \
  --inspect
```

Example output:

```text
source: /path/to/your-gr1-map/my_map.map
kind: Gr1Env
companions: my_map.map, my_map.env, my_map.sht
note: GR1 BeginMapv4.0 (113 materials, 116 textures, 31 geometry objects)
note: Skybox: my_map_skybox.pob
note: Command map bitmap: my_map.rsb
```

- You can pass either the `.env` file or the `.map` file directly to `--input`.
- `--inspect` and `--dry-run` are strictly read-only and never modify source files.

---

## 4. Convert the Map

### Mode A: Full-Fidelity Visual `.glb` + Exact Trimesh Collision (Recommended)

This mode exports the full triangle geometry, normals, UVs, and all decoded `.rsb → .png` textures into a single glTF 2.0 `.glb` visual scene, pairs it with an exact Avian `Collider::trimesh` for movement and bullet raycasts, and carries `.env` fog and daylight settings into the `.map.json`:

```sh
./target/debug/fc-map-convert \
  --input /path/to/your-gr1-map/my_map.env \
  --mission /path/to/your-gr1-map/my_map.mis \
  --id castle \
  --visual-glb-out /tmp/fc-play/assets/maps/castle.glb \
  --visual-scene maps/castle.glb \
  --output /tmp/fc-play/assets/maps/castle.map.json
```

**What this produces:**
- `assets/maps/castle.glb`: Real triangle-mesh architecture and terrain with embedded RGBA8 PNG textures:
  - Darkmapped single-texture rooms (`uv_ch >= 2, is_tex == 1`) automatically read **UV channel 1** (the crisp repeating stone/wall diffuse UVs rather than the low-res lightmap atlas).
  - Two-texture ground meshes (`macro ground` + `detail texture`) bake the macro road/hillside color into per-vertex `COLOR_0` and apply the repeating grass/soil detail texture brightened for DirectX `MODULATE2X` on UV channel 1.
  - Vertex normals are aligned with outward geometric face normals after Z-up → Y-up conversion.
- `assets/maps/castle.map.json`: Schema v2 map file validated against the `#34` loader, referencing `visual_scene: "maps/castle.glb"`, `collision_mesh` (exact trimesh), `environment` (fog & lighting), and 4 verified non-overlapping spawns.

### Mode B: Lightweight Cuboid-Only JSON (No `.glb`)

If you want a compact JSON-only layout without a `.glb` visual mesh (using First Contact's bundled tiling PBR textures instead):

```sh
./target/debug/fc-map-convert \
  --input /path/to/your-gr1-map/my_map.env \
  --mission /path/to/your-gr1-map/my_map.mis \
  --id castle \
  --output /tmp/fc-play/assets/maps/castle.map.json
```

### Exporting Decoded `.rsb` Textures as Standalone `.png` Files

Add `--textures-out <DIR>` to either mode to write every companion `.rsb` texture (RGB565, ARGB4444, ARGB1555, BGR888, BGRA8888) as a standard RGBA8 `.png`:

```sh
./target/debug/fc-map-convert \
  --input /path/to/your-gr1-map/my_map.env \
  --textures-out /tmp/fc-play/textures \
  --id castle \
  --output /tmp/fc-play/assets/maps/castle.map.json
```

### Useful Options

| Flag | Default | Purpose |
| --- | --- | --- |
| `--id <range\|embassy\|castle>` | `range` | Target First Contact level slot. |
| `--mission <PATH>` | auto-detected sibling `.mis` | Mission file for spawn zones (`Map Base`, `Insertion Zone`, `Map Point`). |
| `--scale <FLOAT>` | `1.0` | Uniform coordinate multiplier (e.g. `0.01` if a source uses centimetres). |
| `--yaw-offset-deg <FLOAT>` | `0.0` | Rotate the entire map and spawns around the Y axis. |
| `--visual-glb-out <PATH>` | none | Export full triangle geometry + embedded textures as `.glb`. |
| `--visual-scene <REL>` | `maps/<glb-filename>` | Asset-relative `.glb` path written into `MapFile.visual_scene`. |
| `--textures-out <DIR>` | none | Export decoded `.rsb` bitmaps as RGBA8 `.png` files. |
| `--dry-run` | off | Run full conversion and `#34` validation without writing files. |
| `--force` | off | Allow overwriting existing output `.map.json`, `.glb`, or `.png` files. |

---

## 5. Stage and Playtest Locally

Stage an isolated run directory outside the Git repository so you never pollute tracked files:

```sh
PLAY=/tmp/fc-play
REPO=/path/to/firstcontact

mkdir -p "$PLAY/assets/maps"
for item in "$REPO/assets"/*; do
  name=$(basename "$item")
  [ "$name" != "maps" ] && ln -sf "$item" "$PLAY/assets/$name"
done
cp "$REPO/assets/maps/range.map.json" "$PLAY/assets/maps/range.map.json"
cp "$REPO/assets/maps/embassy.map.json" "$PLAY/assets/maps/embassy.map.json"
```

After running `fc-map-convert` into `$PLAY/assets/maps/castle.map.json` (and `castle.glb`), launch First Contact from `$PLAY`:

- **Offline solo playtest:**
  ```sh
  cd "$PLAY" && "$REPO/target/debug/first-contact" --map castle
  ```
- **Offline with AI bots (skill 1–5):**
  ```sh
  cd "$PLAY" && "$REPO/target/debug/first-contact" --map castle --bots 3
  ```
- **Headless multiplayer server:**
  ```sh
  cd "$PLAY" && "$REPO/target/debug/first-contact" --map castle --server 0.0.0.0:4762
  ```
  Confirm the server prints the exact SHA-256 revision that `fc-map-convert` reported:
  ```text
  map Castle revision <12-hex-hash>
  UDP enabled: true
  Castle server listening on 0.0.0.0:4762
  ```

---

## 6. Coordinate & Validation Guarantees

- **Coordinate system:** GR1 is Z-up `(x, y, z)` in metres. `fc-map-convert` converts to First Contact's Y-up `(x, z, -y)` right-handed frame, centres the map horizontally, and shifts the lowest floor vertex to `y = 0`.
- **Spawn elevation:** At runtime, `Level::spawn` queries `Range::surface_height(x, z)` against solids, `TerrainMesh`, and `collision_mesh` so players always spawn cleanly on top of hillsides and courtyards rather than at `y = 0`.
- **Safety:** Source files under `--input` are never modified; `--input == --output` is rejected; existing outputs are never overwritten unless `--force` is passed; writes are atomic via a temporary sibling file; any validation failure exits with a nonzero status code.

---

## 7. Troubleshooting

| Symptom | Cause & Fix |
| --- | --- |
| `output file '...' already exists` | Overwrite protection is active. Pass `--force` to replace an existing file. |
| `missing N companion .rsb texture(s)` | Some `.rsb` files referenced by the `.map` are not in the map's directory (for example, shared base-game textures). Copy the missing `.rsb` files alongside the `.map` or ignore the warning to fall back to material diffuse colors. |
| `not a Ghost Recon 1 .map file` | The input file does not start with the `BeginMap` binary signature. Verify the file is an uncompressed GR1 PC `.map` file. |
| `spawn N overlaps solid geometry` | A spawn zone from `.mis` sits inside a wall or prop. Adjust `--yaw-offset-deg` / `--scale`, or omit `--mission` to use verified perimeter spawns. |
| `cannot load Castle map` on launch | Run `first-contact` from the directory containing `assets/maps/castle.map.json` (and `assets/maps/castle.glb` when `visual_scene` is set). |
