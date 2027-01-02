---
name: first-contact-character-grading
description: Grade First Contact soldier animation and character art from recorded gameplay. Use to capture a judge set, run the blind and named judge passes, review a change for plausibility before it merges, and turn the scores into the next round of work.
---

# First Contact character grading

We grade soldiers from recorded gameplay footage only. A grade is a claim about what a player sees. Test results, plan notes and commit messages cannot earn credit. The unbroken action sequence is the main recording.

Each round has five steps:

1. capture a judge set from one clean commit;
2. run a blind pass;
3. run a named pass;
4. reconcile the findings with the previous round;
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

- Use a clean checkout of the candidate commit in a muted worktree: `volume = 0` in that worktree's `settings.cfg`.
- Write every output to a new folder under ignored `tmp/`. Record the commit. The judge confirms it against `manifest.json`.

```bash
bash scripts/animation-audit/judge-set.sh tmp/judgeNN
```

`judge-set.sh` builds the checkout once with `FC_ANIMATION_TRACE=1`, then records these items:

- the still sheets and the motion sheets, each with a full-rate movie in `motion/`;
- the nine unbroken takes in `sequence/`. They are rifleman, veteran and ghillie, each seen from three cameras: a fixed gameplay observer, and side and close cameras that follow the soldier. Each take has `take.mp4`, `events.jpg`, `measurements.json` and `trace.jsonl`;
- the twelve remote weapon action takes in `actions/`;
- the GASP side-by-sides;
- the label-blind packet in `blind/`;
- `prompt.md`, which is `judge.md` with the rubric and the paths filled in.

Use `--actions-only` for just the action takes. To compare with an older build at the same inputs and cameras, use `scripts/animation-audit/compare.py BASELINE CANDIDATE OUT`; it builds both commits through `build.sh`. To record single takes, use `scripts/animation-audit/sequence.sh OUT --actor … --view …`.

GPU captures can run in parallel. A global lock is only necessary for performance timing, and a character round has no performance timing.

## Run the judge

The judge is an independent model session. It works read-only and offline, with no web search. It never edits files.

1. **Blind pass first.** Run `blind/prompt.md` in its own session and save the response sealed. The named pass must not see the blind key, and the blind scores are never revised.
2. **Named pass.** Before the run, add these items to `prompt.md`:
   - the commit;
   - the previous overall score;
   - a short list of the changes since the last round, as things to verify;
   - the path to the previous round's `out.json`.

   Then run it:

   ```bash
   codex exec -s read-only -m <judge model> "$(cat tmp/judgeNN/prompt.md)" < /dev/null > tmp/judgeNN/out.txt 2>&1
   ```

3. **Required response.** The judge returns JSON only:
   - all category scores, with `overall` separate and `gaps` keyed by category;
   - per-take sequence scores and the lowest visible result;
   - the plausibility gate;
   - the fixed old defects by ID;
   - numbered defects, worst first, in the format `#N | file and tile or seconds | part, anatomical side, view | fault with estimated size, angle or timing → plausible correction range | prior ID or new`;
   - exactly three improvements chosen for impact per effort, each with a numeric direction and the check the next capture must show;
   - five ordered next priorities.
4. **Reconcile.** Check each defect from the previous round against comparable visible evidence. An old defect is fixed only when the footage shows it.

Keep the score table across rounds. A round counts only when its scores are in. Do not start the next round's work as though the round had succeeded.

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
- When work is deferred, open a GitHub issue for it and give it to reviewers as an accepted limit.

## Clean up

- After a round, delete the numbered raw frames and the build output.
- Keep the review sheets, movies, prompts and judge responses.
- Never run an age-based `*.png` sweep: it deletes review history.
