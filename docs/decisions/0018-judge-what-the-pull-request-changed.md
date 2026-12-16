<!-- markdownlint-disable MD013 -->

# ADR-0018: The pull request check judges the files the pull request changed, at its head

**Status:** Accepted
**Date:** 2026-12-17, in UTC
**Refs:** [ADR-0003](0003-evidence-slices.md), [ADR-0008](0008-branch-protection.md), [ADR-0009](0009-in-toto-evidence.md), [ADR-0011](0011-file-classes.md), [#107](https://github.com/vixygrey/malefica-mcp/issues/107)

## Context

ADR-0003 has the pull request check judge every implementation and test file whose content at the pull request's head differs from the base branch's tip, and ADR-0011 adds build files.
Its reason for comparing against the tip, not the point where the branch started, is that code brought in by merging the base branch is not judged again, while conflict resolutions are.
ADR-0009 states the `MALEFICA_FINAL_CODE_SELF_REPORTED` property in the same words.

The rule fails when a branch is behind its base.
If the base changed a file after the branch started, that file at the head still has its old content, so it differs from the base tip and is judged.
The pull request then needs evidence for a file it never touched, and the only way to give it is to merge or rebase the base, even when nothing conflicts.
Many repositories do not require branches to be up to date before merging, so this would refuse ordinary, honest pull requests, and the refusal would name files the contributor did not write.

## Decision

The pull request check judges an implementation, test, or build file, under the base's file classes, when its content at the head differs both from the base tip and from the **merge base**, the best common ancestor of the base and the head as `git merge-base` gives it.

- The second condition means the pull request changed the file. A deletion is a change, as before.
- A branch that merged the base in has the base tip as its merge base, so the rule judges exactly what ADR-0003's did, conflict resolutions included.
- A branch that is behind is judged only on what it changed. A file it leaves at its old content is not judged, and a merge keeps the base's newer content for it.
- When the base and the head have no common ancestor, every file that differs from the base tip is judged, as ADR-0003 decided.
- What a judged file needs is unchanged: at the head, the blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed while its content held still (ADR-0003, ADR-0006).

### What this changes

- ADR-0003: "every implementation and test file whose content at the pull request's head differs from the base branch's tip" becomes the rule above.
- ADR-0009: `MALEFICA_FINAL_CODE_SELF_REPORTED` and `MALEFICA_FINAL_CODE_OBSERVED` claim the same thing about the files this rule judges. The property names keep their meaning, which was always "the final code the pull request brings was observed".

## Consequences

- A pull request that is behind its base passes on its own changes, without a merge it does not otherwise need.
- When a branch is behind and both sides changed one file, git's merge can combine them into content no run observed.
  The check judges the head, not a merge that has not happened, so it cannot see that content.
  This was also true under ADR-0003's rule. A project that wants the merged code observed requires branches to be up to date before merging, a branch protection setting ([ADR-0008](0008-branch-protection.md)).
- The check needs the merge base, one more `git merge-base` call, and reads three trees instead of two.

## Alternatives considered

- **Keep ADR-0003's rule.** It refuses every pull request that is behind, naming files its author did not write, and the fix is a merge that adds nothing but the base's own changes.
- **Judge against the merge base alone.** It would not judge conflict resolutions in a branch that merged the base, because the merge base would then be the base tip.
- **Judge the merge result.** The check would have to compute a merge in CI, which is what the head would become, not what anyone ran; no run could have observed it.
