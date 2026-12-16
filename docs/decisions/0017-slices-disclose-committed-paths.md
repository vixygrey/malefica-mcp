<!-- markdownlint-disable MD013 -->

# ADR-0017: A slice discloses evidence about every path its commit or the base publishes

**Status:** Accepted, partly superseded by [ADR-0019](0019-disclose-runs-on-published-history.md): a run whose `HEAD` is in the history the slice is committed on is disclosed too.
**Date:** 2026-12-16, in UTC
**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0012](0012-settings-from-the-base.md), [ADR-0013](0013-jujutsu-repositories.md), [ADR-0016](0016-red-records-selector-and-markers.md), [#106](https://github.com/vixygrey/malefica-mcp/issues/106), [#61](https://github.com/vixygrey/malefica-mcp/issues/61)

## Context

ADR-0003 discloses a slice's entry when it "bears on the commit": a `tdd_step` or `verify_gate` entry whose tested content includes "a file in the commit", and a `refused` entry about one.
Tested content for any other file shows only its digest, so no path, name, or content of an uncommitted file leaves the machine.

That rule works for the `pre-commit` hook, which slices into the commit being made.
It fails for the evidence commit that ADR-0013 adds for jj and for recovering after a rebase: that commit holds only `.malefica/evidence/`, so it contains no project file, its slice would disclose no run, and the pull request check would refuse every pull request pushed from jj.
Issue #61 raised the same gap and left it to the decision that became ADR-0013, which did not settle it.

The privacy goal does not need "files in the commit".
It needs that a slice shows nothing about a file that was never published.
A path in a committed tree is published to everyone who can see the commit, and the base's tree is published to everyone who can see the pull request.

Since ADR-0003, entries gained more values that hold paths: a red step's `selector` and `markers` (ADR-0016), a cycle's `files`, the `changed` paths, the test file evidence, and a refusal's `paths`.
ADR-0003's table covers only tested content.

## Decision

### 1. The published paths

A slice's **published paths** are every path in the tree of the commit the slice is committed in, and every path in the tree of the base commit its settings came from (ADR-0012).
When no base was chosen, the tree of that commit's parent takes the base's place, and a root commit has only its own tree.

Every published path is in a committed tree the pull request's reader can see, so disclosing evidence about it reveals no uncommitted file.
A file a pull request deletes is a published path through the base's tree, so the evidence that its deletion was observed can be disclosed.

### 2. Which entries are disclosed

This replaces "a file in the commit" in ADR-0003's rule with "a published path", and keeps the rest of the rule:

- a `tdd_step` or `verify_gate` entry is disclosed when its tested content, at start or end, includes a published path;
- a `refused` entry is disclosed when one of its `paths` is a published path;
- a `task` entry is disclosed when a disclosed `tdd_step` has its key, and a `bug` entry when its `red` is a disclosed entry;
- `trusted` and `opened` entries are always disclosed, as before;
- every other entry is a stub.

### 3. Every value that holds a path follows the same rule

Within a disclosed entry, each value that names a path is disclosed only when that path is a published path, and is otherwise hidden, leaving its digest:

- each tested content item, as ADR-0003 already decides;
- each item of `changed`, `markers`, and a refusal's `paths`;
- `selector` and `test_file`, which each name one file;
- each item of a cycle's `files`, which is disclosed only when it is exactly a published path, because a pattern can name a file that was never published.

Each of these is its own field or list item in the record (ADR-0002), so hiding one leaves the entry's hash unchanged.
Every other field of a disclosed entry is shown as ADR-0003's table says, including `evidence.time` and `evidence.refusals` from `rules.toml`.

### What this changes

- ADR-0003: "a file in the commit" becomes "a published path", and the path rule covers every value that holds a path, not only tested content.
- ADR-0013: the evidence commit's slice discloses the runs that observed the pull request's files, because its tree holds them.

## Consequences

- The `pre-commit` hook and the evidence commit use one rule, so a slice means the same whichever wrote it.
- A slice can disclose entries about committed files its own commit does not change: a run in the slice's `seq` range that observed any file in the commit's tree or the base's.
  That shows a reviewer runs on code already published, which they could read anyway, and nothing about unpublished files.
- A reviewer, or the pull request check, can confirm from the two trees alone that a slice disclosed nothing outside them.
- Hiding unpublished `files` patterns and `selector` files means a slice may not show which test or which declared files a hidden run used.
  The pull request check does not need either: it judges content by blob ID.
- Writing a slice needs the base commit's tree as well as the commit's own.
  The hook and `evidence commit` already resolve the base to check the commit.

## Alternatives considered

- **Files that differ between the base and the commit's tree.** This is the narrowest set the pull request check needs, but it needs the resolved base to compute a diff, and a reviewer cannot check it as simply.
  It discloses less only about files the branch does not change, which are published anyway.
- **Keep "files in the commit", and give the evidence commit a special rule.** Two rules for one format would let a slice's meaning depend on which command wrote it.
- **Disclose the whole entry once any of its paths is published.** Simpler, but a run that saw an uncommitted scratch file beside committed ones would publish that file's path and blob ID.
