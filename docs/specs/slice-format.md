---
spec: slice-format
paths: [crates/malefica/src/slice*.rs, crates/malefica/src/refusal_code*.rs, crates/malefica/src/format_vectors*.rs, crates/malefica/tests/fuzz_inputs.rs, fuzz/fuzz_targets/slice_*.rs, fuzz/fuzz_targets/name.rs, docs/formats/slice-v1.md]
formats: [slice-v1]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Evidence slice format

## Purpose

An evidence slice is the part of an evidence record committed with the code it describes, disclosing only what that commit publishes.
Reviewers, CI, and tools without Malefica read slices and must verify them exactly as Malefica does.
In these requirements, the writer is any program that writes a slice, and the reader any program that reads or verifies one, Malefica or another.
The byte-level reference is [docs/formats/slice-v1.md](../formats/slice-v1.md); [docs/formats/record-v1.md](../formats/record-v1.md) defines the entries a slice holds.

## Requirements

- **SLICE-1:** The slices MUST each be the file `.malefica/evidence/<chain>-<from>-<to>.jsonl`, with `<from>` and `<to>` in decimal with no leading zeros and `<from>` not after `<to>`.
  Test: `slice::tests::file_names_are_strict`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-2:** The writer MUST cut slices from one more than the highest `<to>` among the chain's slices in the commit being made, or from 0 when there are none, through the record's last entry.
  Test: `slice::tests::the_next_slice_starts_after_the_chains_last_committed_one`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-3:** The lines of a slice MUST each be canonical JSON followed by a newline: a version 1 header naming the same chain and range as the file name, then exactly one entry for each `seq` from `<from>` to `<to>`.
  Test: `slice::tests::a_header_must_be_canonical_and_version_1`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-4:** The entries of a slice MUST each be in the record's line format with the record's hash, so a slice has exactly one byte form and reads back to the entries it was written from.
  Test: `slice::tests::a_slice_writes_and_reads_back_exactly`, `slice::prop_tests::a_slice_reads_back_and_matches_the_record`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-5:** The entries of a slice MUST form a chain, with `prev` `null` exactly when `seq` is 0.
  Test: `slice::tests::an_edited_or_reordered_entry_fails_the_chain`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-11:** The reader MUST refuse a file over 32 MiB, with over 10,000 entry lines, not counting the header, or not ending in a newline, or with a line over 8 MiB including its newline.
  Test: `slice::tests::a_slice_over_the_size_limit_is_refused_before_reading`, `slice::tests::a_line_over_the_limit_is_refused`, `format_vectors::the_slice_v1_vectors_give_their_expected_results`
  Vector: slice-v1/no-trailing-newline
  Vector: slice-v1/over-10000-entries
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-12:** The reader MUST refuse an entry that is neither a stub nor discloses `v` 1 and a known `kind`, and a disclosed entry without exactly its kind's fields, list items numbered without gaps, and every disclosed value in its shape.
  Test: `slice::tests::unknown_kinds_and_fields_and_half_hidden_entries_are_refused`, `slice::tests::every_rule_for_a_disclosed_entry_is_enforced`, `format_vectors::the_slice_v1_vectors_give_their_expected_results`
  Vector: slice-v1/kind-hidden
  Vector: slice-v1/version-hidden
  Vector: slice-v1/unknown-kind
  Vector: slice-v1/version-2
  Vector: slice-v1/field-not-of-kind
  Vector: slice-v1/field-missing
  Vector: slice-v1/list-gap
  Vector: slice-v1/value-out-of-shape
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-13:** The reader MUST refuse a disclosed path that is empty, starts with `/`, or has an empty, `.`, or `..` segment, a control character, or a segment that is `.git` or `.jj` in any case.
  Test: `slice::tests::paths_outside_the_repository_or_under_version_control_state_are_refused`, `format_vectors::the_slice_v1_vectors_give_their_expected_results`
  Vector: slice-v1/path-empty
  Vector: slice-v1/path-absolute
  Vector: slice-v1/path-dot-dot
  Vector: slice-v1/path-dot
  Vector: slice-v1/path-empty-segment
  Vector: slice-v1/path-control-character
  Vector: slice-v1/path-under-git
  Vector: slice-v1/path-under-jj-in-any-case
  Why: [evidence-slices](../decisions/evidence-slices.md), [git-only](../decisions/git-only.md)
- **SLICE-14:** The reader MUST use nothing from a slice it refuses.
  Test: `pr_check::tests::a_refused_slice_lends_its_runs_to_no_file`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-16:** The writer MUST split a range that would break a limit of SLICE-11 into consecutive slices, each holding as many entries as the limits allow.
  Test: `slice::tests::a_long_range_is_split_within_the_limits_and_an_oversized_entry_is_refused`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-17:** The writer MUST write no slice for any part of the range, and fail, when an entry's line, with its newline, is over 8 MiB.
  Test: `slice::tests::a_long_range_is_split_within_the_limits_and_an_oversized_entry_is_refused`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-20:** When the base's `evidence.share` is `"none"` or no entry follows the chain's last committed slice, the writer MUST write no slice.
  Test: `slice::tests::sharing_nothing_or_nothing_new_writes_no_slice`
  Why: [evidence-slices](../decisions/evidence-slices.md), [rules-configuration](../decisions/rules-configuration.md)
- **SLICE-21:** The reader MUST refuse a slice whose name, header, or entry count breaks SLICE-3.
  Test: `slice::tests::a_header_must_be_canonical_and_version_1`, `slice::tests::a_name_header_or_count_that_disagrees_is_refused`, `format_vectors::the_slice_v1_vectors_give_their_expected_results`
  Vector: slice-v1/not-a-slice-name
  Vector: slice-v1/header-malformed
  Vector: slice-v1/header-version-2
  Vector: slice-v1/header-not-canonical
  Vector: slice-v1/header-other-range
  Vector: slice-v1/missing-entry
  Vector: slice-v1/extra-entry
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-22:** The reader MUST refuse a slice with any entry edited, reordered, or out of the chain.
  Test: `slice::tests::an_edited_or_reordered_entry_fails_the_chain`, `slice::prop_tests::any_change_to_an_entry_line_is_refused`, `format_vectors::the_slice_v1_vectors_give_their_expected_results`
  Vector: slice-v1/edited-entry
  Vector: slice-v1/reordered-entries
  Vector: slice-v1/relinked-entry
  Vector: slice-v1/entry-not-canonical
  Vector: slice-v1/first-entry-without-prev
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **SLICE-23:** The reader MUST NOT run anything a slice holds.
  Test: `pr_check::tests::nothing_a_slice_holds_is_run`
  Why: [evidence-slices](../decisions/evidence-slices.md)

## Non-goals

- Proving who wrote a slice: nothing signs slices yet, so they are tamper-evident, not tamper-proof.

## Related decisions

- [evidence-slices](../decisions/evidence-slices.md)
- [git-only](../decisions/git-only.md)
- [project-trust](../decisions/project-trust.md)
- [evidence-record](../decisions/evidence-record.md)
- [rules-configuration](../decisions/rules-configuration.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: SLICE-1, SLICE-2, SLICE-3, SLICE-4, SLICE-6, SLICE-7, SLICE-8, SLICE-9, SLICE-10, SLICE-11, SLICE-12, SLICE-13, SLICE-14, and SLICE-15 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-6, now DISCLOSE-1, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-7, now DISCLOSE-2, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-8, now DISCLOSE-3, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-9, now DISCLOSE-4, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-10, now DISCLOSE-5, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/slice-format.md).
- 2026-12-24: SLICE-11 says the header is not an entry line, SLICE-15 says the whole merge is refused, and SLICE-11 and SLICE-15 split into SLICE-16 to SLICE-19, because each requirement should hold one testable behaviour (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-15, now MERGE-1, because merging splits into [slice-merge](slice-merge.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-18, now MERGE-2, because merging splits into [slice-merge](slice-merge.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/slice-format.md).
- 2026-12-24: retired SLICE-19, now MERGE-3, because merging splits into [slice-merge](slice-merge.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/slice-format.md).
- 2026-12-24: SLICE-2 says the last slice of a range ends at the record's last entry, SLICE-5 says `prev` is null exactly when `seq` is 0, as RECORD-16 does, and SLICE-2, SLICE-3, SLICE-5, and SLICE-14 split into SLICE-20 to SLICE-23, because each requirement should hold one testable behaviour, and after the cold read, SLICE-2, SLICE-17, and SLICE-20 say which tree, how much is refused, and that no new entry writes no slice (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/slice-format.md).
