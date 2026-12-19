---
status: accepted
date: 2026-12-12
area: identity
scope: repo
---

# Identity

Malefica has a tribunal identity wherever a person is informed, and stays plain where a model reads, a program calls, or a person must act, over themed commands and errors.
It follows the rules it shares with Hexward, so knowing one tells you how both behave.
The cost is that some readers, such as compliance reviewers, may dislike the theme.

## Decision

- The shared rules are in [Hexward's identity topic](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/identity.md), and both `AGENTS.md` files carry their text; change them in both repositories together.
- The product is Malefica, its mark is ⚖️, the scales, and its lead tagline is "Proof, not testimony."
- The accused is always the agent's unverified claim, never a person.
- Plain: everything a model reads, and everything that asks a person to act, including CLI output.
- Themed: the README, the docs, CLI help, document titles, issue template names, eval titles, and release names.
- Only `init` and `check-config` have themed aliases: `convene` and `examine`.
- The lexicon, identifiers, and names are in [design](../design.md#identity).

## Options considered

- **Tribunal identity under the shared rules (chosen):** distinct, plain where it counts, and predictable to anyone who knows Hexward.
- **Themed primary commands and themed errors:** slower to act on, and different from Hexward.

## Consequences

- Nothing a model, script, or install instruction depends on is themed.
- A new themed word must not clash with Hexward's vocabulary.

## History

- 2026-12-12: decided as ADR-0005, partly superseded by ADR-0013; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0005-identity.md).
- 2026-12-19: moved from ADR-0005 to this topic file (#152).
