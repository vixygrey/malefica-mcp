---
status: proposed
area: ci
scope: repo
---

# Branch protection

Malefica reports whether branch protection still guards the base branch, over claiming to prevent its removal, which no server can do.
A removed rule becomes visible within a day, even when no pull request is open.
The cost is that only credentials prevent anything, and a token that can remove protection can usually hide the report.

## Decision

- Only credentials prevent: Malefica recommends agent tokens without Administration or Actions write, and no bypass for any account an agent acts as.
- `malefica ci check-protection --branch <name>` reports each requirement as met, not met, or unknown, never met when it cannot read one; the [design](../design/branch-protection.md#branch-protection) lists them.
- It runs daily in `malefica-protection.yml`, in `check-pr`, and in `check-config`.
- `hooks.refuse_repo_admin = true` in `rules.toml` refuses shell commands that change repository settings; it defaults to `false` and is friction, not protection.
- Results stay out of the evidence record.

## Options considered

- **Detect and report (chosen):** it states plainly which layer prevents anything.
- **Prevent removal from Malefica:** a shell reaches GitHub's API through `gh`, `curl`, or a script.

## Consequences

- An agent with an administrator token, or acting as a developer who holds bypass, is not protected, and Malefica says so.
- A token that can remove protection can usually disable the workflow or delete its issue too.
- Other forges get no protection check.

## History

- 2026-12-12: first recorded, from [ADR-0008](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0008-branch-protection.md), as a proposal (#28).
- 2026-12-19: moved from ADR-0008 to this topic file (#152).
