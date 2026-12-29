# The Country source art

Run `python3 scripts/country.py /path/to/fc-map-convert` from the map library.
The converter adds the minimap. Upload only the generated the-country.zip through
the lobby. Its two members are the map JSON and the content-addressed GLB.

The source textures are original OpenAI image generations for First Contact.
Near pines use fluted trunks, woody lower limbs and curved needle sprays. Distant spruces have tapered trunks and twisted, lobed crowns.
Tuft and fern images go on foliage cards. Bushes use the bundled three-dimensional
privet meshes at both distances. Never use flat or crossed panels for shrubs. The alpine skyline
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
