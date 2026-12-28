# First Contact

Read AGENTS.md and plan.md before changing the project.

## Visual quality

First Contact aims for high-quality, grounded realism. For new maps and models and changes to existing ones, follow the [visual quality requirements](AGENTS.md#visual-quality) and the [art review guide](.agents/skills/first-contact-art/SKILL.md). Review actual gameplay footage and iterate until every required view scores at least 8/10.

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
