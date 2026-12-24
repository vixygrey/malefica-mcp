---
area: pull-request-result
paths: [crates/malefica/src/pr_check*.rs]
anchored: true
---

# The pull request result

## Purpose

`malefica check-pr` judges a pull request, from a base commit to a head commit, under the rules at the base and, when it passes, produces a result whose `properties` list says what a gate may rely on.
`check-pr` writes the result, and gates and verifiers read it, so each must read a property name exactly as defined here.
In these requirements:

- the pull request's commits are those `git rev-list <base>..<head>` lists, and a commit changes a path whose content differs from its parent's or, for a merge, from every parent's;
- the merge base is the commit `git merge-base <base> <head>` gives;
- the slices read are the slices the pull request adds, with each slice at the base on the same chain whose range overlaps one of theirs, and the merged slices are those slices merged under [SLICE-15](slice-format.md);
- a property is required when one of RESULT-3 to RESULT-6 requires it, and holds when its requirement among RESULT-7 to RESULT-11 is met.

How the check computes each property, and which files it judges, is in [docs/design/pull-request-check.md](../design/pull-request-check.md).

## Requirements

- **RESULT-1:** If a required property doesn't hold, `check-pr` MUST report the property's problems, exit with status 1, and write no result.
  Test: `pr_check::tests::an_unobserved_change_fails_and_says_what_to_do`, `unobserved_code_fails_with_exit_1_and_writes_no_result`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **RESULT-2:** The result's `properties` MUST list each required property that holds, and no other, in this order: `MALEFICA_SETTINGS_ISOLATED`, `MALEFICA_SETTINGS_SIGNED`, `MALEFICA_SLICES_CONSISTENT`, `MALEFICA_TRAILERS_ANCHORED`, `MALEFICA_FINAL_CODE_SELF_REPORTED`.
  Test: `pr_check::tests::an_observed_change_passes_with_every_property_and_a_statement`, `pr_check::tests::without_sharing_neither_final_code_nor_trailers_are_required`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **RESULT-3:** `check-pr` MUST require `MALEFICA_SETTINGS_ISOLATED` and `MALEFICA_SLICES_CONSISTENT` of every pull request whose base has `.malefica/config/`.
  Test: `pr_check::tests::a_settings_change_must_stand_alone_and_names_paths_it_moves_out`, `pr_check::tests::slices_that_were_changed_removed_or_are_not_slices_fail`, `pr_check::tests::without_sharing_neither_final_code_nor_trailers_are_required`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **RESULT-4:** When the base sets `settings.signed_by`, `check-pr` MUST require `MALEFICA_SETTINGS_SIGNED`.
  Test: `pr_check::tests::settings_commits_must_be_signed_by_a_listed_key_when_the_base_asks`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **RESULT-5:** When the base's `evidence.share` is `"commit"` and its `evidence.commit_trailer` is `true`, both their defaults under [RULES-2](rules-format.md), `check-pr` MUST require `MALEFICA_TRAILERS_ANCHORED`.
  Test: `pr_check::tests::trailers_must_name_a_head_a_slice_reaches`, `pr_check::tests::a_base_that_asks_for_no_trailer_has_no_trailer_judged`, `pr_check::tests::without_sharing_neither_final_code_nor_trailers_are_required`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RESULT-6:** When the base's `evidence.share` is `"commit"`, `check-pr` MUST require `MALEFICA_FINAL_CODE_SELF_REPORTED`.
  Test: `pr_check::tests::an_unobserved_change_fails_and_says_what_to_do`, `pr_check::tests::without_sharing_neither_final_code_nor_trailers_are_required`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **RESULT-7:** `MALEFICA_SETTINGS_ISOLATED` MUST hold when, and only when, no commit of the pull request that changes `.malefica/config/` also changes a path outside `.malefica/config/` and `.malefica/evidence/`.
  Test: `pr_check::tests::a_settings_change_must_stand_alone_and_names_paths_it_moves_out`, `pr_check::tests::a_settings_commit_on_its_own_passes`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **RESULT-8:** `MALEFICA_SETTINGS_SIGNED` MUST hold when, and only when, `git verify-commit` verifies an SSH signature on every commit of the pull request that changes `.malefica/config/`, against the allowed-signers file at the path `settings.signed_by` gives, read from the base, as [RULES-9](rules-format.md) sets out.
  Test: `pr_check::tests::settings_commits_must_be_signed_by_a_listed_key_when_the_base_asks`, `pr_check::tests::a_settings_commit_signed_without_ssh_fails`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **RESULT-9:** `MALEFICA_SLICES_CONSISTENT` MUST hold when, and only when, the pull request changes no slice at the base, removes no slice at both the base and the merge base, and adds nothing under `.malefica/evidence/` but files named as [SLICE-1](slice-format.md) sets out, the slices read number at most 1,000 files and 268,435,456 bytes, counted before any is read, and [SLICE-11 to SLICE-15](slice-format.md) refuse none of them.
  Test: `pr_check::tests::slices_that_were_changed_removed_or_are_not_slices_fail`, `pr_check::tests::a_slice_that_does_not_parse_fails_and_gives_no_evidence`, `pr_check::tests::slices_of_one_chain_that_disagree_fail_and_give_no_evidence`, `pr_check::tests::too_much_evidence_is_refused_before_it_is_read`, `pr_check::tests::a_slice_that_overlaps_the_bases_is_read_with_it`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **RESULT-10:** `MALEFICA_TRAILERS_ANCHORED` MUST hold when, and only when, every `Malefica-Record` trailer in the pull request's commits names a chain, `seq`, and hash that the merged slices hold.
  Test: `pr_check::tests::trailers_must_name_a_head_a_slice_reaches`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RESULT-11:** `MALEFICA_FINAL_CODE_SELF_REPORTED` MUST hold when, and only when, every file the check judges has, at the head, the blob ID, or for a deleted file its absence, that an observing entry in the merged slices records in its `tested_end` or, when every `tested_end` item is disclosed, at its `head`; so a pull request that judges no file holds it.
  Test: `pr_check::tests::an_observed_change_passes_with_every_property_and_a_statement`, `final_code::tests::a_file_outside_the_runs_tested_content_is_judged_by_the_runs_head`, `final_code::tests::a_deletion_is_judged_and_can_be_observed`, `pr_check::tests::a_settings_commit_on_its_own_passes`
  Why: [evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md)
- **RESULT-12:** `check-pr` MUST count an entry as observing only when it discloses `commands` equal to the digest of the base's verify commands and no `changed` item, and is either a `tdd_step` whose `step` is `green` or `refactor` and whose `receipt` passed, or a `verify_gate` with at least one `receipts` item, all passed.
  Test: `final_code::tests::a_passing_green_step_observes_content`, `final_code::tests::content_edited_after_the_run_is_not_observed`, `final_code::tests::a_run_under_other_commands_or_that_saw_a_change_does_not_count`
  Why: [evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md)
- **RESULT-13:** `check-pr` MUST NOT list `MALEFICA_FINAL_CODE_OBSERVED`, which is kept for evidence from signed chain heads ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)).
  Check: inspection, that `Property::name` in `crates/malefica/src/pr_check.rs` returns `MALEFICA_FINAL_CODE_OBSERVED` for no variant.
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **RESULT-14:** `check-pr` MUST give a property a new name whenever a change would make it hold, or not hold, for a pull request it didn't before, measured against this area's text when it first named the property.
  Check: inspection, in review of each pull request that changes `Property::name` or RESULT-7 to RESULT-12.
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **RESULT-15:** `check-pr` MUST decide whether it passes, and which properties it lists, from nothing but the head commit, the base commit, `.malefica/config/` at the base, and the verifier ID (`verifier.id`), and not from the time, the repository's visibility, its branch protection, or anything else it reports for information.
  Test: `pr_check::tests::the_verdict_depends_only_on_its_inputs`
  Why: [pull-request-check](../decisions/pull-request-check.md)

## Non-goals

- Proving the evidence true: `MALEFICA_SLICES_CONSISTENT` says the slices are well formed and agree, and `MALEFICA_FINAL_CODE_SELF_REPORTED` rests on slices the contributor's machine wrote and nothing signs yet.
- Which files the check judges, and the result's subjects and policies: [docs/design/pull-request-check.md](../design/pull-request-check.md) sets those out.
- An adoption pull request, whose base has no `.malefica/config/`: it gets the adoption report, which decides its exit status, and no result.

## Related decisions

- [pull-request-check](../decisions/pull-request-check.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [evidence-slices](../decisions/evidence-slices.md)
- [evidence-record](../decisions/evidence-record.md)
- [many-agents](../decisions/many-agents.md)

## History

- 2026-12-22: first recorded, from the Properties section of docs/design/pull-request-check.md (#192).
