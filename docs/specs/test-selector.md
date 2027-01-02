---
spec: test-selector
paths: [crates/malefica/src/test_selector*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Test selector

## Purpose

An agent chooses which test a TDD step runs by passing a test file and an optional test name, and both values reach a shell command through the test template.
These say which values the TDD tool refuses before it puts them into the template.

In these requirements:

- The TDD tool is the `malefica_tdd_cycle` MCP tool, and `test_file` and `test_name` are its parameters: `test_file` is a path relative to the repository root, and `test_name` is given when the call includes it as a string.
- `test.template` is the test template in `gates.toml` ([GATES-8](gates-format.md)).
- The repository root is the root of the worktree the TDD tool runs in, with symbolic links followed.
- To refuse is to return an error, run no command, and append nothing to the evidence record.
- A length counts Unicode scalar values, and a control character is one in Unicode's `Cc` category, such as a newline or a tab.
- A secret path is one, taken relative to the repository root, whose last part is `.env` or starts with `.env.`, that ends in `.pem`, or whose text anywhere contains `secret` or `credentials`, all ignoring case.

## Requirements

- **SELECT-1:** If `test_file` is empty, longer than 1,000 characters, or holds a control character, the TDD tool MUST refuse it.
  Test: `test_selector::tests::an_empty_or_long_test_file_is_rejected`, `test_selector::tests::each_refusal_names_the_value_and_what_to_do`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-2:** If `test_file` is absolute on the host platform or has a part that is exactly `..`, the TDD tool MUST refuse it.
  Test: `test_selector::prop_tests::paths_that_leave_the_repository_are_refused`, `test_selector::tests::the_test_file_must_exist_inside_the_repository`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-3:** If `test_file` does not resolve, after following symbolic links, to an existing regular file, the TDD tool MUST refuse it.
  Test: `test_selector::tests::the_test_file_must_exist_inside_the_repository`, `test_selector::tests::each_refusal_names_the_value_and_what_to_do`, `tdd_step::tests::a_refused_selector_runs_nothing_and_leaves_the_record_unchanged`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-4:** If `test_file` resolves, after following symbolic links, to a path outside the repository root, the TDD tool MUST refuse it.
  Test: `test_selector::tests::a_symlink_that_leaves_the_repository_is_rejected`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-5:** If `test_file`, or the path it resolves to after following symbolic links, is a secret path, the TDD tool MUST refuse it.
  Test: `test_selector::tests::a_secret_path_is_rejected`, `test_selector::tests::a_link_to_a_secret_inside_the_repository_is_rejected`, `tdd_step::tests::a_refused_selector_runs_nothing_and_leaves_the_record_unchanged`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-6:** If `test_name` is given and is empty, longer than 500 characters, or holds a control character, the TDD tool MUST refuse it.
  Test: `test_selector::tests::control_characters_and_long_values_are_rejected`, `test_selector::tests::the_longest_test_name_is_accepted`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-7:** If `test.template` contains `{name}` and the call gives no `test_name`, the TDD tool MUST refuse the call.
  Test: `test_selector::tests::a_template_needs_a_placeholder_and_the_values_it_uses`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **SELECT-8:** When the TDD tool refuses a call under SELECT-1 to SELECT-7, the TDD tool MUST give a message that names the parameter at fault and what to pass instead.
  Test: `test_selector::tests::each_refusal_names_the_value_and_what_to_do`
  Example: ``` `test_file` does not exist: `tests/nope.rs`; create the test first, or pass the path of an existing test file ```
  Why: [gates-configuration](../decisions/gates-configuration.md)

## Non-goals

- How the values are quoted into the template: [RUN-5](gate-runs.md).
- Which templates `gates.toml` accepts: [GATES-8](gates-format.md).
- How green and refactor compare the test file with red's: [tamper checks](test-tamper.md).

## Related decisions

- [gates-configuration](../decisions/gates-configuration.md)

## History

- 2026-12-27: first recorded (#226).
