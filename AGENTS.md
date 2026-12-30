# First Contact development rules

Read the relevant GitHub issue before implementing it. Start with the first unblocked task. State its ID, the player-visible outcome and how to verify it. Keep one task in progress per owner except during the [issue loop](docs/issue-loop.md), where an agent may have up to three active issues. Issues with finished PRs awaiting only approval or merge do not count toward that limit. Record progress and decisions on the relevant GitHub issue.

- Prioritize local movement, shooting accuracy, repeatable range checks and grounded visuals. Networking follows the local range. Defer missions, co-op objectives and enemy AI. Flag changes to these goals for Sjuul. Keep new ideas in the backlog until selected.
- Keep main buildable. Make small local commits. Do not push, add remotes, publish assets or buy packs without permission. Treat references/ as read-only. First Contact is noncommercial. Consider noncommercial assets and record the terms for use, modification, attribution and redistribution before importing code or art.
- Use the selected engine versions and existing systems. Keep shot resolution in the simulation. Stage 1 must run offline without server or networking dependencies. Avoid introducing a framework for a single feature.
- Verify through the normal game entry point. Run relevant existing checks and add focused regression coverage for failures that can recur. Repeat the relevant range checks after changes. In stage 2 observe both clients and server. For art changes follow the visual quality requirements below and check motion.
- Use TODO, IN PROGRESS, BLOCKED and DONE. Record the actual command, outcome and remaining gaps. A compile alone cannot establish gameplay or visual quality. When blocked, record the failing step and what would unblock it.
- End each task with a local diff review, a scoped commit and a short handoff. Preserve other people's work. Keep generated output, restricted source files and reference clones out of commits.
- Close each GitHub issue you implement once its requirements are met. Include the commit and verification result, then confirm the issue is closed. Leave partial work open and report remaining work or permission blockers.
- When asked to work through the GitHub issues one by one, follow [the issue loop guide](docs/issue-loop.md). It covers claiming issues alongside other sessions, verifying changes, landing them on main and closing the issues.

## Visual quality

Aim for high-quality, grounded realism in every new or updated map, building, prop, weapon and character. Simple geometry is useful for blocking out scale and testing collision. Replace visible placeholders before calling the art finished.

1. Follow the [art review guide](.agents/skills/first-contact-art/SKILL.md). Start with the approved concept or generate a target before changing the art. Preserve the map layout and the subject’s identity unless the brief calls for a redesign.
2. On maps, check scale, material transitions, lighting and how objects meet the ground. On models, check silhouettes, joints, grip and surface detail at gameplay distances. Keep sightlines, collision and frame times playable.
3. Compare matched in-game views against the target at normal playing distance, up close and from a difficult angle. Check motion. Fix the largest visible gap and render again until **every view scores at least 8/10** using the guide. Respect higher targets in the brief.
4. Include the target, before and after captures, scores and remaining gaps in the PR. If you cannot run the visual review, mark it pending and say what blocked it.

## Commits

Conventional Commits are required. Leave the game package version unchanged. Release CI assigns versions after merge. Follow [the local commit workflow](CLAUDE.md) and use `git fc-commit` after staging.
