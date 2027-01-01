---
spec: commit-hooks
paths: [crates/malefica/src/commit_hooks*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# The commit hooks

## Purpose

git runs `malefica hook pre-commit` before each commit, `malefica hook commit-msg` once its message is written, and `malefica hook post-commit` after it.
These requirements say what each hook adds to the commit, how it answers git, and how a partial commit keeps its slices.
The commit check the `pre-commit` hook runs is [commit-check](commit-check.md)'s.

In these requirements:

- The index is the one git names to the hooks in `GIT_INDEX_FILE`, or the repository's own when git names none.
- The chain is the record's, from its `opened` entry, and a staged slice is a file in the index directly under `.malefica/evidence/` whose name is a [SLICE-1](slice-format.md) name for the chain.
- The base's settings are as [settings-source](settings-source.md) reads them, and `evidence.share` and `evidence.commit_trailer` are as [rules-format](rules-format.md) reads them.
- The trailer is a `Malefica-Record` trailer whose value is the [HEAD-1](record-heads.md) head of one record entry, and git's `interpret-trailers` reads and writes it.

## Requirements

- **HOOK-1:** If `HEAD` names no commit, or the base has no `.malefica/config/gates.toml`, `pre-commit` MUST stage nothing and `commit-msg` MUST leave the message unchanged.
  Test: `commit_hooks::tests::before_the_first_commit_both_hooks_allow_and_add_nothing`, `commit_hooks::tests::before_the_base_has_settings_both_hooks_allow_and_add_nothing`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **HOOK-2:** When the commit check refuses a commit, `pre-commit` MUST stage nothing and write the refusal to standard error after `malefica: `, so git makes no commit.
  Test: `commit_hooks::tests::an_unobserved_commit_is_refused_and_nothing_is_staged`, `an_unobserved_commit_is_refused_and_makes_no_commit`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HOOK-3:** When the commit check allows a commit and the base's `evidence.share` is `"commit"`, `pre-commit` MUST write the slices [SLICE-2](slice-format.md) cuts, if any, into `.malefica/evidence/` and add each one to the index.
  Test: `commit_hooks::tests::an_observed_commit_is_allowed_with_its_slice_staged`, `commit_hooks::tests::the_next_slice_starts_after_the_last_staged_one`, `a_partial_commit_carries_its_slice_too`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **HOOK-4:** When the base's `evidence.share` is `"commit"` and its `evidence.commit_trailer` is `true`, `commit-msg` MUST set the trailer to the head, as the record holds it, of the entry with the highest `seq` any staged slice holds.
  Test: `commit_hooks::tests::the_trailer_names_the_last_entry_the_staged_slice_holds`, `an_observed_commit_carries_its_slice_and_trailer_and_passes_the_pull_request_check`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HOOK-5:** When the base's `evidence.share` is `"none"` and its `evidence.commit_trailer` is `true`, `commit-msg` MUST set the trailer to the head of the record's last entry.
  Test: `commit_hooks::tests::without_slices_the_trailer_names_the_record_s_last_entry`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HOOK-6:** If the record has no entry, or the base's `evidence.share` is `"commit"` and the index holds no staged slice, `commit-msg` MUST leave the message unchanged.
  Test: `commit_hooks::tests::a_record_that_stages_no_slice_gets_no_trailer`, `commit_hooks::tests::an_untrusted_project_still_lets_other_files_through_with_nothing_added`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HOOK-7:** If the record holds no entry with the highest `seq` any staged slice holds, comparing `seq` alone, `commit-msg` MUST NOT let the commit go ahead, and MUST say to run `malefica record verify`.
  Test: `commit_hooks::tests::a_staged_slice_the_record_does_not_hold_is_an_error`
  Why: [evidence-record](../decisions/evidence-record.md)
- **HOOK-8:** If `pre-commit` or `commit-msg` cannot run git, read the base's settings or use settings [gates-format](gates-format.md) or [rules-format](rules-format.md) refuses, read the message, or write a slice, the hook MUST NOT let the commit go ahead.
  Test: `commit_hooks::tests::git_that_fails_or_cannot_start_is_an_error_naming_the_command`, `commit_hooks::tests::an_unreadable_message_or_failing_git_is_an_error`, `commit_hooks::tests::settings_the_base_cannot_use_are_an_error`, `commit_hooks::tests::a_slice_that_cannot_be_written_is_an_error`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **HOOK-9:** The `pre-commit` and `commit-msg` hooks MUST exit 0 to let the commit go ahead, 1 when the commit check or [RULES-14](rules-format.md) refuses it, and 2, even when a refusal led to it, under HOOK-7, HOOK-8, [COMMIT-8](commit-check.md), or [COMMIT-9](commit-check.md), writing the reason to standard error after `malefica: `.
  Check: demonstration, running each hook from git on a commit it allows, one it refuses, and one under HOOK-8, and reading its exit status; [#256](https://github.com/vixygrey/malefica-mcp/issues/256) adds a test.
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **HOOK-10:** `post-commit` MUST add back to the index, as `HEAD`'s tree holds it, every path under `.malefica/evidence/` that `HEAD`'s tree holds and the index has no entry for, and change nothing else.
  Test: `commit_hooks::tests::a_slice_the_index_dropped_after_a_commit_is_put_back`, `a_partial_commit_carries_its_slice_too`
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **HOOK-11:** If `post-commit` cannot read `HEAD`'s tree or the index, or put a path back, `post-commit` MUST write to standard error the command that puts the paths back, `git reset -q HEAD -- .malefica/evidence/`, and exit 2, which git ignores, and otherwise exit 0.
  Check: demonstration, running `post-commit` where git fails and where it works, and reading standard error and the exit status; [#257](https://github.com/vixygrey/malefica-mcp/issues/257) adds a test.
  Why: [evidence-slices](../decisions/evidence-slices.md)
- **HOOK-12:** When `commit-msg` sets the trailer and the message already has a `Malefica-Record` trailer, `commit-msg` MUST replace that trailer rather than add another.
  Test: `commit_hooks::tests::the_trailer_names_the_last_entry_the_staged_slice_holds`
  Why: [evidence-record](../decisions/evidence-record.md)

## Non-goals

- The issue reference check, and turning the slices or the trailer off: [RULES-14 to RULES-16](rules-format.md).
- How a slice is cut and what it discloses: [slice-format](slice-format.md) and [slice-disclosure](slice-disclosure.md).
- How `malefica init` installs the hooks, and how `malefica status` tells whether git runs them.
- A commit made with `git commit --no-verify`, which runs no hook: [push-check](push-check.md).

## Related decisions

- [evidence-slices](../decisions/evidence-slices.md)
- [evidence-record](../decisions/evidence-record.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)

## History

- 2027-01-02: first recorded (#184).
