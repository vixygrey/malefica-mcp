---
area: slice-disclosure
paths: [crates/malefica/src/disclosure*.rs]
anchored: true
---

# What an evidence slice discloses

## Purpose

An evidence slice discloses the entries that bear on what its commit publishes, and hides everything else, so a public commit never reveals an unpublished path.
In these requirements, the writer is any program that writes a slice, as in [slice-format](slice-format.md); [docs/formats/slice.md](../formats/slice.md) is the byte-level reference.

## Requirements

- **DISCLOSE-1:** The published paths of a slice MUST be every path in the tree of the commit it is committed in and in the tree of the base commit its settings came from, with the parent commit's tree in the base's place when no base is chosen.
  Test: `disclosure::tests::published_paths_are_every_path_in_each_tree`
- **DISCLOSE-2:** The writer MUST disclose a `tdd_step` or `verify_gate` entry whose tested content includes a published path, a `refused` entry with a published path among its `paths`, a `task` entry with the key of a disclosed `tdd_step` entry, and a `bug` entry whose `red` is the `seq` of a disclosed `tdd_step` entry.
  Every entry no rule discloses MUST be a stub, with every field hidden.
  Test: `disclosure::tests::entries_that_bear_on_published_paths_are_disclosed_and_others_are_stubs`, `disclosure::tests::a_task_is_disclosed_with_its_cycle_and_a_bug_with_its_red_step`
- **DISCLOSE-3:** The writer MUST also disclose a `tdd_step` or `verify_gate` entry whose `head` is the commit the slice is committed on top of or an ancestor of it, and MUST always disclose `opened`, `trusted`, and `detected` entries.
  Test: `disclosure::tests::a_run_on_published_history_is_disclosed_with_unpublished_paths_still_hidden`, `disclosure::tests::a_trust_grant_is_always_disclosed`
- **DISCLOSE-4:** The writer MUST hide, in each disclosed entry, every value that names a path that is not published, including each item of `files` that is not exactly a published path.
  An unpublished path, or an unpublished file's blob ID, MUST NOT appear anywhere in a slice.
  Test: `disclosure::tests::within_a_disclosed_entry_every_unpublished_path_is_hidden`, `disclosure::prop_tests::nothing_about_an_unpublished_path_appears_in_a_slice`
- **DISCLOSE-5:** The writer MUST hide `date` when `evidence.time` is `"none"`, `time` unless `evidence.time` is `"full"`, and a refusal's `reason` when `evidence.refusals` is `"check-only"`, and MUST disclose every other field of a disclosed entry.
  Test: `disclosure::tests::the_evidence_settings_hide_times_and_reasons`

## Non-goals

- Hiding that an entry exists: a stub still shows that it was there, and its field names.

## Related decisions

- [slice-disclosure](../decisions/slice-disclosure.md)
- [evidence-slices](../decisions/evidence-slices.md)

## History

- 2026-12-24: first recorded, from SLICE-6 to SLICE-10 in [slice-format](slice-format.md), which it split from (#203).
