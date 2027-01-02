---
spec: result-statement
paths: [crates/malefica/src/pr_statement*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# The result's statement

## Purpose

When a pull request passes, `malefica check-pr` writes its result as an in-toto Statement, which the evidence workflow signs, and gates and verifiers read.
The properties it lists are set out in [pull-request-result](pull-request-result.md); these requirements set out the rest of the statement, so that a verifier can tell which head it covers and under which rules it was judged.
Every digest is lowercase hexadecimal: a git object ID as git prints it, or a SHA-256.
The specification for the format is [in-toto's Simple Verification Result](https://github.com/in-toto/attestation/blob/main/spec/predicates/svr.md), and [docs/design/pull-request-check.md](../design/pull-request-check.md) shows an example.

## Requirements

- **STATEMENT-1:** The result MUST be an in-toto Statement v1, with a `_type` of `https://in-toto.io/Statement/v1` and a `predicateType` of `https://in-toto.io/attestation/svr/v0.2`.
  Test: `pr_statement::tests::a_passing_check_states_what_it_judged_and_under_which_rules`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **STATEMENT-2:** The result's `subject` MUST list exactly the head commit, named `head` with a `gitCommit` digest, then the head's tree, named `head-tree` with a `gitTree` digest.
  Test: `pr_statement::tests::a_passing_check_states_what_it_judged_and_under_which_rules`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **STATEMENT-3:** The result's `verifier.policies` MUST list exactly the base commit, named `base` with a `gitCommit` digest, then the tree of `.malefica/config/` at the base, named `.malefica/config` with a `gitTree` digest, then the command set digest of the base's verify commands ([INPUT-2](record-inputs.md)), named `commands` with a `sha256` digest.
  Test: `pr_statement::tests::a_passing_check_states_what_it_judged_and_under_which_rules`
  Why: [pull-request-check](../decisions/pull-request-check.md), [project-trust](../decisions/project-trust.md)
- **STATEMENT-4:** The result's `verifier.id` MUST be `https://malefica-mcp.dev/verifier/check-pr/v1`.
  Test: `pr_statement::tests::a_passing_check_states_what_it_judged_and_under_which_rules`
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **STATEMENT-5:** `check-pr` MUST take a new `verifier.id`, ending in the next `vN`, whenever a change would make it pass, or fail, for inputs it didn't before, or list a different set of properties for them, measured against the requirements in force when the current `verifier.id` was first used.
  Check: inspection, in review of each pull request that changes what `check-pr` passes or lists.
  Why: [pull-request-check](../decisions/pull-request-check.md)
- **STATEMENT-6:** The result's `timeCreated` MUST be the time `check-pr` writes the result, in UTC, truncated to the second, as `YYYY-MM-DDTHH:MM:SSZ`.
  Test: `pr_statement::tests::a_passing_check_states_what_it_judged_and_under_which_rules`
  Why: [pull-request-check](../decisions/pull-request-check.md)

## Non-goals

- Signing the statement; the evidence workflow does, as [docs/design/pull-request-signing.md](../design/pull-request-signing.md) plans.
- Wrapping slices or the record as in-toto statements; they keep Malefica's own formats.

## Related decisions

- [pull-request-check](../decisions/pull-request-check.md)
- [project-trust](../decisions/project-trust.md)

## History

- 2026-12-24: first recorded, from "The result" in [docs/design/pull-request-check.md](../design/pull-request-check.md) (#200).
