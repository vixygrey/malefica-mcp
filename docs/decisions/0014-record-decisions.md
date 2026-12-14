<!-- markdownlint-disable MD013 -->

# ADR-0014: Malefica records its design decisions as numbered ADRs

**Status:** Accepted
**Date:** 2026-12-14, in UTC
**Refs:** [#68](https://github.com/vixygrey/malefica-mcp/issues/68)

## Context

Design decisions made in chat, in issues, or in someone's head get lost, and agents working in the repository cannot see them.
Code alone shows what was built, not why, or what was ruled out.
Malefica has recorded its decisions this way since ADR-0001, but no record said so.
Quickening gives every new repository in the estate this practice as its first record.

## Decision

- Every design decision is written down as a numbered record in `docs/decisions/`, using [0000-template.md](0000-template.md).
- An accepted record's substance never changes; a new record supersedes it, and the old one is marked as superseded in its status line and in the index.
- The [index](README.md) lists every record with its current status.
- Numbers are never reused, and a number reserved for an open decision, such as 0010 for #40, stays reserved until that record is written.

## Consequences

- Agents and people can find why Malefica works the way it does before changing it.
- Writing a record takes time, and a decision that skips one is invisible to the next contributor.
- This record comes after the decisions it describes, so its number is 0014, not 0001 as in a new repository.

## Alternatives considered

- **Renumbering this record as ADR-0001:** matches the estate's new repositories, but would break every citation of ADR-0001 through ADR-0013 in this repository, in Hexward, and in issues.
