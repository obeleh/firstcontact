# The Country source art

Run `python3 scripts/country.py /path/to/fc-map-convert` from the map library.
The converter adds the minimap. Upload only the generated the-country.zip through
the lobby. Its two members are the map JSON and the content-addressed GLB.

The original landscape textures were generated for First Contact with OpenAI.
The hand-authored bottle label atlas and leaf vein pattern are original procedural
art. The four shrub meshes are built in country_shrubs.py and instanced in the GLB.
No reference photographs are shipped.
Near pines use fluted trunks, woody lower limbs and curved needle sprays. Distant spruces have tapered trunks and twisted, lobed crowns.
Ground plants use meshes instead of crossed tuft and fern cards. The new shrubs mix with the bundled three-dimensional
privet meshes. Never use flat or crossed panels for shrubs. The alpine skyline
sits beyond the foreground ridges. Foam ribbons follow exposed stones above
a gravel creek bed with undercut banks.
Granite, moss, meadow, stream, siding, rings and roof supply the surface colours.
Both river material names enable the game’s scrolling UVs. Vertex alpha varies
across the current to expose the gravel bed along shallow edges.
Fixed glass panes occupy only the transom above each firing aperture.

cover.json records the original boulder placements as x, z, radius and height
in metres. The generator welds positions along UV seams for stone collision.
The visible boulders and their collision use the same triangles. Small loose gravel
is decorative. The grass surface follows the walkable heightfield.

## Round logs

The exporter groups round logs by bark material, length and the diameters
at both ends. Within a group the longest log is at most 20% longer than
the shortest, and each end has a diameter range of at most 5 cm. Each
placement scales along local Z to reach its original endpoints. The group
uses the midpoint of each diameter range, so no radius changes by more
than 12.5 mm. Bark and cut faces meet on the same 32-sided circle.
The irregular split firewood in removable piles keeps its own geometry.

The bundled scene uses the landscape from 6ab2300. The current generator
also includes later creek changes. To reproduce the bundled scene from
the log change alone, run the following from the repository root with
the log change checked out. Use the resulting GLB with the bundled JSON,
which includes the minimap and bell override.

```sh
work=$(mktemp -d)
file=server-maps/scripts/country_art.py
git archive 6ab2300 server-maps/scripts | tar -x -C "$work"
git show "8316c23:$file" > "$work/base.py"
git merge-file --theirs "$work/$file" "$work/base.py" "$file"
python3 "$work/server-maps/scripts/country.py"
```
