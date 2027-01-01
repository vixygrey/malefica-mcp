---
spec: push-check
paths: [crates/malefica/src/push_check*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# The push check

## Purpose

git runs `malefica hook pre-push` before each push, and the push check applies the pull request check's rules to the commits being pushed, so code no disclosed run observed is caught before it leaves the machine.
[evidence-commit](evidence-commit.md) says how to commit the slices a refused push lacks.

In these requirements:

- git writes the hook one line for each ref it pushes, `<local ref> <local commit> <remote ref> <remote commit>`, each commit a full object ID, all zeros for a ref missing on that side.
- A pushed branch is a line whose local ref starts with `refs/heads/` and whose local commit is not all zeros.
- The base is as [settings-source](settings-source.md) reads it: a remote-tracking ref a person chose with `malefica trust --base`, or the choice of no base; until a person makes either choice, no base is chosen.
- Judging a commit against a base is what `malefica check-pr` does with them as its head and base ([pull-request-result](pull-request-result.md), [final-code](final-code.md)): the commit fails when `check-pr` would exit 1, cannot be judged when it would exit 2, and its report is what `check-pr` writes.

## Requirements

- **PUSH-1:** When a remote-tracking ref is the base, `pre-push` MUST judge the commit of each pushed branch against the base's commit, once for each distinct commit.
  Test: `push_check::tests::a_push_whose_code_a_pushed_slice_observed_is_allowed`, `push_check::tests::a_push_of_unobserved_code_is_refused_once_per_commit`, `push_check::tests::an_adoption_is_judged_as_the_pull_request_check_would`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-2:** When the person chose no base, `pre-push` MUST judge the commit of each pushed branch against the line's remote commit.
  Test: `push_check::tests::with_no_base_a_branch_is_judged_against_what_the_remote_has`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-3:** When the person chose no base and a pushed branch's remote commit is all zeros, `pre-push` MUST let that branch go ahead unjudged, writing to standard error that it did and that `malefica trust --base` chooses a base.
  Test: `push_check::tests::with_no_base_a_branch_is_judged_against_what_the_remote_has`, `the_push_check_judges_one_commit_for_the_pre_commit_framework`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-4:** `pre-push` MUST NOT judge a line that deletes a ref, or whose local ref is not under `refs/heads/`.
  Test: `push_check::tests::deletions_and_tags_are_not_judged`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-5:** If `HEAD` names no commit, `pre-push` MUST let the push go ahead, whatever the other requirements here say.
  Test: `push_check::tests::without_a_store_or_a_base_the_check_cannot_judge`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-6:** When neither the tree of a pushed branch's commit nor that of the commit it is judged against holds a path under `.malefica/config/`, `pre-push` MUST let that branch go ahead.
  Test: `push_check::tests::a_repository_that_does_not_use_malefica_is_not_judged`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-7:** If a judged commit fails, `pre-push` MUST refuse the push, writing each failed commit's report, then saying to run the verify gate on the code being pushed, then `malefica evidence commit`, then push again.
  Test: `push_check::tests::a_push_of_unobserved_code_is_refused_once_per_commit`, `a_push_of_code_committed_without_the_hooks_is_refused_until_its_evidence_is_committed`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-8:** If git writes a line that is not four fields separated by single spaces, each commit 40 or 64 lowercase hexadecimal digits, `pre-push` MUST refuse the push and say to run the hook only from git.
  Test: `push_check::tests::git_s_lines_are_read_and_anything_else_is_refused`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-9:** If no base is chosen, the base cannot be resolved, or a commit cannot be judged, `pre-push` MUST refuse the push, even when PUSH-6 would let a branch go ahead.
  Test: `push_check::tests::without_a_store_or_a_base_the_check_cannot_judge`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **PUSH-10:** When given `--to <revision>`, `pre-push` MUST judge, in place of reading standard input, one pushed branch whose local commit is the one the revision names, and whose remote commit is the one `--from <revision>` names, or all zeros without `--from`, and refuse the push when a revision names no commit.
  Test: `the_push_check_judges_one_commit_for_the_pre_commit_framework`
  Why: [git-only](../decisions/git-only.md)
- **PUSH-11:** `pre-push` MUST exit 0 to let the push go ahead, 1 under PUSH-7, and 2 for any other refusal, even alongside PUSH-7, writing each reason to standard error.
  Test: `the_push_check_judges_one_commit_for_the_pre_commit_framework`
  Why: [git-only](../decisions/git-only.md)

## Non-goals

- Which files are judged and what makes a commit fail: [final-code](final-code.md) and [pull-request-result](pull-request-result.md).
- A push made with `git push --no-verify`, or from a tool that runs no git hook: the pull request check is the gate.

## Related decisions

- [git-only](../decisions/git-only.md)
- [pull-request-check](../decisions/pull-request-check.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)

## History

- 2027-01-02: first recorded (#184).
