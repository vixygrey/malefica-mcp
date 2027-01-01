---
status: accepted
area: slices
scope: repo
---

# Slice disclosure

A slice discloses evidence about every path its commit's or its base's tree publishes, and runs on its own history, over the commit's files alone.
One rule serves every writer, and nothing about an unpublished file leaves the machine.
The cost is that a reviewer may not see which test or declared files a hidden run used.

## Decision

- Published paths are every path in the slice's commit tree and its settings' base tree, or the parent's tree with no base.
- A `tdd_step` or `verify_gate` entry is disclosed when its tested content includes a published path, or its `head` is the slice's parent commit or an ancestor.
- A `refused` entry is disclosed when a path it names is published, `task` and `bug` entries follow their steps, `opened`, `trusted`, and `detected` always are, and the rest are stubs.
- In a disclosed entry, a value naming a path shows only when that path is published ([formats/slice-v1.md](../formats/slice-v1.md#what-a-slice-discloses)).

## Options considered

- **Published paths and history (chosen):** checkable from two trees, and evidence commits disclose their runs.
- **Files in the commit:** an evidence commit's slice would disclose no run.
- **Every run with a `head`:** publishes commit IDs of branches outside the pull request.

## Consequences

- A slice shows how many entries were hidden, how many unpublished files each run saw, and blob IDs of drafts of committed files.
- Writing a slice reads the base's tree and asks git once per distinct `head` ([design](../design/slice-disclosure.md#slice-disclosure)).

## History

- 2026-12-15: first recorded, from [ADR-0017](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0017-slices-disclose-committed-paths.md), partly superseded by ADR-0019 (#106).
- 2026-12-16: decided as ADR-0019; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0019-disclose-runs-on-published-history.md).
- 2026-12-19: moved from ADR-0017 and ADR-0019 to this topic file (#152).
