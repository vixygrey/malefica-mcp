---
spec: mcp-tools
paths: [crates/malefica-cli/src/mcp/server*.rs, crates/malefica-cli/src/mcp/tools*.rs, crates/malefica-cli/src/mcp/session*.rs, crates/malefica-cli/src/mcp/schema*.rs, crates/malefica-cli/src/mcp/instructions*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, "ISO/IEC 27001:2022"]
---

# The MCP tools

## Purpose

An agent host starts `malefica mcp`, which serves Malefica's tools over MCP on standard input and output, for the git worktree it starts in.
These requirements say which tools the server offers, what each declares, and what every call records about who made it; [tool-results](tool-results.md) says what a call returns.

In these requirements:

- The server is one `malefica mcp` process, and the writer is [record-format](record-format.md)'s.
- The gate tools are `malefica_tdd_cycle` and `malefica_verify_gate`.
- A client declares the tasks extension when its capabilities at initialization say it supports MCP tasks, as SEP-2663 defines them.
- The themed words are those the [identity rules](../identity-rules.md) give Malefica's lexicon, and a whole word is a run of characters with Unicode's Alphabetic or Numeric property, with no such character before or after it.

## Requirements

- **TOOL-1:** The server MUST list exactly the tools `malefica_tdd_cycle`, `malefica_verify_gate`, `malefica_record_task`, `malefica_record_bug`, `malefica_read_record`, and `malefica_status`.
  Test: `mcp::server::tests::the_server_lists_exactly_the_six_tools`, `the_tool_list_is_valid_and_every_tool_publishes_an_output_schema`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-2:** The server MUST publish for every tool a description, an input schema and an output schema, each with `type` `object`, and the annotation `openWorldHint` set to `false`.
  Test: `mcp::server::tests::every_tool_has_a_description_and_an_output_schema`, `the_tool_list_is_valid_and_every_tool_publishes_an_output_schema`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-3:** The server MUST set `readOnlyHint` to `true` for `malefica_read_record` and `malefica_status`, and to `false` with `destructiveHint` set to `false` for every other tool.
  Test: `mcp::server::tests::only_the_reading_tools_are_marked_read_only`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-4:** The input schemas MUST list as `required` exactly `step`, `key`, and `test_file` for `malefica_tdd_cycle`, `name` for `malefica_record_task`, `bug` and `red` for `malefica_record_bug`, and nothing, with no `required` field or an empty one, for `malefica_read_record`, and set `additionalProperties` to `false` in these four.
  Test: `mcp::server::tests::inputs_name_their_required_fields_and_take_no_others`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-5:** If a call's arguments don't match its tool's input schema, the server MUST return a result whose `isError` is `true` and whose text names an argument that doesn't match.
  Test: `bad_arguments_are_tool_errors_and_an_unknown_tool_is_invalid_params`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-6:** The server MUST offer no tool that changes `.malefica/config/`, the index, or a ref, or that chooses a base.
  Type: security
  Check: inspection, that no tool handler under `crates/malefica-cli/src/mcp/`, directly or through the code it calls, writes under `.malefica/config/`, runs a git command that changes the index or a ref, or sets the base, beyond accepting a base ref that moved forward as [settings-source](settings-source.md) allows; [#260](https://github.com/vixygrey/malefica-mcp/issues/260) adds a test.
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-7:** If `git rev-parse --show-toplevel` finds no worktree where the server started, the server MUST refuse every tool call, saying where to run Malefica.
  Example: `/tmp/x is not inside a git worktree (fatal: not a git repository (or any of the parent directories): .git); run Malefica from the project's directory, in a git repository with a working tree`
  Test: `outside_a_repository_every_tool_says_where_to_run`, `mcp::server::tests::a_task_on_a_server_without_a_worktree_completes_with_the_refusal`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-8:** The server MUST draw a session ID of 128 bits from the operating system's random source when it starts, written as 32 lowercase hexadecimal characters, and the writer MUST set it as the `session` of every entry a call to the server appends.
  Test: `mcp::session::tests::a_session_id_is_32_lowercase_hex_characters_and_new_each_time`, `mcp::tools::tests::a_cycle_runs_red_green_and_refactor_and_records_each_step`, `an_agent_can_work_through_a_whole_cycle`
  Why: [many-agents](../decisions/many-agents.md)
- **TOOL-9:** The writer MUST set the `client` of every entry a call appends to the `clientInfo.name` the host gave at initialization when it is 1 to 100 Unicode scalar values, none of category Cc, and to `null` otherwise.
  Test: `mcp::session::tests::a_client_name_is_kept_only_when_it_is_short_plain_text`, `an_agent_can_work_through_a_whole_cycle`
  Why: [many-agents](../decisions/many-agents.md)
- **TOOL-10:** When the client declares the tasks extension, the server MUST run every gate tool call as an MCP task, and otherwise run it within the call.
  Test: `with_the_extension_a_gate_is_a_task_that_completes_with_its_result`, `without_the_extension_gates_run_inline_and_task_methods_are_refused`, `mcp::server::tests::a_gate_task_starts_working_and_completes_with_the_tool_result`
  Why: [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- **TOOL-11:** When a gate tool call, or its task, is cancelled before the writer appends the run's entry, the server MUST stop the command it runs, and the writer MUST append nothing for the run.
  Test: `cancelling_a_task_stops_its_command_and_records_nothing`, `mcp::server::tests::a_task_cancelled_while_its_command_runs_stops_it_and_records_nothing`, `mcp::tools::tests::a_cancelled_run_records_nothing_and_says_so`
  Why: [evidence-record](../decisions/evidence-record.md)
- **TOOL-12:** The server MUST write no themed word, as a whole word in any case, in its instructions, a tool's description or schemas, or a result, not counting values it passes on from the record or the caller.
  Test: `mcp::plain_tests::the_instructions_tools_and_schemas_are_plain`, `mcp::plain_tests::results_and_refusals_are_plain`
  Why: [identity](../decisions/identity.md)

## Non-goals

- Granting trust, which no tool does: [TRUST-3](project-trust.md).
- What the TDD tool and the verify gate run and accept: [tdd-cycles](tdd-cycles.md) and [gate-runs](gate-runs.md).
- MCP's own handshake, version negotiation, task methods, and whether a cancelled call gets a response, which MCP specifies.
- How fast a stopped command ends.

## Related decisions

- [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)
- [many-agents](../decisions/many-agents.md)
- [evidence-record](../decisions/evidence-record.md)
- [identity](../decisions/identity.md)

## History

- 2027-01-02: first recorded (#184).
