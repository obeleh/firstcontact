# Working through the issue backlog

This guide is for an agent asked to "solve the GitHub issues one by one". The agent owns each pull request through merge and issue closure. Run the loop only when the maintainer has asked for it. That request is the authorization under [AGENTS.md](../AGENTS.md) to push the issue branch and merge its pull request.

## Keep working during builds, tests, CI and review

**Keep at most three active issues per agent.** Count by session claim token because agents may share a GitHub login. Work on one issue at a time until only an unattended step remains.

- Count issues in development and those waiting for builds, tests, visual verification or CI.
- Exclude an issue once its PR is ready for merge except for approval or the merge itself. All applicable checks must have passed and no changes, conflicts or feedback may be outstanding. Keep monitoring the PR through merge and issue closure. The one-hour inactivity rule still applies.
- If a finished PR needs work again, count its issue again and prioritize it. If that brings the total to three or more, claim nothing new until the count drops below three.

1. Run long local builds, test suites and scripted game checks in the background. Keep the task ID, exit status and log in the issue worktree’s `tmp/`. Arrange a completion notification when available. Leave the tested files unchanged until the job finishes.
2. When only a local check, CI or review is pending, record what passed and what remains on the issue. Link the PR if one exists. Keep the claim, branch and worktree. The one-hour inactivity rule still applies.
3. Immediately claim the next independent issue from fresh `origin/main` if you have a free slot. Use its own worktree and Cargo target directory. If another build would compete for resources or skew a benchmark, use the time for investigation or code review instead. Leave dependent work until the prerequisite merges.
4. On completion, at each iteration boundary and before ending the session, revisit pending jobs and open PRs. Verify ownership before resuming. Reclaim expired issues only if still available. Inspect results, fix failures, address feedback and merge ready PRs first. A background launch alone never counts as a pass.
5. If all three slots are occupied, finish existing work before claiming more. If nothing actionable remains, wait for a running local job to finish or report pending PRs and their blockers. Avoid repeated polling. Never abandon a running job or release a claim just to free a slot.

## Return inactive issues to To Do

At the start of every iteration and before ending a session, check all open issues labelled `in progress`. **After one hour without progress, return the issue to To Do.** In this repository that means the issue stays open, with the claim released, the claiming agent unassigned and the `in progress` label removed.

1. Start the clock at the claim. Use the latest substantive update since then, including a code change in a local or Coder worktree, a commit, a PR update, a review or a progress report describing work completed. Record local progress on the issue so other machines can see it. An idle branch, an open PR, label changes and repeated status pings do not extend the claim.
2. At 60 minutes or more, recheck the issue, linked PR and available worktrees immediately before releasing. If the work has merged, verify completion and close the issue instead. If progress resumed or the claim changed, leave it alone.
3. Use the release steps below with the original claim token and the actual claimant's login in place of `@me`. Record the last progress time, branch, PR and remaining work. Preserve other assignees, labels, branches, worktrees and open PRs. Verify the issue is back in To Do.
4. A new claimant should continue the existing work and PR where possible. Never discard uncommitted changes or create a duplicate PR.

## Claiming an issue

Several sessions may work the backlog at once. Claim every issue on GitHub before you write code, so any session can see from the issue list alone that it is taken.

A claim has two parts. The assignee and the `in progress` label mark the issue as taken. A `CLAIM` comment says which session took it. Sessions may share one GitHub account, in which case the assignee cannot tell them apart. When two sessions claim at once, **the oldest open `CLAIM` comment wins.**

- Make a claim token for your session once, for example `claim-$(date +%s)-$RANDOM`. Use it in every claim and release comment.
- Find unclaimed issues with `gh issue list -R obeleh/firstcontact --search "no:assignee -label:\"in progress\"" --limit 100`.
- Before you claim an issue, also check `git worktree list` and `git log origin/main --oneline -30`. Check any matching worktree, branch or commit for existing work. Skip active claims and completed work. Follow the handoff for released claims.
- Claim it:

  ```sh
  gh issue edit N -R obeleh/firstcontact --add-assignee @me --add-label "in progress"
  gh issue comment N -R obeleh/firstcontact -b "CLAIM <token>: <approach>"
  ```

  State any rules you are deciding in the comment, such as win conditions or limits, so the issue records them.
- Wait a few seconds, then read the comments again with `gh issue view N -R obeleh/firstcontact --comments`. If another token has an older `CLAIM` comment with no matching `RELEASE`, you lost the race. Post `RELEASE <token>: lost the claim race`, leave the assignee and label alone, and pick another issue. Do not write code until this check passes.
- If you stop working on an issue without landing it, release it:

  ```sh
  gh issue comment N -R obeleh/firstcontact -b "RELEASE <token>: <reason and where the work stands>"
  gh issue edit N -R obeleh/firstcontact --remove-assignee @me --remove-label "in progress"
  ```

- Run `git fetch` and `git log HEAD..origin/main --oneline` again before you push. If another session has landed the same issue, stop. Do not merge your version over theirs. Report the overlap, and offer any missing pieces as a follow-up.

## Choosing an issue

- Take issues whose requirements can be met in code and verified locally.
- Skip design questions, issues that need new art, models, sounds or paid packs (asset work needs the maintainer's permission), and issues that are already claimed.
- When issues depend on each other, do the groundwork issue first.

## Setting up a worktree

Work in a separate worktree for each issue, branched from fresh `main`, so other sessions' checkouts stay untouched.

```sh
git fetch origin
git worktree add ../firstcontact-<topic>-<issue> -b feat/<topic>-<issue> origin/main
cd ../firstcontact-<topic>-<issue>
python3 scripts/fc_version.py install
```

- Put logs, screenshots, patches and throwaway scripts in this worktree's `tmp/`, never in the shared `/tmp`. `tmp/` is ignored by Git.
- Use a private Cargo target directory, `CARGO_TARGET_DIR=$PWD/tmp/target`, so parallel sessions do not block each other on the build lock.

## Implementing

- Read the code you are changing first. Follow the patterns in `src/net.rs` for server state, chat commands (`/bot`, `/team`, `/match`) and replies.
- The server is authoritative and the client predicts with the shared simulation. Keep gameplay rules on the server and send the client what it needs to display them.
- Any change to a type sent over the wire changes the postcard encoding. This includes a new `Reply` variant, a new field, or a new enum variant inside a sent struct. Bump `VERSION` in `src/transport.rs` and the protocol-tag test in `src/net.rs` in the same commit. Renaming a variant does not change the encoding.
- Keep the headless server build working. Code and tests that use `Client` or Bevy rendering need `#[cfg(feature = "client")]`.
- Add focused tests for the rules you introduce: a unit test of the state machine and, where it matters, a loopback server test with a real `Client`. Chat allows one message a second, so space out scripted commands in tests.

## Verifying

Run all three checks before every push. The first runs the game's tests and those of the `fc-sim` and `fc-server` crates with the client features on:

```sh
CARGO_TARGET_DIR=$PWD/tmp/target cargo test
cargo test --no-default-features
cargo build --release --no-default-features
```

If a test fails only when the machine is busy, rerun the suite before you treat it as broken, and say in your report that it flaked.

A compile and passing tests do not prove a player-visible change. Start the game through its normal entry point and look at the result:

- Start every test client in the background. The maintainer may be playing or working while you test, and a game window that comes to the front takes their keyboard and mouse. On macOS, `scripts/background-app.sh tmp/target/debug/first-contact` wraps the binary in a background-only app. The wrapper alone can still show a window over another game. Run the path it prints instead of the binary, and run it again after every build. A headless `--server` does not open a window and needs no wrapper.
- For scripted offline and practice shots, set `FC_SHOT_1440P=1 FC_SHOT_OFFSCREEN=1` alongside `FC_SHOT` and `FC_SHOT_DIR` to render without showing or focusing a window. Keep using the wrapper on macOS. If the maintainer is playing, defer visible clients and performance runs until their game exits.
- `"$(scripts/background-app.sh tmp/target/debug/first-contact)" --map embassy --bots 2,3 --mode team` runs a local practice match with bots.
- Capture the window with `screencapture -x -o -l <window-id> tmp/shot.png`. This works while the window is behind other windows. Find the window ID by process ID, for example `osascript -l JavaScript -e "ObjC.import('CoreGraphics'); ObjC.deepUnwrap(ObjC.castRefToObject(\$.CGWindowListCopyWindowInfo(\$.kCGWindowListOptionAll, 0))).find(w => w.kCGWindowOwnerPID == $PID && w.kCGWindowLayer == 0).kCGWindowNumber"`. Allow about half a minute for a debug build to load the map before you capture it.
- Never capture the whole screen. It records the maintainer's other windows.
- To show a state on demand, add a temporary environment-variable hack. First save your real work with `git diff > tmp/real.patch`. Afterwards revert with `git checkout -- .` and restore with `git apply tmp/real.patch`. Never commit the hack. Before running `git checkout -- .`, remove any intent-to-add (`git add -N`) files from the index: checkout replaces their contents with an empty blob.
- Stop only the game process you started. Another session's game may be running, so never use a broad `pkill`.
- If plain `main` misbehaves, for example the client crashes at startup, confirm that on `main` without your changes. Fix it first as a separate `fix:` commit.

## Formatting

The whole tree is `rustfmt`-clean (#192).

- Run `cargo fmt --all` before you commit. CI fails on `cargo fmt --all --check`.
- `python3 scripts/lint-changed.py` fails on Clippy warnings in your changed lines. The `Lint changed lines` workflow runs it on each push and pull request.
- On macOS, never edit files with `sed -i`. Use the editor tool or a short Python script.

## Committing, landing and closing

- Stage only your files, never `tmp/`. Leave the first-contact version unchanged. CI computes it after merge. Commit with `git fc-commit -m "type(scope): summary" -m "body"` (see [CLAUDE.md](../CLAUDE.md)). End the body with `Closes #N` on its own line, one line for each issue the commit finishes. Repeat those closing lines in the pull request description so GitHub closes the issues on merge.
- Do not add a `Co-Authored-By` trailer.
- The agent owns both opening and merging the pull request. Push the issue branch with `git push -u origin HEAD` and run `gh pr create --base main`. Include the change, verification results and linked issues. Never push directly to `main`.
- Monitor checks and address failures and review comments. If the branch conflicts with `main`, update it, retain main’s first-contact version in both Cargo files and preserve dependency changes and rerun the checks.
- Request any required independent approval and share the PR link with the maintainer. Continue the loop while review is pending. Never bypass branch protection.
- Once checks pass and approvals are in place, merge with `gh pr merge N --merge` using the PR number. Verify the merge on `origin/main` and check the resulting CI run.
- After the merge, confirm with `gh issue view N --json state` that each issue is closed. Then remove its label with `gh issue edit N -R obeleh/firstcontact --remove-label "in progress"`, so closed issues do not show up as active work.

## Reporting

End each issue with a short report. List the commit SHA, what a player will notice, the checks you ran and their results, and anything left open. If the work duplicated another session or you cannot close an issue, say so and state what action the maintainer needs to take.
