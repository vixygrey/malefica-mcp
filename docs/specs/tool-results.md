---
spec: tool-results
paths: [crates/malefica-cli/src/mcp/reply*.rs, crates/malefica-cli/src/mcp/schema*.rs, crates/malefica/src/record_view*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# The MCP tool results

## Purpose

Every call to a tool [mcp-tools](mcp-tools.md) lists ends in an answer, a refusal, or a cancellation.
These requirements say what each result holds, so a host and an agent can tell a run that failed from a call that did nothing, and always learn what to do next.
They also say how `malefica_read_record` pages through the record, and which warnings a result carries.

In these requirements:

- The server and the gate tools are as [mcp-tools](mcp-tools.md) defines them.
- An answer is the result of a call the tool carried out, a refusal the result of a call it would not or could not carry out, and a cancellation the result of a call stopped before it finished; a gate tool call is an answer when, and only when, the writer appended its run's entry.
- A run is what a call to a gate tool observed and the writer appended, the writer being [record-format](record-format.md)'s; it passed as [CYCLE-6](tdd-cycles.md) and [RUN-3](gate-runs.md) say, and a call appends at most one entry.
- Malefica's hooks are `pre-commit`, `commit-msg`, `post-commit`, and `pre-push` ([commit-hooks](commit-hooks.md), [push-check](push-check.md)).
- An answer's size is the number of Unicode scalar values in its summary plus those in its structured output written as compact JSON, with no character escaped that JSON lets through.

## Requirements

- **REPLY-1:** The server MUST give every answer the tool's structured output, valid against the tool's output schema, and exactly one text content, a non-empty summary of it.
  Test: `mcp::reply::tests::an_answer_carries_its_output_and_its_summary`, `an_agent_can_work_through_a_whole_cycle`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REPLY-2:** The server MUST set an answer's `isError` to `true` when, and only when, the answer reports a run that did not pass.
  Test: `mcp::reply::tests::a_failed_run_is_an_error_result_that_keeps_its_output`, `mcp::tools::tests::a_step_that_does_not_pass_is_a_failed_result_with_the_diagnostic`, `an_agent_can_work_through_a_whole_cycle`
  Why: [evidence-record](../decisions/evidence-record.md)
- **REPLY-3:** The server MUST give every refusal and cancellation an `isError` of `true`, exactly one text content, its message, and no structured output.
  Test: `mcp::reply::tests::a_refusal_is_an_error_result_with_only_its_message`, `mcp::reply::tests::a_cancelled_call_is_an_error_result_with_only_its_message`, `untrusted_commands_are_refused_with_what_to_do`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REPLY-4:** The server MUST make every refusal's message say what the agent can do next.
  Check: inspection, of every `Reply::Refusal` built under `crates/malefica-cli/src/mcp/` and every error message one passes on; [#261](https://github.com/vixygrey/malefica-mcp/issues/261) adds a test that drives each refusal.
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REPLY-5:** If an answer's size is over 100,000, the server MUST send in its place a refusal that gives the size in tokens, at four characters each rounded up, and the tool's fixed advice on asking for less, and MUST NOT send part of the answer.
  Test: `mcp::reply::tests::a_result_over_the_cap_is_refused_whole_and_names_the_advice`, `mcp::reply::tests::tokens_are_four_characters_each_rounded_up`
  Example: ``the result is about 25001 tokens, over the 25000-token limit, so it was not sent; ask for fewer entries with `limit`, and read the rest a page at a time with `from_seq` ``
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REPLY-6:** When a call that ends in an answer appends an entry, the server MUST give that entry's `seq` and `hash` as the answer's `entry`.
  Test: `an_agent_can_work_through_a_whole_cycle`, `mcp::tools::tests::tasks_record_their_key_and_requirements`, `mcp::tools::tests::a_cycle_runs_red_green_and_refactor_and_records_each_step`
  Why: [evidence-record](../decisions/evidence-record.md)
- **REPLY-7:** When a gate tool refuses commands no person has trusted, and the writer records the refusal ([RUN-7](gate-runs.md)), the refusal's message MUST end with `The refusal is recorded as entry <seq>.`, giving that entry's `seq`.
  Test: `mcp::tools::tests::untrusted_commands_are_refused_and_the_refusal_is_recorded`
  Why: [project-trust](../decisions/project-trust.md)
- **REPLY-8:** `malefica_read_record` MUST return, oldest first, the entries of the `kind` and with the grouping `key` given, with `seq` from `from_seq`, or the first entry, to `to_seq`, or the last, both included, at most `limit` of them, 50 when `limit` is not given, and `next_seq` set to the `seq` of the next matching entry, or `null` when none is left.
  Test: `mcp::tools::tests::reading_the_record_shows_entries_a_page_at_a_time`, `record_view::tests::an_empty_query_reads_the_first_fifty_entries_and_where_to_go_next`, `record_view::tests::paging_reads_each_matching_entry_once_in_order`, `record_view::tests::filters_combine`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REPLY-9:** If `limit` is not 1 to 200, or `from_seq` is after `to_seq`, `malefica_read_record` MUST refuse the call.
  Test: `record_view::tests::a_limit_out_of_range_or_a_reversed_range_is_refused`, `mcp::tools::tests::reading_the_record_shows_entries_a_page_at_a_time`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **REPLY-10:** The results of the gate tools and `malefica_status` MUST name each of Malefica's hooks that git doesn't run, with what is lost and that `malefica init` installs it.
  Test: `mcp::tools::tests::the_gate_tools_and_status_say_which_hooks_do_not_run`
  Example: ``Malefica's pre-commit hook does not run here, so commits are not checked and carry no evidence slice; run `malefica init`, which installs it or says what to add to your hook manager``
  Why: [evidence-slices](../decisions/evidence-slices.md)

## Non-goals

- The fields of each tool's output, which its output schema gives.
- A refusal that MCP itself makes, such as for an unknown tool, and whether a cancelled call's result is sent.
- How Malefica tells whether git runs a hook.

## Related decisions

- [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- [evidence-record](../decisions/evidence-record.md)
- [project-trust](../decisions/project-trust.md)

## History

- 2027-01-02: first recorded (#184).
