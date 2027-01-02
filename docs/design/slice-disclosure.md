---
status: partly-built
decisions: [rules-configuration, settings-from-the-base, slice-disclosure]
specs: [rules-format, slice-disclosure]
---

# Slice disclosure

<!-- markdownlint-disable MD013 -->

[formats/slice-v1.md](../formats/slice-v1.md#what-a-slice-discloses) states which entries and values a slice discloses ([slice-disclosure](../decisions/slice-disclosure.md)).
This section describes what follows from that rule.

## Published paths

- A slice's published paths come from two trees: the commit the slice is committed in, and the base commit its settings came from ([settings-from-the-base](../decisions/settings-from-the-base.md)).
  When no base was chosen, the parent commit's tree takes the base's place, and a root commit has only its own tree.
- Every published path is in a committed tree the pull request's reader can see, so disclosing evidence about it reveals no uncommitted file.
- A file a pull request deletes is a published path through the base's tree, so the evidence that its deletion was observed can be disclosed.
- A slice can disclose entries about committed files its own commit does not change: a run in the slice's `seq` range that observed any file in the commit's tree or the base's.
  That shows a reviewer runs on code already published, and nothing about unpublished files.
- A reviewer, or the pull request check, can confirm from the two trees alone that a slice disclosed nothing outside them.
- The `pre-commit` hook and `malefica evidence commit` use the same rule, so a slice means the same whichever wrote it.
  An evidence commit's tree holds the pull request's files, so its slice discloses the runs that observed them.

## Runs on published history

- A `tdd_step` or `verify_gate` entry is also disclosed when its `head` is the commit the slice is committed on top of, or an ancestor of it.
  That commit's tree is pushed with the pull request, so the run's view of every file outside its tested content is published.
- git decides whether a `head` is in that history, as `git merge-base --is-ancestor` gives it, once for each distinct `head` in the slice's range.
- A run whose `head` is elsewhere, such as another branch or a commit a rebase rewrote, is disclosed only when its tested content includes a published path.
- This makes two ordinary flows readable to the pull request check: a rerun of the verify gate after a rebase, which sees a clean working tree, and a run made after committing, followed by `malefica evidence commit`.
- Such a slice reveals that the run happened, with its receipts, timing, and `head`.
  That `head` is in the history being pushed, so its ID is already public.
- Within a disclosed entry, each tested content item and every other value naming a path outside the published paths stays hidden.

## What a slice still reveals

- No path, file name, or content of an unpublished file leaves the machine.
  A slice reveals how many entries were hidden, and how many unpublished files each run saw, and nothing more about them.
- Each value that names a path is its own field or list item in the record ([formats/record-v1.md](../formats/record-v1.md#fields-and-kinds)), so hiding one leaves the entry's hash unchanged.
- A disclosed entry can include blob IDs of earlier versions of committed files, such as the implementation at red.
  Those versions were never published, but they are drafts of files the commit makes public.
- Hiding unpublished `files` patterns and `selector` files means a slice may not show which test or which declared files a hidden run used.
  The pull request check needs neither, because it judges content by blob ID.

## Cost

- Writing a slice needs the base commit's tree as well as the commit's own.
  The hook and `malefica evidence commit` already resolve the base to check the commit.
- Writing a slice asks git one question for each distinct `head` in its range.
