---
area: record-inputs
paths: [crates/malefica/src/command_set*.rs, crates/malefica/src/tested_content*.rs]
anchored: true
---

# What a record entry ran, and on what

## Purpose

A gate's entry in the evidence record names the commands that ran, by digest, and the content they ran on, by the tested content.
In these requirements, the writer is any program that writes a record, as in [record-format](record-format.md); [docs/formats/record.md](../formats/record.md) gives the fields' encoding.

## Requirements

- **INPUT-1:** The entries MUST NOT hold a command's text or a selected test's name, only the SHA-256 of each.
  Test: `record_entry::tests::an_observed_receipt_keeps_the_command_digest_and_the_timings`, `record_entry::tests::a_red_selector_keeps_the_name_only_as_a_digest_and_matches_exactly`
- **INPUT-2:** The command set digest MUST change when a verify command's name, text, or order, the test template, or the inherited environment names change.
  It MUST NOT change when only timeouts, the queue limit, or file classes change.
  Test: `command_set::tests::every_part_that_decides_what_runs_changes_the_digest`, `command_set::tests::settings_that_run_nothing_leave_the_digest_alone`
- **INPUT-3:** The tested content of an entry MUST list every file that differs from `HEAD`, or from the empty tree before the first commit, except ignored files and `.malefica/`, each with the blob ID git would commit or null when deleted.
  A rename MUST be listed as a deletion and an addition.
  Test: `tested_content::tests::every_kind_of_change_is_listed_with_the_id_git_would_commit`, `tested_content::tests::a_rename_is_a_deletion_and_an_addition`

## Non-goals

- The byte encoding of either field; [docs/formats/record.md](../formats/record.md) gives it.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [project-trust](../decisions/project-trust.md)

## History

- 2026-12-24: first recorded, from RECORD-11 to RECORD-13 in [record-format](record-format.md), which it split from (#203).
