<!-- markdownlint-disable MD013 -->

# ADR-0019: A slice discloses a run whose HEAD is in the history it is committed on

**Status:** Accepted
**Date:** 2026-12-17, in UTC
**Refs:** [ADR-0003](0003-evidence-slices.md), [ADR-0013](0013-jujutsu-repositories.md), [ADR-0017](0017-slices-disclose-committed-paths.md), [#107](https://github.com/vixygrey/malefica-mcp/issues/107)

## Context

ADR-0017 discloses a `tdd_step` or `verify_gate` entry only when its tested content, the files that differed from `HEAD` while it ran, includes a published path.
A run on a clean working tree has empty tested content, so its entry is always a stub, though it observed every file at its `HEAD`.

Two ordinary flows depend on such a run:

- **Recovering from a rebase**, as ADR-0003 prescribes: rebase, rerun the verify gate, then commit a slice. The rerun sees a clean tree.
- **Committing first and verifying after**: commit without the hook, or under jj, run the gate, then `malefica evidence commit` (ADR-0013).

In both, the slice would disclose no run that observed the pull request's files, and the pull request check would refuse it.
The pull request check's tests for #107 found this.
The local commit check is not affected, because it reads the whole record, not slices.

## Decision

A slice also discloses a `tdd_step` or `verify_gate` entry when its `head` is the commit the slice is committed on top of, or an ancestor of it.

- That commit's tree is pushed with the pull request, so the run's view of every file it did not list in its tested content is published content.
- Everything else in ADR-0017 is unchanged. Within a disclosed entry, each tested content item and every other value naming a path outside the published paths stays hidden.
- Whether a run's `head` is in that history is decided by git, as `git merge-base --is-ancestor` gives it, once for each distinct `head`.
- A run whose `head` is elsewhere, such as another branch or a commit a rebase rewrote, is disclosed only under ADR-0017's rule, as before.

### What this changes

- ADR-0017, section 2: a third reason to disclose a `tdd_step` or `verify_gate` entry.

## Consequences

- A rerun after a rebase, and a run made after committing, become evidence the pull request check can read.
- A slice reveals that such a run happened, with its receipts, timing, and `head`. That `head` is in the history being pushed, so its ID is already public.
- Writing a slice asks git one question for each distinct `head` in its range.

## Alternatives considered

- **Disclose every run that has a `head`.** Simpler, but it would publish commit IDs from branches the pull request does not contain, which ADR-0017 kept private.
- **Record the full tested tree in each entry.** It would make every run carry every path, which a slice would then have to hide, and it changes the record format for a problem the history already answers.
