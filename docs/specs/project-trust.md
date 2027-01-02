---
spec: project-trust
paths: [crates/malefica/src/trust*.rs, crates/malefica/src/repository_state*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Project trust

## Purpose

Malefica runs no command from `gates.toml` until a person has trusted that exact command set.
These say how trust is granted, kept, listed, and revoked, and what the TDD tool and the verify gate do without it; [RUN-7](gate-runs.md) records their refusals.
Which commands a set covers is [GATES-10](gates-format.md), and that the gates run nothing untrusted is [RUN-6](gate-runs.md).

In these requirements:

- The TDD tool is the `malefica_tdd_cycle` MCP tool, and the verify gate the `malefica_verify_gate` MCP tool. The writer is [record-format](record-format.md)'s.
- The command set is the base's, as [settings-source](settings-source.md) reads it: each verify command, the test template, and every environment name a gate inherits ([RUN-4](gate-runs.md)). Its digest is [INPUT-2](record-inputs.md)'s.
- The trust file is the repository's file in Malefica's user state directory: `~/Library/Application Support/malefica` on macOS, and elsewhere `$XDG_STATE_HOME/malefica`, or `~/.local/state/malefica` when that variable is unset or relative. A set is trusted when the trust file holds a grant for its digest; no trust file trusts no set. It lists grants oldest first, each with its grant time, such as `2026-12-01T09:30:00Z`.
- No interactive terminal is attached when standard input or standard output is not a terminal.
- A yes is an answer of `y`, `Y`, `yes`, `Yes`, or `YES`, ignoring whitespace around it; the end of input is not a yes.

## Requirements

- **TRUST-1:** If the command set is not trusted, the TDD tool and the verify gate MUST refuse, showing every part of the set untruncated, and say to run `malefica trust` in a terminal.
  Test: `trust::tests::untrusted_commands_are_refused_with_every_command_in_full`, `untrusted_commands_are_refused_with_what_to_do`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-2:** If the trust file exists but cannot be read or parsed, the TDD tool and the verify gate MUST fail with that error, and not refuse the commands as untrusted.
  Test: `trust::tests::trust_that_cannot_be_read_is_an_error_not_a_refusal`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-3:** The MCP server MUST offer no tool that grants trust.
  Check: inspection: no MCP tool handler under `crates/malefica-cli/src/mcp/`, directly or through the code it calls, reaches `trust::grant` or `trust::grant_commands`.
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-4:** If no interactive terminal is attached and neither `--list` nor `--revoke` is given, `malefica trust` MUST refuse, choosing no base and trusting nothing.
  Test: `trust_command::tests::granting_needs_an_interactive_terminal_and_changes_nothing_without_one`, `trusting_without_a_terminal_is_refused_and_grants_nothing`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-5:** If no interactive terminal is attached, `malefica init` MUST choose no base and trust nothing, and say to run `malefica trust` in a terminal.
  Test: `init::tests::without_a_terminal_it_writes_the_files_but_chooses_and_trusts_nothing`, `init_without_a_terminal_sets_up_everything_but_the_base_and_trust`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-6:** `malefica` MUST show every part of the command set untruncated and ask before `malefica trust` or `malefica init` grants trust, and MUST grant it only on a yes.
  Test: `trust_command::tests::the_first_run_proposes_the_base_shows_the_commands_and_trusts_them`, `trust_command::tests::anything_but_yes_trusts_nothing`, `trust_command::tests::ids_are_shortened_for_people_and_yes_is_read_loosely`, `init::tests::declining_trust_trusts_nothing_and_a_second_run_changes_nothing`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-7:** If `HEAD`'s `.malefica/config/` differs from the base's, `malefica trust` MUST say so and MUST NOT show `HEAD`'s commands.
  Test: `trust_command::tests::pending_settings_on_head_are_mentioned_and_not_shown`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **TRUST-8:** When a person grants trust, the writer MUST append a `trusted` entry whose `granted` is the set's digest and whose `source` is `init` or `trust`, the command that granted it.
  Test: `trust::tests::a_grant_records_a_trusted_entry_then_keeps_trust`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-9:** If the command set is already trusted, `malefica` MUST NOT ask to trust it or append another `trusted` entry.
  Test: `trust_command::tests::commands_already_trusted_are_not_asked_about_again`, `init::tests::commands_already_trusted_are_not_asked_about_again`, `trust::tests::a_grant_records_a_trusted_entry_then_keeps_trust`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-10:** `malefica` MUST key the trust file by the commit `git rev-list --first-parent --max-parents=0 HEAD` prints and the canonical path `git rev-parse --git-common-dir` prints, so every worktree of a repository shares it and a clone does not.
  Test: `repository_state::tests::worktrees_share_the_state_and_a_fresh_clone_does_not`
  Why: [project-trust](../decisions/project-trust.md), [many-agents](../decisions/many-agents.md)
- **TRUST-11:** `malefica` MUST write the trust file with mode `0600`.
  Test: `repository_state::tests::the_file_is_canonical_json_readable_only_by_the_user`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-12:** When a grant would make the trust file hold 33 sets, `malefica` MUST remove the oldest grant, never the new one, and print its time.
  Test: `repository_state::tests::the_oldest_set_is_dropped_past_the_limit`, `trust_command::tests::trusting_past_the_limit_says_which_set_was_dropped`, `init::tests::trusting_the_written_commands_past_the_limit_says_which_set_was_dropped`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-13:** The `--list` option of `malefica trust` MUST work without an interactive terminal, and show the base and each trusted set's short digest, grant time, granting command, and commands.
  Test: `trust_command::tests::listing_and_revoking_work_without_a_terminal`, `trust_command::tests::listing_shows_a_repository_with_no_base`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-14:** The `--revoke` option of `malefica trust` MUST work without an interactive terminal, stop trusting the current command set, and say whether it was trusted.
  Test: `trust_command::tests::listing_and_revoking_work_without_a_terminal`, `trust::tests::revoking_stops_the_commands_and_says_whether_they_were_trusted`
  Why: [project-trust](../decisions/project-trust.md)
- **TRUST-15:** If the repository has no commits, `malefica` MUST keep no trust for it, and refuse every MCP tool, saying to commit first.
  Test: `repository_state::tests::a_repository_with_no_commits_cannot_be_trusted_yet`, `mcp::tools::tests::a_repository_without_commits_is_refused_by_every_tool`, `init::tests::a_repository_with_no_commits_is_set_up_without_a_base_or_trust`
  Why: [project-trust](../decisions/project-trust.md)

## Non-goals

- Which commands a set covers, and when a change asks for trust again: [gates-format](gates-format.md).
- How the base is chosen, beyond choosing none without a terminal: [settings-source](settings-source.md).
- CI, which needs no trust.
- An agent with a shell, which can run the commands or edit the trust file itself.

## Related decisions

- [project-trust](../decisions/project-trust.md)
- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [many-agents](../decisions/many-agents.md)

## History

- 2026-12-27: first recorded (#222).
- 2026-12-27: TRUST-12 covers `malefica init` too, which had dropped a set silently when trusting the commands it wrote, the Purpose gives the trust file's order and grant times, and `paths` adds `repository_state*.rs`, where the trust file is kept; TRUST-9 drops a phrase that only repeated TRUST-6 (#223); [the old text](https://github.com/vixygrey/malefica-mcp/blob/80c62cec765d4663fc85a132aaeb3d9f2124142f/docs/specs/project-trust.md).
