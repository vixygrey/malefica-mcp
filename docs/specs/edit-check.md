---
spec: edit-check
paths: [crates/malefica/src/check_edit*.rs, crates/malefica/src/edit_payload*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# The edit check at the host

## Purpose

A host's adapter runs `malefica check-edit --host <name>` before each file-edit tool call, with the host's pre-edit hook payload on standard input, and the command answers whether the call may go ahead.

In these requirements:

- An edit tool is Claude Code's `Edit`, `Write`, `MultiEdit`, or `NotebookEdit`; Codex's `apply_patch`, `Edit`, or `Write`; Copilot CLI's `edit`, `create`, `write`, `str_replace_editor`, `Edit`, `Write`, or `apply_patch`; Pi's or Oh My Pi's `edit` or `write`; OpenCode's `edit`, `write`, `multiedit`, `apply_patch`, or `patch`; or Antigravity's `write_file` or `edit_file`.
- The session's repository is the worktree `git rev-parse --show-toplevel` names when run in the payload's `cwd`, or in the directory `check-edit` runs in when the payload has no `cwd` or an empty one; a relative `cwd` is resolved against that directory.
- A repository is set up when a base ([settings-source](settings-source.md)) is chosen for it in the user state directory, or its `HEAD` commit's tree has a `.malefica/config` tree.

When requirements conflict, the call is blocked.

## Requirements

- **EDIT-1:** If EDIT-2 and EDIT-3 pass and the tool is not an edit tool, `check-edit` MUST allow the call without reading any settings, state, or record.
  Test: `check_edit::tests::a_tool_that_edits_nothing_is_allowed_without_reading_anything`, `edit_payload::tests::a_tool_that_does_not_edit_yields_no_paths`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-2:** If the payload is longer than 67,108,864 bytes, `check-edit` MUST block the call after reading at most 67,108,865 bytes of it.
  Test: `check_edit::tests::a_payload_over_the_limit_is_blocked_unread`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-3:** If `--host` names no host this spec lists, or the payload cannot be read, is not UTF-8 or not JSON, is not a shape `check-edit` reads for the host, or is an edit tool's payload that names no path, `check-edit` MUST block the call.
  Test: `check_edit::tests::a_payload_that_cannot_be_read_is_blocked`, `check_edit::tests::a_payload_malefica_cannot_read_is_blocked`, `edit_payload::tests::an_edit_tool_without_a_path_is_an_error`, `edit_payload::prop_tests::an_edit_tool_with_no_path_is_blocked`, `edit_payload::tests::copilot_tool_args_that_are_not_json_block_an_edit`, `a_payload_it_cannot_read_and_a_host_it_does_not_know_are_blocked`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-4:** `check-edit` MUST resolve a relative path against the directory the session's repository was found from.
  Test: `check_edit::tests::relative_paths_are_resolved_against_the_payloads_directory`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-5:** `check-edit` MUST judge each path in the worktree git finds from the deepest existing directory that is the path, after links are resolved, or one above it; when that directory has a segment that is `.git` or `.jj` in any ASCII case, git looks from the directory above the first such segment.
  Test: `edit_check::tests::a_path_s_repository_is_the_worktree_git_finds_from_its_nearest_directory`, `check_edit::tests::a_file_in_a_nested_repository_belongs_to_it_not_to_the_outer_one`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-6:** `check-edit` MUST judge every path in the session's repository by that repository's base, settings, cycles, and record.
  Test: `check_edit::tests::the_repository_is_the_one_the_payloads_directory_is_in`, `check_edit::tests::an_uncovered_implementation_edit_is_blocked_and_recorded_with_the_hosts_session`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-7:** When a path is in another repository that is set up, `check-edit` MUST judge it by that repository's base, settings, cycles, and record.
  Test: `check_edit::tests::an_edit_in_another_set_up_repository_is_judged_and_recorded_there`, `check_edit::tests::another_repository_with_committed_settings_and_no_base_blocks_until_one_is_chosen`
  Why: [many-agents](../decisions/many-agents.md)
- **EDIT-8:** When a path is in another repository that is not set up, or in no repository, `check-edit` MUST allow that path and MUST NOT create or change any file in that repository.
  Test: `check_edit::tests::an_edit_in_another_repository_without_malefica_is_allowed_and_writes_nothing_there`, `check_edit::tests::a_path_in_no_repository_is_allowed`
  Why: [many-agents](../decisions/many-agents.md)
- **EDIT-9:** If git finds no worktree for a path, but the directory git looked from or one above it has a `.git` or one that cannot be checked, `check-edit` MUST block the call.
  Test: `check_edit::tests::an_edit_in_a_repository_git_cannot_read_is_blocked`, `edit_check::tests::a_path_in_no_repository_has_none_and_a_repository_git_cannot_read_is_an_error`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-10:** When one call names paths in several repositories, `check-edit` MUST judge each repository on its own, record each refusal in that repository's record, and give each repository's reason, the session's first and each other after `in <root>:`.
  Test: `check_edit::tests::paths_in_two_repositories_are_each_judged_and_recorded_in_their_own`
  Why: [many-agents](../decisions/many-agents.md)
- **EDIT-11:** If git cannot run, the session's repository cannot be found, a path cannot be resolved, the base, settings, or state needed cannot be read, or a refusal cannot be recorded, `check-edit` MUST block the call with a reason that starts `the edit is blocked because Malefica could not check it:`, after `in <root>:` for another repository.
  Test: `check_edit::tests::an_edit_malefica_cannot_judge_is_blocked`, `check_edit::tests::another_repository_whose_state_cannot_be_read_is_blocked_not_allowed`, `check_edit::tests::another_repository_with_committed_settings_and_no_base_blocks_until_one_is_chosen`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-12:** When the host is not Antigravity, `check-edit` MUST exit 0 with nothing on standard error to allow a call, and exit 2 with the line `malefica: <reason>` on standard error to block it.
  Test: `check_edit::tests::an_uncovered_implementation_edit_is_blocked_and_recorded_with_the_hosts_session`, `check_edit::tests::a_covered_edit_and_a_test_file_edit_are_allowed`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-13:** When the host is Copilot CLI, `check-edit` MUST block a call with the JSON object `{"permissionDecision": "deny", "permissionDecisionReason": <line>}` and no other key on standard output, `<line>` being its standard error line, and leave standard output empty for every other host but Antigravity.
  Test: `check_edit::tests::copilot_also_gets_its_deny_decision_on_standard_output`, `check_edit::tests::an_uncovered_implementation_edit_is_blocked_and_recorded_with_the_hosts_session`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-14:** When the host is Antigravity, `check-edit` MUST exit 0, with `{"decision": "allow"}` on standard output to allow a call, or `{"decision": "deny", "reason": <line>}` on standard output and `<line>`, which is `malefica: <reason>`, on standard error to block it.
  Test: `check_edit::tests::antigravity_gets_its_decision_on_standard_output_and_exit_0_either_way`
  Why: [host-adapters](../decisions/host-adapters.md)
- **EDIT-15:** `check-edit` MUST record each refusal as a `refused` entry whose `check` is `edit` ([formats/record-v1.md](../formats/record-v1.md#fields-and-kinds)), with the `--host` name as its `client`, and as its `session` the host's session ID when that ID is 1 to 128 ASCII letters, digits, `.`, `_`, `:`, or `-`, or `null` otherwise; the ID is `sessionId`, or else `session_id`, for Copilot CLI, `conversationId` for Antigravity, and `session_id` for the others.
  Test: `check_edit::tests::an_uncovered_implementation_edit_is_blocked_and_recorded_with_the_hosts_session`, `edit_payload::tests::the_session_id_is_kept_only_when_it_is_an_identifier`
  Why: [evidence-record](../decisions/evidence-record.md)

## Non-goals

- Which paths a repository refuses; [Many agents](../design/many-agents.md#many-agents) and [Protected directory](../design/protected-directory.md#protected-directory) say that.
- What an adapter does when `check-edit` cannot start or exits with another code; [host-adapters](../decisions/host-adapters.md) says.

## Related decisions

- [host-adapters](../decisions/host-adapters.md)
- [many-agents](../decisions/many-agents.md)
- [evidence-record](../decisions/evidence-record.md)

## History

- 2026-12-25: first recorded, from the `check-edit` rules in [design/host-adapters.md](../design/host-adapters.md) (#214).
