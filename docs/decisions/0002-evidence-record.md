<!-- markdownlint-disable MD013 -->

# ADR-0002: The evidence record is a local hash-chained log, anchored in commit trailers

**Status:** Accepted, partly superseded by [ADR-0011](0011-file-classes.md): the commit check also judges build files.
[ADR-0016](0016-red-records-selector-and-markers.md) partly supersedes it too: a red `tdd_step` also records its test selector, with the test name as a digest, and its skip-marker counts.
It is also partly superseded by [ADR-0012](0012-settings-from-the-base.md): `config` describes the base commit's settings, and entries gain a `base` field.
[ADR-0013](0013-jujutsu-repositories.md) partly supersedes it too: a commit without a trailer no longer fails the pull request check on its own.
[ADR-0023](0023-detected-entry.md) partly supersedes it too: a `detected` entry records the digests of the commands `init` detected.
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [ADR-0003](0003-evidence-slices.md), [ADR-0006](0006-many-agents.md), [Hexward ADR-0012](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/0012-hash-chained-logbook.md), [Hexward ADR-0027](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/0027-logbook-store-and-anchors.md)

## Context

ADR-0001 makes the evidence record the core of Malefica and leaves its format, location, and commit policy to this decision.
In reader-facing text the record is the Dossier.

TrueNorth kept almost no evidence.
Each receipt went back to the agent in the tool result and was not stored.
`.agent/runtime/evidence.json` held two commit hashes: the `HEAD` at the last passing TDD step and at the last passing verify gate.
The commit check accepted a commit when a green step had passed since the previous commit.

That left three gaps:

- Anything that reported on evidence later, such as the traceability report, depended on the agent copying receipts from its own transcript.
- The commit check knew that some test run passed, not that it passed on the content being committed. The edit check allows implementation edits at green, so an agent could pass green, edit the implementation again, and commit code no test run had seen.
- Editing or deleting `evidence.json` left no trace.

Hexward solved a similar problem for its logbook. Its entries are hash-chained, it records the chain head outside the repository, and it checks the chain against every recorded head (Hexward ADR-0012 and ADR-0027).
Malefica adopts the same model, sized for a log that only Malefica writes.

## Decision

### Location and lifetime

- The record is a JSON Lines file at `.malefica/runtime/evidence.jsonl`, one entry per line.
- `.malefica/runtime/` is ignored by git. `malefica init` writes the ignore rule. The record is local and is not committed.
- Each worktree has its own record and chain.
- Nothing in Malefica truncates, rewrites, or rotates the record. Entries are only ever appended.

### Entries

Every entry has three structural parts and a set of fields:

- `seq`: a sequence number, starting at 0 and increasing by one.
- `prev`: the hash of the previous entry, or `null` for entry 0.
- `hash`: the entry's hash, defined under "Hashing" below.
- Fields, each with a name, a value, and a random 128-bit salt. Every entry has these fields:
  - `v`: the schema version, starting at 1.
  - `kind`: one of the kinds below.
  - `date` and `time`: the UTC date and time of day of the append, as two fields so a shared slice can show one without the other. Time comes from the local clock and is for reading, not ordering. Order is `seq`.
  - `config`: the SHA-256 of the committed `.malefica/config/` tree at `HEAD`, so every entry shows which settings it ran under.
  - `commands`: the SHA-256 of the trusted command set in force (ADR-0004), so every run can be matched to the `trusted` entry that allowed it.
  - `session` and `client`: the writing server's random session ID and the client name its host reports, so a reviewer can tell agents apart (ADR-0006). Both are for reading only.

Each kind adds its own fields, listed below.
Where a field holds a list, such as tested content, each item is a separate field with its own salt, so each item can be shown or hidden on its own.

### Hashing

The record uses selective disclosure, so a shared slice can hide some fields and still verify (ADR-0003):

- A field's digest is the SHA-256 of its salt, its name, and its value canonicalized with RFC 8785 (the JSON Canonicalization Scheme).
- An entry's `hash` is the SHA-256 of `prev`, `seq`, and the field digests sorted by field name.
- A verifier given a field's value and salt recomputes its digest. A verifier given only a digest still recomputes the entry's hash. The salt stops anyone confirming a guess about a hidden value.
- The local record stores every value and salt, so it always verifies in full.

The first entry of every record is `opened`.
It holds a random 128-bit `chain` ID, the runtime version, and the repository's root commit, so a record can be matched to its repository without storing a remote URL.

The kinds in phase 1:

| Kind | Written when | Holds |
| :--- | :--- | :--- |
| `opened` | The record is created | The chain ID, the runtime version, and the repository's root commit |
| `tdd_step` | A TDD red, green, or refactor step finishes, pass or fail | The step, the grouping key, the files the cycle covers, the gate receipt, the test file evidence from the tamper checks, `HEAD`, and the tested content at start and end |
| `verify_gate` | A verify gate run finishes, pass, failure, or timeout | A receipt for each named verify command (ADR-0007), `HEAD`, and the tested content at start and end |
| `refused` | The edit check, the commit check, or a tamper check refuses | Which check refused, the paths involved, and a reason code |
| `task` | A task is recorded | The task name, its grouping key, its tracker reference, and its requirement IDs, if any |
| `bug` | A bug is recorded | The bug ID, the optional tracker link, and the `seq` of the regression test's red step |
| `trusted` | The developer trusts a set of gate commands (ADR-0004) | The SHA-256 of the trusted set, and whether trust came from `init` or `trust` |

Failed and refused runs are recorded as well as passes.
A record of only passes would let retrying until green hide every failure.

The **tested content** is what makes an entry evidence about code, not only about a moment in time.
It lists every file that differs from `HEAD` when the command starts (modified, added, deleted, or untracked and not ignored), each with its git blob ID, the same ID `git hash-object` gives.
Files under `.malefica/` are left out, so the record and its slices never appear in their own tested content.
Unchanged files are covered by `HEAD`.
Together, `HEAD` and the tested content identify exactly what the command ran against.
It is recorded when the command starts and again when it ends. A run whose content changed in between never counts as passing (ADR-0006).

### The chain and its heads

- Each entry's `hash` covers the previous entry's `hash`, so editing or removing an entry breaks every later hash.
- A chain cannot show that entries were cut from its end. After every append, Malefica writes the head (the chain ID, `seq`, and `hash`) to the user state directory, outside the repository, as Hexward does.
- `malefica record anchor` prints the current head, so it can be kept anywhere else.
- `malefica record verify` recomputes the chain and checks it against every head it can find: the user state directory, heads passed on the command line, and heads named in commit trailers reachable from `HEAD`. A chain shorter than a head, or one that disagrees with a head, is reported as tampered, with the first entry that fails.

### Commit trailers

- The commit check runs in the `pre-commit` hook, where it can also stage the commit's evidence slice (ADR-0003).
- When it passes, the `commit-msg` hook adds a trailer naming the current head: `Malefica-Record: <chain> <seq> <hash>`.
- Once the commit is pushed, the head lives in shared history. Rewriting the record afterwards is detectable by anyone who can run `malefica record verify` against the record and that history.
- A project can turn the trailer off with `evidence.commit_trailer` in `.malefica/config/rules.toml`, under the protections in ADR-0003. The commit check still runs.
- A commit made with `--no-verify` carries no trailer and no slice. The pull request check fails it when the base branch requires them (ADR-0003).

### What the record changes

- **The commit check binds to content.** A commit that changes implementation or test files passes only when the record holds a passing `tdd_step` (green or refactor) or `verify_gate` entry whose content, meaning its `HEAD` tree with its tested content applied, gives every implementation and test file in the commit the blob ID that is being committed. Matching content, not the same `HEAD`, is what counts, so amending a commit works. Content edited after the last passing run fails the check, and the message says which files differ.
- **TDD state comes from the record.** The edit check and the TDD tool derive each grouping key's current step from its latest `tdd_step` entries. Any cache of that state can be rebuilt from the record, so TDD state is no longer a second file to keep consistent.
- **`evidence.json` is gone.** The record replaces it.
- **Receipts are still returned.** Every tool result still includes its receipt, and the entry's `seq` and `hash` are added to it, so an agent can cite an entry it cannot alter.

### Who writes and who reads

- Only the runtime writes the record: the MCP server for tool calls, the `check-edit` command and `pre-commit` hook for refusals, and `init` and `trust` for trust grants.
- Every append takes an exclusive file lock on the record, writes one complete line, and flushes it to disk before the tool result returns. A crash can leave at most a partial last line, which verification reports and the next append moves aside before continuing the chain.
- Any number of servers and hook commands may append to one record (ADR-0006). The file lock keeps every append whole.
- Agents read the record through `malefica_read_record`, filtered by grouping key, task, kind, or `seq` range. No tool edits it.
- `malefica_trace_report` builds the traceability report from the record, never from receipts an agent relays.

### What the record never stores

Source text, command output, command lines, environment variables, test names the agent supplied, or anything from the agent's conversation.
Commands appear only as SHA-256 digests, files only as paths and blob IDs.

### Left for later decisions

- **Signing** (phase 2). How chain heads are signed, with which key, and how a signature binds to a commit.
- **Hexward's evidence export.** Malefica does not merge Hexward's entries into its record. A later decision may reference them by Hexward's sequence numbers and chain hashes.
- **Size.** The record grows without limit. A later decision can add archiving if size ever matters, as long as archived entries stay verifiable.

## Consequences

- The record is tamper-evident, not tamper-proof. Someone with local access can rewrite entries written after the last head that left the machine, until phase 2 signs the heads. The docs say so.
- The commit check gets stricter. Editing after green and committing without rerunning fails, for anyone committing with the hooks installed, not only agents. The fix is to rerun the refactor step or the verify gate, and the message says so.
- A commit of some of the changed files is checked file by file against the tested content, but the tests ran with every change present. The record shows exactly which files were present, so a reviewer can see this, but the commit check does not block it.
- Deleting the record, with `git clean -fdx` or by removing the worktree, loses local evidence. The heads in the user state directory and in pushed commit trailers show that a record existed and how far it reached, so the loss is visible.
- A fresh clone has no record, so the first implementation commit needs a passing run in that clone, as in TrueNorth.
- The local record holds paths and blob IDs of files that were never committed. Selective disclosure keeps them out of shared slices (ADR-0003). The local record itself never leaves the machine.
- Field-level hashing costs more than hashing one line: one SHA-256 per field and a canonical JSON encoder. Entries are small, so the cost is negligible next to running a test suite.
- The failure and refusal entries give the outcome benchmark and reviewers a direct count of how often an agent tried to cheat, with no extra instrumentation.
