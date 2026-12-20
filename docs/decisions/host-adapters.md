---
status: accepted
date: 2026-12-19
area: adapters
scope: repo
---

# Host adapters

Malefica's host adapters let an edit run, with a visible warning, when `malefica check-edit` cannot start, over blocking every edit.
A missing or broken binary never stops a host's editing, and the commit and pull request checks still judge the result.
The cost is that breaking `PATH` skips the edit check, which only those later checks catch.

## Decision

- A host's adapter runs `malefica check-edit --host <name>` before each file-edit tool call, with the host's payload on standard input.
- `check-edit` exits 0 to allow the edit and 2 to block it, with the reason on standard error, and blocks on every error it meets.
- An adapter lets the edit run, with a warning, only when `check-edit` cannot start or exits with another code.
- A person installs adapters with `malefica init --host <name>` or `malefica adapters install <name>`, and each install adds only Malefica's hook entry.
- Adapter files are not protected paths ([protected-directory](protected-directory.md)).
- The [design](../design.md#host-adapters) has the rest.

## Options considered

- **Let the edit run (chosen):** a broken install never stops work that later checks still judge.
- **Block every edit:** uninstalling Malefica stops all editing until each adapter is removed.

## Consequences

- An agent that breaks `PATH`, or removes an adapter entry with an edit tool, skips the edit check; code no passing run observed still fails the commit and pull request checks.
- Edits through Hexward are checked once Hexward publishes its pre-apply input (#174).

## History

- 2026-12-19: decided on #14.
