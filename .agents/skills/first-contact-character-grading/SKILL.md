---
name: first-contact-character-grading
description: Grade First Contact soldier animation and character art from recorded gameplay. Use to capture a judge set, run the blind and named judge passes, review a change for plausibility before it merges, and turn the scores into the next round of work.
---

# First Contact character grading

We grade soldiers from recorded gameplay footage only. A grade is a claim about what a player sees. Test results, plan notes and commit messages cannot earn credit. The unbroken action sequence is the main recording.

Each round has five steps:

1. capture the judge set from one clean commit with one command;
2. run the blind and named passes with one command;
3. check the top findings by eye and reconcile them with the previous round;
4. add the round to the score table;
5. turn the result into work.

Every change also gets a plausibility review before it merges.

## The standard

- **10** holds up to close inspection in a shipped AAA tactical shooter. For locomotion, the 10 is the UE5 Game Animation Sample Project (GASP). Keep its footage local in `tmp/gasp-ref/` and never commit it.
- **8.5**: a player sees no defect at game distance. Give a one-line gap for every category below 8.5.
- **Military style.** Soldiers look robust, strong and purposeful, sometimes fierce:
  - the chest is upright and open, and the head is over the shoulders;
  - footfalls are deliberate;
  - the tactical walk is at low ready, the knees are soft and the centre of mass is lower;
  - turns and braking are decisive.

  Score military posture separately from movement quality. Style never overrides plausibility.
- **Categories.** The categories and the six sequence axes are in [the rubric](../../../scripts/animation-audit/rubric.md), and the named prompt is in [the named prompt template](../../../scripts/animation-audit/judge.md).
  - The categories are continuity, face, locomotion, aim, actions, reactions, secondary and fairness, plus military posture and sequence.
  - The sequence axes are contact, weight, responsiveness, military posture, expression and continuity.
- **How to score.** The lowest visible view controls each score. A better view cannot cancel a defect in another view. Use `null` for anything you cannot see, and list it under `unseen` with no credit and no penalty.

## Plausibility is a hard gate

Human anatomy comes before any number. A pose that a body cannot make is a defect even when a test passes and the judge score goes up. Never ask for a held or exaggerated pose to satisfy a score.

- **Joint ranges:**
  - knee flexion 0–140° and elbow 0–145°;
  - wrist flexion within ±70°;
  - total spine twist within ±45°;
  - joint speed around 400°/s or less, except at impact.
- **Walk at 1.3–1.5 m/s:**
  - pelvic roll about ±3–4°;
  - lateral travel ±2–2.5 cm;
  - bob 4–5 cm peak to peak.

  Do not apply these walk limits to a run or a fall.
- **A blocker is:**
  - an impossible joint, a reversed elbow or knee, or a flipped ankle;
  - a limb, rifle, cloth or kit through the body or the ground;
  - a foot that floats or slides in a planted phase;
  - a held limb in a fall;
  - a motion clearly exaggerated compared with a real person.
- **Gate result:** `fail` on any visible breach. `unseen` when a required check is hidden and nothing failed. Otherwise `pass`. There is no sign-off with `fail` or `unseen`.

A pose change that the joint-limit tests reject does not merge, whatever it does to the score. Accepted limits that are tracked in GitHub issues are not blockers unless the change makes them worse.

## Capture a judge set

- Use a clean checkout of the candidate commit in a muted worktree: `volume = 0` in that worktree's `settings.cfg`. The command refuses uncommitted changes to tracked files.
- Keep the GASP footage in `tmp/gasp-ref/` (gasp.mp4, pivot.png, coat.png, traverse.png) or pass `--refs`. Never commit it.
- Each game process runs under the shared GPU slot helper: `FC_GPU_SLOT`, or `tmp/scripts/gpu-slot.sh` in the checkout. GPU captures can run in parallel. A global lock is only necessary for performance timing, and a character round has no performance timing.

One command captures the whole set:

```bash
bash scripts/animation-audit/judge-set.sh tmp/judgeNN \
  --baseline <previous round's commit> \
  --previous tmp/judgeMM/out.json \
  --changes tmp/judgeNN-changes.md
```

- `--baseline` adds an A/B against that commit in `ab/`: the start-turn-stop, the three deaths, the aim raise and the faces, at the same inputs and cameras. If the maps differ, the baseline renders on the candidate's map data and the manifest records it.
- `--previous` copies the previous answer to `previous-out.json` and lists its defects for reconciliation.
- `--changes` is a Markdown list of the changes since the previous round, as things to verify.
- The accepted limits come from [accepted-limits.txt](../../../scripts/animation-audit/accepted-limits.txt), one `#<issue> <text>` per line. Use `--limits FILE` or `--limit '#N text'` to change them. Before a round, check that each issue is still open (`gh issue view N`) and remove the closed ones.
- `--new-evidence GROUP` (for example `supplement`) asks the judge to score that group as separate rows. See the score table below.
- `--prompt-only` rewrites `prompt.md` of a finished set with new prompt inputs, without a new capture.

The command builds the checkout once with `FC_ANIMATION_TRACE=1` and records:

- the still sheets and the motion sheets, each with a full-rate movie in `motion/`;
- the nine unbroken takes in `sequence/`: rifleman, veteran and ghillie, each from a fixed gameplay observer and from side and close cameras that follow the soldier. Each take has `take.mp4`, `events.jpg`, `measurements.json` and `trace.jsonl`;
- the twelve remote weapon action takes in `actions/`;
- the supplementary takes in `supplement/`: the stairs, crouched, prone, reload and running deaths; the prone return, pivot and stress takes; the ghillie crawl, walk and run; the launcher, M18, SOPMOD and prone reloads; speech at 1 m and 5 m, a mixed line and the binocular cycle;
- the GASP side-by-sides (`gasp-walk`, `gasp-start`, `gasp-stop`, `gasp-turn`, `gasp-pivot`);
- the label-blind packet in `blind/`, with its key beside the set in `tmp/judgeNN-blind-key.json`, never inside it;
- `prompt.md`, the named prompt. It is [judge.md](../../../scripts/animation-audit/judge.md) filled with the commit, the previous score and defects, the changes, the accepted limits, the rubric and an inventory of every image in the set.

The command fails if any image is missing, blank or not in the inventory. Use `--only GROUP` to capture part of the set for a check; a partial set cannot be judged. Use `--actions-only` for just the action takes. To record single takes, use `scripts/animation-audit/sequence.sh OUT --actor … --view …`.

## Run the judge

The judge is an independent model session. It works read-only and offline, with no web search. It never edits files.

```bash
uv run -q scripts/animation-audit/judge.py tmp/judgeNN [--model <judge model>]
```

- The runner starts the blind pass (working directory `blind/`, prompt `blind/prompt.md`) and the named pass (working directory the set, prompt `prompt.md`) at the same time. The named pass cannot see the blind key or the blind answer: they are beside the set.
- It always passes `-c model_reasoning_effort=high`, so rounds stay comparable. It records the model, the effort, the commit and the prompt digest in `judge.json`, and fails if the judge ran at another effort.
- It then runs `scripts/animation-audit/results.py tmp/judgeNN`. That script takes the last JSON object from each answer, writes `out.json` and `tmp/judgeNN-blind.json` (the blind pass mapped back to FC and GASP with the key), and prints the score table row and the mean and minimum for each blind dimension. You can run it again by itself.
- The blind scores are never revised.

The named answer is JSON only:

- all category scores, with `overall` separate and `gaps` keyed by category;
- per-take sequence scores and the lowest visible result;
- the plausibility gate;
- the fixed old defects by ID;
- numbered defects, worst first, in the format `#N | file and tile or seconds | part, anatomical side, view | fault with estimated size, angle or timing → plausible correction range | prior ID or new`;
- no accepted limits, unless the build makes one visibly worse than in the previous round. Then it is a defect with the issue number;
- exactly three improvements chosen for impact per effort, each with a numeric direction and the check the next capture must show;
- five ordered next priorities.

## Check by eye before you accept a round

The judge's numbers are a claim, not a result. Before a round counts:

1. Open the sheets behind the three worst defects and behind every category that moved more than one point from the previous round.
2. Confirm by eye that the frames show what the judge says. Check plausibility first (the gate above), then the number.
3. Reconcile each defect from the previous round against comparable visible evidence. An old defect is fixed only when the footage shows it.
4. If the sheets do not support a claim, record that in the plan and do not count the score.

A round counts only when its scores are in and checked. Do not start the next round's work as though the round had succeeded.

## Score table

Keep one table across rounds, with one row per round. `results.py` prints the row:

| Round | Commit | Model | Effort | Evidence | Overall | Continuity | Face | Locomotion | Aim | Actions | Reactions | Secondary | Fairness | Military posture | Sequence |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|

- Evidence lists the groups in the set (for example `sheets, sequence, actions, supplement, gasp, ab, blind`). Compare overall scores only between rows with the same model, effort and evidence.
- A new evidence type gets its own rows for one round (`--new-evidence`), beside the normal row. It counts in the overall from the next round on.
- Keep the blind FC and GASP means and minimums beside the table.

## Plausibility review before a merge

Before a lane's change is stacked, give it to a separate read-only reviewer. Use the sheets that cover what the change touched:

- describe the change in a few lines;
- list every sheet and say that each sheet is a grid of frames in time order;
- give the joint and gait ranges above.

The reviewer judges only what the frames show. It does not rate the overall look, and it reports frames it could not make out as `unclear`. It returns:

```json
{"verdict": "accept" | "fix-first", "defects": [{"image": "...", "frame_s": 0.0, "body_part": "...", "what": "...", "why_implausible": "...", "severity": "blocker|minor"}], "unclear": ["..."]}
```

Use `fix-first` only for a blocker. Record minors in the plan. If the reviewer finds a blocker, fix it and review again before the change merges.

## Turn scores into work

- Every judge defect becomes a plan row with its ID, the file and time, and the correction range. Every user observation from footage also becomes a row, before any work on it starts.
- Pick the lowest category first. The weakest visible view controls the round.
- Judge visible quality from captures. Do not write unit tests that only assert a visible state, such as a one-handed binocular carry. Tests guard contracts, joint limits and hit volumes.
- Quality comes before performance. Run benchmarks after the character work, not between rounds.
- When work is deferred, open a GitHub issue for it and add it to `scripts/animation-audit/accepted-limits.txt`, so the judge and reviewers see it as an accepted limit.

## Clean up

- After a round, delete the numbered raw frames and the build output.
- Keep the review sheets, movies, prompts and judge responses.
- Never run an age-based `*.png` sweep: it deletes review history.
