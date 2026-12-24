# First Contact development rules

Read plan.md before changing the project. Start with the first unblocked task. State its ID, the player-visible outcome and how to verify it. Keep one task in progress per owner except during the [issue loop](docs/issue-loop.md), where a second independent issue may be claimed while the first waits for checks or review. The planning owner updates the task table and records decisions.

- Prioritize local movement, shooting accuracy, repeatable range checks and grounded visuals. Networking follows the local range. Defer missions, co-op objectives and enemy AI. Flag changes to these goals for Sjuul. Keep new ideas in the backlog until selected.
- Keep main buildable. Make small local commits. Do not push, add remotes, publish assets or buy packs without permission. Treat references/ as read-only. First Contact is noncommercial. Consider noncommercial assets and record the terms for use, modification, attribution and redistribution before importing code or art.
- Use the selected engine versions and existing systems. Keep shot resolution in the simulation. Stage 1 must run offline without server or networking dependencies. Avoid introducing a framework for a single feature.
- Verify through the normal game entry point. Run relevant existing checks and add focused regression coverage for failures that can recur. Repeat the relevant range checks after changes. In stage 2 observe both clients and server. For art changes compare the three views in plan.md and check motion.
- Use TODO, IN PROGRESS, BLOCKED and DONE. Record the actual command, outcome and remaining gaps. A compile alone cannot establish gameplay or visual quality. When blocked, record the failing step and what would unblock it.
- End each task with a local diff review, a scoped commit and a short handoff. Preserve other people's work. Keep generated output, restricted source files and reference clones out of commits.
- Close each GitHub issue you implement once its requirements are met. Include the commit and verification result, then confirm the issue is closed. Leave partial work open and report remaining work or permission blockers.
- When asked to work through the GitHub issues one by one, follow [the issue loop guide](docs/issue-loop.md). It covers claiming issues alongside other sessions, verifying changes, landing them on main and closing the issues.

## Commits

Conventional Commits are required. Leave the game package version unchanged. Release CI assigns versions after merge. Follow [the local commit workflow](CLAUDE.md) and use `git fc-commit` after staging.
