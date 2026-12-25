---
area: record-entries
paths: [crates/malefica/src/record_entry*.rs]
anchored: true
---

# Record entries by kind

## Purpose

Each entry in the evidence record has a kind, and each kind has its own fields, encoded as [record-format](record-format.md) sets out.
In these requirements, the writer and the reader are as [record-format](record-format.md) defines them.
These requirements say how an entry's fields are laid out and which entries the reader refuses.
[docs/formats/record.md](../formats/record.md#fields-and-kinds) lists every kind and its fields.

## Requirements

- **ENTRY-1:** The reader of the local record MUST refuse an entry with a hidden field or a version that is missing or is not 1.
  Test: `record_entry::tests::hidden_fields_cannot_be_read_as_a_local_entry`, `record_entry::tests::other_versions_and_a_missing_version_are_refused`
- **ENTRY-2:** The reader MUST refuse a field that the entry's kind does not have, a list whose positions do not run from 0 without gaps, and a list stored as one field holding an array.
  Test: `record_entry::tests::fields_outside_the_kind_are_refused`, `record_entry::tests::broken_lists_are_refused`
- **ENTRY-3:** The writer MUST store a list one item per field, named by its position after a dot, with no leading zeros and never by its content, and an empty list as no fields.
  Test: `record_entry::tests::lists_become_one_field_per_item_and_empty_lists_none`

## Non-goals

- Hiding a list's length, or which field names an entry has, when its fields are hidden.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [red-records](../decisions/red-records.md)

## History

- 2026-12-24: first recorded, from RECORD-9, RECORD-10, and RECORD-6's rule for lists in [record-format](record-format.md), which it split from; ENTRY-1 names a missing version, after the cold read (#207).
