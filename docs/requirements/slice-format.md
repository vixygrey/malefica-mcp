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
- **SLICE-11:** The reader MUST refuse a file over 32 MiB, with over 10,000 entry lines, not counting the header, or not ending in a newline, or with a line over 8 MiB including its newline.
  Test: `slice::tests::a_slice_over_the_size_limit_is_refused_before_reading`, `slice::tests::a_line_over_the_limit_is_refused`
- **SLICE-12:** The reader MUST refuse an entry that is neither a stub nor discloses `v` 1 and a known `kind`, and a disclosed entry without exactly its kind's fields, list items numbered without gaps, and every disclosed value in its shape.
  Test: `slice::tests::unknown_kinds_and_fields_and_half_hidden_entries_are_refused`, `slice::tests::every_rule_for_a_disclosed_entry_is_enforced`
- **SLICE-13:** The reader MUST refuse a disclosed path that is empty, starts with `/`, or has an empty, `.`, or `..` segment, a control character, or a segment that is `.git` or `.jj` in any case.
  Test: `slice::tests::paths_outside_the_repository_or_under_version_control_state_are_refused`
- **SLICE-14:** The reader MUST use nothing from a slice it refuses, and MUST NOT run anything a slice holds.
  Test: `pr_check::tests::a_refused_slice_lends_its_runs_to_no_file`, `pr_check::tests::nothing_a_slice_holds_is_run`
- **SLICE-15:** When the reader merges slices by `seq`, the reader MUST refuse the whole merge if copies of an entry differ in `prev`, `hash`, field names, or a disclosed value's digest, if entries whose `seq` differ by 1 do not chain, or if slices of one chain have headers with different `root` values.
  Test: `chain_merge::tests::slices_with_gaps_merge_and_disagreeing_copies_do_not`
- **SLICE-16:** The writer MUST split a range that would break a limit of SLICE-11 into consecutive slices, each holding as many entries as the limits allow.
  Test: `slice::tests::a_long_range_is_split_within_the_limits_and_an_oversized_entry_is_refused`
- **SLICE-17:** The writer MUST write no slice, and fail, when an entry's line, with its newline, is over 8 MiB.
  Test: `slice::tests::a_long_range_is_split_within_the_limits_and_an_oversized_entry_is_refused`
- **SLICE-18:** When the reader merges copies of an entry, the merged entry MUST disclose each field that any copy discloses.
  Test: `chain_merge::tests::overlapping_slices_merge_with_the_disclosed_copy_winning`
- **SLICE-19:** When the reader merges slices whose ranges leave gaps in `seq`, the reader MUST merge them, gaps included.
  Test: `chain_merge::tests::slices_with_gaps_merge_and_disagreeing_copies_do_not`

## Non-goals

- Proving who wrote a slice: nothing signs slices yet, so they are tamper-evident, not tamper-proof.
- Complete chains: slices on different branches may overlap, and a merge may have gaps.

## Related decisions

- [evidence-slices](../decisions/evidence-slices.md)
- [git-only](../decisions/git-only.md)
- [project-trust](../decisions/project-trust.md)
- [evidence-record](../decisions/evidence-record.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: SLICE-1, SLICE-2, SLICE-3, SLICE-4, SLICE-6, SLICE-7, SLICE-8, SLICE-9, SLICE-10, SLICE-11, SLICE-12, SLICE-13, SLICE-14, and SLICE-15 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-6, now DISCLOSE-1, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-7, now DISCLOSE-2, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-8, now DISCLOSE-3, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-9, now DISCLOSE-4, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-10, now DISCLOSE-5, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: SLICE-11 says the header is not an entry line, SLICE-15 says the whole merge is refused, and SLICE-11 and SLICE-15 split into SLICE-16 to SLICE-19, because each requirement should hold one testable behaviour (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/slice-format.md).
