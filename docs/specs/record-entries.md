---
spec: record-entries
paths: [crates/malefica/src/record_entry*.rs]
formats: [record-v1]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Record entries by kind

## Purpose

Each entry in the evidence record has a kind, and each kind has its own fields, encoded as [record-format](record-format.md) sets out.
In these requirements, the writer and the reader are as [record-format](record-format.md) defines them.
These requirements say how an entry's fields are laid out, which entries the reader refuses, and what a TDD step records of its test.
[docs/formats/record-v1.md](../formats/record-v1.md#fields-and-kinds) lists every kind and its fields.

## Requirements

- **ENTRY-1:** The reader of the local record MUST refuse an entry with a hidden field or a version that is missing or is not 1.
  Test: `record_entry::tests::hidden_fields_cannot_be_read_as_a_local_entry`, `record_entry::tests::other_versions_and_a_missing_version_are_refused`, `format_vectors::the_record_v1_vectors_give_their_expected_results`
  Vector: record-v1/hidden-field
  Vector: record-v1/version-2
  Vector: record-v1/version-missing
  Why: [evidence-record](../decisions/evidence-record.md)
- **ENTRY-2:** The reader MUST refuse a field that the entry's kind does not have, a list whose positions do not run from 0 without gaps, and a list stored as one field holding an array.
  Test: `record_entry::tests::fields_outside_the_kind_are_refused`, `record_entry::tests::broken_lists_are_refused`, `format_vectors::the_record_v1_vectors_give_their_expected_results`
  Vector: record-v1/field-not-of-kind
  Vector: record-v1/list-gap
  Vector: record-v1/list-as-array
  Why: [evidence-record](../decisions/evidence-record.md)
- **ENTRY-3:** The writer MUST store a list one item per field, named by its position after a dot, with no leading zeros and never by its content, and an empty list as no fields.
  Type: privacy
  Source: ISO/IEC 27001:2022
  Test: `record_entry::tests::lists_become_one_field_per_item_and_empty_lists_none`
  Why: [evidence-record](../decisions/evidence-record.md)
- **ENTRY-4:** When the writer writes a red `tdd_step` entry, the writer MUST set its `selector` field to an object holding: `file`, the test file's path relative to the repository root; `name`, the SHA-256 of the test name in UTF-8, or `null` when red was given no name; `blob`, the blob ID `git hash-object --path` gives for the test file's working-tree content; and `bytes`, that file's size in bytes, both taken when red ran.
  Test: `record_entry::tests::a_red_selector_keeps_the_name_only_as_a_digest_and_matches_exactly`, `tdd_step::tests::a_full_cycle_runs_red_then_green_then_refactor`
  Why: [red-records](../decisions/red-records.md)
- **ENTRY-5:** When the writer writes a red `tdd_step` entry, the writer MUST list in its `markers` one `{"path", "count"}` item for each file red scanned for skip markers, including those with a count of 0, sorted by `path` in ascending byte order.
  Test: `tdd_step::tests::red_records_its_test_and_markers_and_green_and_refactor_neither`
  Why: [red-records](../decisions/red-records.md)
- **ENTRY-6:** When the writer writes a green or refactor `tdd_step` entry, the writer MUST set its `selector` to `null` and write no `markers` fields.
  Test: `tdd_step::tests::red_records_its_test_and_markers_and_green_and_refactor_neither`
  Why: [red-records](../decisions/red-records.md)

## Non-goals

- Hiding a list's length, or which field names an entry has, when its fields are hidden.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [red-records](../decisions/red-records.md)

## History

- 2026-12-24: first recorded, from RECORD-9, RECORD-10, and RECORD-6's rule for lists in [record-format](record-format.md), which it split from; ENTRY-1 names a missing version, after the cold read (#207).
- 2026-12-26: ENTRY-4 to ENTRY-6 added, from the red-records design, which folds into its record and this spec (#220); [the old text](https://github.com/vixygrey/malefica-mcp/blob/0642a7ae4a88b0dca4217856ede2bb3f84fc9205/docs/specs/record-entries.md).
