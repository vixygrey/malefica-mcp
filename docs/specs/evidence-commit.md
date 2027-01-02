---
spec: evidence-commit
paths: [crates/malefica/src/evidence_commit*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# The evidence commit

## Purpose

`malefica evidence commit`, which a person or an agent runs in a shell, commits the slices a pull request lacks, after a rebase or after committing first and verifying after, so the push check ([push-check](push-check.md)) and the pull request check can find the runs that observed its code.

In these requirements:

- The base's settings are as [settings-source](settings-source.md) reads them, and `evidence.share` and `evidence.commit_trailer` are as [rules-format](rules-format.md) reads them.
- A staged slice, the index, and the trailer are as [commit-hooks](commit-hooks.md) defines them.
- The evidence commit is the commit the command makes.

## Requirements

- **EVIDENCE-1:** When neither EVIDENCE-4 nor EVIDENCE-5 applies, `malefica evidence commit` MUST write and stage the slices [SLICE-2](slice-format.md) cuts, as `pre-commit` does under [HOOK-3](commit-hooks.md), without running the commit check.
  Test: `evidence_commit::tests::new_evidence_gets_a_commit_of_its_own_with_its_trailer`, `evidence_commit::tests::a_slice_staged_by_a_commit_that_was_abandoned_is_committed`
  Why: [git-only](../decisions/git-only.md)
- **EVIDENCE-2:** When neither EVIDENCE-4 nor EVIDENCE-5 applies, `malefica evidence commit` MUST make a new commit on `HEAD` with `git commit -- .malefica/evidence/`, git's hooks running, so the commit changes nothing outside `.malefica/evidence/` and every other staged change stays staged.
  Test: `evidence_commit::tests::new_evidence_gets_a_commit_of_its_own_with_its_trailer`, `evidence_commit::tests::a_slice_staged_by_a_commit_that_was_abandoned_is_committed`, `a_push_of_code_committed_without_the_hooks_is_refused_until_its_evidence_is_committed`
  Why: [git-only](../decisions/git-only.md)
- **EVIDENCE-3:** When the base's `evidence.commit_trailer` is `true`, the evidence commit MUST carry the trailer with the head, as the record holds it, of the entry with the highest `seq` any staged slice holds, and otherwise no trailer.
  Test: `evidence_commit::tests::new_evidence_gets_a_commit_of_its_own_with_its_trailer`, `evidence_commit::tests::a_base_that_asks_for_no_trailer_gets_an_evidence_commit_without_one`
  Why: [evidence-record](../decisions/evidence-record.md)
- **EVIDENCE-4:** When `HEAD` names a commit and the base has no `.malefica/config/`, its `evidence.share` is `"none"`, or no change under `.malefica/evidence/` is left to commit, `malefica evidence commit` MUST make no commit, and write why to standard output.
  Test: `evidence_commit::tests::nothing_is_committed_when_the_base_shares_no_slices_or_has_no_settings`, `evidence_commit::tests::new_evidence_gets_a_commit_of_its_own_with_its_trailer`
  Why: [git-only](../decisions/git-only.md)
- **EVIDENCE-5:** If `HEAD` names no commit, or `git commit` fails, `malefica evidence commit` MUST fail, saying to make the first commit, or to fix what git reports.
  Test: `evidence_commit::tests::before_the_first_commit_there_is_nothing_to_commit_on`, `evidence_commit::tests::a_commit_git_refuses_is_an_error_with_git_s_reason`
  Why: [git-only](../decisions/git-only.md)
- **EVIDENCE-6:** `malefica evidence commit` MUST exit 0 when it makes the evidence commit or under EVIDENCE-4, and 2 when it fails, under EVIDENCE-5 or because it cannot read the base's settings or the record, or write or stage a slice.
  Check: demonstration, running the command in each case and reading its exit status; [#259](https://github.com/vixygrey/malefica-mcp/issues/259) adds a test of the failing case.
  Why: [git-only](../decisions/git-only.md)

## Non-goals

- Rewriting history: the command never amends, rebases, or squashes a commit.
- A base that cannot be resolved, which every command refuses: [settings-source](settings-source.md) and [SIGNING-7](settings-signing.md).
- An MCP tool that commits evidence: no tool writes outside the record ([verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)).

## Related decisions

- [git-only](../decisions/git-only.md)
- [slice-disclosure](../decisions/slice-disclosure.md)
- [evidence-record](../decisions/evidence-record.md)

## History

- 2027-01-02: first recorded (#184).
