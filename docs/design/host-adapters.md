---
status: partly-built
decisions: [file-classes, host-adapters, identity, many-agents, supported-platforms]
specs: [edit-check]
---

# Host adapters

<!-- markdownlint-disable MD013 -->

A host runs the edit check before its file-edit tools change a file, through Malefica's adapter for that host ([host-adapters](../decisions/host-adapters.md)).
Which paths the edit check refuses is in [Many agents](many-agents.md#many-agents) and [Protected directory](protected-directory.md#protected-directory), and what `check-edit` blocks is in [edit-check](../specs/edit-check.md); this document describes how a host reaches it.

## `check-edit`

`malefica check-edit --host <name>` reads one host's pre-edit hook payload on standard input, and [edit-check](../specs/edit-check.md) says which calls it blocks and how it answers.
The names are `claude-code`, `codex`, `copilot`, `pi`, `oh-my-pi`, `opencode`, and `antigravity`.
Hosts call it, so it has no themed alias ([identity](../decisions/identity.md)).

- The session's repository comes from the payload's `cwd` because the payload's directory is the session's, which can differ from where the host started the hook, as after a session moves into another worktree.
- Each path is resolved, and links followed as the edit check follows them, before git finds its repository ([#179](https://github.com/vixygrey/malefica-mcp/issues/179)).
  Version control state belongs to the worktree it serves, so it stays protected there.
  A file inside a submodule or a nested repository belongs to that repository, as the record treats it ([formats/record-v1.md](../formats/record-v1.md)).
- A repository that is not set up is left alone, so an edit in an unrelated checkout never gives it a `.malefica/` directory.
  A fresh clone of a repository that uses Malefica is set up by its committed settings, so it refuses until someone chooses its base, as the session's does.
- A broken repository is never taken for no repository, so a `.git` git cannot read blocks the edit.
- A refusal in a repository other than the session's for an uncovered file also says to open the cycle with a Malefica server started in that repository, because Malefica's tools work in the worktree their server started in.
- An edit tool's payload that names no path is blocked rather than read as editing nothing, so a payload shape Malefica does not know never lets an edit through.
- Claude Code and Codex show the agent standard error.
  Copilot CLI passes a reason to the agent only in its deny decision on standard output.
  Antigravity ignores a hook that exits with anything but 0, and logs a hook with no JSON output as a failure, so its allow is written out too ([host-adapters](../decisions/host-adapters.md)).
- The session ID is `session_id` from Claude Code and Codex, `sessionId` or `session_id` from Copilot CLI, and `conversationId` from Antigravity, whose subagents each have their own ([many-agents](../decisions/many-agents.md)); the TypeScript adapters send Pi's and Oh My Pi's.
  Only identifier characters are kept, so a payload cannot put free text in the record.
- In a repository with no commits nothing is configured, so only protected paths are refused.
- **Cost:** one process per edit tool call, which reads the base's settings and the record each time, and one `git rev-parse` for each path it judges.

## Adapters

Each adapter is a project file the host loads, embedded in the binary so the shipped file is the tested one.
Each was written against its host's documentation as of December 2026.

| Host | File | What the host runs |
| :--- | :--- | :--- |
| Claude Code | `.claude/settings.json`, shared | A `PreToolUse` hook on `Edit`, `Write`, and `NotebookEdit` |
| Codex | `.codex/hooks.json`, shared | A `PreToolUse` hook on `apply_patch`, which Codex also matches for `Edit` and `Write` |
| Copilot CLI | `.github/hooks/malefica-check-edit.json` | A `preToolUse` hook on `edit`, `create`, `str_replace_editor`, and `apply_patch` |
| Pi | `.pi/extensions/malefica-check-edit.ts` | An extension's `tool_call` handler for `edit` and `write` |
| Oh My Pi | `.omp/hooks/pre/malefica-check-edit.ts` | A hook's `tool_call` handler for `edit` and `write` |
| OpenCode | `.opencode/plugins/malefica-check-edit.ts` | A plugin's `execute.before` tool hook for `edit`, `write`, and `patch` |
| Antigravity | `.agents/hooks.json`, shared | A `PreToolUse` hook named `malefica-check-edit` on `write_file` and `edit_file` |

- The TypeScript adapters send `check-edit` the session's directory, the tool's name and input, and, for Pi and Oh My Pi, the host's session ID.
  The OpenCode adapter is a plugin in OpenCode's current API and imports nothing from OpenCode.
- Antigravity's hooks file is the one its App, CLI, and IDE read for a workspace, and it maps hook names to hooks, so Malefica's is a hook of its own name.
  Antigravity runs the command through `sh`, from a directory its documentation does not name, which is why `check-edit` reads the repository from the payload's `cwd`.
- When `check-edit` cannot start, or exits with a code other than 0 or 2, the edit runs ([host-adapters](../decisions/host-adapters.md)), and the commit check and the pull request check still judge what it changed:
  - Claude Code and Codex already let a call run when a hook fails that way, and show the failure.
  - Copilot CLI denies a call on any non-zero exit, so its adapter exits 0 itself and writes the warning to standard error.
    Copilot documents no place where it shows a passing hook's standard error, so its warning may not reach the person.
  - Antigravity lets a call run when a hook fails, and only logs it, so its adapter prints an allow whose `reason` is the warning, and writes the warning to standard error.
    Antigravity documents `reason` as shown to the agent or the person, but not whether it is shown on an allow, so its warning may not reach either.
  - The TypeScript adapters show the warning through the host's notice, or on standard error without one.
- Some hosts run a project's adapter only once a person allows it: Codex runs project hooks only in a trusted project, after a person reviews and trusts them with `/hooks`, and Pi loads project extensions only in a trusted project.
  Antigravity's App skips a workspace's hooks in Restricted Mode, until every folder in the project is trusted, as its documentation says.
  Its CLI is reported to load `.agents/` only from a trusted workspace; Google documents trust for the App only, and nothing for the IDE.
  The install says so for each.
- The adapter files are project files to commit, so every clone gets them.
  The commit check judges them like any other file: the JSON files are build files and the TypeScript files implementation, under the default file classes ([file-classes](../decisions/file-classes.md)).
- Adapter files are not protected paths, so an edit tool can remove Malefica's entry.
  Edits after that are neither checked nor recorded, while the commit and pull request checks still apply.
- An edit to a file in another repository, such as another folder of an Antigravity project, is checked only when Malefica is set up there ([`check-edit`](#check-edit)).
- Antigravity is reported to skip every hook under `--dangerously-skip-permissions`, so no edit is checked there.
- Antigravity runs hooks through `cmd.exe` on Windows, where its adapter's command does not run; Malefica supports Windows only under WSL ([supported-platforms](../decisions/supported-platforms.md)).
- [#174](https://github.com/vixygrey/malefica-mcp/issues/174) checks edits made through Hexward as its pre-apply check.

## Installing adapters

`malefica init --host <name>` installs adapters while it sets a repository up, and `malefica adapters install <name>...` installs them in a repository already set up.
`malefica adapters print <name>` prints one adapter and says where it goes, to review it or install it by hand.
People run these, and they have no themed alias.

- An install plans every target before it writes any; when one target cannot take its adapter, nothing is written, and the command says why for each.
- A shared settings file gains Malefica's hook entry after the entries already there, and no other entry changes, as the hook coexistence rules Malefica shares with Hexward require ([malefica-boundary](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/malefica-boundary.md)).
  The entry is inserted into the file's text, indented like its neighbours, so every other byte stays as it was.
  The result must read back as the old settings with exactly that entry added, or nothing is written.
- Antigravity's hooks file gains Malefica's hook after the hooks already there, under the name `malefica-check-edit`, the same way.
- A settings file that names `hooks` or `hooks.PreToolUse` twice is never changed, because which one a host reads is not certain, and neither is a hooks file that names `malefica-check-edit` twice.
- A settings file that already runs `malefica check-edit` is left as it is, and so is an adapter file that matches Malefica's.
  An adapter file with other content is never replaced: the install says to compare it with `adapters print` and remove it.
  A hooks file whose `malefica-check-edit` hook is not Malefica's is treated the same way.
- A settings file that is not a JSON object with an object `hooks` and a list `hooks.PreToolUse` is never changed, and neither is a hooks file that is not a JSON object.
- A target that changed between planning and writing stops the install there.
- Every write goes through the file boundary, which refuses links in the path and writes outside `.malefica/` only to these seven files.
