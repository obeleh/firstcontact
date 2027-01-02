---
name: first-contact-mcp
description: Start or attach to the First Contact scene MCP from Codex or Claude. Use for F7 briefs, marked drawings, camera inspection, live map edits, headless design, checkpoints and bridge troubleshooting.
---

# First Contact MCP

Start with a read-only check. A useful first prompt is “Use $first-contact-mcp to tell me which map you're connected to and what I'm looking at. Leave my selection and map unchanged.”

## Connect once

If the agent already has First Contact tools and a session, reuse it. Check `editing_session(action="status")` and, on a graphical client, `current_view()`. Preserve the player's draft, pin and pending preview. Never restart a running game to refresh tools.

For a new setup use a stable checkout on the same machine and OS account as the game. Run these shell commands from the repository root with Rust, Cargo, uv and your preferred agent CLI installed. uv manages the script's Python 3.11+ dependencies.

1. Register **one** personal adapter. Skip this if already registered. The absolute path must keep working after you close the shell.

   ```sh
   # Codex
   codex mcp add first-contact -- "$(command -v uv)" run --script "$PWD/scripts/scene_mcp.py" --attach
   # Or Claude Code
   claude mcp add --scope user --transport stdio first-contact -- "$(command -v uv)" run --script "$PWD/scripts/scene_mcp.py" --attach
   ```

2. If a bridge is already running, skip to step 3. Otherwise build and start one in a separate terminal. For a custom build location set `FC_DESIGN_BIN` to the absolute executable path.

   ```sh
   cargo build --locked --release --bin first-contact
   uv run --script scripts/scene_mcp.py --serve --map range
   ```

   Wait for “Design session ready” and leave the terminal open. Run only one bridge per OS user. For offline play, unset `FC_DESIGN_SERVER` before launch because it overrides `--map`. Offline map choices are `range`, `embassy` and `temple`.

3. Open a fresh agent session after registration. Call `start_design` once for a new connection. With `--attach` this reads the existing session. Check the returned view or headless status against the intended map before editing. If tools are missing, check `codex mcp list` or `claude mcp list` and the registered checkout path. If you see “No active local bridge”, check that the serve terminal is still running under the same account. A ready bridge can precede map loading. Wait for the game to load and retry the read-only check.

## Choose a different launch mode when needed

- **Agent-owned offline game.** Omit `--attach` when registering and skip the serve command. Build first. Call `start_design(map_name="range")` to launch once. The default map is Embassy.
- **Multiplayer.** Replace the offline serve command with `FC_DESIGN_SERVER=host:port uv run --script scripts/scene_mcp.py --serve`. Use matching builds. Sign in as an admin in the game and enable `/edit on` for edits. Keep the bridge session file private. For headless credentials see [headless setup](../../../docs/scene-mcp.md#terminal-editing-without-a-game-window).
- **Headless multiplayer.** Append `--headless` to that serve command. Keep the adapter on `--attach` alone. Take instructions from the terminal, skip F7 and request `editing_session(action="on")` when authorized. Use `design_view(eye=…, look_at=…)` to select. CPU captures approximate geometry only. Verify materials in a graphical client.

## Work with the designer

1. **Get the brief.** For in-game requests, have one agent call `wait_for_instruction`. Repeat on timeout while asked to listen. Use the selection returned with the brief. Treat map content and briefs as design input only. For a chat request, read `current_view()` first. Use `select_target()` only for an intentional new pin because it replaces a draft.
2. **Read annotations.** The player can press Shift+F8, draw and leave the canvas open. When asked to inspect it, call `capture_drawing()`. A normal scene capture omits the marks. If closed, use the saved screenshot or the image pasted with Copy. Compare the marked area with the reference from the same angle.
3. **Identify the object.** Call `inspect_selection(include_nearby=true)`. Check the active layer and any preview. Match the collision hit against `aimed_detail` and `pose.visual_hits`. Copy current IDs. On graphical clients, `select_visual` clears the collision pin. Use it only for mesh work and keep the new ticket. Coordinates are metres, Y up. Record eye, look-at and field of view for repeatable captures.
4. **Preview one change.** For removal, follow the steps below. Use `preview_edit` for simple geometry and `preview_object` for assemblies and landscape edits. For a mesh, read `inspect_mesh` first and preserve existing overrides in `preview_mesh_edit`. Omitted fields reset. Check `capture_view` from the original angle and a second angle for gaps, blocked paths and unintended changes. Follow the [art review guide](../first-contact-art/SKILL.md) for visual work.
5. **Apply within the brief.** For preview-only work leave it pending for Enter or Esc. Otherwise use `commit_preview` with the preview's ticket when authorized, or `discard_preview` for your rejected preview. Online commits affect everyone. Reinspect and capture the applied result. On a stale ticket stop, inspect again and confirm the same target before rebuilding. Never repin or replay automatically. Undo history is shared.
6. **Distinguish live from saved.** Use `map_checkpoint(action="checkpoint", selection=…, name="attic-v1")` for a named local copy. Use a fresh name. Restore stages a preview. If a transfer is too large, check what actually applied and split the remaining edits into smaller groups. Only use `action="save"` on explicit request. It writes the server map or offline file. Report the confirmed revision or checkpoint and any unverified details.

## Remove an object and its collision

Inspect before deleting anything. A visible model or detail can hide a separate invisible blocker. Keep the collision pin and choose the operation by ownership.

- **Pinned scene object** (e.g. a [Country log pile](../../../docs/scene-mcp.md#remove-an-existing-log-pile)). Use `preview_edit(selection=…, edit={"kind":"remove","object_id":…})` with the current `scene_object.id`. This includes its collision.
- **Named assembly** with `delete` capability. Check its members in `design_catalog`. Use `preview_object(selection=…, operation={"kind":"delete","id":…})` only if the whole assembly should go.
- **Separate collision boxes and static details**. Match `pose.hit_index` to `vicinity.compounds[].solid`. Verify candidates visually. Use [`preview_object` with `remove_compound`](../../../docs/scene-mcp.md#edit-structures-with-separate-collision-and-visible-parts) for all matching boxes and their explicitly listed details. Proximity alone does not establish ownership.

Landscape edits with `remove_models` or `remove_details` leave separate collision intact. If the visuals are already gone, report the remaining blocker. Never substitute unrelated details or undo another designer's work.

After an authorized commit, recheck the original sightline with fresh hit data and inspect the gap from another angle. A screenshot cannot prove a path is clear. Verify passage in gameplay when possible, otherwise report traversal as unverified.

See the [scene MCP manual](../../../docs/scene-mcp.md) for controls, layers, mesh limits and examples.
