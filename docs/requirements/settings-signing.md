---
area: settings-signing
paths: [crates/malefica/src/settings_signature*.rs, crates/malefica/src/settings_history*.rs]
anchored: true
---

# Signed settings commits

## Purpose

When `settings.signed_by` in `.malefica/config/rules.toml` names an allowed-signers file, a commit that changes `.malefica/config/` counts only when a listed key signed it, so a change to what the gates run can't land unsigned.
The key's syntax is in [rules-format](rules-format.md), and the byte-level reference is [docs/formats/rules.md](../formats/rules.md).

## Requirements

- **SIGNING-1:** The allowed-signers file MUST exist as a regular file at the same commit as the rest of the settings, and a copy only in the working tree MUST NOT count.
  Signatures MUST be judged by git against that file, so git's reading of it is the only one.
  Test: `base_config::tests::the_signers_file_must_be_committed_with_the_rules`, `settings_signature::tests::a_commit_signed_by_a_listed_key_verifies`, `settings_signature::tests::git_alone_reads_the_allowed_signers_file`
- **SIGNING-2:** When the base sets `signed_by`, the pull request check MUST judge every settings commit in the pull request against the base's allowed-signers file.
  Test: `pr_check::tests::settings_commits_must_be_signed_by_a_listed_key_when_the_base_asks`
- **SIGNING-3:** When a new base is chosen locally, `malefica` MUST judge each commit that changes `.malefica/config/` between the last accepted base and the new one against the file its parent's settings name, so a commit cannot add the key that signs it.
  A merge MUST need a signature only where it differs from every parent.
  Test: `settings_history::tests::a_commit_cannot_add_the_key_that_signs_it`, `settings_history::tests::a_merge_that_brings_in_a_signed_change_needs_no_signature`
- **SIGNING-4:** If a base's settings commits fail that judgement, `malefica` MUST refuse the base, and MUST run nothing and judge nothing until a person confirms the base with `malefica trust --base`.
  Test: `base_ref::tests::a_base_whose_settings_commits_are_not_signed_is_refused_and_not_accepted`

## Non-goals

- Reading the allowed-signers file's contents; git does.

## Related decisions

- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [pull-request-check](../decisions/pull-request-check.md)

## History

- 2026-12-24: first recorded, from RULES-8 to RULES-11 in [rules-format](rules-format.md), which it split from (#203).
