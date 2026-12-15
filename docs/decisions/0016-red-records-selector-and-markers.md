<!-- markdownlint-disable MD013 -->

# ADR-0016: A red step records its test selector and skip-marker counts, so green can be checked from the record

**Status:** Accepted

**Date:** 2026-12-15, in UTC

**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0006](0006-many-agents.md), [#10](https://github.com/vixygrey/malefica-mcp/issues/10)

## Context

ADR-0002 moved TDD state from TrueNorth's `state.json` into the evidence record: a grouping key's step comes from its latest `tdd_step` entries, and any cache of that state must be rebuildable from the record.
Green and refactor need four things from red to do their job:

| Green needs | In the record today |
| :--- | :--- |
| Red's test file | Yes: the path red selected |
| The test file's content and size at red, to report whether it changed or shrank | The blob ID is derivable from red's `HEAD` tree with its tested content, but the size is not: git never stored a new, untracked test file |
| The test name, so green runs the same test red saw failing | No |
| Red's skip-marker count for each file it scanned, so green can see an `#[ignore]` or `.skip` added since red | No, and not derivable |

The counts and the size cannot be derived because tested content holds blob IDs only.
For an untracked file, git computes the ID without storing the content, so nothing is left to count.
TrueNorth kept the test name and the counts in `state.json`.
Without them in the record, either green cannot check that it runs red's test, or the tamper check that catches a skipped test cannot run.

ADR-0002 also says the record never stores anything from the agent's conversation.
The test name comes from the agent's tool call.

## Decision

A `tdd_step` entry gains two fields.

- **`selector`:** on a red step, an object with `file`, the test file path red selected; `name`, the SHA-256 of the test name in UTF-8, or `null` when red was given no name; `blob`, the test file's blob ID when red ran, as `git hash-object` gives it; and `bytes`, its size.
  On green and refactor, `null`.
  - The name is stored as a digest, so the record holds nothing the agent wrote except paths, which it already holds.
  - Green and refactor must be given the same test file, and the same test name when red had one; they refuse a selector whose file or name digest differs from red's.
- **`markers`:** on a red step, a list with one object per file red scanned for skip markers, `{"path": <path>, "count": <count>}`, sorted by path.
  On green and refactor, an empty list.
  - Each item is its own field, as for every list (ADR-0002), so a slice can disclose or hide each one.

Green and refactor read red's `selector` and `markers` from the latest red entry that opened the key's current cycle.
This extends ADR-0002's list of what a `tdd_step` holds, and changes nothing else in it.

## Consequences

- TDD state, including what the tamper checks compare against, comes from the record alone, as ADR-0002 requires.
- An agent must repeat the test name at green and refactor; TrueNorth let it leave the name out.
  The refusal for a mismatch says to pass the name red was given.
- A test name is short and often guessable, so its digest does not keep it secret from someone with the record who guesses it.
  Every field's digest is salted (ADR-0002), so a slice that hides the field reveals nothing; the local record is the developer's own.
- Red entries grow by one field per scanned file.

## Alternatives considered

- **Store the test name itself:** green could reuse it without being told again, but the record would hold text from the agent's tool call, against ADR-0002.
- **Keep the name and counts in a cache file under `.malefica/runtime/`, as TrueNorth did:** the cache could not be rebuilt from the record, which ADR-0002 rules out, and an agent could edit it to forget a skipped test.
- **Drop the skip-marker check:** green could no longer notice a failing test skipped between red and green, which is the main way past a TDD cycle that the tamper checks exist to catch.
