# `fc-map-convert` — Offline Map Conversion CLI (Issue #56)

`fc-map-convert` is a standalone, offline CLI that converts user-supplied map sources into First Contact's versioned `.map.json` format (schema v2 from Issue #34), validates the output directly through the `#34` loader and standing-player spawn-safety checks, and writes deterministically without modifying source files.

For a full step-by-step Ghost Recon 1 conversion walkthrough (including `.glb` visual scenes, exact trimesh collision, `.rsb → .png` textures, and local playtesting), see [docs/gr1-map-conversion-guide.md](gr1-map-conversion-guide.md).

## Building

Build the headless offline binary without GPU/client dependencies:

```sh
cargo build --locked --offline --no-default-features --bin fc-map-convert
```

Run it directly via Cargo or from `target/debug/fc-map-convert`:

```sh
target/debug/fc-map-convert --help
```

## Usage

```sh
fc-map-convert --input <source-map> --output <destination.map.json> [OPTIONS]
fc-map-convert --input <source-map> --inspect
```

### Options

| Flag | Description |
| --- | --- |
| `-i, --input <PATH>` | Read-only source map file (`.map`, `.env`, or synthetic `.json`). |
| `-o, --output <PATH>` | Destination `.map.json` file path. |
| `--mission <PATH>` | Optional Ghost Recon 1 `.mis` companion file for spawn zones (`Map Base`, `Insertion Zone`, `Map Point`). |
| `--textures-out <DIR>` | Decode companion GR1 `.rsb` bitmaps (RGB565, ARGB4444, ARGB1555, BGR888, BGRA8888) into PNG files or, with `--ktx2`, BC3 files in `DIR` (case-insensitive companion lookup). |
| `--visual-glb-out <PATH>` | Export full triangle geometry, normals, UVs, and embedded textures (PNG by default) to a `.glb` file (and emit an exact `collision_mesh` trimesh). |
| `--ktx2` | With `--visual-glb-out`, embed BC3 textures with mipmaps for the First Contact client. For other viewers or hardware without BC3 support, keep the default PNG encoding. |
| `--visual-scene <REL>` | Relative asset path written into `MapFile.visual_scene` (e.g. `maps/castle.glb`). |
| `--id <range\|embassy\|castle>` | Override the target First Contact level ID. |
| `--scale <FLOAT>` | Uniform coordinate scale multiplier (default: `1.0`). |
| `--yaw-offset-deg <FLOAT>` | Rotate spawns, solids, and scenery around the Y axis in degrees (default: `0.0`). |
| `--force` | Allow overwriting an existing `--output` file. Without `--force`, existing files are never overwritten. |
| `--dry-run` | Run full conversion, `#34` schema validation, and spawn-safety checks without writing `--output`. |
| `--inspect` | Inspect the source path and companion files without converting. |
| `-h, --help` | Print usage and options. |

### Safety Guarantees

- Source files under `--input` are strictly read-only.
- `--input` and `--output` cannot resolve to the same file.
- Existing `--output` files are preserved unless `--force` is passed.
- Output writes happen atomically via a temporary sibling file so failed conversions never leave partial files behind.
- Any validation, conversion, or I/O error exits with a nonzero status code (`1` for conversion/validation errors, `2` for CLI argument errors).

## Synthetic Source Format (`fc-source-v1`)

Until user-supplied Ghost Recon 1 sample files are available, the converter supports an original synthetic JSON format (`fc-source-v1`) for testing scale, orientation, material mapping, companion-asset reporting, `#34` validation, and headless server loading:

```json
{
  "format": "fc-source-v1",
  "id": "range",
  "units_per_meter": 1.0,
  "companion_assets": [],
  "spawns": [
    { "pos": [-8.0, 8.0], "yaw_deg": 0.0 },
    { "pos": [8.0, 8.0], "yaw_deg": 0.0 },
    { "pos": [-8.0, -8.0], "yaw_deg": 180.0 },
    { "pos": [8.0, -8.0], "yaw_deg": 180.0 }
  ],
  "brushes": [
    { "material": "soil", "pos": [0.0, -0.25, 0.0], "size": [48.0, 0.5, 48.0] },
    { "material": "concrete", "pos": [0.0, 1.0, 0.0], "size": [6.0, 2.0, 0.4] }
  ],
  "props": [
    { "kind": "pine", "pos": [12.0, 0.0, -12.0], "scale": [1.1, 1.1, 1.1] }
  ]
}
```

## Ghost Recon 1 (`BeginMapv4.0`) Support

`fc-map-convert` parses Ghost Recon 1 binary `.map` files (`BeginMapv4.0`), XML `.env` environment files (`<MapFileName>`, `<SkyboxFileName>`, `<CMBitmap>`), and optional `.mis` mission files (`<Zone>` spawn bases/points):

```sh
fc-map-convert \
  --input /path/to/mp_castle.env \
  --mission /path/to/mp06_castle.mis \
  --id embassy \
  --output /tmp/embassy.map.json
```

- Converts GR1 Z-up `(x, y, z)` coordinates to First Contact Y-up `(x, z, -y)` normalized to ground `y = 0`, applying `--scale` and `--yaw-offset-deg`.
- Extracts `MaterialList` diffuse colors, decodes companion `.rsb` textures (case-insensitively) to sample real average surface RGB colors, and optionally exports RGBA8 `.png` files via `--textures-out <DIR>`.
- Decomposes room triangle faces (`MN = 4`) into thin coplanar wall and elevated-floor slabs so hollow interiors stay walkable, and maps foliage and prop meshes (`MN = 35` / `++*`) to scenery. The base of each prop uses the lowest source vertex relative to the same floor as the rooms.
- Check conversion diagnostics for the map and bitmap names of missing or unreadable textures. A fallback tint can hide a missing bitmap. Verify the scene before publishing.
- Selects up to 4 clear standing-player spawns from `.mis` `Map Base` / `Insertion Zone` / `Map Point` entries, filling remaining slots with verified non-overlapping perimeter spawns.

## Current Limitations

- **Geometry and placement**. Without a visual GLB, rooms use simplified box collision. A visual GLB export also writes collision triangles for solid faces. The converter reads prop geometry bounds. Objects stored in local coordinates still need their instance transforms for correct world placement. Earlier exports with flattened heights need reconversion from source.
- **Textures and lighting**. The client reads native BC3 from the embedded KTX2 image through the texture source. This is specific to First Contact. Skyboxes (`.pob`) and Sherman tables (`.sht`) are not converted.
- **Asset redistribution:** Original game files and derived proprietary assets must remain outside the public repository and releases unless redistribution rights are confirmed.
