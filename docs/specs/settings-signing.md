---
spec: settings-signing
paths: [crates/malefica/src/settings_signature*.rs, crates/malefica/src/settings_history*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Signed settings commits

## Purpose

When `settings.signed_by` in `.malefica/config/rules.toml` names an allowed-signers file, a commit that changes `.malefica/config/` counts only when a listed key signed it, so a change to what the gates run can't land unsigned.
The key's syntax is in [rules-format](rules-format.md), and the byte-level reference is [docs/formats/rules.md](../formats/rules.md).

## Requirements

- **SIGNING-1:** The allowed-signers file MUST be a regular file in the same commit as the rest of the settings, and a copy only in the working tree MUST NOT count.
  Test: `base_config::tests::the_signers_file_must_be_committed_with_the_rules`
  Why: [settings-signing](../decisions/settings-signing.md)
- **SIGNING-2:** When the base sets `signed_by`, the pull request check MUST judge every settings commit in the pull request against the base's allowed-signers file.
  Test: `pr_check::tests::settings_commits_must_be_signed_by_a_listed_key_when_the_base_asks`
  Why: [settings-signing](../decisions/settings-signing.md)
- **SIGNING-3:** When the base a person chose with `malefica trust --base` has moved to a commit that descends from the last commit accepted for it, `malefica` MUST judge each commit after that one, up to and including the new commit, that changes `.malefica/config/` and whose first parent's settings set `signed_by`, against the allowed-signers file those settings name, so a commit cannot add the key that signs it.
  Test: `settings_history::tests::a_commit_cannot_add_the_key_that_signs_it`
  Why: [settings-signing](../decisions/settings-signing.md)
- **SIGNING-4:** If a base's settings commits fail that judgement, `malefica` MUST refuse the base until a person accepts it with `malefica trust --base`.
  Test: `base_ref::tests::a_base_whose_settings_commits_are_not_signed_is_refused_and_not_accepted`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SIGNING-5:** `malefica` MUST judge each signature with `git verify-commit`, given the allowed-signers file as `gpg.ssh.allowedSignersFile`, and read that file no other way.
  Test: `settings_signature::tests::a_commit_signed_by_a_listed_key_verifies`, `settings_signature::tests::git_alone_reads_the_allowed_signers_file`
  Why: [settings-signing](../decisions/settings-signing.md)
- **SIGNING-6:** `malefica` MUST count a merge as changing `.malefica/config/` only where the merge's settings differ from those of every parent.
  Test: `settings_history::tests::a_merge_that_brings_in_a_signed_change_needs_no_signature`
  Why: [settings-signing](../decisions/settings-signing.md)
- **SIGNING-7:** While `malefica` refuses the base, `malefica` MUST refuse every gate, edit check, and commit check.
  Test: `base_ref::tests::a_base_whose_settings_commits_are_not_signed_is_refused_and_not_accepted`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SIGNING-8:** If the base a person chose has moved to a commit that doesn't descend from the last commit accepted for it, `malefica` MUST refuse the base until a person accepts it with `malefica trust --base`.
  Test: `base_ref::tests::a_rewritten_base_is_refused_until_a_person_confirms_it`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)

## Non-goals

- Reading the allowed-signers file's contents; git does.

## Related decisions

- [settings-signing](../decisions/settings-signing.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [pull-request-check](../decisions/pull-request-check.md)

## History

- 2026-12-24: first recorded, from RULES-8 to RULES-11 in [rules-format](rules-format.md), which it split from (#203).
- 2026-12-24: SIGNING-3 says when a base moves and from which commit it is judged, SIGNING-1, SIGNING-3, and SIGNING-4 split into SIGNING-5 to SIGNING-7, and SIGNING-8 states that a rewritten base is refused, because each requirement should hold one testable behaviour; SIGNING-5 gives the signature rule a subject (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/settings-signing.md).
