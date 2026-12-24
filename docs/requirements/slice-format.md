---
area: slice-format
paths: [crates/malefica/src/slice*.rs, crates/malefica/tests/fuzz_inputs.rs, fuzz/fuzz_targets/slice_*.rs, fuzz/fuzz_targets/name.rs, docs/formats/slice.md]
anchored: true
---

# Evidence slice format

## Purpose

An evidence slice is the part of an evidence record committed with the code it describes, disclosing only what that commit publishes.
Reviewers, CI, and tools without Malefica read slices and must verify them exactly as Malefica does.
In these requirements, the writer is any program that writes a slice, and the reader any program that reads or verifies one, Malefica or another.
The byte-level reference is [docs/formats/slice.md](../formats/slice.md); [docs/formats/record.md](../formats/record.md) defines the entries a slice holds.

## Requirements

- **SLICE-1:** The slices MUST each be the file `.malefica/evidence/<chain>-<from>-<to>.jsonl`, with `<from>` and `<to>` in decimal with no leading zeros and `<from>` not after `<to>`.
  Test: `slice::tests::file_names_are_strict`
- **SLICE-2:** The writer MUST start a slice at one more than the highest `<to>` among the chain's slices in the tree it is committed in, or at 0 when there are none, and end it at the record's last entry.
  It MUST write no slice when `evidence.share` is `"none"`.
  Test: `slice::tests::the_next_slice_starts_after_the_chains_last_committed_one`, `slice::tests::sharing_nothing_or_nothing_new_writes_no_slice`
- **SLICE-3:** The lines of a slice MUST each be canonical JSON followed by a newline: a version 1 header naming the same chain and range as the file name, then exactly one entry for each `seq` from `<from>` to `<to>`.
  The reader MUST refuse a slice whose name, header, or entry count breaks this.
  Test: `slice::tests::a_header_must_be_canonical_and_version_1`, `slice::tests::a_name_header_or_count_that_disagrees_is_refused`
- **SLICE-4:** The entries of a slice MUST each be in the record's line format with the record's hash, so a slice has exactly one byte form and reads back to the entries it was written from.
  Test: `slice::tests::a_slice_writes_and_reads_back_exactly`, `slice::prop_tests::a_slice_reads_back_and_matches_the_record`
- **SLICE-5:** The entries MUST form a chain, with `prev` `null` only when `seq` is 0, and the reader MUST refuse a slice with any entry edited, reordered, or out of the chain.
  Test: `slice::tests::an_edited_or_reordered_entry_fails_the_chain`, `slice::prop_tests::any_change_to_an_entry_line_is_refused`
- **SLICE-6:** The published paths of a slice MUST be every path in the tree of the commit it is committed in and in the tree of the base commit its settings came from, with the parent commit's tree in the base's place when no base is chosen.
  Test: `disclosure::tests::published_paths_are_every_path_in_each_tree`
- **SLICE-7:** The writer MUST disclose a `tdd_step` or `verify_gate` entry whose tested content includes a published path, a `refused` entry with a published path among its `paths`, a `task` entry with the key of a disclosed `tdd_step` entry, and a `bug` entry whose `red` is one.
  Every entry no rule discloses MUST be a stub, with every field hidden.
  Test: `disclosure::tests::entries_that_bear_on_published_paths_are_disclosed_and_others_are_stubs`, `disclosure::tests::a_task_is_disclosed_with_its_cycle_and_a_bug_with_its_red_step`
- **SLICE-8:** The writer MUST also disclose a `tdd_step` or `verify_gate` entry whose `head` is the commit the slice is committed on top of or an ancestor of it, and MUST always disclose `opened`, `trusted`, and `detected` entries.
  Test: `disclosure::tests::a_run_on_published_history_is_disclosed_with_unpublished_paths_still_hidden`, `disclosure::tests::a_trust_grant_is_always_disclosed`
- **SLICE-9:** The writer MUST hide, in each disclosed entry, every value that names a path that is not published, including each item of `files` that is not exactly a published path.
  An unpublished path, or an unpublished file's blob ID, MUST NOT appear anywhere in a slice.
  Test: `disclosure::tests::within_a_disclosed_entry_every_unpublished_path_is_hidden`, `disclosure::prop_tests::nothing_about_an_unpublished_path_appears_in_a_slice`
- **SLICE-10:** The writer MUST hide `date` when `evidence.time` is `"none"`, `time` unless `evidence.time` is `"full"`, and a refusal's `reason` when `evidence.refusals` is `"check-only"`, and MUST disclose every other field of a disclosed entry.
  Test: `disclosure::tests::the_evidence_settings_hide_times_and_reasons`
- **SLICE-11:** The reader MUST refuse a file over 32 MiB, over 10,000 entries, or not ending in a newline, or with a line over 8 MiB including its newline.
  The writer MUST split a range that would break a limit into consecutive slices, and refuse an entry longer than a line may be.
  Test: `slice::tests::a_slice_over_the_size_limit_is_refused_before_reading`, `slice::tests::a_line_over_the_limit_is_refused`, `slice::tests::a_long_range_is_split_within_the_limits_and_an_oversized_entry_is_refused`
- **SLICE-12:** The reader MUST refuse an entry that is neither a stub nor discloses `v` 1 and a known `kind`, and a disclosed entry without exactly its kind's fields, list items numbered without gaps, and every disclosed value in its shape.
  Test: `slice::tests::unknown_kinds_and_fields_and_half_hidden_entries_are_refused`, `slice::tests::every_rule_for_a_disclosed_entry_is_enforced`
- **SLICE-13:** The reader MUST refuse a disclosed path that is empty, starts with `/`, or has an empty, `.`, or `..` segment, a control character, or a segment that is `.git` or `.jj` in any case.
  Test: `slice::tests::paths_outside_the_repository_or_under_version_control_state_are_refused`
- **SLICE-14:** The reader MUST use nothing from a slice it refuses, and MUST NOT run anything a slice holds.
  Test: `pr_check::tests::a_refused_slice_lends_its_runs_to_no_file`, `pr_check::tests::nothing_a_slice_holds_is_run`
- **SLICE-15:** When the reader merges slices by `seq`, the reader MUST refuse copies that differ in `prev`, `hash`, field names, or a disclosed value's digest, neighbours that do not chain, and slices naming different root commits.
  It MUST disclose a field any copy discloses, and allow gaps.
  Test: `slice::tests::slices_with_gaps_merge_and_disagreeing_copies_do_not`, `slice::tests::overlapping_slices_merge_with_the_disclosed_copy_winning`

## Non-goals

- Proving who wrote a slice: nothing signs slices yet, so they are tamper-evident, not tamper-proof.
- Hiding that an entry exists: a stub still shows that it was there, and its field names.
- Complete chains: slices on different branches may overlap, and a merge may have gaps.

## Related decisions

- [evidence-slices](../decisions/evidence-slices.md)
- [slice-disclosure](../decisions/slice-disclosure.md)
- [git-only](../decisions/git-only.md)
- [project-trust](../decisions/project-trust.md)
- [evidence-record](../decisions/evidence-record.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: SLICE-1, SLICE-2, SLICE-3, SLICE-4, SLICE-6, SLICE-7, SLICE-8, SLICE-9, SLICE-10, SLICE-11, SLICE-12, SLICE-13, SLICE-14, and SLICE-15 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/slice-format.md).
