---
status: accepted
date: 2026-12-12
area: safety
scope: repo
---

# Project trust

Malefica runs no project command until a person trusts that exact command set, over running a repository's committed commands.
Pointing an agent at a fresh clone never runs its code through Malefica unasked.
The cost is one confirmation per repository and per changed command set, and no protection for a developer who trusts without reading.

## Decision

- Trust covers the verify commands, the test template, and the gate environment allowlist, by SHA-256; locally, the set is the base's ([settings-from-the-base](settings-from-the-base.md)).
- Trust lives in the user state directory, keyed by repository, so a fresh clone asks again.
- Until trusted, the TDD tool and the verify gate refuse and show each command in full.
- Only `malefica init` and `malefica trust` grant trust, in an interactive terminal, never through an MCP tool.
- The record gains `trusted` and `detected` entries, holding digests, never command text.
- CI's test workflow runs the base's verify commands without trust ([design](../design.md#project-trust)).
- Trust only lets commands run; unlike [Hexward's](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/project-trust.md), it never loosens a setting.

## Options considered

- **Trust kept outside the repository (chosen):** an agent that wants trust must run a shell command the host's approval shows.
- **Run the committed commands:** an MCP tool call would bypass the host's approval.

## Consequences

- An agent with a shell can still run the commands, or edit the trust state; trust closes the route around the host's approval, not the shell.
- The adoption report's comparison with detected commands is self-reported.

## History

- 2026-12-12: decided as ADR-0004, partly superseded by ADR-0012; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0004-project-trust.md).
- 2026-12-18: decided as ADR-0023; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0023-detected-entry.md).
- 2026-12-19: moved from ADR-0004 and ADR-0023 to this topic file (#152).
