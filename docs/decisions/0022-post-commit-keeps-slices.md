<!-- markdownlint-disable MD013 -->

# ADR-0022: A post-commit hook keeps a partial commit's slices in the index

**Status:** Accepted
**Date:** 2026-12-18, in UTC
**Refs:** [ADR-0003](0003-evidence-slices.md), [ADR-0005](0005-identity.md), [ADR-0013](0013-jujutsu-repositories.md), [#12](https://github.com/vixygrey/malefica-mcp/issues/12), [#140](https://github.com/vixygrey/malefica-mcp/issues/140)

## Context

ADR-0003's `pre-commit` hook writes the commit's slice and stages it, so the slice is part of the commit it describes.
A partial commit, `git commit <paths>`, breaks that in a way only a later commit shows.
git builds a partial commit from a temporary index, which it names to hooks in `GIT_INDEX_FILE`, and `pre-commit` stages the slice there, so the commit holds it.
git then updates the real index only for the paths given.
Measured with git 2.56.1, in `crates/malefica-cli/tests/cli_check_commit.rs`: after `git commit -m <message> -- src/a.rs`, `git status --porcelain` shows the slice as staged for deletion (`D`) and as an untracked file (`??`).
The next commit then deletes the slice from the tree, and the pull request check, which reads slices from the head's tree, loses its evidence.

The hook cannot stage into the real index itself: during a partial commit git holds the real index's lock, and replaces the index when the commit ends.

## Decision

- A new hook command, `malefica hook post-commit`, runs after each commit.
  It puts every slice `HEAD` holds that the index lacks back into the index, as `git reset -q HEAD -- <paths>` does, and changes nothing else.
  After a whole commit there is nothing to put back, and it does nothing.
- git ignores `post-commit`'s exit code, and the commit is already made, so a failure prints the command that puts the slices back.
- It is a command other programs call, so it has no themed alias (ADR-0005, rule 5).
- `init` installs it beside `pre-commit` and `commit-msg`, or prints the line to add for the hook manager in use, and the hook status reports it (#12).

This partly supersedes ADR-0003, where Malefica's hooks are `pre-commit` and `commit-msg`, as ADR-0013 did to add `pre-push`.

## Consequences

- A partial commit keeps its slice in the tree of every later commit, as a whole commit does.
- One more process runs after each commit. When nothing was dropped it runs one `git diff` and exits.
- A project whose hook manager does not run Malefica's `post-commit` still loses the slice of a partial commit at its next commit.
  The pull request check then fails on the code that slice described, and says to run the verify gate and `malefica evidence commit`, so the loss is visible and recoverable.

## Alternatives considered

- **Refuse partial commits in `pre-commit`.** It would protect the slices by taking away a common way to commit, for a problem a later hook fixes.
- **Stage the slice into the real index from `pre-commit`.** git holds the real index's lock during a partial commit, so the write fails or is overwritten.
- **Leave it.** The pull request check would catch it, but only after the evidence was lost, and every partial commit would need an evidence commit to recover.
