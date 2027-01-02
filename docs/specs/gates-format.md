---
spec: gates-format
paths: [crates/malefica/src/gates_config*.rs, crates/malefica/src/gate_environment*.rs, docs/gates.schema.json, docs/formats/gates.md]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# The gates.toml format

## Purpose

`.malefica/config/gates.toml` names the commands the gates run, their time limits and environment, and the class of every file.
Malefica reads it, and so may editors, CI, and other tools that check or apply it.
In these requirements, the reader is any program that reads the file, Malefica or another.
The byte-level reference, with every key and default, is [docs/formats/gates.md](../formats/gates.md), and [docs/gates.schema.json](../gates.schema.json) publishes the file's shape.

## Requirements

- **GATES-3:** The reader MUST read the whole file before using any of it, and report every unknown key, wrong type, and broken rule at once, each with its key and array entry, except as GATES-20 says.
  Test: `gates_config::tests::every_problem_is_reported_at_once_and_nothing_is_applied`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-4:** `verify.command` MUST list 1 to 20 commands, each with a `name` of 1 to 32 lowercase ASCII letters, digits, `_`, or `-` that starts with a letter and is unique in the file.
  Test: `gates_config::tests::verify_commands_are_bounded_and_named_once_each`, `gates_config::tests::command_names_are_plain_identifiers`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-5:** The `run` of each verify command and `test.template` MUST each be one non-empty line of at most 4096 bytes with no control characters.
  Test: `gates_config::tests::commands_are_single_lines_of_bounded_plain_text`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-6:** The durations in `gates.toml` MUST each be a whole number from 1, with no leading zero, followed by `s`, `m`, or `h`, and at most 24 hours.
  Test: `gates_config::tests::durations_are_whole_numbers_of_one_unit`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-8:** `test.template` MUST contain `{file}` or `{name}`, each in plain shell text: not inside single quotes, double quotes, or backquotes, not right after `\` or `$`, and not in a comment.
  Type: security
  Test: `gates_config::tests::templates_that_would_break_the_selector_quoting_are_refused`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-9:** The reader MUST refuse a name in `environment.allow` that looks like a credential, as the reference defines, or that starts with `MALEFICA_`, in any case.
  Type: security
  Test: `gate_environment::tests::common_credential_classes_and_the_reserved_prefix_are_refused`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-10:** The trust a person grants MUST be bound to the command set digest ([INPUT-2](record-inputs.md)), so that it covers exactly each verify command's `name` and `run` in order, `test.template`, and the names in `environment.allow`.
  Type: security
  Test: `command_set::tests::every_part_that_decides_what_runs_changes_the_digest`, `command_set::tests::settings_that_run_nothing_leave_the_digest_alone`
  Why: [project-trust](../decisions/project-trust.md)
- **GATES-14:** The published JSON Schema MUST accept every file Malefica accepts.
  Test: `gates_config::prop_tests::the_schema_accepts_every_file_malefica_accepts`
  Why: [settings-schemas](../decisions/settings-schemas.md)
- **GATES-15:** When `.malefica/config/` does not exist, `malefica init` MAY write `gates.toml` from the repository's root files, adding each detected language's commands in the order [docs/formats/gates.md](../formats/gates.md#what-malefica-init-writes) gives, the first giving the test template.
  Test: `detect::tests::several_languages_add_their_commands_in_order_and_the_first_gives_the_template`
  Why: [project-trust](../decisions/project-trust.md)
- **GATES-19:** If the file has any problem GATES-3 or GATES-20 reports, the reader MUST apply none of it.
  Test: `gates_config::tests::every_problem_is_reported_at_once_and_nothing_is_applied`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-20:** If `version` is missing or is not the integer `1`, the reader MUST report that problem alone.
  Test: `gates_config::tests::another_version_stops_the_reading_there`, `gates_config::tests::required_settings_are_named_when_missing`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-21:** The reader MUST default `verify.timeout` to 10 minutes, a command's own timeout to `verify.timeout`, `test.timeout` to 5 minutes, and `queue.max_wait` to 15 minutes.
  Test: `gates_config::tests::a_minimal_file_gets_every_default`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **GATES-22:** The reader MUST check every rule the published JSON Schema cannot express.
  Test: `gates_config::tests::the_schema_cannot_tell_a_whole_float_from_the_version`
  Why: [settings-schemas](../decisions/settings-schemas.md)
- **GATES-23:** When `malefica init` detects the repository's languages, `malefica init` MUST only read the repository's files, and run nothing.
  Type: security
  Test: `init::tests::detecting_runs_nothing_and_changes_no_project_file_even_once_trusted`
  Why: [project-trust](../decisions/project-trust.md)
- **GATES-24:** If `.malefica/config/` exists, `malefica init` MUST NOT change any file under `.malefica/config/`.
  Test: `init::tests::a_configured_repository_keeps_its_settings_and_trusts_the_bases_commands`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)

## Non-goals

- Multi-line commands; longer steps belong in a script in the repository.

## Related decisions

- [gates-configuration](../decisions/gates-configuration.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [project-trust](../decisions/project-trust.md)
- [many-agents](../decisions/many-agents.md)
- [settings-schemas](../decisions/settings-schemas.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: GATES-1, GATES-2, GATES-3, GATES-5, GATES-6, GATES-9, GATES-10, GATES-11, GATES-12, and GATES-13 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-11, now CLASS-1, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-12, now CLASS-2, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-13, now CLASS-3, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/gates-format.md).
- 2026-12-24: GATES-1 names `malefica trust --base` as how a base is chosen, GATES-2 names `malefica status` as where pending settings are reported, and GATES-2 and GATES-10 split into GATES-16 to GATES-18, because each requirement should hold one testable behaviour; GATES-18 says what asking for trust again does (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-1, now SOURCE-1, because where the settings come from splits into [settings-source](settings-source.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-2, now SOURCE-2, because where the settings come from splits into [settings-source](settings-source.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-16, now SOURCE-3, because where the settings come from splits into [settings-source](settings-source.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-17, now SOURCE-4, because where the settings come from splits into [settings-source](settings-source.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-7, now RUN-2 and RUN-3, because how a gate runs splits into [gate-runs](gate-runs.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-18, now RUN-6, because how a gate runs splits into [gate-runs](gate-runs.md) (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
- 2026-12-24: GATES-5, GATES-8, and GATES-9 move their rules for running a command to [gate-runs](gate-runs.md) as RUN-1, RUN-5, and RUN-4, and GATES-3, GATES-6, GATES-14, and GATES-15 split into GATES-19 to GATES-24, because each requirement should hold one testable behaviour, and after the cold read, GATES-3, GATES-5, GATES-10, GATES-14, GATES-15, GATES-19, GATES-20, GATES-23, and GATES-24 say more exactly what they cover (#207); [the old text](https://github.com/vixygrey/malefica-mcp/blob/dc37f0a4e5148b89448715803a5a61577a19fb33/docs/requirements/gates-format.md).
