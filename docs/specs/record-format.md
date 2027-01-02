---
spec: record-format
paths: [crates/malefica/src/record_hash*.rs, crates/malefica/src/refusal_code*.rs, crates/malefica/src/format_vectors*.rs, docs/formats/record-v1.md]
formats: [record-v1]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Evidence record format

## Purpose

The evidence record is the hash-chained log of what Malefica observed in one worktree, encoded so that anyone can check a record or an evidence slice without Malefica.
Writers and verifiers of records and slices follow these requirements: in them, the writer is any program that writes a record or a slice, and the reader any program that reads or verifies either, Malefica or another; [docs/formats/record-v1.md](../formats/record-v1.md) gives the byte-level encoding, field tables, and worked examples.

## Requirements

- **RECORD-1:** The canonical JSON form that RFC 8785 defines MUST be the form of every entry line, field digest input, and entry hash input.
  Test: `record_hash::tests::canonical_json_matches_the_rfc_8785_examples`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-2:** The numbers in the record MUST be integers from -9007199254740991 to 9007199254740991, with no fraction and no exponent.
  Test: `record_hash::tests::only_safe_integers_are_record_values`, `record_hash::tests::lines_with_bad_salts_digests_or_seq_break_the_encoding`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-3:** The record MUST be a JSON Lines file in which each line is the canonical JSON of one entry, followed by a newline.
  Test: `record_hash::tests::lines_that_are_not_canonical_are_refused`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-4:** The entries MUST each have exactly the keys `seq`, `prev`, `hash`, and `fields`, and each field MUST be either disclosed, holding `salt` and `value`, or hidden, holding only `digest`.
  Test: `record_hash::tests::lines_outside_the_entry_shape_are_malformed`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-6:** The field names MUST each be lowercase ASCII letters, digits, and `_`, starting with a letter, and a list item's name adds `.` and its position, as [ENTRY-3](record-entries.md) sets out.
  Test: `record_hash::tests::field_names_follow_the_naming_rule`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-7:** The digest of a field MUST be the SHA-256 of the canonical JSON of `[salt, name, value]`.
  Test: `record_hash::tests::an_entry_hash_covers_the_digests_prev_and_seq`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-8:** The reader MUST verify a whole record when, and only when, its first entry has `seq` 0 and `prev` null, each later entry's `seq` is one more and its `prev` is the previous hash, and each hash matches the one computed from the entry.
  Test: `record_hash::tests::removed_reordered_and_relinked_entries_break_the_chain`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-16:** When the reader verifies part of a record from any entry, the reader MUST require that entry to have `prev` null exactly when its `seq` is 0.
  Test: `record_hash::tests::part_of_a_chain_verifies_from_anywhere`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-18:** The writer MUST return an error, and write nothing, rather than write a number that RECORD-2 doesn't allow.
  Test: `record_hash::tests::only_safe_integers_are_record_values`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-19:** The reader MUST refuse to read a number that RECORD-2 doesn't allow.
  Test: `record_hash::tests::only_safe_integers_are_record_values`, `record_hash::tests::lines_with_bad_salts_digests_or_seq_break_the_encoding`, `format_vectors::the_record_v1_vectors_give_their_expected_results`
  Vector: record-v1/fraction
  Vector: record-v1/exponent
  Vector: record-v1/above-safe-range
  Vector: record-v1/below-safe-range
  Vector: record-v1/seq-above-safe-range
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-20:** The reader MUST refuse a line in any other byte form than RECORD-3's, such as extra whitespace, another key order, or another spelling of a value.
  Test: `record_hash::tests::lines_that_are_not_canonical_are_refused`, `format_vectors::the_record_v1_vectors_give_their_expected_results`
  Vector: record-v1/extra-whitespace
  Vector: record-v1/key-order
  Vector: record-v1/escaped-character
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-21:** The salts MUST each be 32 lowercase hexadecimal characters, and the digests and hashes 64.
  Test: `record_hash::tests::lines_with_bad_salts_digests_or_seq_break_the_encoding`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RECORD-22:** The hash of an entry MUST be the SHA-256 of the canonical JSON of `{"digests": {<name>: <digest>, ...}, "prev": <prev>, "seq": <seq>}`, with the digest of every field, disclosed or hidden, so hiding a field leaves the hash unchanged.
  Test: `record_hash::tests::an_entry_hash_covers_the_digests_prev_and_seq`, `record_hash::tests::hiding_a_field_keeps_the_hash_and_the_line_readable`
  Why: [evidence-record](../decisions/evidence-record.md)

## Non-goals

- Showing that entries were cut from the end of a chain; heads kept outside the repository and in commit trailers cover that ([evidence-record](../decisions/evidence-record.md)).
- Tamper-proofing: until heads are signed, someone with local access can rewrite every entry after the last head that left the machine.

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
- 2026-12-24: retired RECORD-5, now STORE-1, because the record store splits into [record-store](record-store.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-14, now STORE-2, because the record store splits into [record-store](record-store.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-17, now STORE-3, because the record store splits into [record-store](record-store.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-15, now HEAD-1 to HEAD-4, because heads and trailers split into [record-heads](record-heads.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-9, now ENTRY-1, because entries by kind split into [record-entries](record-entries.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2026-12-24: retired RECORD-10, now ENTRY-2, because entries by kind split into [record-entries](record-entries.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2026-12-24: RECORD-2, RECORD-3, RECORD-4, RECORD-6, and RECORD-7 split into RECORD-18 to RECORD-22, and ENTRY-3, because each requirement should hold one testable behaviour, and after the cold read, RECORD-6 names a list item's `.` and position, and RECORD-22 gives the hash input's shape (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/record-format.md).
- 2027-01-01: RECORD-18 says the writer returns an error rather than "MUST refuse", because in a format spec MUST refuse is the reader refusing one input file, which a vector can show, and a writer's refusal can't be (#187); [the old text](https://github.com/vixygrey/malefica-mcp/blob/ee19bab126d075441c4978df6a1500561c00a493/docs/specs/record-format.md).
