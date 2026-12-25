---
status: built
decisions: [evidence-record, file-classes, git-only, many-agents, protected-directory]
specs: []
---

# Protected directory

<!-- markdownlint-disable MD013 -->

The edit check refuses the host's file-edit tools on every path under `.malefica/` ([protected-directory](../decisions/protected-directory.md)).

- The rule covers `config/`, `evidence/`, `runtime/`, and anything a later Malefica adds under `.malefica/`.
  `runtime/` holds the evidence record, its lock and partial file, and the gate queue ([evidence-record](../decisions/evidence-record.md), [many-agents](../decisions/many-agents.md)).
- The match ignores ASCII case, because macOS file systems usually do: `.Malefica/runtime` names the same directory as `.malefica/runtime`.
- The refusal's reason code is `edit_protected_path`, the same code the edit check gives for `.git/` and `.jj/`, which hold version control state ([git-only](../decisions/git-only.md)).
- Everything under `.malefica/` is class other ([file-classes](../decisions/file-classes.md)), so nothing a project puts there is judged.
  A project cannot keep its own files there and edit them with an agent through the host's tools.

## What the edit check does not cover

- A shell command can still reach every file under `.malefica/`.
  The record's hash chain makes an edit to the record evident, but only afterwards, when `record verify` runs or a head no longer matches.
  An edit to a gate queue ticket can make another agent's run wait or go first.
  The pull request check, which reads settings from the base branch, catches edits to settings and evidence that reach a pull request.
- Git hooks are not protected.
  Projects keep other hooks beside Malefica's, and agents edit them for good reasons.
- Removing or disabling Malefica's hook is caught by the pull request check: code committed without the hook fails it, unless a later slice shows a passing run observed that code.
- The TDD tool and the verify gate report in their results when Malefica's hooks are not installed or not active, so the agent and the developer find out before the pull request.
