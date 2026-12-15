<!-- markdownlint-disable MD013 -->

# ADR-0015: The edit check protects all of `.malefica/`, not only its settings and evidence

**Status:** Accepted

**Date:** 2026-12-15, in UTC

**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0006](0006-many-agents.md), [ADR-0013](0013-jujutsu-repositories.md), [#10](https://github.com/vixygrey/malefica-mcp/issues/10)

## Context

ADR-0003, rule 4 has the edit check refuse the host's file-edit tools on `.malefica/config/` and `.malefica/evidence/`, because Malefica owns those directories and an agent has no reason to edit them.
It does not name `.malefica/runtime/`, which holds the evidence record, its lock and partial file, and the gate queue (ADR-0002, ADR-0006).

The reason rule 4 gives applies to `runtime/` as much as to the other two: only Malefica writes there.
The record's hash chain makes an edit evident, but only after the fact, when `record verify` runs or a head no longer matches (ADR-0002).
An edit to a gate queue ticket can make another agent's run wait or go first.
Refusing the host's edit tools there costs nothing, because no agent task needs to edit Malefica's runtime files.

## Decision

- The edit check refuses the host's file-edit tools on every path under `.malefica/`, including `config/`, `evidence/`, `runtime/`, and anything a later Malefica adds there.
- The match ignores ASCII case, because macOS file systems usually do, and `.Malefica/runtime` names the same directory as `.malefica/runtime`.
- This replaces the list of directories in ADR-0003, rule 4, and only that list.
  The rest of rule 4 stands: git hooks are not protected, a shell command can still reach these files, and rule 5 and the pull request check are what catch that.
- The refusal's reason code is `edit_protected_path`, as for `.git/` and `.jj/` (ADR-0013).

## Consequences

- An agent cannot rewrite the record or the gate queue through the host's edit tools by mistake or on purpose.
  A shell command still can, and the hash chain and the pull request check remain the defense there, so this narrows one route rather than closing every one.
- A project cannot keep its own files under `.malefica/` and edit them with an agent.
  Malefica already classifies everything under `.malefica/` as other (ADR-0011), so nothing a project puts there is judged, and nothing there was meant to be edited by agents.

## Alternatives considered

- **Keep rule 4's two directories, and leave `runtime/` to the hash chain:** keeps ADR-0003 unchanged, but an edit to the record would be caught only later, and an edit to the gate queue not at all.
- **List `runtime/` as a third directory:** protects today's files, but every new directory under `.malefica/` would need another record.
