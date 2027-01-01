---
status: accepted
area: evidence
scope: repo
---

# Evidence record

Malefica keeps evidence in a local, append-only, hash-chained record whose heads are also kept outside the repository and in commit trailers, over a state file of the last passing commits.
Edits and cuts become evident, and every check reads one source.
The cost is that the record is tamper-evident, not tamper-proof, until its heads are signed.

## Decision

- The record is `.malefica/runtime/evidence.jsonl`, one per worktree, ignored by git, append-only.
- Entries are hash-chained and their fields salted, so a slice can hide a field and still verify ([formats/record-v1.md](../formats/record-v1.md)).
- Failures and refusals are recorded too.
- Each append writes the chain head to the user state directory, and a commit may carry it in a `Malefica-Record` trailer.
- A commit passes the commit check only when a passing run observed its judged files' content ([file-classes](file-classes.md)).
- TDD state comes from the record alone ([red-records](red-records.md)).
- Only the runtime writes it; it never stores source text, command output, command lines, environment variables, or anything from the agent's conversation.

## Options considered

- **A local hash-chained record (chosen):** binds evidence to content and shows tampering, like Hexward's [logbook](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/logbook.md).
- **A state file of the last passing commits:** it showed that some run passed, not on what content, and edits left no trace.

## Consequences

- Someone with local access can rewrite entries after the last head that left the machine, until heads are signed ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)).
- Deleting the record loses local evidence, though its heads show it existed ([design](../design/evidence-record.md#evidence-record)).

## History

- 2026-12-12: first recorded, from [ADR-0002](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0002-evidence-record.md), partly superseded by ADR-0011, ADR-0012, ADR-0013, ADR-0016, and ADR-0023 (#1).
- 2026-12-19: moved from ADR-0002 to this topic file (#152).
