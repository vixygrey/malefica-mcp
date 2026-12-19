---
status: accepted
date: 2026-12-12
area: concurrency
scope: repo
---

# Many agents

Any number of agents and Malefica servers can work in one worktree, over a writer lease that lets one server own it.
Each TDD cycle unlocks only the files it declares, and a run counts only if its content held still.
The cost is that agents in one worktree wait for each other's test runs.

## Decision

- No writer lease: the record's file lock keeps appends whole, and each worktree has its own record and chain.
- The red step must name the implementation files its cycle covers, as paths or glob patterns.
- The edit check allows an implementation edit only when a cycle at red or green covers that file; overlapping cycles are allowed and noted.
- Each run records the tested content at start and end; if it changed, the entry names the files, and the run never counts as passing.
- At most one verify gate or TDD step runs in a worktree at a time; others wait in arrival order, up to `queue.max_wait` ([gates-configuration](gates-configuration.md)).
- Every entry carries the server's random 128-bit session ID and the host's reported client name, for reading only.
- Trust is per repository, shared by its worktrees ([project-trust](project-trust.md)).

## Options considered

- **Declared files and a gate queue (chosen):** agents work in parallel without using each other's failing tests.
- **A writer lease:** refuses every other server's tools.

## Consequences

- Queued runs are slower than parallel ones, so separate worktrees stay the recommended setup ([design](../design.md#many-agents)).

## History

- 2026-12-12: decided as ADR-0006; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0006-many-agents.md).
- 2026-12-19: moved from ADR-0006 to this topic file (#152).
