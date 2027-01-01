---
status: built
decisions: [evidence-record, evidence-slices, file-classes, many-agents, project-trust, pull-request-check, red-records, settings-from-the-base, slice-disclosure]
specs: [record-format, record-inputs, record-entries, record-store, record-heads, commit-check, commit-refusals, commit-hooks, tool-results]
---

# Evidence record

<!-- markdownlint-disable MD013 -->

The evidence record is the local log of what Malefica observed ([evidence-record](../decisions/evidence-record.md)).
In reader-facing text it is called the Dossier.
[formats/record-v1.md](../formats/record-v1.md) specifies its encoding, fields, hashes, files, and heads byte for byte.

## Location and lifetime

- `malefica init` writes the rule that makes git ignore `.malefica/runtime/`, so the record is never committed.
- Each worktree has its own record and its own chain.
- Nothing in Malefica truncates, rewrites, or rotates the record.
- The record grows without limit.
  Archiving is not provided; if size ever matters, archived entries must stay verifiable.

## Entries

Every entry carries the fields that [formats/record-v1.md](../formats/record-v1.md#fields-and-kinds) lists, including `config` and `base`, which name the settings it ran under ([settings-from-the-base](../decisions/settings-from-the-base.md)), and `commands`, which matches every run to the `trusted` entry that allowed it ([project-trust](../decisions/project-trust.md)).
`date` and `time` are two fields so a slice can show one without the other; time comes from the local clock and is for reading, and order is `seq`.
`session` and `client` let a reviewer tell agents apart, and are for reading only ([many-agents](../decisions/many-agents.md)).
Each item of a list is its own salted field, so each item can be shown or hidden on its own.
The salt stops anyone confirming a guess about a hidden value, and the local record stores every value and salt, so it always verifies in full.

| Kind | Written when |
| :--- | :--- |
| `opened` | The record is created; it is always the first entry |
| `tdd_step` | A TDD red, green, or refactor step finishes, pass or fail |
| `verify_gate` | A verify gate run finishes: pass, failure, or timeout |
| `refused` | The edit check, the commit check, or a tamper check refuses |
| `task` | A task is recorded |
| `bug` | A bug is recorded |
| `trusted` | The developer trusts a set of gate commands, through `init` or `trust` |
| `detected` | `init` records the digests of the commands it detected |

Failed and refused runs are recorded as well as passes, because a record of only passes would let retrying until green hide every failure.
The failure and refusal entries also give reviewers and the outcome benchmark a direct count of how often an agent tried to get past a check.

## Tested content

`HEAD` and the tested content together identify exactly what a command ran against: the tested content lists every file that differs from `HEAD`, and `HEAD` covers the rest ([formats/record-v1.md](../formats/record-v1.md#fields-and-kinds)).
It is recorded when the command starts and again when it ends, and a run whose content changed in between never counts as passing ([many-agents](../decisions/many-agents.md)).
Files under `.malefica/` are left out, so the record and its slices never appear in their own tested content.

## The commit check

The rules are the [commit-check spec](../specs/commit-check.md)'s COMMIT-1 to COMMIT-9 and the [commit-refusals spec](../specs/commit-refusals.md)'s REFUSE-1 to REFUSE-4; this section keeps how the check works and why.

- The commit check runs in the `pre-commit` hook, where the hook can also stage the commit's evidence slice ([HOOK-3](../specs/commit-hooks.md), [evidence-slices](../decisions/evidence-slices.md)).
- A commit that changes implementation, test, or build files needs one passing run that observed the content it commits (COMMIT-3, COMMIT-4): the run's `HEAD` tree, with its tested content applied, gives each such file the blob ID being committed ([file-classes](../decisions/file-classes.md)).
- Matching content, not the same `HEAD`, is what counts, so amending a commit works.
- Content edited after the last passing run fails the check for anyone committing with the hooks installed, not only agents, and the refusal says which files differ and what to run (REFUSE-1, REFUSE-2).
- A commit of some of the changed files is checked file by file against the tested content (COMMIT-5), although the tests ran with every change present.
  The record shows which files were present, so a reviewer can see this, but the commit check does not block it.
- A fresh clone has no record, so its first implementation commit needs a passing run in that clone.

## Heads and trailers

- After every append, Malefica writes the head (the chain ID, `seq`, and `hash`) to the user state directory, outside the repository, because a chain cannot show that entries were cut from its end.
- `malefica record anchor` prints the current head, so it can be kept anywhere else, and `malefica record verify` checks the chain against every head it finds ([formats/record-v1.md](../formats/record-v1.md#heads-and-the-trailer)).
- The `commit-msg` hook adds the `Malefica-Record` trailer when the base's rules ask for it, as [HOOK-4 to HOOK-6](../specs/commit-hooks.md) say.
  `evidence.commit_trailer` in `rules.toml` turns it off ([formats/rules.md](../formats/rules.md)), and the commit check still runs.
- Once a commit is pushed, its head lives in shared history, and rewriting the record afterwards is detectable by anyone who runs `malefica record verify` against the record and that history.
- A commit made with `--no-verify` carries no trailer and no slice.
  A commit without a trailer fails nothing on its own; the pull request check asks only that every trailer present names a head a slice reaches ([pull-request-check](../decisions/pull-request-check.md)).
- Deleting the record, with `git clean -fdx` or by removing the worktree, loses local evidence.
  The heads in the user state directory and in pushed trailers show that a record existed and how far it reached, so the loss is visible.
- Until heads are signed, the record is tamper-evident, not tamper-proof ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)).

## Who writes and who reads

- Only the runtime writes the record: the MCP server for tool calls, the `check-edit` command and the `pre-commit` hook for refusals, and `init` and `trust` for trust grants and detected commands.
- Every append takes an exclusive file lock, writes one complete line, and flushes it to disk before the tool result returns ([formats/record-v1.md](../formats/record-v1.md#files)).
  Any number of servers and hook commands may append to one record, and the lock keeps every append whole ([many-agents](../decisions/many-agents.md)).
- TDD state, meaning each grouping key's current step, comes from its latest `tdd_step` entries, for the edit check and the TDD tool alike; any cache of it can be rebuilt from the record.
- Every tool result still returns its receipt, with the entry's `seq` and `hash` added ([REPLY-6](../specs/tool-results.md)), so an agent can cite an entry it cannot alter.
- Agents read the record through `malefica_read_record`, filtered by grouping key, kind, or `seq` range ([REPLY-8](../specs/tool-results.md)), and by task once [#262](https://github.com/vixygrey/malefica-mcp/issues/262) lands; no tool edits it.
- `malefica_trace_report` builds the traceability report from the record, never from receipts an agent relays.
- Malefica does not merge Hexward's evidence export into its record.

## What the record never stores

The record never stores source text, command output, command lines, environment variables, test names the agent supplied, or anything from the agent's conversation.
Commands appear only as SHA-256 digests, test names only as digests ([red-records](../decisions/red-records.md)), and files only as paths and blob IDs.
It stores no remote URL: the `opened` entry's root commit matches a record to its repository.
The local record holds paths and blob IDs of files that were never committed; it never leaves the machine, and slices hide those paths ([slice-disclosure](../decisions/slice-disclosure.md)).
Hashing each field costs one SHA-256 per field and a canonical JSON encoder, which is small next to running a test suite.
