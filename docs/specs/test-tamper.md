---
spec: test-tamper
paths: [crates/malefica/src/tdd_step*.rs, crates/malefica/src/test_integrity*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Tampering between red and green

## Purpose

Red sees a test fail; green and refactor must see that same test pass, not a deleted or skipped one.
These requirements say what green and refactor check against red before they run, in the TDD tool, the `malefica_tdd_cycle` MCP tool ([tdd-cycles](tdd-cycles.md)).

In these requirements:

- Red's test is the test file and test name red was given. The writer is [record-format](record-format.md)'s.
- The scanned files are red's test file and every file `git ls-files --modified --others --exclude-standard` lists.
- A skip marker is matched anywhere in a file, by its extension, with spaces allowed before each `(`; other files have none.
- In `.rs` files it is `#[ignore`, spaces allowed after `[`, so `#[ignore = "…"]` counts and `#![ignore` doesn't.
- In `.js`, `.jsx`, `.mjs`, `.cjs`, `.ts`, `.tsx`, `.mts`, and `.cts` files it is `it`, `test`, `describe`, `context`, or `suite` then `.skip(` or `.only(`, or `xit(`, `xtest(`, or `xdescribe(`.
- In `.py` files it is `@pytest.mark.skip`, which `skipif` matches too, `@unittest.skip`, `pytest.skip(`, or `.skipTest(`.
- In `.go` files it is `t.` or `b.` then `Skip(`, `Skipf(`, or `SkipNow(`.

## Requirements

- **TAMPER-1:** If green or refactor names a test file that is not red's, byte for byte, or a test name that is not red's, or omits a name red had, or gives one red didn't, the TDD tool MUST refuse it.
  Test: `tdd_step::tests::green_keeps_reds_files_and_reds_test`
  Why: [red-records](../decisions/red-records.md)
- **TAMPER-2:** If git finds no file at red's test file's path at green or refactor, the TDD tool MUST refuse the step before running anything, and the writer MUST append a `refused` entry with check `tamper` and reason `test_file_gone`.
  Test: `tdd_step::tests::a_test_file_deleted_since_red_is_a_recorded_tamper_refusal`
  Why: [red-records](../decisions/red-records.md)
- **TAMPER-3:** If TAMPER-2 doesn't refuse the step and a scanned file has more skip markers at green or refactor than red recorded ([ENTRY-5](record-entries.md)), or than at `HEAD`, or zero, for a file red did not record, the TDD tool MUST refuse the step before running anything, and the writer MUST append a `refused` entry with check `tamper` and reason `skip_markers_added`.
  Test: `tdd_step::tests::a_skip_marker_added_since_red_is_a_recorded_tamper_refusal`, `test_integrity::tests::a_marker_added_after_red_is_reported_and_existing_ones_are_not`, `test_integrity::tests::a_file_red_did_not_record_is_compared_with_head_or_zero`, `test_integrity::tests::each_language_table_counts_its_skip_markers`
  Why: [red-records](../decisions/red-records.md)
- **TAMPER-4:** If red's test file's blob ID or its size in bytes differs from red's, the TDD tool MUST say in its result that it changed, and that it shrank when it is smaller, and still run the step.
  Test: `tdd_step::tests::a_test_file_that_changed_or_shrank_is_reported_not_refused`
  Why: [red-records](../decisions/red-records.md)

## Non-goals

- How a test file and name are checked and put into the test template: [RUN-5](gate-runs.md) and #226.
- What red records of its test and markers: [ENTRY-4 and ENTRY-5](record-entries.md).
- A test weakened without a skip marker, which a reviewer sees through TAMPER-4.

## Related decisions

- [red-records](../decisions/red-records.md)
- [many-agents](../decisions/many-agents.md)

## History

- 2026-12-27: first recorded (#225).
