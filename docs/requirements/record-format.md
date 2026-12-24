---
area: record-format
paths: [crates/malefica/src/record_hash*.rs, crates/malefica/src/record_entry*.rs, crates/malefica/src/record_store*.rs, crates/malefica/src/record_trailer*.rs, crates/malefica/src/record_verify*.rs, docs/formats/record.md]
anchored: true
---

# Evidence record format

## Purpose

The evidence record is the hash-chained log of what Malefica observed in one worktree, encoded so that anyone can check a record or an evidence slice without Malefica.
Writers and verifiers of records and slices follow these requirements: in them, the writer is any program that writes a record or a slice, and the reader any program that reads or verifies either, Malefica or another; [docs/formats/record.md](../formats/record.md) gives the byte-level encoding, field tables, and worked examples.

## Requirements

- **RECORD-1:** The canonical JSON form that RFC 8785 defines MUST be the form of every entry line, field digest input, and entry hash input.
  Test: `record_hash::tests::canonical_json_matches_the_rfc_8785_examples`
- **RECORD-2:** The record values MUST hold no fractional or exponent numbers, and every integer MUST lie between -9007199254740991 and 9007199254740991; the writer MUST refuse to write any other number, and the reader MUST refuse to read one.
  Test: `record_hash::tests::only_safe_integers_are_record_values`, `record_hash::tests::lines_with_bad_salts_digests_or_seq_break_the_encoding`
- **RECORD-3:** The record MUST be a JSON Lines file in which each line is the canonical JSON of one entry, followed by a newline.
  The reader MUST refuse a line in any other byte form, such as extra whitespace, another key order, or another spelling of a value.
  Test: `record_hash::tests::lines_that_are_not_canonical_are_refused`
- **RECORD-4:** The entries MUST each have exactly the keys `seq`, `prev`, `hash`, and `fields`, and each field MUST be either disclosed, holding `salt` and `value`, or hidden, holding only `digest`.
  Salts MUST be 32 lowercase hexadecimal characters, and digests and hashes MUST be 64 lowercase hexadecimal characters.
  Test: `record_hash::tests::lines_outside_the_entry_shape_are_malformed`, `record_hash::tests::lines_with_bad_salts_digests_or_seq_break_the_encoding`
- **RECORD-5:** The writer MUST draw a fresh salt of 128 random bits for every field of every entry.
  Test: `record_store::tests::every_field_of_every_entry_gets_its_own_salt`
- **RECORD-6:** The field names MUST each be lowercase ASCII letters, digits, and `_`, starting with a letter.
  A list MUST be stored one item per field, named by its position after a dot with no leading zeros and never by its content, and an empty list MUST have no fields.
  Test: `record_hash::tests::field_names_follow_the_naming_rule`, `record_entry::tests::lists_become_one_field_per_item_and_empty_lists_none`
- **RECORD-7:** The digest of a field MUST be the SHA-256 of the canonical JSON of `[salt, name, value]`, and an entry's hash MUST be the SHA-256 of the canonical JSON of `{"digests", "prev", "seq"}` over the digest of every field, disclosed or hidden.
  Hiding a field MUST therefore leave the entry's hash unchanged.
  Test: `record_hash::tests::an_entry_hash_covers_the_digests_prev_and_seq`, `record_hash::tests::hiding_a_field_keeps_the_hash_and_the_line_readable`
- **RECORD-8:** The reader MUST verify a whole record when, and only when, its first entry has `seq` 0 and `prev` null, each later entry's `seq` is one more and its `prev` is the previous hash, and each hash matches the one computed from the entry.
  Test: `record_hash::tests::removed_reordered_and_relinked_entries_break_the_chain`
- **RECORD-9:** The reader of the local record MUST refuse an entry with a hidden field or a version other than 1.
  Test: `record_entry::tests::hidden_fields_cannot_be_read_as_a_local_entry`, `record_entry::tests::other_versions_and_a_missing_version_are_refused`
- **RECORD-10:** The reader MUST refuse a field that the entry's kind does not have, a list whose positions do not run from 0 without gaps, and a list stored as one field holding an array.
  Test: `record_entry::tests::fields_outside_the_kind_are_refused`, `record_entry::tests::broken_lists_are_refused`
- **RECORD-14:** If an append finds a last line with no newline, the writer MUST move it to the end of `.malefica/runtime/evidence.partial` rather than cut any complete entry.
  Test: `record_store::tests::a_partial_last_line_is_moved_aside_and_the_chain_continues`
- **RECORD-15:** The writer MUST write a head as chain ID, `seq`, and hash separated by single spaces, with no leading zeros in `seq`, and the reader MUST NOT read a head in any other spelling.
  The reader MUST count, not check, a `Malefica-Record` trailer that names another chain, and MUST fail a head given with `--head` that names another chain.
  Test: `record_trailer::tests::heads_in_other_forms_are_not_read`, `record_verify::tests::trailers_for_other_records_are_counted_and_bad_ones_reported`, `record_verify::tests::heads_given_on_the_command_line_must_name_this_record`
- **RECORD-16:** When the reader verifies part of a record from any entry, the reader MUST require that entry to have `prev` null exactly when its `seq` is 0.
  Test: `record_hash::tests::part_of_a_chain_verifies_from_anywhere`
- **RECORD-17:** The writer MUST refuse to append when the record no longer holds the entry its stored chain head names, with that hash.
  Test: `record_store::tests::a_record_cut_short_is_refused_against_its_head`

## Non-goals

- Showing that entries were cut from the end of a chain; heads kept outside the repository and in commit trailers cover that ([evidence-record](../decisions/evidence-record.md)).
- Tamper-proofing: until heads are signed, someone with local access can rewrite every entry after the last head that left the machine.
- Hiding a list's length, or which field names an entry has, when its fields are hidden.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [evidence-slices](../decisions/evidence-slices.md)
- [red-records](../decisions/red-records.md)
- [project-trust](../decisions/project-trust.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: RECORD-1, RECORD-2, RECORD-4, RECORD-5, RECORD-6, RECORD-7, RECORD-8, RECORD-9, RECORD-10, RECORD-11, RECORD-13, RECORD-14, and RECORD-15 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-11, now INPUT-1, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-12, now INPUT-2, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-13, now INPUT-3, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/record-format.md).
- 2026-12-24: RECORD-8 states an exact condition, RECORD-14 names where a partial line goes, and RECORD-8 and RECORD-14 split into RECORD-16 and RECORD-17, because each requirement should hold one testable behaviour (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/record-format.md).
