---
status: accepted
area: adapters
scope: repo
---

# Host adapters

Malefica's host adapters let an edit run, with a visible warning, when `malefica check-edit` cannot start, over blocking every edit.
A missing or broken binary never stops a host's editing, and the commit and pull request checks still judge the result.
The cost is that breaking `PATH` skips the edit check, which only those later checks catch.

## Decision

- Each host's adapter runs `malefica check-edit --host <name>` on the host's payload before each file-edit tool call.
- `check-edit` exits 0 to allow and 2 to block, with the reason on standard error, and blocks on every error.
  Antigravity ignores a non-zero exit, so for it `check-edit` exits 0 and prints its decision on standard output.
- An adapter lets the edit run, with a warning, only when `check-edit` cannot start or exits with another code.
- `malefica init --host <name>` and `malefica adapters install <name>` install adapters, adding only Malefica's hook entry.
- Adapter files are not protected paths ([protected-directory](protected-directory.md)).
- The [design](../design/host-adapters.md#host-adapters) has the rest.

## Options considered

- **Let the edit run (chosen):** a broken install never stops work that later checks still judge.
- **Block every edit:** uninstalling Malefica stops all editing until each adapter is removed.
- **Exit 2 for Antigravity, translated by its adapter:** a hand-written hook without the wrapper would never block.

## Consequences

- An agent that breaks `PATH`, or removes an adapter entry, skips the edit check; the commit and pull request checks still fail code no passing run observed.
- Edits through Hexward are checked once Hexward publishes its pre-apply input (#174).

## History

- 2026-12-19: first recorded (#14).
- 2026-12-20: Antigravity's answer added on #173; [its last text](https://github.com/vixygrey/malefica-mcp/blob/e46a1afc600bf0562e3d0e95c2dfb1d2d829602c/docs/decisions/host-adapters.md).
