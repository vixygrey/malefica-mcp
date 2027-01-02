---
spec: final-code
paths: [crates/malefica/src/final_code*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Final code

## Purpose

`malefica check-pr` judges the files a pull request changes, and `MALEFICA_FINAL_CODE_SELF_REPORTED` holds when the evidence in its slices observed each judged file's content at the head.
In these requirements:

- the pull request, the merge base, and the merged slices are as [pull-request-result](pull-request-result.md) defines them;
- the paths are those in the tree of the base or of the head;
- a path's content at a commit is the object ID its tree entry names there, a blob or a submodule's commit, or its absence, so a change of mode alone changes nothing;
- the base's file classes are the classes [CLASS-1 and CLASS-4](file-classes.md) give under the base's `.malefica/config/gates.toml`, so every path under `.malefica/` at the repository root is `other`.

How the check reads the trees and the evidence is in [docs/design/pull-request-check.md](../design/pull-request-check.md).

## Requirements

- **FINAL-1:** When the base and the head have a common ancestor, `check-pr` MUST judge a path when, and only when, the base's file classes don't class it as `other`, and its content at the head differs both from its content at the base and from its content at the merge base.
  Test: `final_code::tests::a_file_is_judged_exactly_when_the_pull_request_changed_it`, `final_code::tests::files_the_base_changed_after_the_branch_started_are_not_judged`, `final_code::tests::a_conflict_resolution_in_a_merge_of_the_base_is_judged`, `final_code::tests::a_plain_merge_of_the_base_changes_nothing`, `final_code::tests::a_deletion_is_judged_and_can_be_observed`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **FINAL-2:** When the base and the head have no common ancestor, `check-pr` MUST judge a path when, and only when, the base's file classes don't class it as `other`, and its content at the head differs from its content at the base.
  Test: `final_code::tests::a_head_with_no_common_history_judges_every_differing_file`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **FINAL-3:** `MALEFICA_FINAL_CODE_SELF_REPORTED` MUST hold when, and only when, each judged file's content at the head is the content that some observing entry in the merged slices records for its path in `tested_end`, or, when that entry's `tested_end` has no item for the path and every `tested_end` item is disclosed, the path's content at the commit the entry's `head` names, when the repository holds it; so a pull request that judges no file holds it.
  Test: `pr_check::tests::an_observed_change_passes_with_every_property_and_a_statement`, `final_code::tests::a_file_outside_the_runs_tested_content_is_judged_by_the_runs_head`, `final_code::tests::a_deletion_is_judged_and_can_be_observed`, `pr_check::tests::a_settings_commit_on_its_own_passes`
  Why: [evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md)
- **FINAL-4:** `check-pr` MUST count an entry as observing when, and only when, it discloses `commands` equal to the [INPUT-2](record-inputs.md) digest of the base's verify commands, holds no `changed` item, disclosed or hidden, and is either a `tdd_step` that discloses a `step` of `green` or `refactor` and a `receipt` whose `status` is `pass`, or a `verify_gate` with at least one `receipts` item, every one disclosed with a `status` of `pass`.
  Test: `final_code::tests::a_passing_green_step_observes_content`, `final_code::tests::content_edited_after_the_run_is_not_observed`, `final_code::tests::a_run_under_other_commands_or_that_saw_a_change_does_not_count`
  Why: [evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md)

## Non-goals

- Judging the merge itself: when a branch is behind and both sides changed one file, git's merge can combine them into content no run observed. A project that wants the merged code observed requires branches to be up to date ([branch-protection](../decisions/branch-protection.md)).
- Judging each commit: the per-commit report is for information only.

## Related decisions

- [pull-request-check](../decisions/pull-request-check.md)
- [evidence-slices](../decisions/evidence-slices.md)
- [many-agents](../decisions/many-agents.md)
- [branch-protection](../decisions/branch-protection.md)

## History

- 2026-12-24: first recorded, FINAL-1 and FINAL-2 from "Which files are judged" in [docs/design/pull-request-check.md](../design/pull-request-check.md), and FINAL-3 and FINAL-4 from RESULT-11 and RESULT-12 in [pull-request-result](pull-request-result.md) (#200).
