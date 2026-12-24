---
area: gates-format
paths: [crates/malefica/src/gates_config*.rs, crates/malefica/src/gate_environment*.rs, crates/malefica/src/base_config*.rs, docs/gates.schema.json, docs/formats/gates.md]
anchored: true
---

# The gates.toml format

## Purpose

`.malefica/config/gates.toml` names the commands the gates run, their time limits and environment, and the class of every file.
Malefica reads it, and so may editors, CI, and other tools that check or apply it.
In these requirements, the reader is any program that reads the file, Malefica or another.
The byte-level reference, with every key and default, is [docs/formats/gates.md](../formats/gates.md), and [docs/gates.schema.json](../gates.schema.json) publishes the file's shape.

## Requirements

- **GATES-1:** The reader MUST read `gates.toml` only from a commit: the base a person chose with `malefica trust --base`, otherwise `HEAD`, and never from the working tree.
  Test: `base_config::tests::uncommitted_settings_are_never_read`, `base_config::tests::with_no_base_settings_come_from_head_and_nothing_is_pending`
- **GATES-2:** When a base is chosen and `.malefica/config/` at `HEAD` differs from it, the reader MUST show in `malefica status` that the settings at `HEAD` are pending.
  Test: `base_config::tests::a_settings_change_on_head_is_pending_and_never_applied`
- **GATES-3:** The reader MUST read the whole file before using any of it, report every unknown key, wrong type, and broken rule at once with its key and array entry, and then apply none of the file.
  A file whose `version` is not the integer `1` MUST be reported for that alone.
  Test: `gates_config::tests::every_problem_is_reported_at_once_and_nothing_is_applied`, `gates_config::tests::another_version_stops_the_reading_there`
- **GATES-4:** `verify.command` MUST list 1 to 20 commands, each with a `name` of 1 to 32 lowercase ASCII letters, digits, `_`, or `-` that starts with a letter and is unique in the file.
  Test: `gates_config::tests::verify_commands_are_bounded_and_named_once_each`, `gates_config::tests::command_names_are_plain_identifiers`
- **GATES-5:** The commands in `gates.toml` MUST each be one non-empty line of at most 4096 bytes with no control characters.
  A gate MUST run it through `/bin/sh -c` in the worktree root with standard input closed.
  Test: `gates_config::tests::commands_are_single_lines_of_bounded_plain_text`, `gate_runner::tests::standard_input_is_closed`, `verify_gate::tests::commands_run_through_bin_sh_in_the_worktree_root`, `tdd_step::tests::the_test_template_runs_through_bin_sh_in_the_worktree_root`
- **GATES-6:** The durations in `gates.toml` MUST each be a whole number from 1, with no leading zero, followed by `s`, `m`, or `h`, and at most 24 hours.
  The reader MUST default `verify.timeout` to 10 minutes, a command's own timeout to `verify.timeout`, `test.timeout` to 5 minutes, and `queue.max_wait` to 15 minutes.
  Test: `gates_config::tests::durations_are_whole_numbers_of_one_unit`, `gates_config::tests::a_minimal_file_gets_every_default`
- **GATES-7:** The verify gate MUST run every verify command in order, each even after one fails, and pass only when all of them exit 0 and no file's content changed while they ran.
  Test: `verify_gate::tests::every_command_runs_even_after_one_fails`, `verify_gate::tests::a_file_changed_during_the_run_keeps_it_from_passing`
- **GATES-8:** `test.template` MUST contain `{file}` or `{name}`, each in plain shell text: not inside single quotes, double quotes, or backquotes, not right after `\` or `$`, and not in a comment.
  A runner MUST replace each placeholder with its value single-quoted, so the value reaches the command as one literal word.
  Test: `gates_config::tests::templates_that_would_break_the_selector_quoting_are_refused`, `test_selector::prop_tests::a_quoted_value_reaches_the_command_as_exactly_one_literal_word`
- **GATES-9:** The gates MUST each inherit only `PATH`, `HOME`, `TMPDIR`, `TMP`, and `TEMP` when they are set, and the names in `environment.allow`.
  The reader MUST refuse an allowed name that looks like a credential, as the reference defines, or that starts with `MALEFICA_`, in any case.
  Test: `verify_gate::tests::commands_get_only_the_environment_trust_covers`, `gate_environment::tests::common_credential_classes_and_the_reserved_prefix_are_refused`
- **GATES-10:** The trust a person grants MUST be bound to the command set digest ([INPUT-2](record-inputs.md)), so that it covers exactly each verify command's `name` and `run` in order, `test.template`, and every name a gate inherits.
  Test: `command_set::tests::every_part_that_decides_what_runs_changes_the_digest`, `command_set::tests::settings_that_run_nothing_leave_the_digest_alone`
- **GATES-14:** The published JSON Schema MUST accept every file a conforming reader accepts, and the reader MUST still check the rules the schema cannot express.
  Test: `gates_config::prop_tests::the_schema_accepts_every_file_malefica_accepts`, `gates_config::tests::the_schema_cannot_tell_a_whole_float_from_the_version`
- **GATES-15:** When `.malefica/config/` does not exist, `malefica init` MAY write `gates.toml` from the repository's root files, adding each detected language's commands in the reference's order, the first giving the test template.
  It MUST only read those files, run nothing, and never replace existing settings.
  Test: `detect::tests::several_languages_add_their_commands_in_order_and_the_first_gives_the_template`, `init::tests::detecting_runs_nothing_and_changes_no_project_file_even_once_trusted`, `init::tests::a_configured_repository_keeps_its_settings_and_trusts_the_bases_commands`
- **GATES-16:** When a base is chosen and `.malefica/config/` at `HEAD` differs from it, the reader MUST NOT apply the difference.
  Test: `base_config::tests::a_settings_change_on_head_is_pending_and_never_applied`
- **GATES-17:** If the commit GATES-1 reads from has no `gates.toml`, the reader MUST treat the repository as not configured, so no gate runs.
  Test: `base_config::tests::a_base_without_settings_is_not_configured_and_says_to_merge`
- **GATES-18:** When the command set digest is not one a person has trusted, the gates MUST run no verify command and no test command until a person trusts that set with `malefica trust`.
  Test: `verify_gate::tests::untrusted_commands_never_run_and_the_refusal_is_recorded`, `tdd_step::tests::untrusted_commands_are_refused_before_anything_runs`

## Non-goals

- Multi-line commands; longer steps belong in a script in the repository.
- Applying settings before they reach the base.

## Related decisions

- [gates-configuration](../decisions/gates-configuration.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [project-trust](../decisions/project-trust.md)
- [many-agents](../decisions/many-agents.md)

## History

- 2026-12-19: first recorded (#152).
- 2026-12-22: GATES-1, GATES-2, GATES-3, GATES-5, GATES-6, GATES-9, GATES-10, GATES-11, GATES-12, and GATES-13 open in the EARS form, because Muniment's requirement-areas asks for it (#194); [the old text](https://github.com/vixygrey/malefica-mcp/blob/19b63e6b0004572395ae32ecd8e015a244b76fed/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-11, now CLASS-1, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-12, now CLASS-2, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/gates-format.md).
- 2026-12-24: retired GATES-13, now CLASS-3, because the area splits by subject (#203); [the old text](https://github.com/vixygrey/malefica-mcp/blob/82428d019ba418d71ff0a86ffbfa3c806306ec52/docs/requirements/gates-format.md).
- 2026-12-24: GATES-1 names `malefica trust --base` as how a base is chosen, GATES-2 names `malefica status` as where pending settings are reported, and GATES-2 and GATES-10 split into GATES-16 to GATES-18, because each requirement should hold one testable behaviour; GATES-18 says what asking for trust again does (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/gates-format.md).
