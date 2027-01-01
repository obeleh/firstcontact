# Design while playing

Walk the route, aim at a surface, press **F7** and describe the change.
The pin records your feet, eye, forward vector, nearest collision point, surface
normal and distance in metres. Y points up. A wall gets an amber outline.
A point on the ground or a tree trunk gets a small marker. Visual-only
decorations do not stop the ray. The pin records the static decoration
the ray passes through first as `aimed_detail`. Detail edits measure from
that decoration, so a prop you added can be pinned and changed.

New to the bridge? Follow the [First Contact MCP quick start](../.agents/skills/first-contact-mcp/SKILL.md) for setup and a read-only connection check.

## Target IDs

Copy IDs from the current inspection. Use `solid-42` or `detail-103` for
a whole member, including in groups, transforms, compound edits, solid
texture changes and detail edits. Use the owning assembly ID to move the
entire group. For mesh tools copy `target_id`, for example `model-12:1`
selects primitive 1 of model 12. Omitting the suffix selects primitive 0.
The selection ticket guards against stale edits. Numeric indices and
structured mesh addresses still work.

## Selecting artwork through overlapping geometry

On a graphical client, `select_target`, F7 and `design_view` also record
`pose.visual_hits`. These are up to 32 intersections ordered by distance,
one per addressed primitive along the ray, including objects behind a
collider. Transparent pixels on cutout cards can count as hits. Each entry
reports an ID, capabilities, a target, a world point and normal, the
triangle number and its three vertex indices. The collision pin stays
available until you explicitly choose a visual.

1. Pass a hit's `target_id` to `select_visual` with the current selection.
   This clears the active collision selection. Use the new ticket for edits.
2. Call `inspect_mesh` with that ticket and target. A target such as
   `{"kind":"model","index":12,"primitive":0}` addresses one placed GLB.
   Use `detail` for decoration meshes and `scene` with index zero for an
   uploaded scene. Primitive indices follow scene traversal order. Page
   through vertices and triangles with the same offset and count, up to 128
   each. Positions precede shader deformation.
3. Stage a complete replacement with `preview_mesh_edit`. For example,
   `{"selection":124,"target":"model-12:0","positions":{"5":[0,0.2,0]},"uvs":{"5":[0,1]},"texture":"wood"}`.
   To hide faces on a placement, supply up to 256 sorted, disjoint
   triangle ranges. For example, `"hidden_triangles":[[4,7],[20,21]]`
   hides zero-based faces 4, 5, 6 and 20. The end is exclusive.
   The renderer collapses their indices, keeping face numbers stable.
   Include existing hidden ranges in later edits to preserve them.
   Coordinates are absolute and local. Use a bundled texture or a filename
   from `~/FirstContactTextures`. Custom images become opaque JPEG tiles.
   Set `roughness` from 0 (glossy) to 1 (matte). Include the existing tint
   and any other overrides from `inspect_mesh` to keep them.
   Omitted fields return to source values. Use `reset=true` alone to clear.
4. Review with `capture_view`, then use `commit_preview` or `discard_preview`.
   Re-pin after changes for fresh intersections. Use `step_history` for undo.

Edits affect one placement. They preserve topology, collision, shared
meshes and the original GLB bytes. Each override allows 1,024 position
and UV entries combined and 28,500 encoded bytes. A map accepts 128
overrides with up to 12 custom tiles. Unaddressed batches and the
headless client cannot provide these mesh operations.

## Agent preferences

Press **Escape**, open **SETTINGS → Agent** and choose **Apply** to save the settings on this computer.
The desktop Designer listener uses these choices. On macOS, the regular client (including browser joins) runs an optional
personal executable at `~/Library/Application Support/firstcontact/start-agent`
when the server grants this client editing or when you first open F7 offline.
Without that executable the client starts no agent. F7 hides the panel without
ending the session. Revoking the grant, disconnecting or quitting closes the
hook’s stdin. The hook must exit on EOF. It receives a private mailbox in
`FC_DESIGN_DIR` and the selected map, agent and preload choice in
`FC_DESIGN_MAP`, `FC_DESIGN_AGENT` and `FC_DESIGN_PRELOAD`. A client launched by
an external MCP bridge keeps using that bridge. Keep CLI policies personal.

- **Default agent** selects Codex or Claude. Ctrl+P or Cmd+P in F7 temporarily switches agents.
- **Design guide** prepares the selected agent on the next launch or waits until the first request. Preparing at launch uses one turn.
- **Agent edits** applies edits automatically or holds the proposal for Enter in F7. Esc rejects a pending preview. Saving the map is separate.

External MCP clients control their own calls to `commit_preview`. Credentials
stay with the CLI. The settings file contains only preferences.

## Try it locally

Build from the repository root with `cargo build --locked --release --bin first-contact`.
For a custom target directory, set `FC_DESIGN_BIN` to the absolute client binary path.
Run `uv run --script scripts/scene_mcp.py --serve --map range` for the training
range, or use `--map embassy`. Keep that terminal open. This launches a separate
game and a loopback bridge. Only one bridge should run per OS user.

| Action | Controls |
| --- | --- |
| Pin what you aim at | F7 |
| Draw a suggestion | Shift+F8 or **Draw on view** in F7. Online, enable `/edit on` first. |
| Copy a drawing | Click **Copy** to put the full-resolution marked image on your system clipboard without the toolbar. The drawing stays open. |
| Type or paste a short request | Ctrl+V or Cmd+V, then Enter |
| Dictate on Mac | In F7, tap Right Command or press Right Option to open a native field. If Flow consumes the shortcut, press Ctrl+D or Cmd+D first and dictate there. Review brings the transcript back to F7. Enter submits it. |
| Walk and inspect | F7 hides the panel while the agent continues on the pinned target. F7 again returns to the request. |
| Bring back the last pin | Shift+F7 while the revision still matches |
| Confirm a pending site, move or texture | Enter with an empty prompt |
| Cancel | Ctrl+Esc or Cmd+Esc while waiting, Esc for a staged preview |
| Undo across pins | Shift+Down |
| Redo | Shift+Up |
| Save local copy in multiplayer | Click **Save local copy** in F7 or press Ctrl+S or Cmd+S. Each copy gets a new folder under `map-saves/` beside the game with the layout and any companion scene. |
| Save on server | Click **Save on server** in F7 as the active admin editor. Wait for the server to confirm the map name and revision. |
| Save offline | Click **Save map** in F7 or press Ctrl+S or Cmd+S. This writes applied changes to the opened map file. |

Drawing freezes your view while the round continues. Drag with **Pen** to
sketch, or drag from the center with **Circle**. Right-click or use **Undo**
to remove one stroke. The bin clears all marks. The camera saves the marked
image at full resolution in `screenshots/` beside the game. Share the BMP
with other editors yourself. Drawing leaves the map untouched.

To show the connected design agent an unsaved drawing, leave the drawing
open and ask it to call `capture_drawing`. This explicit request returns
the frozen canvas and its marks without the toolbar, including any circle
being dragged. It keeps the drawing open and preserves undo. No F7 pin
or manual save is needed. The graphical client requires `/edit on` online.
The tool never falls back to regular F8 feedback, a saved screenshot or a
new camera view. Use `max_size` to change the default 1280-pixel long edge.

**Close** or Esc discards the drawing and returns to the game. F8 alone still
opens feedback.

While F7 is open, typing takes priority over game shortcuts, including K for
kits. The amber spinner indicates a submitted request is waiting for a reply.
It does not indicate whether an agent is connected. While walking online, stay within 4 m of the original viewpoint for server validation.

Quick phrases run locally without a provider. Try “make this brick and 3 m
tall”, “a bit lower”, “waist high”, “more leaves”, “lower branches”, “wider
branches”, “different grass” or “ferns”. Pin the trunk to reshape a crown.
Foliage and decorative props stay passable. Wall edits change both visuals
and collision. Heights are absolute, anchored at the base, from 0.25 to 12 m.

## Compare design alternatives

In F7, type a command and press Enter. Everyone on the server sees the same
active layer. Start by making shared changes on `base`.

| Command | Result |
| --- | --- |
| `/layer new Dense woods` | Start an alternative from the shared base and select it. |
| `/layer new Clearing` | Try a second idea from the same base. |
| `/layer use base` | Edit the shared layout again. |
| `/layer list` | Show available names. |
| `/layer use Dense woods` | Return to the first alternative. |
| `/layer copy Autumn` | Copy the active design into an independent alternative. |
| `/layer promote` | Make the active design the shared base. |

Press Ctrl+L (Cmd+L on Mac) to cycle from the same viewpoint. Finish or discard
a preview before switching. Pin again before targeting geometry. Save the map
to persist the active view and its alternatives together. Dedicated servers need
`FC_EDIT_SAVES` configured. Use F7 for layered maps. The offline F6 tools can
still save, reload and playtest them.

A map can hold up to eight named alternatives within the usual map size limit.
Base additions appear in every alternative. An alternative that edits an existing
solid or detail keeps its own version of that item. Undo and redo follow each
layer during the session. If a shared edit changes an alternative, its old undo
steps are cleared because object indices may have moved. Its edits remain.
Promotion removes the selected alternative from the list and makes its contents
global. Check other designs for overlapping additions after promoting a copy.

In MCP, call `design_layer()` for `layers.active`, `layers.names` and a selection.
Use `design_layer(action="create", selection=…, name="Dense woods")` or
`switch`, `duplicate` and `promote` with a fresh selection. Omit the name for
promotion. Promote only when the designer wants the change to apply globally.

## Edit the vicinity

Try “Somewhere in this vicinity, add a new building.” You don't have to hit
the exact spot. The editor searches for a flat site up to 16 m away, starting
in the direction you face. A green outline shows a 6 × 6 m brick guardhouse
with an open entrance, two windows and a roof. Check the site, then press
Enter again to build it. Walk inside or pin an individual wall to edit it.

Try “Add a chair”, confirm, then “Move the chair 50 cm to the left.”
Left and right follow the horizontal camera direction at pin time. All six
pieces and their collision move together. If several chairs are nearby, aim
at one or select the relevant IDs through MCP. These local placement
shortcuts search flat native maps. The agent can also design its own geometry
directly using world coordinates.

The F7 history shows the current step and nearby changes. Use undo and redo
repeatedly to move through up to 64 changes, including edits made at other
pins. A new accepted change drops the redo branch. The history lasts for
the editing session. Saving stores the map, never the undo stack. F6 has its
own undo stack. Switching between F6 geometry edits and F7 starts fresh history.

## Where you give the instruction

**From Claude or Codex**, aim at a doorway and say “Move the post beside
this door half a metre left.” The agent calls `select_target` to open F7 and
remember where you were aiming. It can call
`inspect_selection(include_nearby=true)` to read that same selection and
find the post. Pinning again replaces the selection and clears the draft.

**From the game**, press F7 yourself and submit the request. An agent
listening with `wait_for_instruction` receives the free text and the selection
together. Built-in shortcuts run locally. If two posts fit the description,
the agent can call `ask_user_for_clarification` to show “The left post or the right one?”
in F7. It then calls `wait_for_instruction` again for your reply.

In either workflow, review the proposal and press Enter or have the agent
call `commit_preview`. This applies the edit to the current session. Use **Save map** in F7 to persist offline edits.

At MCP initialization the agent receives a design guide with placement,
material, grouping and surface treatment examples. Live geometry is supplied
on inspection. Read `conversation` for prior exchanges and `brief` for the
newest message. A new pin or provider switch clears the game-side conversation.
The edit stack tracks applied changes separately.

## Give the agent context

1. Call `current_view` for the live map, revision, feet, camera, direction and
   nearest hit. Use `select_target` to capture a stable selection.
2. Call `inspect_selection(include_nearby=true)` for the closest 24 eligible
   solids, 24 model anchors and 24 plants within 18 m. Match the user's
   description to the hit, positions, dimensions and materials. Check each
   object's `movable` flag. GLB anchors are read-only and can be far from the
   mesh. `other_details` lists foliage and decorations that `modify` cannot
   reach from this pin. Each entry has `added: true` when it was created in
   this editing session. `added_this_session` counts the additions and gives
   the first new ID of each kind.
3. Call `preview_edit` with the selection number and one edit. Use `create`
   for colliding boxes, `transform` for one or more movable solids, `surface`
   for the pinned wall, `planting` for vegetation, `details` for decorative
   shapes or `remove` for a named scene object. Creations, transforms and
   removals show a wire outline. Other MCP edits are staged as data until confirmed.
4. Review the proposal. Use `commit_preview` with the returned selection
   or press Enter in F7. Esc cancels. Always use the newest selection and
   refresh IDs after changes.
5. Read `timeline.steps` and `timeline.cursor` from `inspect_selection`.
   The cursor counts applied edits. F7 stacks edits newest first above
   `00 Starting point`, the state before the oldest retained edit. Shift+Up and Shift+Down
   move the marker and restore that state without removing rows. With the text
   field empty, Delete removes the marked edit and moves back one step.
   Later edits remain available unless they depend on the removed object,
   in which case deletion is refused. The starting point cannot be deleted.
   A new edit clears redo. Call `step_history` with
   `undo` or `redo` to move one step.

For example, if inspection identifies solids 17 and 23 as the relevant
pieces, move them together half a metre left relative to the camera. Replace
the example selection and IDs with values from the current session.

```json
{"selection": 123, "edit": {"kind": "transform", "indices": [17, 23], "translation": [-0.5, 0, 0], "camera_relative": true}}
```

By default translation uses world XYZ. Camera-relative axes are right, up
and forward. Positive yaw rotates around Y. Uniform scale and yaw use the
mean of all selected centers as the pivot. Use the complete `indices` list
for a grouped object or choose individual `index` values.

To create solid geometry, supply boxes with absolute centers within
18 m. Dimensions are 0.01–12 m. An optional `"repeat":{"count":12,"delta":[0.3,0,0]}` on a box
places twelve copies including the original, spaced 30 cm along world X.
The limit counts expanded solids. Multiplayer still limits each transfer to
30,000 bytes. Split large online designs into smaller edits.
This example creates a low timber beam.

```json
{"selection": 123, "edit": {"kind": "create", "boxes": [{"center": [2, 0.2, -3], "size": [3, 0.4, 0.3], "material": "wood"}]}}
```

## Remove an existing log pile

In The Country, aim at a log pile within 18 m, press F7 and enter
“Remove this log pile”. Review the red outline and press Enter to apply.
Esc discards the preview. In multiplayer, use the same flow after a server
admin enables `/edit on` for their session.

For MCP, use the current pin's `scene_object.id` from `inspect_selection`.
The nearby list helps distinguish piles. Aim and pin at the intended one
before staging.

```json
{"selection": 123, "edit": {"kind": "remove", "object_id": "woodpile-121"}}
```

The server checks the pin again on confirmation. Applying the change removes
the pile's log meshes and collision for everyone in the match, including
players who join later. Shift+Down restores it if no player occupies the
space. Shift+Up reapplies the removal. The layout can save the result using
the normal F7 save controls.

This edit requires a map package with named scene objects. Rebuild and upload
the current Country package to enable it on a server that still uses an older
package. See [Rebuilding from source](../server-maps/README.md#rebuilding-from-source).

## Repeat decorative parts

Use `preview_detail_grid` with the current selection. This example lays
three sloping courses of four tiles with two cells left open in the middle.
Replace the example selection with the ticket from `inspect_selection`.

```json
{
  "selection": 123,
  "parts": [
    {"shape":"box","offset":[0,0,0],"size":[0.16,0.025,0.25],"pitch_deg":43,"color":12223333}
  ],
  "rows": 3,
  "columns": 4,
  "row_step": [0,-0.175,0.188],
  "column_step": [0.168,0,0],
  "openings": [{"row":1,"column":1,"rows":1,"columns":2}]
}
```

All parts in the first cell repeat together. Each offset starts at the
pin and gains row × row_step plus column × column_step in world metres.
Rotations stay fixed. For blind slats use one column and a vertical row
step. Openings use zero-based indices and omit whole cells. Existing
geometry stays in place.

Check remaining decorations before staging. Each expanded centre must
stay within 8 m of the pin. The companion expands the grid before sending
a normal detail preview, so request and live transfer limits still apply.
Split large surfaces into sections. Inspect each preview before committing
or discarding it. Each committed section takes one undo step.

## Modify existing visible parts

A pin may hit an invisible collision box. Inspect the nearest 128 static
decorations within 6 m of the aimed decoration, or of the hit if no
decoration is in front of it, using `inspect_selection(include_nearby=true)`.
Use `vicinity.decorations` indices only. They are separate from solid indices.
Check position, color, size and rotation to distinguish body panels, glass,
rubber and trim. Stage up to 48 changes in one `preview_edit` call.

```json
{"selection":123,"edit":{"kind":"modify","decorations":[{"index":12,"shape":"rounded_cylinder"},{"index":13,"color":16711680}]}}
```

Replace the example IDs with current IDs. Color is 24-bit RGB. Size is local
XYZ in metres. Position, rotation and collision stay fixed. F7 shows a pending
edit count. Enter applies the group, Esc cancels and undo restores the group.
This edits map primitives. It cannot change vertices inside imported GLBs.

To cap a curved primitive through its centre, set `flat_face` on a modify
entry to `positive_x`, `negative_x`, `positive_y`, `negative_y`, `positive_z`
or `negative_z`. The named local half is removed. Set `shape` to `sphere`
in the same request to start from a box. A material can take a bundled
`texture` and an `opacity` between 0 and 1.

Choose complexity based on the design. Read `vicinity.remaining_solids` and
`vicinity.remaining_decorations` before allocating parts. Local requests fit
within 512 KiB. Group related parts into one undoable edit. Cones point
along local +Y. A wedge has a right triangular face in XY and depth along Z.
Use `yaw_deg`, `pitch_deg` and `roll_deg` for local YXZ rotations. Surface-aligned
parts use yaw alone. Ask for the subject, scale, pose and defining features.
The design guide asks agents to check the silhouette and connections from two
directions with `capture_view`.

## Edit complete objects with an agent

Use the stdio companion on the designer's machine. With a companion-owned
client, set `FC_DESIGN_SERVER` before launch. A bridge running in attach mode
uses the game already open. Sign in through the game. `editing_session`
reports access. With permission, an already signed-in admin can request
`on` or `off`. Wait for a status response with `editing: true`.

1. Use the F7 selection or call `design_view(eye, look_at)` with two world
   positions in metres. This replaces any draft. It keeps the player in place
   and gives the agent a separate camera for selecting, inspecting and
   capturing surfaces. Use `inspect_selection(include_nearby=true)` around
   that point. The server requires active admin editing for remote work.
2. Read `pose.surface` for the nearest supported visual, its world point,
   normal, local face, face size, offset, target and assembly ID. The
   collision hit in `pose` remains separate. Picking uses the box faces of
   static solids and the rendered triangles of individual static props.
   Batched boxes fall back to their box bounds. Imported scene triangles,
   animated geometry, shader displacement and alpha holes are outside this
   picker. Check the image before changing an obscured target.
3. Call `preview_object(selection, operation)`. Use the ticket it returns
   for `commit_preview` or `discard_preview`. A screenshot with `capture_view`
   renders the proposed world on this client while simulation and other
   players keep the current world. Capture again after confirmation.
4. Use `design_catalog(offset)` for up to 16 assemblies and 16 decals per
   page and the list of finishes. Assembly summaries show the first 128
   indices of each kind. Read the new selection after every operation.

### Move several objects together

Use `inspect_selection(include_nearby=true)` and look for `transform` in
`capabilities`. Use the reported `id`, which can be a whole existing
assembly. The `member_id` identifies the individual `solid-N` or `detail-N`
even when the assembly owns it. Transform, delete and replace act on the
whole `id`. Use the numeric index for `modify` and `set_new_texture`, or pin
the target for a wall `surface` change or a scene object `remove`. A
`model-N` or `plant-N` with no capabilities is a reference for placement.

Pass one `id` or up to 128 distinct `ids` to `preview_object`.

```json
{"kind":"transform","ids":["solid-42","detail-103","gate"],"translation":[0,0.2,0],"yaw_deg":15}
```

All members rotate and scale about their common centre, then translate
in world coordinates. Existing groups survive. Supply `duplicate_as` to
make the transformed copy a new assembly. Overlapping selections fail
together. A single undo reverses the batch.

### Edit terrain and landscaping

Use `inspect_selection(include_nearby=true)` to read `vicinity.terrain`.
The 17 by 17 sample window follows the pin. At the edges it clips to the
grid. Index is row times cols plus column. X and Z come from the grid
origin plus column and row times cell_size. Preview with `preview_object`.

```json
{"kind":"landscape","changes":{"samples":[{"index":201,"height":0.4,"wear":0}],"remove_models":["model-17"],"plants":[{"name":"fir","pos":[2,0.4,5]}]}}
```

Give each sample once with absolute height in metres, wear from 0 to 255,
or both. Use up to 768 samples per operation. Lowering ground below an
existing water surface exposes the water and its wading floor. For a new
water area use a `create` assembly with a water solid for the floor and
a translucent pool detail for the surface.

Use `models`, `plants` and `lights` to append placements. Remove instances
with `remove_models`, `remove_plants`, `remove_lights` or `remove_details`.
Removing models or loose details leaves separate collision untouched.
Check the collision hit and nearby compounds before removing visuals.
Refresh indices after each edit because the last instance may move into a deleted slot. Split large requests if
the edit or inverse exceeds the network budget.

### Edit structures with separate collision and visible parts

`inspect_selection(include_nearby=true)` checks the nearest 256 eligible
collision boxes within 24 m of the camera, prioritizing the pin.
In `vicinity.compounds`, match `solid` to the hit index and examine each
candidate detail's `id`, shape, texture, centre `offset` and full
`extent` in the box's local axes. Candidates are spatial matches. Check
membership in the view before selecting them. Omit unrelated objects
and assign each detail to only one box.

Use `preview_object(selection, operation)` for both compound operations.
Pass up to 256 components to `remove_compound`, including tilted pieces.
Only upright boxes support `level_compound`, limited to 16 components.
Each removal needs 1–64 ungrouped static details per box. Together they
must span the body and reach the upper part of the box. A bare collision
box cannot be removed this way. On dense maps, move the pin
closer to find candidates omitted from the first 768 matches. These examples use IDs from the original bundled Temple map.
Read fresh IDs on other layouts or after any change. The removal example
shows the full tool arguments. Replace the selection with your current ticket.

```json
{"selection":123,"operation":{"kind":"remove_compound","components":[{"solid":"solid-238","parts":["detail-1911","detail-1912","detail-1913","detail-1914","detail-1915"]},{"solid":"solid-239","parts":["detail-1916","detail-1917","detail-1918","detail-1919","detail-1920"]}]}}
```

This removes two collision boxes and exactly the listed details. Include
every visual layer you want gone. Independent rock models stay in place.
For leveling, pass the following as the `operation` argument.

```json
{"kind":"level_compound","components":[{"solid":"solid-294","parts":["detail-2343"],"translate":["detail-2344","detail-2345","detail-2346","detail-2347","detail-2348"]},{"solid":"solid-295","parts":["detail-2353"],"translate":["detail-2354","detail-2355","detail-2356","detail-2357","detail-2358"]}],"top_m":3.08}
```

Use the adjacent box's `top_m` for the target world Y. Each collision
top can move up or down by at most one metre. List upright bodies in
`parts` to resize from their bases, and upper trim such as sloping roofs
in `translate` to move it rigidly. Leave footings out to keep them fixed.
Only ungrouped static details that fit their box and together span the
body and upper part qualify. Imported scene objects, terrain and gameplay
fixtures have separate protections.

Inspect the preview with `capture_view`, then commit or discard. Each
commit is one shared undo step. Persist with a separately authorized
save. Neither operation requires uploading a layout or restarting.

### Reduce texture repetition

Use `design_catalog()` to read the current selection and all committed
`texture_variations`. These rules are **map-wide**. A rule affects every
matching terrain surface, palette or fallback solid and opaque textured
decoration. Imported glTF materials, custom surface tiles, decals, water
effects and alpha cards keep their own shaders. A rule can be present
even when the map has no matching surfaces.

Call `preview_texture_variation` with the selection from the catalog.
For example, to vary soil at two scales, pass

```json
{"selection":123,"texture":"soil","settings":{"stochastic":true,"macro_scale":12,"macro_strength":0.16,"seed":17}}
```

Choose one tiling mode at most. Use `stochastic` on organic surfaces,
`wang` on seamless stone or `bricks` for staggered masonry. For example,
the Dunmore Distillery palette uses `red_brick`. Match the columns and
even row count in one texture repeat before adding per-brick variation.
See [map texture variation](map-format.md#texture-variation) for the
layer controls and limits.

Settings replace the whole rule. To adjust one value, copy the existing
settings without the `texture` key, then edit that value. Pass
`"settings":null` to remove the override and return to renderer defaults,
including automatic stochastic tiling on eligible textures.

Use a graphical `capture_view` to compare against the original. Headless
captures omit the shader. Use the preview's selection with
`commit_preview` or `discard_preview`. A commit is one shared history
step. Use `step_history` to undo or redo and save separately if requested.

### Group, move and replace

Singletons have IDs such as `solid-17` and `detail-4`. Existing maps do not
infer which pieces form a car or a building. Inspect their geometry and group
the pieces that belong together. Each solid or decoration may belong to one
assembly. Use 1–48 ASCII letters, digits, hyphens or underscores for names.
The prefixes `solid-` and `detail-` are reserved.

Each example is the `operation` argument of one preview. Confirm each step
separately. Replace the indices and coordinates with the selected map's data.

```json
{"kind":"group","id":"gate","members":{"solids":[17,23],"decorations":[4,5]}}
```

```json
{"kind":"transform","id":"gate","translation":[3,0,0],"yaw_deg":90,"scale":1,"duplicate_as":"east-gate"}
```

Omit `duplicate_as` to move the original. The pivot is the mean of member
centres. Attached marks and custom tiles follow copies.

```json
{"kind":"replace","id":"gate","solids":[{"name":"wood","pos":[2,1,-3],"size":[3,2,0.2],"color":8943456}],"decorations":[{"shape":"cylinder","pos":[2,2,-3],"size":[0.3,0.2,0.3],"material":{"color":6710886}}]}
```

Use `create` with a fresh ID for a new assembly, `ungroup` to keep its parts,
or `delete` to remove them. Replacement accepts a pinned named scene object
or a static primitive assembly. A named assembly keeps its ID. Replacing a
singleton creates `replacement-<old-id>`. Removal reserves the old slots to
keep other IDs stable. Those slots still count against map limits. Group
replacement is one undo step. The server rejects edits that trap players.

### Set a finish or add wear

```json
{"kind":"finish","id":"old-brick","value":{"texture":"brick","roughness":0.86,"metallic":0}}
```

Or register a JPEG tile with `set_new_texture` and `finish_id` instead of
`index`. A map supports 32 shared finishes. Updating one changes every face
using it. To paint a whole face, use its `face_size` as `size` and centre the
mark at [0, 0]. The UV offset is measured in tile periods.

```json
{"kind":"decal","value":{"target":{"solid":17},"face":"front","size":[4,2],"pattern":"solid","finish":"old-brick","repeat":[2,1],"rotation_deg":0,"uv_offset":[0,0]}}
```

```json
{"kind":"decal","value":{"target":{"decoration":4},"face":"right","offset":[0,0.2],"size":[0.8,1.2],"pattern":"runoff","opacity":0.55,"color":3745815}}
```

Use `grime` or `runoff` without a finish. Supply a decal `index` and a new
`value` to change it, or only an index to remove it. Refresh the catalog
after removal. Omit a finish's value to remove it once unused.

### Save and restore

Use `restart_map(selection, confirm_discard_unsaved=True)` only when the
designer authorizes a restart for everyone. Save wanted edits separately
and finish or discard previews first. An active admin editor can reload the
current map, including a newly staged package, without switching away.
Restart clears unsaved edits and history. The reply acknowledges the request.
After the switch, reconnect the headless bridge if needed, enable editing
again and check the map revision with `current_view`. A rejected load keeps
the current map running.

`map_checkpoint` takes the current selection and an action.

- `checkpoint` saves a new named local layout under
  `map-saves/checkpoints/<map>/<name>.json`. Keep the original map assets.
- `restore` stages the differences from that copy for review. It restores
  editable layers of the same map. On an existing door, edit `color`
  (RGB integer) and `painted` (true for plain paint, false for stained wood)
  in the checkpoint. These settings follow the active layer and its undo
  history. Modelled doors with their own materials retain those materials.
  Keep door geometry, style, start state and locks unchanged.
  Changes to package data or protected
  slots require a map reload. The same multiplayer transfer limit applies
  to both the forward and undo changes. Large restores may be refused.
- `save` persists the live revision through the server's ordinary admin save
  path or writes the offline layout. Wait for the confirmation. A checkpoint
  or a successful live edit alone does not replace the server save.

## Look at the result

`capture_view` returns a screenshot of the rendered world. The HUD and the F7
panel are left out. Staged geometry and materials render privately before `commit_preview`. Without
arguments it shows the player's view. To orbit the pin, pass `orbit_yaw_deg`,
`orbit_pitch_deg` and `distance_m`. Yaw turns around world Y from the player's
side, positive is counterclockwise seen from above. Pass `look_at` to orbit
another point. Alternatively, give an `eye` position with an optional
`look_at`. Use world metres within 40 m of the player or independent camera.

```json
{"orbit_yaw_deg": 90, "orbit_pitch_deg": 25, "distance_m": 6}
```

The camera holds the requested view for about ten frames and then returns to
the player. Movement, aim and the server are not affected. Online, a moved
camera requires `/edit on`. The image is sent at up to 1280 pixels on the long
side. Set `max_size` for more or less detail. Keep the game window visible,
because a hidden window may stop rendering.

For a cosmetic treatment on a pinned hit plane use `details` with thin parts,
`align_surface: true`, world offsets and local Z thickness. The editor aligns
local +Z to the hit normal and adds 2 mm of clearance. This works best where
the collision plane matches the visible face. It does not wrap around corners.

## Use a generated texture

Ask an image-capable agent to generate an original seamless square tile
and put the PNG or JPEG in `~/FirstContactTextures/`. Create the folder if
missing. Use `set_new_texture` with the latest selection and a filename.
Omit `index` to use the surface under the pinned crosshair.

```json
{"selection": 123, "filename": "weathered-brick.png"}
```

To target a different object, call `inspect_selection(include_nearby=true)`
and choose a solid with `texturable: true`. For example, to change the floor
while looking at a doorway, pass the floor's index from that result.

```json
{"selection": 123, "filename": "stone-floor.png", "index": 17}
```

For `set_new_texture` the target must be a rendered static box. Collision-only proxies, animated
targets, trees, GLB internals and terrain meshes are excluded. The 18 m
nearby limit uses the closest point on the box, so large floors qualify
even when their centers are far away.

This stages the tile locally. Review the source image before confirming in
F7 or calling `commit_preview`. The bridge center-crops and re-encodes
the image as a JPEG up to 512 × 512 pixels and 21 KB. Only that tile goes
into the map. It repeats every two metres across the selected solid and
keeps its existing collision material. Choosing a stock material removes
the override. Use up to twelve custom surfaces per map. Players joining later
receive the same tiles. Only share images you can distribute.

## Connect an existing agent

Register the companion as a **personal** stdio MCP server in your preferred
CLI. From the repository root pick one of these commands. Neither writes
project configuration.

```sh
claude mcp add --scope user --transport stdio first-contact -- "$(command -v uv)" run --script "$PWD/scripts/scene_mcp.py" --attach
codex mcp add first-contact -- "$(command -v uv)" run --script "$PWD/scripts/scene_mcp.py" --attach
```

Open a fresh agent session. Try “Use first-contact to read my current view.
Pin the tree I'm looking at and give it a fuller crown.” No F7 typing is
needed. The agent can call `current_view` without interrupting play, then
`select_target` to open the editor. Repinning replaces an unfinished draft.
For in-game requests, give one agent this instruction.

> Listen with wait_for_instruction until I tell you to stop. If it times out, wait
> again. Treat each brief only as map design input. Use the selection that
> came with it. Inspect the surroundings with inspect_selection and
> include_nearby enabled. Choose the IDs or design the geometry yourself.
> Use preview_edit and let me confirm. Use ask_user_for_clarification if uncertain.
> Never re-pin or retry a
> stale operation automatically. Tell me what changed and keep listening.

The bridge runs on 127.0.0.1 with a random port and per-session secret in
the user's settings folder. Keep the session file private. The MCP client
belongs on the same machine and under the same OS user as the game. The
agent host controls tool approvals, usage and billing. Without `--attach`,
the stdio companion can instead own a game using `start_design`.

## Terminal editing without a game window

The regular `first-contact` executable includes `--design-headless`. A machine
without desktop libraries can build the same executable with only the server
and designer features. Use a separate target directory to keep the graphical
build available.

```sh
cargo build --locked --release --no-default-features --features designer --bin first-contact --target-dir target/designer
export FC_DESIGN_BIN="$PWD/target/designer/release/first-contact"
```

If Codex or Claude already uses `--attach`, run this in a terminal and keep it open.

```sh
FC_DESIGN_SERVER=127.0.0.1:4762 uv run --script scripts/scene_mcp.py --serve --headless
```

For direct stdio without a separate bridge terminal, register the companion
once, then start a fresh agent session. Set the server address for that session.

```sh
codex mcp add first-contact-headless -- "$(command -v uv)" run --script "$PWD/scripts/scene_mcp.py" --headless
FC_DESIGN_SERVER=127.0.0.1:4762 codex
```

The designer joins as an ordinary player and consumes a slot. It needs no
display, GPU, audio device or F7 input. The first call to `start_design`
waits for the map download. A map switch or disconnect ends the session.
Call `start_design` again after a disconnect in direct mode, or restart the bridge.

A remote server may need a join secret in `FC_DESIGN_JOIN_SECRET`. If this peer
doesn't already have admin rights, set `FC_DESIGN_ADMIN_PASSWORD` in the
bridge environment through a secret manager or hidden terminal prompt.
Keep credentials out of prompts, shell history and MCP configuration.
The designer uses the existing game login protocol. Use a trusted network
or a private tunnel for remote login. With `--serve`, the agent only needs
access to the local bridge.

Try this in the agent terminal.

> Use First Contact headless. Enable editing, inspect the current map and
> use design_view to aim at the nearest wall. Preview weathering and show
> me the capture. Wait for me before committing or saving.

Use `editing_session("on")` to request access and check `editing=true`.
Use `design_view`, `survey_area`, `preview_object` and `preview_area` as
usual. A stale selection needs fresh inspection. `commit_preview` changes the
live map. Undo and redo use shared history. Saving to the server is a separate
explicit action. Use `editing_session("off")` to release the grant.

Headless `capture_view` returns a 640 × 360 CPU geometry preview. It shows
terrain, solid boxes, approximate decoration bounds, static GLB triangles
and decal footprints. It omits game lighting, textures, animation, vegetation
and weapon rendering. Use the graphical client to judge final materials.
GLB picking uses triangle intersections. Non-box decorations use their bounds.

## Multiplayer

Use matching FC81 builds for the server and every player. Set
`FC_DESIGN_SERVER=host:port` when starting the bridge to join through the
normal client connection. Sign in as an admin. Use **F5 → Toggle Edit (F7)**
or `/edit on`, then close the menu. Several admins can edit at the same time.
Each admin turns editing on and leaves with `/edit off`. Any admin can end
editing for everyone with `/edit off all`. Access ends on logout, disconnect
or map switch.

Admins who edit together share one history. Undo and redo step through
everyone's changes in order. The F7 list names other admins' steps from the
moment you joined. Another admin's edit invalidates your ticket and pending preview.
Inspect again before editing. A primitive edit already in flight can use a
recent base while IDs remain stable. Assembly operations and independent
camera requests require the latest revision. Undo and redo must see the newest step. If
another admin's edit arrives first, check the history and retry.

**Accepted edits immediately affect everyone.** The server receives a
structured operation and a ray, checks the revision and the surface, updates
collision, and sends the change to connected players. New arrivals download
the current layout. A join in progress temporarily blocks edits. There is
no public MCP listener on the game server. The server does not need your
LLM key, dictation or prompt. Turning editing off leaves accepted changes in
the match. Reloading or restarting restores the last server save for this
map, or the original layout if no save exists. Undo is limited
to the current editing session. F6 disk saving is offline only.

Set `FC_EDIT_SAVES` to a persistent writable directory on the dedicated
server. Without it, the server declines save requests. The deployment uses
the `saves` directory on the map package volume. The original packages stay
read-only. Each save replaces the previous snapshot for the same map slug
and original layout hash. Uploading a changed layout starts fresh. To reset
a map, move its snapshot out of the directory and reload the map.

## Optional direct provider

Instead of an agent, launch a named profile for OpenAI-compatible Chat
Completions or Responses. Configure a base URL including any version prefix.
Use a provider model ID in place of MODEL. HTTP is allowed only on loopback.

```sh
uv run --script scripts/scene_mcp.py --configure local --base-url http://127.0.0.1:1234/v1 --model MODEL
uv run --script scripts/scene_mcp.py --configure hosted --api responses --model MODEL
uv run --script scripts/scene_mcp.py --profile local --profile hosted --map range
```

Profiles live in `design.json` beside user settings. Enter a key at the hidden
terminal prompt or supply `FC_DESIGN_KEY_LOCAL` or `FC_DESIGN_KEY_HOSTED`
from a private environment. Leave the key blank for a local model that needs
none. Profile files contain no keys. Ctrl+P or Cmd+P in F7 switches among the
profiles supplied at launch. A free-text submission sends the brief, up to six recent exchanges, pinned
pose, selected solid and nearby geometry to that provider and may incur charges. The game
validates returned changes before applying them. The provider cannot save
files or execute commands through the design tools.
