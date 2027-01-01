---
status: accepted
area: slices
scope: repo
---

# Evidence slices

Each commit carries a redacted slice of the evidence record under `.malefica/evidence/`, over keeping the record only on the developer's machine.
Reviewers and the pull request check see the evidence behind every change from the first release.
The cost is that slices are self-reported until chain heads are signed, and every commit adds one generated file.

## Decision

- The `pre-commit` hook writes and stages each commit's slice as `.malefica/evidence/<chain>-<from>-<to>.jsonl` ([formats/slice-v1.md](../formats/slice-v1.md)).
- A slice binds to its commit by blob IDs, never the commit hash, so a rebase that keeps the content keeps it valid.
- [Slice disclosure](slice-disclosure.md) decides what a slice shows; readers parse slices as hostile input.
- The hooks are `malefica hook pre-commit`, `commit-msg`, `pre-push`, and `post-commit`, which restores a partial commit's slices to the index.
- `init` installs hooks only without a hook manager, and never overwrites one ([design](../design/evidence-slices.md#hooks)).

## Options considered

- **A slice in each commit (chosen):** reviewers see evidence, and selective disclosure keeps unpublished files private.
- **Commit trailers alone:** prove a record existed, but hide its entries from reviewers.
- **Refusing partial commits:** takes away a common way to commit, for a problem a `post-commit` hook fixes.

## Consequences

- Until heads are signed (#40), the [pull request check](pull-request-check.md) calls slice evidence self-reported, never proven.
- Slices accumulate in history, and GitHub collapses them in diffs; other forges show them.
- A hook manager that skips `post-commit` loses partial commits' slices, which the pull request check reports.

## History

- 2026-12-12: first recorded, from [ADR-0003](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0003-evidence-slices.md), partly superseded by ADR-0009, ADR-0011, ADR-0012, ADR-0013, ADR-0015, ADR-0017, ADR-0018, ADR-0020, ADR-0022, and ADR-0023 (#1).
- 2026-12-17: decided as ADR-0022; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0022-post-commit-keeps-slices.md).
- 2026-12-19: moved from ADR-0003 and ADR-0022 to this topic file (#152).
