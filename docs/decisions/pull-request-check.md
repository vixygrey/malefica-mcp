---
status: accepted
area: ci
scope: repo
---

# Pull request check

The pull request check judges the files a pull request changed, and only the evidence workflow signs its result, an in-toto statement, over signing the test job's result.
Standard tools can verify it without knowing Malefica.
The cost is a result tied to GitHub, whose phase 1 claims about code stay self-reported.

## Decision

- An implementation, test, or build file is judged when, at the head, it differs from both the base tip and the merge base.
- A judged file needs, at the head, a blob ID a disclosed, passing run observed.
- A property is listed only when it holds, and its name says how strong its evidence is.
- `signing.mode` chooses the signer; private repositories never use Sigstore's public instance, and forks are never signed.
- Results live on the `malefica/attestations` branch, and `malefica check-result` applies a gate's rules ([design](../design/pull-request-check.md#pull-request-check)).

## Options considered

- **Sign the evidence workflow's result (chosen):** it runs the base branch's workflow and no pull request code.
- **Sign the test job's result:** it runs the pull request's workflow.
- **Judge against the base tip alone:** it refuses branches behind their base over files they never touched.

## Consequences

- Content git's merge combines from both sides is never observed unless branches must be up to date ([branch-protection](branch-protection.md)).
- Private repositories get unsigned results until #45 or #42, and an exploited parser could sign false results for same-repository branches.
- `malefica/attestations` grows forever; vandalism makes gates fail closed.

## History

- 2026-12-12: first recorded, from [ADR-0009](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0009-in-toto-evidence.md), partly superseded by ADR-0018 (#37).
- 2026-12-16: decided as ADR-0018; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0018-judge-what-the-pull-request-changed.md).
- 2026-12-19: moved from ADR-0009 and ADR-0018 to this topic file (#152).
