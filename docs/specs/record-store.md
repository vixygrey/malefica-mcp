---
spec: record-store
paths: [crates/malefica/src/record_store*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# The local record store

## Purpose

The writer appends entries to the local evidence record, in the format [record-format](record-format.md) sets out, and keeps the chain's head beside it.
In these requirements, the writer and the reader are as [record-format](record-format.md) defines them.
These requirements say how an append keeps the record whole after a crash or a change behind the writer's back.
[docs/formats/record-v1.md](../formats/record-v1.md#files) names the files.

## Requirements

- **STORE-1:** The writer MUST draw a fresh salt of 128 bits from the operating system's random source for every field of every entry.
  Test: `record_store::tests::every_field_of_every_entry_gets_its_own_salt`
  Why: [evidence-record](../decisions/evidence-record.md)
- **STORE-2:** If an append finds a last line with no newline, the writer MUST first append it to `.malefica/runtime/evidence.partial` and cut the record back to its last complete line, so no complete entry is cut.
  Test: `record_store::tests::a_partial_last_line_is_moved_aside_and_the_chain_continues`
  Why: [evidence-record](../decisions/evidence-record.md)
- **STORE-3:** The writer MUST refuse to append when the record no longer holds the entry its chain head, stored in `<state dir>/heads/<chain>.json`, names, with that hash.
  Test: `record_store::tests::a_record_cut_short_is_refused_against_its_head`
  Why: [evidence-record](../decisions/evidence-record.md)

## Non-goals

- Tamper-proofing: until heads are signed, someone with local access can rewrite every entry after the last head that left the machine.
- Recovering a record the writer refuses; a person moves it aside, and the next run starts a new record.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)

## History

- 2026-12-24: first recorded, from RECORD-5, RECORD-14, and RECORD-17 in [record-format](record-format.md), which it split from; STORE-1 to STORE-3 name the random source, the order of an append, and where the head is stored, after the cold read (#207).
