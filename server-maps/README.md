# First Contact server maps

Kestrel Pass and The Country are original maps delivered through the lobby.
Each directory contains the playable package tree. Keeping it outside
[assets/maps](../assets/maps) lets the client download the maps on demand.

To prepare a lobby upload from the repository root, choose a map and zip
its map file and the scene named by `visual_scene`. The archive must start
with `assets/`.

```sh
map=kestrel-pass  # or the-country
mkdir -p tmp
(
  cd "server-maps/$map" || exit 1
  file="assets/maps/$map.map.json"
  scene=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["visual_scene"])' "$file")
  zip -q - "$file" "assets/$scene" > "../../tmp/$map.zip"
)
```

## Rebuilding from source

Run these commands from the repository root with Python 3 and Cargo.
The converter adds the minimap. Both generators use `kestrel_art.py`.
See [The Country source art](scripts/country/README.md) for the texture inputs.

```sh
cargo build --release --bin fc-map-convert
converter="${CARGO_TARGET_DIR:-target}/release/fc-map-convert"
python3 server-maps/scripts/kestrel.py "$converter"
python3 server-maps/scripts/country.py "$converter"
```

When a scene changes, commit the source, map JSON and referenced GLB together.
Remove the previous GLB once no map references it. Leave upload ZIPs out of Git.

The Country generator keeps each log pile in a separate named glTF node.
Its layout associates each `scene_objects` entry with that node and the
pile's existing collision-only solid. Keep both files from the same run.
When combining generator changes from separate branches, rebuild the
layout and scene together with the updated converter. Use the resulting
`server-maps/the-country.zip` for the lobby upload. The rebuilt package
enables log pile removal with matching FC78 clients and server.
