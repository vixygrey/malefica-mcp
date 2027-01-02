---
spec: rules-format
paths: [crates/malefica/src/rules_config*.rs, docs/rules.schema.json]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# The rules.toml format

## Purpose

`.malefica/config/rules.toml` sets what evidence slices disclose, whether commits carry a `Malefica-Record` trailer, who may sign settings commits, and the issue reference check.
Malefica reads it, and so may editors, CI, and tools without Malefica, which must read it exactly as Malefica does.
In these requirements, the reader is any program that reads the file, Malefica or another.
These requirements are the rules a second reader or a reviewer must honour.
The byte-level reference, with every key, value, and default, is [docs/formats/rules.md](../formats/rules.md).

## Requirements

- **RULES-3:** If `version` is missing or is not the integer `1`, the reader MUST report that problem alone, so an empty file is refused.
  Test: `rules_config::tests::the_version_is_required_and_another_version_is_reported_alone`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-4:** The reader MUST report every unknown table or key, wrong type, and broken rule at once, each with its key and what to write instead.
  Test: `rules_config::tests::every_problem_in_the_file_is_reported_at_once`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-5:** When `rules.toml` is not a readable file or has a problem the reader reports, `malefica` MUST run no gate and report no pass or fail, as when `gates.toml` has one.
  Type: security
  Test: `ci_verify::tests::settings_the_base_cannot_use_are_an_error`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-6:** The published JSON Schema MUST NOT reject any file Malefica accepts.
  Test: `rules_config::prop_tests::the_schema_accepts_every_file_malefica_accepts`
  Why: [settings-schemas](../decisions/settings-schemas.md)
- **RULES-7:** `settings.signed_by` MUST be a path from the repository root under `.malefica/config/`, with no empty, `.`, or `..` segment, no backslash, and no control character, that names neither `gates.toml` nor `rules.toml`.
  Type: security
  Test: `rules_config::tests::the_signers_file_must_be_a_plain_path_to_a_file_under_the_settings`, `rules_config::prop_tests::a_signers_path_is_accepted_exactly_when_it_is_a_plain_file_under_the_settings`
  Why: [settings-signing](../decisions/settings-signing.md)
- **RULES-12:** `commits.reference_pattern` MUST use the syntax of Rust's `regex` crate, case-sensitive as written.
  Test: `rules_config::tests::the_default_pattern_matches_issues_and_tickets_only`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-13:** The reader MUST refuse a reference pattern that can match zero characters, or that can never match anything.
  Test: `rules_config::tests::a_pattern_that_can_match_nothing_or_never_match_is_refused`, `rules_config::prop_tests::no_accepted_pattern_fits_an_empty_message`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-14:** When `commits.require_reference` is `true`, the `commit-msg` hook MUST refuse a message the pattern does not match after `git stripspace --strip-comments`, except a commit that changes only `.malefica/evidence/`.
  Test: `commit_hooks::tests::a_required_reference_is_checked_outside_comments`, `commit_hooks::tests::an_evidence_commit_needs_no_reference`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-15:** When `evidence.share` is `"none"`, the `pre-commit` hook MUST stage no slice.
  Test: `commit_hooks::tests::a_base_that_shares_no_slices_stages_none`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-16:** When `evidence.commit_trailer` is `false`, the `commit-msg` hook MUST add no `Malefica-Record` trailer.
  Test: `commit_hooks::tests::a_base_that_asks_for_no_trailer_gets_none`
  Why: [evidence-record](../decisions/evidence-record.md)
- **RULES-17:** The reader MUST give every table and key but `version` that `rules.toml` leaves out its default, so a file holding only `version = 1` reads as no file does.
  Test: `rules_config::tests::a_file_with_only_its_version_is_every_default`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-18:** If the file has any problem RULES-4 reports, the reader MUST apply none of it.
  Test: `rules_config::tests::every_problem_in_the_file_is_reported_at_once`, `rules_config::prop_tests::one_bad_value_anywhere_rejects_the_whole_file`
  Why: [rules-configuration](../decisions/rules-configuration.md)
- **RULES-19:** The published JSON Schema SHOULD reject every structural mistake Malefica rejects, an unknown table or key, a value of the wrong type or outside its set, and a missing or other `version`; it accepts `version = 1.0`, which Malefica rejects, since JSON has one kind of number.
  Test: `rules_config::prop_tests::the_schema_rejects_every_structural_mistake_malefica_rejects`, `rules_config::tests::the_schema_rejects_the_structural_mistakes_malefica_rejects`, `rules_config::tests::the_schema_cannot_tell_a_whole_float_from_the_version`
  Why: [settings-schemas](../decisions/settings-schemas.md)
- **RULES-20:** `commits.reference_pattern` MUST be 1 to 256 Unicode characters, with no control character, and compile within a size limit of 1 MiB in the `regex` crate.
  Test: `rules_config::tests::a_pattern_has_limits_on_its_length_characters_and_size`
  Why: [rules-configuration](../decisions/rules-configuration.md)

## Non-goals

- Requiring an issue reference by default; the check is opt-in.
- Defining what a slice holds for each `evidence.time` and `evidence.refusals` value; [slice-disclosure](slice-disclosure.md) does.
- The pull request check's signing settings, `signing.mode` and `signing.key`, which are not part of version 1 ([#44](https://github.com/vixygrey/malefica-mcp/issues/44)).

## Related decisions

- [rules-configuration](../decisions/rules-configuration.md)
- [settings-signing](../decisions/settings-signing.md)
- [settings-schemas](../decisions/settings-schemas.md)
- [evidence-slices](../decisions/evidence-slices.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [slice-disclosure](../decisions/slice-disclosure.md)
- [pull-request-check](../decisions/pull-request-check.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: RULES-1, RULES-2, RULES-4, RULES-5, RULES-10, RULES-11, RULES-13, and RULES-15 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/rules-format.md).
- 2026-12-24: retired RULES-8, now SIGNING-1, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/rules-format.md).
- 2026-12-24: retired RULES-9, now SIGNING-2, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/rules-format.md).
- 2026-12-24: retired RULES-10, now SIGNING-3, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/rules-format.md).
- 2026-12-24: retired RULES-11, now SIGNING-4, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/rules-format.md).
- 2026-12-24: RULES-15 names the hooks it binds, and splits into RULES-15 and RULES-16, because each requirement should hold one testable behaviour; its rule that the pull request check judges no trailers is RESULT-5's, under [pull-request-result](pull-request-result.md) (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/rules-format.md).
- 2026-12-24: retired RULES-1, now SOURCE-5 and SOURCE-6, because where the settings come from splits into [settings-source](settings-source.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/rules-format.md).
- 2026-12-24: retired RULES-2, now SOURCE-7 and RULES-17, because where the settings come from splits into [settings-source](settings-source.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/rules-format.md).
- 2026-12-24: RULES-1, RULES-2, RULES-4, RULES-6, and RULES-12 split into RULES-17 to RULES-20, and SOURCE-6, because each requirement should hold one testable behaviour; RULES-1's pending rule is SOURCE-2's and SOURCE-3's, which cover all of `.malefica/config/`; and RULES-3 and RULES-7 each read as one rule, and after the cold read, RULES-5, RULES-19, and RULES-20 say what cannot be used, what the schema accepts, and the size limit (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/rules-format.md).
