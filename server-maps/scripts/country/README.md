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
