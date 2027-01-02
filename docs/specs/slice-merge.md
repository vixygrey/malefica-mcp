---
spec: slice-merge
paths: [crates/malefica/src/chain_merge*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Merging slices

## Purpose

Slices of one chain come from different commits and branches, so a reader merges them by `seq` before it reads any evidence from them.
In these requirements, the writer and the reader are as [slice-format](slice-format.md) defines them.
These requirements say when a merge is refused, and what the merged chain holds.
The slices are as [slice-format](slice-format.md) sets out, and [docs/formats/slice-v1.md](../formats/slice-v1.md#merging) is the byte-level reference.

## Requirements

- **MERGE-1:** When the reader merges slices by `seq`, the reader MUST refuse the whole merge, using nothing from any of its slices, if copies of an entry differ in `prev`, `hash`, field names, or a field's digest under [RECORD-7](record-format.md), if entries whose `seq` differ by 1 do not chain, or if headers naming the same chain name different root commits in `root`.
  Test: `chain_merge::tests::slices_with_gaps_merge_and_disagreeing_copies_do_not`, `chain_merge::tests::neighbouring_entries_from_different_slices_must_chain`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **MERGE-2:** When the reader merges copies of an entry, the merged entry MUST disclose each field that any copy discloses.
  Test: `chain_merge::tests::overlapping_slices_merge_with_the_disclosed_copy_winning`, `chain_merge::prop_tests::merging_is_independent_of_order`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **MERGE-3:** When the reader merges slices whose ranges leave gaps in `seq`, the reader MUST merge them, gaps included, unless MERGE-1 refuses the merge.
  Test: `chain_merge::tests::slices_with_gaps_merge_and_disagreeing_copies_do_not`
  Why: [evidence-slices](../decisions/evidence-slices.md)

## Non-goals

- Complete chains: slices on different branches may overlap, and a merge may have gaps.

## Related decisions

- [evidence-slices](../decisions/evidence-slices.md)

## History

- 2026-12-24: first recorded, from SLICE-15, SLICE-18, and SLICE-19 in [slice-format](slice-format.md), which it split from; MERGE-1 and MERGE-3 say what a refused merge uses and which rule wins, after the cold read (#207).
