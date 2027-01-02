---
spec: record-inputs
paths: [crates/malefica/src/command_set*.rs, crates/malefica/src/tested_content*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# What a record entry ran, and on what

## Purpose

A gate's entry in the evidence record names the commands that ran, by digest, and the content they ran on, by the tested content.
In these requirements, the writer is any program that writes a record, as in [record-format](record-format.md); [docs/formats/record-v1.md](../formats/record-v1.md) gives the fields' encoding.

## Requirements

- **INPUT-1:** The entries MUST NOT hold a command's text or a selected test's name, only the SHA-256 of each.
  Type: privacy
  Source: ISO/IEC 27001:2022
  Test: `record_entry::tests::an_observed_receipt_keeps_the_command_digest_and_the_timings`, `record_entry::tests::a_red_selector_keeps_the_name_only_as_a_digest_and_matches_exactly`
  Why: [evidence-record](../decisions/evidence-record.md)
- **INPUT-2:** The command set digest MUST change when a verify command's name, text, or order, the test template, or the inherited environment names change.
  Test: `command_set::tests::every_part_that_decides_what_runs_changes_the_digest`
  Why: [project-trust](../decisions/project-trust.md)
- **INPUT-3:** The `tested_start` and `tested_end` lists of a `tdd_step` or `verify_gate` entry MUST each list every file whose working-tree content differs from `HEAD`, or from the empty tree before the first commit, tracked or untracked, except files git ignores and paths under `.malefica/` at the repository root, each with the blob ID git would commit for it, or null when deleted.
  Test: `tested_content::tests::every_kind_of_change_is_listed_with_the_id_git_would_commit`
  Why: [many-agents](../decisions/many-agents.md)
- **INPUT-4:** The command set digest MUST NOT change when only timeouts, the queue limit, or file classes change.
  Test: `command_set::tests::settings_that_run_nothing_leave_the_digest_alone`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **INPUT-5:** The tested content MUST list a rename as a deletion and an addition.
  Test: `tested_content::tests::a_rename_is_a_deletion_and_an_addition`
  Why: [many-agents](../decisions/many-agents.md)

## Non-goals

- The byte encoding of either field; [docs/formats/record-v1.md](../formats/record-v1.md) gives it.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [project-trust](../decisions/project-trust.md)

## History

- 2026-12-24: first recorded, from RECORD-11 to RECORD-13 in [record-format](record-format.md), which it split from (#203).
- 2026-12-24: INPUT-3 names the entry kinds and fields that hold tested content and says untracked files count, and INPUT-2 and INPUT-3 split into INPUT-4 and INPUT-5, because each requirement should hold one testable behaviour (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/record-inputs.md).
