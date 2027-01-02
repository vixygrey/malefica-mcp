---
spec: commit-refusals
paths: [crates/malefica/src/commit_check*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# What a commit refusal says

## Purpose

When the commit check ([commit-check](commit-check.md)) refuses a commit, its refusal tells whoever is committing what to do next, and the record keeps it, so a reviewer can see what was refused and why.

In these requirements:

- The commit, a judged file, a run that counts, and a refusal are as [commit-check](commit-check.md) defines them, and the writer is [record-format](record-format.md)'s.
- The latest run that counts is the one with the highest `seq`.
- A list of paths is in the byte order of the paths as git stores them, joined by `, `, and a shortened list gives a list of at most five whole, and otherwise its first five, then `, and <n> more`, `<n>` being how many it leaves out.

## Requirements

- **REFUSE-1:** When [COMMIT-4](commit-check.md) refuses a commit, the refusal MUST give the judged files the commit changes whose content the latest run that counts didn't observe, as a shortened list, with that run's `seq`, or, when no run counts, every judged file the commit changes, as a shortened list.
  Test: `commit_check::tests::content_edited_after_the_run_is_refused_with_the_differing_files`, `commit_check::tests::with_no_passing_run_the_commit_is_refused`, `commit_check::tests::long_lists_are_shortened`
  Example: `refused: src/a.rs differs from what the latest passing run (entry 12) observed; run the verify gate, or the cycle's refactor step, then commit again`
  Why: [evidence-record](../decisions/evidence-record.md)
- **REFUSE-2:** When [COMMIT-4](commit-check.md) refuses a commit, the refusal MUST say to run the verify gate or the cycle's refactor step, then commit again, and, when the base's command set is not trusted ([project-trust](project-trust.md)), to ask the developer to run `malefica trust` in a terminal first.
  Test: `commit_check::tests::content_edited_after_the_run_is_refused_with_the_differing_files`, `commit_check::tests::runs_under_other_commands_do_not_count`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REFUSE-3:** When [COMMIT-2](commit-check.md) refuses a commit, the refusal MUST give the paths under `.malefica/config/` and the other paths as two shortened lists, and say to commit `.malefica/config/` on its own, then the rest.
  Check: demonstration, committing a settings change with another file and reading the refusal; [#254](https://github.com/vixygrey/malefica-mcp/issues/254) adds a test of its wording.
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **REFUSE-4:** When the commit check refuses a commit, the writer MUST append one `refused` entry whose `check` is `commit`, with the `reason` `settings_not_alone` and, as `paths`, every path the commit changes under `.malefica/config/`, then every one it changes outside both `.malefica/config/` and `.malefica/evidence/`, or the `reason` `content_not_tested` and, as `paths`, every file REFUSE-1 gives, before the list is shortened.
  Test: `commit_check::tests::a_settings_change_must_stand_alone`, `commit_check::tests::content_edited_after_the_run_is_refused_with_the_differing_files`
  Why: [evidence-record](../decisions/evidence-record.md)

## Non-goals

- How the refusal reaches git: [HOOK-2](commit-hooks.md).
- The wording of a failure under [COMMIT-8 and COMMIT-9](commit-check.md), which is the failing part's own.

## Related decisions

- [evidence-record](../decisions/evidence-record.md)
- [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)

## History

- 2027-01-02: first recorded (#184).
