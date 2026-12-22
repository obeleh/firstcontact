# First Contact

Read AGENTS.md and plan.md before changing the project.

## Required commit workflow

Every commit must use Conventional Commits and bump the first-contact package version in both Cargo.toml and Cargo.lock. This includes docs, chores and merges. Never skip the hooks.

Install once per clone and repeat after hook changes with `python3 scripts/fc_version.py install`. This installs local Git aliases and hooks for all linked worktrees. Requires Python 3.9 or later.

1. Stage the intended changes with `git add`. Finish staging any Cargo edits first.
2. Run `git fc-commit "fix(net): preserve queued movement"`. The command calculates the next version, stages both Cargo files and commits your staged changes.
3. For a separate review step use `git fc-bump "fix(net): preserve queued movement"`, inspect `git diff --cached`, then use `git commit -m "fix(net): preserve queued movement"`.

Use a lowercase type, optional scope, optional breaking marker, a colon and space, then a summary. Separate a body or footer with a blank line. Use a second `-m` for the body when using `git fc-commit -m "..." -m "..."`.

- A breaking marker such as `feat(api)!: change the protocol` or a `BREAKING CHANGE:` footer increments major.
- `feat` increments minor.
- All other types including `fix`, `docs`, `test`, `refactor`, `ci` and `chore` increment patch.

The pre-commit hook checks the staged versions against HEAD. The commit-msg hook validates the message and exact bump. For a merge use `git merge --no-ff --no-commit <branch>`, resolve conflicts and run `git fc-commit "chore(merge): integrate the branch"`. The higher parent version is the baseline. Retrying the helper recalculates from the parents, avoiding double bumps. Existing SHA-based preview releases remain unchanged.
