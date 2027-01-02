# First Contact

Read AGENTS.md before changing the project. During an issue loop, follow the [claim limit and finished PR rules](docs/issue-loop.md#keep-working-during-builds-tests-ci-and-review).

## New features

When the user requests a new feature, implement it on a branch, run the relevant checks and open a pull request by default. Include the PR link, check results and any remaining verification gaps in the handoff. Respect explicit requests to keep work local or stop at a proposal. Opening a PR does not authorize a merge or deployment.

## Visual quality

First Contact aims for high-quality, grounded realism. For new maps and models and changes to existing ones, follow the [visual quality requirements](AGENTS.md#visual-quality) and the [art review guide](.agents/skills/first-contact-art/SKILL.md). Review actual gameplay footage and iterate until every required view scores at least 8/10.

Use three-dimensional shrubs with branches and leaves that hold their shape from every angle. Flat panels, crossed textures and billboards are not allowed for bushes, including in generated maps and distant levels of detail. Reuse the bundled privet meshes where they fit. Check the silhouette from the side and while walking past.

## Instancing repeated scenery

Prefer instancing for repeated trees, shrubs, rocks and props. Reuse the same mesh and material handles for each model and level of detail so Bevy can batch compatible draws. Vary position, rotation and scale per placement. Use a small set of shared variants when the silhouettes need more variety.

Keep those references intact when generating or exporting maps. For example, place the same fir model many times and keep each tree independently cullable. Check a dense view in the running game to confirm that repeated meshes batch together. Compare frame times and shadows while moving and aiming through a scope.

## New surface textures

Every tiled surface texture needs a parallax decision in `src/parallax.rs`. The test `every_relief_surface_on_the_bundled_maps_gets_its_depth_map` in `src/scene.rs` fails until it has one.

- Add a depth map to `RELIEF` when its relief would move at least two texels at a grazing view: depth in metres ÷ world period in metres × texture width ≥ 2. Joints, seams, gaps between stones and loose ballast usually qualify.
- For Poly Haven textures, convert the 1K displacement map of the same set to `assets/<name>-depth.png`: 8-bit greyscale, inverted so that white is deepest, stretched to the full range (`ffmpeg -i disp.png -vf "format=gray16le,negate,normalize=smoothing=0:independence=0,format=gray" -pix_fmt gray out.png`). Check the diffuse is byte-identical to the Poly Haven file so the two align. A generated texture writes its depth map from the same script and the same random draws.
- Keep the depth at 2 cm or less: silhouettes stay flat, so deeper relief shows at edges.
- Add the texture to `FLAT` with a reason when it is smooth, polished, fine grit over a long repeat, or already carries its relief in a normal map. Add cut-outs, decals, sky and water to the test's decor list.
- Credit every depth map in `assets/CREDITS.md`.
- Spawners must hand textured materials to `parallax::register` with the texture's world period, and the mesh needs UVs and tangents (`Mesh::generate_tangents`). Without tangents Bevy draws neither normal nor depth maps.
- Compare matched screenshots with `FC_PARALLAX=0` and without, up close and at a grazing angle.

## Paths that work on Windows, macOS and Linux

The game ships for Windows, macOS and Linux. Every path in code, scripts, tests, tools and documentation must work on each of them.

- Never commit an absolute or user-specific path such as `/Users/<name>/...`, `C:\Users\...` or `~/...`. Resolve paths from the repository, the running executable or the script instead. In Rust, use `game_root()` and the per-platform config folder in `src/settings.rs`, or `std::env::current_exe()`. In Python, use `Path(__file__).resolve().parent`.
- Build paths with `Path::join` or `pathlib`, never by concatenating strings with `/` or `\`. Store paths in data files such as maps, manifests and JSON with `/` separators, and join them into a native path only when you open the file.
- Match the case of every file name exactly. The default macOS and Windows file systems ignore case, but Linux does not, so a wrong case works locally and fails on Linux.
- Keep file names portable: no `< > : " | ? *` or `\`, no trailing dot or space, and no reserved Windows names such as `CON`, `NUL` or `COM1`.
- Give a command for each platform in documentation, or use one that runs on all three, such as a Python script.

## Copies of the macOS launcher

On macOS, `firstcontact://` join links open a copy of `First Contact.app` that Launch Services chooses. Every copy has the same bundle version, so any registered copy can take the links and start an old build: an update backup, a release staging folder, a CI temp folder, or a test install.

- Never leave a copy of `First Contact.app` registered outside the install you want to play. Remove it, or unregister it with `lsregister -u <app>` and rename it to `First Contact.app.disabled`. `lsregister` is at `/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister`.
- After you install or update a Mac client, make sure that links open the installed copy:

  ```sh
  osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSWorkspace.sharedWorkspace.URLForApplicationToOpenURL($.NSURL.URLWithString("firstcontact://x")).path.js'
  ```

## Required commit workflow

Use Conventional Commits. Install once per clone and repeat after hook changes with `python3 scripts/fc_version.py install` (Python 3.9+). Stage your changes and use `git fc-commit "fix(net): preserve queued movement"`. Never skip the hooks.

Leave the first-contact package version in Cargo.toml and Cargo.lock unchanged, including on merge commits. Dependency changes are allowed. For branches started under the old rules, refresh from main and retain main's package version in both files without dropping dependency changes. Reinstall the hooks from the updated checkout.

Use a lowercase type, optional scope, optional breaking marker, a colon and space, then a summary. Separate a body or footer with a blank line. Use a second `-m` for the body when using `git fc-commit -m "..." -m "..."`.

- A breaking marker such as `feat(api)!: change the protocol` or a `BREAKING CHANGE:` footer increments major.
- `feat` increments minor.
- All other types including `fix`, `docs`, `test`, `refactor`, `ci` and `chore` increment patch.

## Release versions

Release CI computes one bump per first-parent commit on main, starting from the package version just before scripts/release_version.py entered main. Each merge uses the strongest change among the commits it introduces. Repeated builds of the same SHA agree regardless of completion order. Commits that skip publication can leave gaps in published versions.

Use `python3 scripts/release_version.py` on a full main checkout to print its version. Only disposable build checkouts use `--stamp` before compiling. Plain local builds report the checked-in baseline. Never commit stamped files. GitHub Releases retain the preview-SHA links used by the lobby and add a vX.Y.Z tag on the same commit.
