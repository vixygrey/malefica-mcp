<!-- markdownlint-disable MD013 -->

# ADR-0023: `init` records the digests of the commands it detected in a `detected` entry

**Status:** Accepted

**Date:** 2026-12-18, in UTC

**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0004](0004-project-trust.md), [#12](https://github.com/vixygrey/malefica-mcp/issues/12), [#144](https://github.com/vixygrey/malefica-mcp/issues/144)

## Context

ADR-0003 has `init` record what it detected in the `opened` entry, so the adoption report can warn when the committed commands differ.
`opened` is written when the record is created, which may be before `init`, and ADR-0002 keeps command text out of the record.
Before the base has settings, the hooks write no slices, so nothing would carry the entry to the adoption pull request.

## Decision

- `init` appends a `detected` entry: the SHA-256 of each detected verify command, by name, and of the test template, never their text.
  When it detects nothing, the list is empty and the template is `null`.
- Slices always disclose it, like `opened` and `trusted`.
- `init` writes the first slice itself, under the default rules it writes, for the person to commit with `.malefica/config/`.
- The adoption report compares each chain's newest disclosed `detected` entry with the pull request's commands: matching, changed, added by hand, or dropped.

This partly supersedes ADR-0002, with a new kind, and ADR-0003, which named `opened`.

## Consequences

- A reviewer sees which commands changed after `init`, and the record still holds no command text.
- The comparison is self-reported, like all slice evidence.
- An adoption without `init`'s slice gets no comparison, and the report says so.

## Alternatives considered

- **Record it in `opened`.** `opened` may predate `init`.
- **Let the `pre-commit` hook slice the adoption commit.** It would apply rules nobody merged, and share even when the adoption sets `share = "none"`.
