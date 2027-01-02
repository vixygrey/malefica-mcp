---
spec: tdd-cycles
paths: [crates/malefica/src/tdd*.rs, crates/malefica/src/cycle*.rs, crates/malefica/src/edit_check*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# TDD cycles

## Purpose

An agent runs a TDD cycle through the TDD tool, the `malefica_tdd_cycle` MCP tool: red names a grouping key, the implementation files the cycle is for, a test file, and optionally a test name; green and refactor run the same test.
These requirements say what each step accepts, when it counts, and which edits an open cycle allows.

In these requirements:

- A step that runs is recorded, whether it counts or not; a step refused before it runs records nothing unless its requirement says so. The writer is [record-format](record-format.md)'s.
- A step counts when its test's exit is the one the step needs and its entry lists no `changed` file ([INPUT-3](record-inputs.md)).
- A cycle is the steps with one key in the worktree's record, keys compared exactly. Its step is the last that counted; it is open at red or green, and closed before any step counts and after refactor.
- A cycle covers a path when one of red's files is that path, or a pattern that matches it in the version 1 syntax of [gates.md](../formats/gates.md), read from the worktree root.
- An implementation file is a file of that class ([file-classes](file-classes.md)), and an edit to a file is an edit tool call that names it ([edit-check](edit-check.md)).

## Requirements

- **CYCLE-1:** The TDD tool MUST accept only the step after the cycle's step, in the order red, green, refactor, then red again.
  Test: `tdd::tests::a_fresh_cycle_starts_at_red`, `tdd::tests::red_advances_to_green_only`, `tdd::tests::green_advances_to_refactor_only`, `tdd::tests::refactor_returns_to_red_for_the_next_cycle`, `tdd_step::tests::steps_out_of_order_are_refused_and_record_nothing`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-2:** If a key is empty, longer than 200 Unicode scalar values, or holds a character of Unicode category Cc, the TDD tool MUST refuse the step.
  Test: `cycle::tests::keys_are_bounded_plain_text`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-3:** If red names no files, more than 100, or one that is not a path or pattern in the version 1 syntax of [gates.md](../formats/gates.md), the TDD tool MUST refuse it.
  Type: security
  Test: `cycle::tests::declared_files_are_paths_or_patterns_with_literal_text`, `cycle::tests::the_list_is_bounded_and_each_pattern_checked`, `tdd_step::tests::red_needs_declared_files_that_do_not_cover_everything`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-4:** If a file red names has no character other than `*`, `?`, and `/`, the TDD tool MUST refuse it.
  Type: security
  Test: `cycle::tests::patterns_that_cover_everything_are_refused`, `cycle::prop_tests::an_accepted_pattern_never_covers_every_name`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-5:** The TDD tool MUST read each file red names from the worktree root, so `main.go` is the root's `main.go` alone.
  Test: `cycle::tests::a_bare_name_is_the_root_file_not_every_file_of_that_name`, `cycle::prop_tests::a_plain_path_covers_exactly_itself`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-6:** The TDD tool MUST count red only when its test exits with a code other than 0, 126, or 127, and green and refactor only when it exits 0; a test a signal ends or that times out counts for no step.
  Test: `tdd_step::tests::a_full_cycle_runs_red_then_green_then_refactor`, `tdd_step::tests::red_fails_when_the_test_already_passes_or_cannot_run`, `record_entry::tests::an_observed_receipt_passes_only_on_the_exit_the_gate_requires`
  Why: [red-records](../decisions/red-records.md)
- **CYCLE-7:** If a step's entry lists a `changed` file, the TDD tool MUST NOT count the step, whatever the test's exit code.
  Type: security
  Test: `tdd_step::tests::a_step_whose_content_changed_does_not_move_the_cycle`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-8:** If green or refactor is given files, even none, the TDD tool MUST refuse it.
  Test: `tdd_step::tests::green_keeps_reds_files_and_reds_test`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-9:** When red counts, the TDD tool MUST name in its result each other open cycle that covers a path red names, or names a path red's files cover.
  Type: security
  Test: `tdd_step::tests::red_names_other_open_cycles_that_cover_its_files`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-10:** If no open cycle, of any key, covers an implementation file, the edit check MUST refuse an edit to it, saying to run red with that file, and the writer MUST append a `refused` entry with check `edit` and reason `edit_outside_cycle`.
  Type: security
  Test: `edit_check::tests::an_implementation_edit_no_cycle_covers_is_refused_with_the_next_step`, `edit_check::tests::an_open_cycle_of_any_key_covers_only_its_declared_files`
  Example: `refused: src/a.rs is not covered by an open TDD cycle. Write a failing test, then call malefica_tdd_cycle with step "red" and files ["src/a.rs"].`
  Why: [many-agents](../decisions/many-agents.md)
- **CYCLE-11:** The edit check MUST NOT require a cycle for a test, build, or other file; the edit check's other rules still apply.
  Type: security
  Test: `edit_check::tests::test_build_other_and_outside_files_need_no_cycle`
  Why: [file-classes](../decisions/file-classes.md)

## Non-goals

- What green and refactor check against red: [test-tamper](test-tamper.md).
- How a test file and name are checked and put into the test template: [test-selector](test-selector.md) and [RUN-5](gate-runs.md).
- Trust: [project-trust](project-trust.md).
- Protected paths, paths outside the worktree, and how `check-edit` reaches the edit check: [edit-check](edit-check.md).
- Two patterns that overlap without either naming a path the other covers, which CYCLE-9 does not find.
- How the test command runs ([gate-runs](gate-runs.md)), what a step records ([ENTRY-4 to ENTRY-6](record-entries.md)), and the full suite, which is the verify gate's.

## Related decisions

- [many-agents](../decisions/many-agents.md)
- [red-records](../decisions/red-records.md)
- [file-classes](../decisions/file-classes.md)

## History

- 2026-12-27: first recorded (#225).
