---
area: rules-format
paths: [crates/malefica/src/rules_config*.rs, docs/rules.schema.json]
anchored: true
---

# The rules.toml format

## Purpose

`.malefica/config/rules.toml` sets what evidence slices disclose, whether commits carry a `Malefica-Record` trailer, who may sign settings commits, and the issue reference check.
Malefica reads it, and so may editors, CI, and tools without Malefica, which must read it exactly as Malefica does.
In these requirements, the reader is any program that reads the file, Malefica or another.
These requirements are the rules a second reader or a reviewer must honour.
The byte-level reference, with every key, value, and default, is [docs/formats/rules.md](../formats/rules.md).

## Requirements

- **RULES-1:** The reader MUST read `rules.toml` from the same commit as `gates.toml`, the base or `HEAD` when no base was chosen, never from the working tree, and MUST NOT let anything override it.
  A change to it on `HEAD` MUST stay pending until it is merged and fetched.
  Test: `base_config::tests::rules_come_from_the_base_and_head_changes_are_pending`
- **RULES-2:** If the commit the reader reads has no `rules.toml`, the reader MUST give every setting its default, and every table and key but `version` MAY be left out and then MUST take its default.
  A file holding only `version = 1` MUST read the same as no file.
  Test: `base_config::tests::without_rules_toml_every_rule_is_the_default`, `rules_config::tests::a_file_with_only_its_version_is_every_default`
- **RULES-3:** `version` MUST be the integer `1`; a file with another version, or none, MUST be reported for that alone, so an empty file is refused.
  Test: `rules_config::tests::the_version_is_required_and_another_version_is_reported_alone`
- **RULES-4:** The reader MUST report every unknown table or key, wrong type, and broken rule at once, each with its key and what to write instead, and MUST apply none of the file.
  Test: `rules_config::tests::every_problem_in_the_file_is_reported_at_once`, `rules_config::prop_tests::one_bad_value_anywhere_rejects_the_whole_file`
- **RULES-5:** When `rules.toml` cannot be used, `malefica` MUST run nothing and judge nothing, as when `gates.toml` cannot be used.
  Test: `ci_verify::tests::settings_the_base_cannot_use_are_an_error`
- **RULES-6:** The published JSON Schema MUST NOT reject any file Malefica accepts, and SHOULD reject every structural mistake Malefica rejects: an unknown table or key, a value of the wrong type or outside its set, and a missing or other `version`.
  The one it cannot reject is `version = 1.0`, because JSON has one kind of number.
  Test: `rules_config::prop_tests::the_schema_accepts_every_file_malefica_accepts`, `rules_config::prop_tests::the_schema_rejects_every_structural_mistake_malefica_rejects`, `rules_config::tests::the_schema_rejects_the_structural_mistakes_malefica_rejects`, `rules_config::tests::the_schema_cannot_tell_a_whole_float_from_the_version`
- **RULES-7:** `settings.signed_by` MUST be a path from the repository root under `.malefica/config/`, with no empty, `.`, or `..` segment, no backslash, and no control character, and MUST NOT name `gates.toml` or `rules.toml`.
  Test: `rules_config::tests::the_signers_file_must_be_a_plain_path_to_a_file_under_the_settings`, `rules_config::prop_tests::a_signers_path_is_accepted_exactly_when_it_is_a_plain_file_under_the_settings`
- **RULES-8:** The allowed-signers file MUST exist as a regular file at the same commit as the rest of the settings, and a copy only in the working tree MUST NOT count.
  Signatures MUST be judged by git against that file, so git's reading of it is the only one.
  Test: `base_config::tests::the_signers_file_must_be_committed_with_the_rules`, `settings_signature::tests::a_commit_signed_by_a_listed_key_verifies`, `settings_signature::tests::git_alone_reads_the_allowed_signers_file`
- **RULES-9:** When the base sets `signed_by`, the pull request check MUST judge every settings commit in the pull request against the base's allowed-signers file.
  Test: `pr_check::tests::settings_commits_must_be_signed_by_a_listed_key_when_the_base_asks`
- **RULES-10:** When a new base is chosen locally, `malefica` MUST judge each commit that changes `.malefica/config/` between the last accepted base and the new one against the file its parent's settings name, so a commit cannot add the key that signs it.
  A merge MUST need a signature only where it differs from every parent.
  Test: `settings_history::tests::a_commit_cannot_add_the_key_that_signs_it`, `settings_history::tests::a_merge_that_brings_in_a_signed_change_needs_no_signature`
- **RULES-11:** If a base's settings commits fail that judgement, `malefica` MUST refuse the base, and MUST run nothing and judge nothing until a person confirms the base with `malefica trust --base`.
  Test: `base_ref::tests::a_base_whose_settings_commits_are_not_signed_is_refused_and_not_accepted`
- **RULES-12:** `commits.reference_pattern` MUST use the syntax of Rust's `regex` crate, case-sensitive as written, and MUST be 1 to 256 characters with no control character that compiles within Malefica's size limit.
  Test: `rules_config::tests::a_pattern_has_limits_on_its_length_characters_and_size`, `rules_config::tests::the_default_pattern_matches_issues_and_tickets_only`
- **RULES-13:** The reader MUST refuse a reference pattern that can match zero characters, or that can never match anything.
  Test: `rules_config::tests::a_pattern_that_can_match_nothing_or_never_match_is_refused`, `rules_config::prop_tests::no_accepted_pattern_fits_an_empty_message`
- **RULES-14:** When `commits.require_reference` is `true`, the `commit-msg` hook MUST refuse a message the pattern does not match after `git stripspace --strip-comments`, except a commit that changes only `.malefica/evidence/`.
  Test: `commit_hooks::tests::a_required_reference_is_checked_outside_comments`, `commit_hooks::tests::an_evidence_commit_needs_no_reference`
- **RULES-15:** When `evidence.share` is `"none"`, the commits MUST carry no slice, and when `evidence.commit_trailer` is `false`, commits MUST carry no `Malefica-Record` trailer and the pull request check MUST NOT judge the trailers a pull request holds.
  Test: `commit_hooks::tests::a_base_that_shares_no_slices_stages_none`, `commit_hooks::tests::a_base_that_asks_for_no_trailer_gets_none`, `pr_check::tests::a_base_that_asks_for_no_trailer_has_no_trailer_judged`

## Non-goals

- Changing the settings from the working tree, the environment, or the command line; only the committed file counts.
- Reading the allowed-signers file's contents; git does.
- Requiring an issue reference by default; the check is opt-in.
- Defining what a slice holds for each `evidence.time` and `evidence.refusals` value; the slice format does.
- The pull request check's signing settings, `signing.mode` and `signing.key`, which are not part of version 1 ([#44](https://github.com/vixygrey/malefica-mcp/issues/44)).

## Related decisions

- [evidence-slices](../decisions/evidence-slices.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [slice-disclosure](../decisions/slice-disclosure.md)
- [pull-request-check](../decisions/pull-request-check.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: RULES-1, RULES-2, RULES-4, RULES-5, RULES-10, RULES-11, RULES-13, and RULES-15 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/rules-format.md).
