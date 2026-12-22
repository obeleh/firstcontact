# First Contact development rules

Read plan.md before changing the project. Start with the first unblocked task. State its ID, the player-visible outcome and how to verify it. Keep one task in progress per owner. The planning owner updates the task table and records decisions.

- Protect the intended pace, freedom of approach, grounded visuals and one-life co-op loop. Flag changes to these goals for Sjuul. Keep new ideas in the backlog until selected.
- Keep main buildable. Make small local commits. Do not push, add remotes, publish assets or buy packs without permission. Treat references/ as read-only. Check licensing before importing code or art.
- Use the selected engine versions and existing systems. Keep server authority and shared simulation intact. Avoid introducing a framework for a single feature.
- Verify through the normal player or server entry point. Run relevant existing checks and add focused regression coverage for failures that can recur. For multiplayer changes observe both clients and server. For art changes compare the three views in plan.md and check motion.
- Use TODO, IN PROGRESS, BLOCKED and DONE. Record the actual command, outcome and remaining gaps. A compile alone cannot establish gameplay or visual quality. When blocked, record the failing step and what would unblock it.
- End each task with a local diff review, a scoped commit and a short handoff. Preserve other people's work. Keep generated output, restricted source files and reference clones out of commits.
