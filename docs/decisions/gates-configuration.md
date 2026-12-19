---
status: accepted
date: 2026-12-12
area: configuration
scope: repo
---

# Gates configuration

`.malefica/config/gates.toml` names the verify commands, the test template, the file classes, the environment allowlist, and the queue limit, over a single verify command and an allowlist of leading binaries.
A project can make lint, type checks, or a security scan part of its evidence.
The cost is that a verify gate takes as long as all its commands.

## Decision

- `verify.command` is a named list; the verify gate runs every command in order and passes only when all pass, with a receipt for each.
- `test.template` is the command a TDD step runs, and must contain `{file}` or `{name}`.
- `files.test`, `files.build`, and `files.other` replace the defaults ([file-classes](file-classes.md)).
- `environment.allow` adds names a gate may inherit; credential-like names are refused.
- `queue.max_wait` limits the wait for the worktree's gate queue ([many-agents](many-agents.md)).
- Trust covers the verify commands, the test template, and the inherited names; timeouts, the queue limit, and file classes run nothing and need no new trust ([project-trust](project-trust.md)).
- An invalid file is refused whole, with each key and reason ([formats/gates.md](../formats/gates.md)).

## Options considered

- **Named commands that trust covers exactly (chosen):** each check shows in the record.
- **An allowlist of leading binaries:** it checked only the first word of a shell command, so it was never a boundary.

## Consequences

- Fast checks belong in Hexward's feedback commands or the host ([malefica-boundary](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/malefica-boundary.md)).
- A file class change needs no trust, but reviewers are shown every path it moves out of implementation.

## History

- 2026-12-12: decided as ADR-0007; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0007-gates-configuration.md).
- 2026-12-19: moved from ADR-0007 to this topic file (#152).
