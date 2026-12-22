---
status: accepted
area: configuration
scope: repo
---

# Settings from the base

Local checks read `.malefica/config/` from a remote-tracking base ref the developer chose, over `HEAD`, matching the pull request check.
A commit that loosens settings changes nothing until a person merges it and each machine fetches it.
The cost is that settings cannot be tried through Malefica before they merge, and local rules lag until the next fetch.

## Decision

- Settings and gate commands come only from a commit, and no environment variable or flag overrides them.
- Locally, that commit is the tip of a remote-tracking ref, such as `refs/remotes/origin/main`, as last fetched; Malefica never fetches.
- A person chooses the base interactively, and it is stored beside trust ([project-trust](project-trust.md)).
- With no remote, a person may choose no base, and settings then come from `HEAD`, as every result says.
- Settings that differ on `HEAD` are pending, and `check-config` lists them.
- A commit that changes `.malefica/config/` changes nothing else outside `.malefica/evidence/`.
- Each entry names its `base` commit.

## Options considered

- **A remote-tracking base (chosen):** one place where settings take effect, after review.
- **`HEAD`:** one ordinary commit switches the local checks off for the rest of the session.
- **A local branch or upstream:** the agent writes to both.

## Consequences

- Adoption waits until the configuration is merged, except with no remote.
- An agent with a shell can still move a ref forward, edit the base state, or disable hooks; none passes the pull request check ([design](../design/settings-from-the-base.md#settings-from-the-base)).

## History

- 2026-12-13: first recorded, from [ADR-0012](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0012-settings-from-the-base.md) (#55).
- 2026-12-19: moved from ADR-0012 to this topic file (#152).
