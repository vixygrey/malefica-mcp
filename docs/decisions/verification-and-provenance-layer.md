---
status: accepted
area: scope
scope: repo
---

# Verification and provenance layer

Malefica is a verification and provenance layer that proves agent-written code was test-verified, over a general workflow framework.
It sits beneath spec frameworks and agent hosts instead of competing with them.
The cost is that planning, design, and review stay with other tools, so Malefica stands on its evidence alone.

## Decision

- **The scope test:** a feature belongs only if it produces, stores, checks, or presents evidence the server observed.
- The evidence lives in a record only the runtime writes ([evidence-record](evidence-record.md)), shared in commits as slices ([evidence-slices](evidence-slices.md)).
- The commit check accepts a commit only when a passing run observed its content.
- A task is an evidence anchor, verified by the committed, trusted gate; Malefica keeps no plans or statuses, and never reads spec files.
- The MCP tools never grant trust, change settings, or write outside the record.
- Malefica writes only in `.malefica/`, its hooks, ignore and attribute lines, its CI workflows, and the user state directory.
- Hexward stays a separate tool ([malefica-boundary](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/malefica-boundary.md)); the [design](../design/verification-and-provenance-layer.md#verification-and-provenance-layer) has the rest.

## Options considered

- **A verification and provenance layer (chosen):** observed evidence is what no free workflow framework offers.
- **A general workflow runtime, as TrueNorth was:** free spec frameworks already cover planning.

## Consequences

- Until its chain heads are signed ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)), a process with write access to the repository can forge the record.
- If external interest is weak about two months after launch, the direction is reconsidered.

## History

- 2026-12-12: first recorded, from [ADR-0001](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0001-verification-and-provenance-layer.md) (#1).
- 2026-12-19: moved from ADR-0001 to this topic file (#152).
- 2027-01-02: the MCP tools are not counted, because the count changes as tools land and TOOL-1 lists them (#184); [the old text](https://github.com/vixygrey/malefica-mcp/blob/a2794f714f64910583881f725d8210b0f843111d/docs/decisions/verification-and-provenance-layer.md).
