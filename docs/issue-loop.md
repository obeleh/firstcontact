# Working through the issue backlog

This guide is for an agent asked to "solve the GitHub issues one by one". The agent picks an issue, implements it, verifies it, lands it on `main`, closes it and moves to the next. Run the loop only when Sjuul has asked for it. That request is the permission to push to `main` that [AGENTS.md](../AGENTS.md) otherwise withholds.

## One issue per session at a time

Several sessions often work the backlog at once, and they all use the same GitHub account, which can comment on issues but cannot assign or label them. A claim comment is therefore the lock, and it only works if every session follows the same rule: **the oldest open claim on an issue wins.** In December 2026, sessions duplicated #36 and #10 because a second session started without reading the first one's claim.

- Make a claim token for your session once, for example `claim-$(date +%s)-$RANDOM`, and use it in every claim and release comment.
- Before you claim an issue, read its comments, `git worktree list` and `git log origin/main --oneline -30`. Skip an issue with an open claim, a worktree or branch named after it, or a commit that mentions it.
- Claim it with `gh issue comment N -R obeleh/firstcontact -b "CLAIM <token>: <approach>"`. State any rules you are deciding, such as win conditions or limits, so the issue records them.
- Wait a few seconds, then list the comments again with `gh issue view N -R obeleh/firstcontact --comments`. If an older `CLAIM` comment from another token has no matching `RELEASE` comment, you lost the race: post `RELEASE <token>: lost the claim race` and pick another issue. Do not write any code before this check passes.
- If you stop working on an issue without landing it, post `RELEASE <token>: <reason and where the work stands>`. A claim with no release and no progress comment for 24 hours is stale; mention that in your own claim when you take it over.
- Run `git fetch` and `git log HEAD..origin/main --oneline` again before you push. If another session has landed the same issue, stop. Do not merge your version over theirs. Report the overlap, and offer any missing pieces as a follow-up.

## Choosing an issue

- Take issues whose requirements can be met in code and verified locally.
- Skip design questions, issues that need new art, models, sounds or paid packs (asset work needs Sjuul's permission), and items marked `[In progress]` by someone else.
- Do the groundwork first when issues depend on each other. Team issues (#8–#14, #35, #36) needed the team match from #7 and #11.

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

Run all three checks before every push:

```sh
CARGO_TARGET_DIR=$PWD/tmp/target cargo test --bin first-contact
cargo test --no-default-features
cargo build --release --no-default-features
```

The full client suite can occasionally fail the map-join test under load. Rerun the suite before you treat that test as broken, and say in your report that it flaked.

A compile and passing tests do not prove a player-visible change. Start the game through its normal entry point and look at the result:

- `tmp/target/debug/first-contact --map embassy --bots 2,3 --mode team` runs a local practice match with bots.
- Capture the window with `screencapture -x -o -l <window-id> tmp/shot.png`. Find the window ID by process ID and by a title that starts with "First Contact".
- To show a state on demand, such as a held scoreboard or a bot posed in front of the camera, add a temporary environment-variable hack. First save your real work with `git diff > tmp/real.patch`. Afterwards revert with `git checkout -- .` and restore with `git apply tmp/real.patch`. Never commit the hack. Before running `git checkout -- .`, remove any intent-to-add (`git add -N`) files from the index: checkout replaces their contents with an empty blob.
- Stop only the game process you started. Another session's game may be running, so never use a broad `pkill`.
- If plain `main` misbehaves, for example the client crashes at startup, confirm that on `main` without your changes. Fix it first as a separate `fix:` commit.

## Formatting

The crate is not `rustfmt`-clean. Running `cargo fmt` over everything rewrites code you did not touch.

- Format only your own hunks. One way is to format HEAD's copy of the file and your copy, then apply just the difference between them to the file.
- Run `rustfmt --edition 2024 --check <file>`. Every diff it reports must lie outside the line ranges you changed.
- Format new files completely.
- On macOS, never edit files with `sed -i`. Use the editor tool or a short Python script.

## Committing, landing and closing

- Stage only your files, never `tmp/`. Commit with `git fc-commit -m "type(scope): summary" -m "body"` (see [CLAUDE.md](../CLAUDE.md)). End the body with `Closes #N` on its own line, one line for each issue the commit finishes. Pushing to `main` then closes the issues on GitHub. The shared account cannot edit or close issues directly.
- Do not add a `Co-Authored-By` trailer.
- Push with `git push origin HEAD:main`.
- When the push is rejected because `main` moved:
  - Undo your commit with `git reset --soft HEAD~1`, then `git checkout HEAD -- Cargo.toml Cargo.lock`.
  - Stash your work, fast-forward to `origin/main`, and pop the stash.
  - Resolve any conflicts and rerun the checks.
  - Commit again with `git fc-commit`, which recalculates the version bump.
  - Push again. If `main` has moved once more, repeat these steps.
- After the push, confirm with `gh issue view N --json state` that each issue is closed.

## Reporting

End each issue with a short report. List the commit SHA, what a player will notice, the checks you ran and their results, and anything left open. If the work duplicated another session or you cannot close an issue, say so and tell Sjuul what action is needed.
