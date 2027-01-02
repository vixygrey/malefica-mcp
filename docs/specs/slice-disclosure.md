---
spec: slice-disclosure
paths: [crates/malefica/src/disclosure*.rs]
anchored: true
type: privacy
sources: [ISO/IEC 27001:2022]
---

# What an evidence slice discloses

## Purpose

An evidence slice discloses the entries that bear on what its commit publishes, and hides everything else, so a public commit never reveals an unpublished path.
In these requirements, the writer is any program that writes a slice, as in [slice-format](slice-format.md); [docs/formats/slice-v1.md](../formats/slice-v1.md) is the byte-level reference.

## Requirements

- **DISCLOSE-1:** The published paths of a slice MUST be every file path, a blob, symlink, or submodule, in the tree of the commit it is committed in and in the tree of the base commit its settings came from, or, when no base is chosen, in the tree of that commit's first parent, so a root commit with no base publishes only its own tree.
  Test: `disclosure::tests::published_paths_are_every_path_in_each_tree`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-2:** The writer MUST disclose a `tdd_step` or `verify_gate` entry whose tested content includes a published path.
  Test: `disclosure::tests::entries_that_bear_on_published_paths_are_disclosed_and_others_are_stubs`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-3:** The writer MUST disclose a `tdd_step` or `verify_gate` entry whose `head` is the first parent of the commit the slice is committed in, or an ancestor of that first parent.
  Test: `disclosure::tests::a_run_on_published_history_is_disclosed_with_unpublished_paths_still_hidden`, `disclosure::tests::history_heads_are_the_runs_heads_that_are_the_tip_or_its_ancestors`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-4:** The writer MUST hide, in each disclosed entry, every value that names a path that is not published, including each item of `files` that is not exactly a published path.
  Test: `disclosure::tests::within_a_disclosed_entry_every_unpublished_path_is_hidden`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-5:** The writer MUST hide `date` when `evidence.time` is `"none"`, and `time` unless `evidence.time` is `"full"`.
  Test: `disclosure::tests::the_evidence_settings_hide_times_and_reasons`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **DISCLOSE-6:** The writer MUST disclose a `refused` entry with a published path among its `paths`.
  Test: `disclosure::tests::entries_that_bear_on_published_paths_are_disclosed_and_others_are_stubs`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-7:** The writer MUST disclose a `task` entry whose `key` is the `key` of a disclosed `tdd_step` entry.
  Test: `disclosure::tests::a_task_is_disclosed_with_its_cycle_and_a_bug_with_its_red_step`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-8:** The writer MUST disclose a `bug` entry whose `red` is the `seq` of a disclosed `tdd_step` entry.
  Test: `disclosure::tests::a_task_is_disclosed_with_its_cycle_and_a_bug_with_its_red_step`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-9:** The writer MUST disclose every `opened`, `trusted`, and `detected` entry.
  Test: `disclosure::tests::a_trust_grant_is_always_disclosed`, `disclosure::tests::a_detected_entry_is_always_disclosed_and_reads_back`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-10:** The writer MUST write every entry that no rule discloses as a stub, with every field hidden.
  Test: `disclosure::tests::entries_that_bear_on_published_paths_are_disclosed_and_others_are_stubs`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-11:** The slice MUST NOT hold an unpublished path, or an unpublished file's blob ID, anywhere.
  Test: `disclosure::prop_tests::nothing_about_an_unpublished_path_appears_in_a_slice`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)
- **DISCLOSE-12:** The writer MUST hide a `refused` entry's `reason` when `evidence.refusals` is `"check-only"`.
  Test: `disclosure::tests::the_evidence_settings_hide_times_and_reasons`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **DISCLOSE-13:** The writer MUST disclose every field of a disclosed entry that no other rule hides.
  Test: `disclosure::tests::within_a_disclosed_entry_every_unpublished_path_is_hidden`, `disclosure::tests::a_published_test_file_and_declared_file_stay_disclosed`
  Why: [slice-disclosure](../decisions/slice-disclosure.md)

## Non-goals

- Hiding that an entry exists: a stub still shows that it was there, and its field names.

## Related decisions

- [slice-disclosure](../decisions/slice-disclosure.md)
- [evidence-slices](../decisions/evidence-slices.md)
- [rules-configuration](../decisions/rules-configuration.md)

## History

- 2026-12-24: first recorded, from SLICE-6 to SLICE-10 in [slice-format](slice-format.md), which it split from (#203).
- 2026-12-24: DISCLOSE-1 and DISCLOSE-3 name the first parent and the root commit, and DISCLOSE-2 to DISCLOSE-5 split into DISCLOSE-6 to DISCLOSE-13, because each requirement should hold one testable behaviour (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/slice-disclosure.md).
