---
spec: gate-runs
paths: [crates/malefica/src/verify_gate*.rs, crates/malefica/src/gate_runner*.rs, crates/malefica/src/test_selector*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# How the gates run

## Purpose

The verify gate and the test gate run the commands `.malefica/config/gates.toml` names, as [gates-format](gates-format.md) reads them.
These requirements say how a gate runs a command, what it inherits, and when the verify gate passes, so the record's receipts mean the same for every runner.
[docs/formats/gates.md](../formats/gates.md) is the byte-level reference.

## Requirements

- **RUN-1:** The gates MUST run each command through `/bin/sh -c` in the worktree root, with standard input closed.
  Type: functional
  Test: `gate_runner::tests::standard_input_is_closed`, `verify_gate::tests::commands_run_through_bin_sh_in_the_worktree_root`, `tdd_step::tests::the_test_template_runs_through_bin_sh_in_the_worktree_root`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **RUN-2:** The verify gate MUST run every verify command in order, whatever the ones before it did.
  Type: functional
  Test: `verify_gate::tests::every_command_runs_even_after_one_fails`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **RUN-3:** The verify gate MUST pass when, and only when, every verify command exits 0 and the tested content ([INPUT-3](record-inputs.md)) is the same at the end of the run as at its start.
  Test: `verify_gate::tests::every_command_runs_even_after_one_fails`, `verify_gate::tests::a_file_changed_during_the_run_keeps_it_from_passing`
  Why: [gates-configuration](../decisions/gates-configuration.md), [many-agents](../decisions/many-agents.md)
- **RUN-4:** The commands a gate runs MUST each inherit only those of `PATH`, `HOME`, `TMPDIR`, `TMP`, `TEMP`, and the names in `environment.allow` that are set.
  Test: `verify_gate::tests::commands_get_only_the_environment_trust_covers`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **RUN-5:** The test gate MUST replace each `{file}` and `{name}` in `test.template` with its value single-quoted, so the value reaches the command as one literal word.
  Test: `test_selector::prop_tests::a_quoted_value_reaches_the_command_as_exactly_one_literal_word`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **RUN-6:** When the command set digest is not one a person has trusted, the gates MUST run no verify command and no test command until a person trusts that set with `malefica trust`.
  Test: `verify_gate::tests::untrusted_commands_never_run_and_the_refusal_is_recorded`, `tdd_step::tests::untrusted_commands_are_refused_before_anything_runs`
  Why: [project-trust](../decisions/project-trust.md)
- **RUN-7:** When a gate refuses to run a command set no person has trusted, the writer MUST record the refusal in the evidence record.
  Test: `verify_gate::tests::untrusted_commands_never_run_and_the_refusal_is_recorded`, `tdd_step::tests::untrusted_commands_are_refused_before_anything_runs`, `trust::tests::a_refusal_is_recorded_as_a_trust_refusal`
  Why: [project-trust](../decisions/project-trust.md)

## Non-goals

- Sandboxing a command: a gate limits what a command inherits, not what it can reach.
- Deciding which commands run; [gates-format](gates-format.md) and the trust a person grants do.

## Related decisions

- [gates-configuration](../decisions/gates-configuration.md)
- [project-trust](../decisions/project-trust.md)

## History

- 2026-12-24: first recorded, from GATES-5, GATES-7, GATES-8, GATES-9, and GATES-18 in [gates-format](gates-format.md), which it split from; and after the cold read, RUN-2, RUN-4, and RUN-5 say more exactly what they cover, and RUN-7 states the refusal record RUN-6's test already checks (#207).
- 2026-12-27: RUN-7 covers the test gate's refusal too, which the project-trust spec's draft had as its own requirement (#222); [the old text](https://github.com/vixygrey/malefica-mcp/blob/fb9b1f490f515ad08b660cfa4291fa48c68596a5/docs/specs/gate-runs.md).
