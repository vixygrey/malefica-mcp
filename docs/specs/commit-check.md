---
spec: commit-check
paths: [crates/malefica/src/commit_check*.rs, crates/malefica/src/record_query*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# The commit check

## Purpose

`malefica hook pre-commit` runs the commit check on the commit git is about to make, so no implementation, test, or build file is committed through the hook with content no passing run observed.
These requirements say when the check allows a commit; [commit-refusals](commit-refusals.md) says what a refusal says and records, and [commit-hooks](commit-hooks.md) what the hook does with the answer.

In these requirements:

- The base and its settings are as [settings-source](settings-source.md) reads them, so when the person chose no base, the base is `HEAD`; the index is [commit-hooks](commit-hooks.md)'s, and the writer is [record-format](record-format.md)'s.
- The commit changes each path `git diff --cached --name-only --no-renames HEAD` prints for the index, and gives it the object ID the index holds at stage 0, a blob or a submodule's commit, or deletes it; a change of mode alone keeps the ID.
- A judged file is a path the base's file classes ([CLASS-1 and CLASS-4](file-classes.md)) class as implementation, test, or build.
- A passing run is a green or refactor `tdd_step` entry whose receipt passed, or a `verify_gate` entry with at least one receipt, every one passed ([formats/record-v1.md](../formats/record-v1.md#fields-and-kinds)). A run counts unless COMMIT-6 or COMMIT-7 excludes it.
- A run observed a path's content when its `tested_end` has an item for the path whose blob is that ID, or `null` when the commit deletes the path; or, when `tested_end` has no item for the path, the tree of the run's `head` commit gives the path that ID, or lacks the path when the commit deletes it, a `null` `head` lacking every path.
- The check consults the runs that count from the highest `seq` down, and stops at the first that observed the content.
- A refusal is the check's answer under COMMIT-2 or COMMIT-4; a failure under COMMIT-8 or COMMIT-9 is not a refusal.

## Requirements

- **COMMIT-1:** If `HEAD` names no commit, or the base resolves and has no `.malefica/config/gates.toml`, the commit check MUST allow the commit, whatever the other requirements here say.
  Test: `commit_hooks::tests::before_the_first_commit_both_hooks_allow_and_add_nothing`, `commit_hooks::tests::before_the_base_has_settings_both_hooks_allow_and_add_nothing`, `commit_check::tests::the_adoption_commit_may_hold_settings_and_code`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **COMMIT-2:** If `HEAD`'s tree holds a path under `.malefica/config/` and the commit changes a path under `.malefica/config/`, the commit check MUST refuse the commit when it also changes a path outside both `.malefica/config/` and `.malefica/evidence/`.
  Test: `commit_check::tests::a_settings_change_must_stand_alone`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **COMMIT-3:** When the commit changes no judged file, the commit check MUST allow it, unless COMMIT-2 refuses it.
  Test: `commit_check::tests::build_files_are_judged_and_other_files_are_not`, `commit_hooks::tests::an_untrusted_project_still_lets_other_files_through_with_nothing_added`
  Why: [file-classes](../decisions/file-classes.md)
- **COMMIT-4:** When the commit changes a judged file, the commit check MUST allow it, unless COMMIT-2 refuses it, when, and only when, one run that counts observed the content the commit gives every judged file it changes, and otherwise refuse it.
  Test: `commit_check::tests::a_commit_of_observed_content_is_allowed_and_names_the_run`, `commit_check::tests::content_edited_after_the_run_is_refused_with_the_differing_files`, `commit_check::tests::with_no_passing_run_the_commit_is_refused`, `commit_check::tests::a_deletion_needs_a_run_that_saw_the_file_gone`, `record_query::tests::only_passing_green_refactor_and_verify_runs_count`, `record_query::tests::files_the_run_did_not_change_come_from_its_head`, `record_query::prop_tests::the_covering_run_is_the_latest_matching_passing_run`, `record_query::tests::a_run_before_the_first_commit_has_only_its_tested_content`
  Why: [evidence-record](../decisions/evidence-record.md)
- **COMMIT-5:** The commit check MUST compare only the judged files the commit changes, so a run made while other files were changed still counts.
  Test: `commit_check::tests::a_partial_commit_is_checked_file_by_file`
  Why: [evidence-record](../decisions/evidence-record.md)
- **COMMIT-6:** The commit check MUST NOT count a run whose `commands` is not the [INPUT-2](record-inputs.md) digest of the command set the base's settings hold when the check runs.
  Test: `commit_check::tests::runs_under_other_commands_do_not_count`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **COMMIT-7:** The commit check MUST NOT count a run whose `changed` list is not empty, whatever its receipts say.
  Test: `commit_check::tests::a_run_whose_content_changed_never_satisfies_the_commit_check`
  Why: [many-agents](../decisions/many-agents.md)
- **COMMIT-8:** If the commit check cannot resolve the chosen base, read the index, or read the tree of the `head` commit of a run it consults, the commit check MUST NOT allow the commit.
  Test: `commit_check::tests::a_missing_base_is_an_error`, `commit_check::tests::git_failures_reading_the_index_are_errors`, `record_query::tests::tree_id_failures_are_errors`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **COMMIT-9:** If no base is chosen, or the commit check cannot read the base's settings, `HEAD`'s tree, or the record, or cannot append a refusal, the commit check MUST NOT allow the commit.
  Check: demonstration, making each unreadable in turn and running `git commit`; [#253](https://github.com/vixygrey/malefica-mcp/issues/253) adds a test.
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)

## Non-goals

- What `pre-commit` stages, prints, and exits with: [commit-hooks](commit-hooks.md).
- A commit made with `git commit --no-verify`, or where the hooks don't run: the push check ([push-check](push-check.md)) and the pull request check ([final-code](final-code.md)) judge its code.
- Which other files were present when a run passed: the record shows them, and the check doesn't refuse a commit for them.
- Refusing a base whose settings history doesn't hold: [SIGNING-7](settings-signing.md).

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [file-classes](../decisions/file-classes.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [many-agents](../decisions/many-agents.md)
- [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)

## History

- 2027-01-02: first recorded (#184).
