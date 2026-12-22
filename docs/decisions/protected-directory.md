---
status: accepted
area: safety
scope: repo
---

# Protected directory

The edit check refuses the host's file-edit tools on every path under `.malefica/`, over protecting only its settings and evidence.
An agent cannot rewrite the record, gate queue, settings, or slices through them, and new directories are covered.
The cost is that a project cannot keep agent-edited files there, and a shell command still reaches them.

## Decision

- The rule covers `config/`, `evidence/`, `runtime/`, and anything else under `.malefica/`.
- The match ignores ASCII case, because macOS file systems usually do, so `.Malefica/runtime` is refused too.
- The refusal's reason code is `edit_protected_path`, as for `.git/` and `.jj/` ([git-only](git-only.md)).
- Git hooks are not protected, because projects keep other hooks beside Malefica's and agents edit them for good reasons.
- Everything under `.malefica/` is class other, so no check judges it ([file-classes](file-classes.md)).

## Options considered

- **All of `.malefica/` (chosen):** costs nothing, because no agent task needs to edit Malefica's own files.
- **Only `config/` and `evidence/`:** the hash chain would catch an edit to the record only later, and nothing would catch an edit to the gate queue.
- **Listing `runtime/` as a third directory:** every new directory would need another decision.

## Consequences

- A shell command can still edit these files, so this narrows one route rather than closing every one; the hash chain and the [pull request check](pull-request-check.md) remain the defense there ([design](../design/protected-directory.md#protected-directory)).
- A project cannot keep its own files under `.malefica/` and edit them with an agent.

## History

- 2026-12-15: first recorded, from [ADR-0015](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0015-malefica-directory-protected.md) (#10).
- 2026-12-19: moved from ADR-0015 to this topic file (#152).
