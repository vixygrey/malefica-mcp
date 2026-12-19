---
status: accepted
date: 2026-12-13
area: vcs
scope: repo
---

# Git only

Malefica supports git only, over also supporting colocated Jujutsu repositories.
No Jujutsu release can break a supported setup, and a push check and an evidence commit cover commits that skipped git's hooks.
The cost is that a team on Jujutsu loses a tested path, and the pull request check is its only gate.

## Decision

- Supported means tested, documented, and named in Malefica's messages; only git is.
- A colocated Jujutsu repository may work as a git repository, but nothing tests it and no message names Jujutsu.
- `malefica hook pre-push` applies the [pull request check](pull-request-check.md) to the commits being pushed.
- `malefica evidence commit` commits only `.malefica/evidence/`, with `git commit`; Malefica never rewrites a commit.
- Only the trailers present are checked; a commit with no trailer fails nothing on its own.
- Paths under `.git/` or `.jj/` are refused in slices and to host edits.
- Malefica itself is developed with git.
- The mechanism is in [design](../design.md#git-only).

## Options considered

- **Git only (chosen):** one promise, with nothing to re-measure at each Jujutsu release.
- **Keep colocated Jujutsu support:** ties support to a pre-1.0 tool whose behavior can change in any release.
- **Keep Jujutsu as experimental:** keeps the testing cost, and invites reliance without a promise.

## Consequences

- Under Jujutsu no git hook runs, so no local check runs; the pull request check still fails one without evidence.
- Restoring Jujutsu support takes a new decision with fresh measurements.

## History

- 2026-12-13: decided as ADR-0013, partly superseded by ADR-0020; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0013-jujutsu-repositories.md).
- 2026-12-16: decided as ADR-0020; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0020-git-only.md).
- 2026-12-19: moved from ADR-0013 and ADR-0020 to this topic file (#152).
