---
spec: record-heads
paths: [crates/malefica/src/record_trailer*.rs, crates/malefica/src/record_verify*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Record heads and trailers

## Purpose

A head names the last entry of a chain, and a `Malefica-Record` commit trailer carries one, so a verifier can tell whether entries were cut from a record's end.
In these requirements, the writer and the reader are as [record-format](record-format.md) defines them.
These requirements say how a head is spelled, and how a verifier treats heads that name another chain.
[docs/formats/record-v1.md](../formats/record-v1.md#heads-and-the-trailer) is the byte-level reference.

## Requirements

- **HEAD-1:** The writer MUST write a head as chain ID, `seq`, and hash, separated by single spaces, with no leading zeros in `seq`.
  Test: `record_trailer::tests::heads_in_other_forms_are_not_read`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HEAD-2:** The reader MUST NOT read a head in any spelling but HEAD-1's.
  Test: `record_trailer::tests::heads_in_other_forms_are_not_read`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HEAD-3:** The reader MUST report how many `Malefica-Record` trailers name another chain, and check none of them.
  Test: `record_verify::tests::trailers_for_other_records_are_counted_and_bad_ones_reported`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HEAD-4:** The reader MUST fail verification when a head given with `--head` names another chain.
  Test: `record_verify::tests::heads_given_on_the_command_line_must_name_this_record`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HEAD-5:** The reader MUST fail verification when a `Malefica-Record` trailer is not a head in HEAD-1's spelling.
  Test: `record_verify::tests::trailers_for_other_records_are_counted_and_bad_ones_reported`
  Why: [evidence-record](../decisions/evidence-record.md)

## Non-goals

- Signing heads; until they are signed, a head shows only that entries existed, not who wrote them.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [git-only](../decisions/git-only.md)

## History

- 2026-12-24: first recorded, from RECORD-15 in [record-format](record-format.md), which it split from; HEAD-3 and HEAD-4 say what the verifier reports, and HEAD-5 states the refusal of an unreadable trailer that HEAD-3's test already checks, after the cold read (#207).
