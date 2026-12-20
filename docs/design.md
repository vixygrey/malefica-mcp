<!-- markdownlint-disable MD013 -->

# Design

*How Malefica works.*

This document describes the mechanism behind each decision in [docs/decisions/](decisions/README.md): what Malefica does, with the values, names, and limits a contributor needs.
Each section follows the decision record it belongs to, and the record says why.
The requirements on those formats are in [docs/requirements/](requirements/README.md), and the byte-level formats are in [formats/record.md](formats/record.md), [formats/slice.md](formats/slice.md), [formats/gates.md](formats/gates.md), and [formats/rules.md](formats/rules.md), and the pull request workflows in [pull-request-workflows.md](pull-request-workflows.md); this document links them rather than repeating them.

## Verification and provenance layer

Malefica proves that a change was test-verified, and does not prescribe how an agent plans, designs, reviews, or organizes work ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)).
The repository and package are `malefica-mcp`, and the product is Malefica, as `hexward-mcp` is Hexward.

### The scope test

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed.
A feature that helps an agent plan, design, review, or organize work fails the test, even when it improves outcomes.
A new feature cites the test in its issue.

### The evidence record and the commit check

- Every TDD step and verify gate appends its receipt, pass or fail, with the commit it ran at, the content it ran against, and the task when the call names one ([evidence-record](decisions/evidence-record.md)).
- Refused edits and commits are recorded too.
- The commit check accepts a commit only when a passing run observed the content being committed.
- The traceability report is built from the record, never from receipts an agent relays.
- Each commit that adds entries carries a redacted slice of the record, so reviewers see the evidence behind it ([evidence-slices](decisions/evidence-slices.md)).
- `.malefica/config/gates.toml` holds the commands that produce evidence and the files they judge ([gates-configuration](decisions/gates-configuration.md)).
- The record is unsigned. Until its chain heads are signed ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)), a process with write access to the repository can forge it.

### Tasks and trackers

- A task is an evidence anchor: a name, an optional grouping key, an optional tracker reference, and optional requirement IDs.
- Every task is verified by the project's committed, trusted gate. A task has no command of its own, so nothing untrusted is ever recorded as if it would run.
- Malefica keeps no plans, priorities, statuses, or release indexes.
- Requirement IDs are strings the agent copies from whatever spec tool the project uses, such as Spec Kit, OpenSpec, or BMAD.
  Malefica never reads or parses spec files.
  The traceability report groups evidence by requirement ID, so a team gets requirement-to-evidence traceability from any framework.
- Malefica records a reference to an external tracker when the project has one, and never requires one.
  A bug can be recorded without an external link.
- Provenance rests on the evidence record and Malefica's task names, not on IDs typed into commit messages.
- The `pre-commit` hook runs the commit check.
  The `commit-msg` hook adds the record's trailer and, only when the project opts in, checks for an issue reference matching an ID pattern the project sets.
- A project without a tracker can use every check.
  A team that needs commits tied to tickets, as change control in regulated fields often does, turns on the reference check.

### Tools

Malefica's MCP server has eight tools, each with one job:

| Tool | Job | Changes anything |
| :--- | :--- | :--- |
| `malefica_tdd_cycle` | Runs one red, green, or refactor step. The red step names the implementation files its cycle covers ([many-agents](decisions/many-agents.md)). | Appends to the record |
| `malefica_verify_gate` | Runs the committed verify commands and reports each result ([gates-configuration](decisions/gates-configuration.md)). | Appends to the record |
| `malefica_record_task` | Records a task: a name, an optional grouping key, an optional tracker reference, and optional requirement IDs. | Appends to the record |
| `malefica_record_bug` | Records a bug and links it to the red step of its regression test. The tracker link is optional. | Appends to the record |
| `malefica_read_record` | Returns entries filtered by task, grouping key, kind, or `seq` range. | No |
| `malefica_trace_report` | Builds the traceability report from the record, grouped by requirement ID and by task. | No |
| `malefica_status` | Reports trust for the current gate commands, whether Malefica's hooks are active, the open cycles and the files they cover, and the gate queue, so an agent can orient itself in one call. | No |
| `malefica_get_skill` | Returns a shipped skill, for hosts without skill support. | No |

- The read-only tools carry the read-only annotation, so hosts can approve them without asking.
- Long gate runs use the MCP tasks extension where the host supports it.
- Results are structured, with output schemas, and every receipt includes its record entry's `seq` and `hash`.
- No tool grants trust, changes settings, or writes outside the record ([project-trust](decisions/project-trust.md), [evidence-slices](decisions/evidence-slices.md)).

### What Malefica writes

Malefica writes only:

- its own workspace under `.malefica/`, including the evidence slices it commits;
- one ignore rule and one `.gitattributes` line for that workspace;
- its git hooks (`pre-commit`, `commit-msg`, `pre-push`, and `post-commit`) and the `core.hooksPath` setting that enables them, only when the project uses no hook manager; otherwise `init` prints the lines to add to the project's own hooks ([evidence-slices](decisions/evidence-slices.md), [git-only](decisions/git-only.md));
- the opt-in host adapters, only when a person runs `init --host` or `adapters install` ([host-adapters](decisions/host-adapters.md));
- the pull request workflows, when `malefica ci install` writes them, and CODEOWNERS entries only when asked with `--codeowners` ([pull-request-workflows.md](pull-request-workflows.md)).

Outside the repository, it writes only to the user state directory: the record's chain heads ([evidence-record](decisions/evidence-record.md)) and trust decisions ([project-trust](decisions/project-trust.md)).

It reads nothing of a project's specs or guidance; traceability comes from the requirement IDs on tasks.
`init` works in an existing project and never overwrites or moves a file it does not own.

### Server instructions and skills

- The server instructions describe Malefica's tools and when to use them.
  Under MCP 2026-07-28 they arrive in the `server/discover` result, which a host may skip, so anything an agent must know also appears in the tool descriptions and in every refusal message.
- Skills exist only for processes those channels cannot teach well.
  A skill earns its place only when agents use Malefica's tools correctly more often with it than with the tool descriptions and server instructions alone; calling a tool is not enough.
  The benchmark measures each skill, and a skill that does not clear the bar is removed.
- A new skill needs the scope test and a benchmark result that clears the bar.
- The skills are written new for Malefica and carry no inherited text, so Malefica owes no upstream license notice; the archived TrueNorth repository keeps the bigpowers credit.
- Skills have no separate contract file.
  Each skill declares the Malefica tools it drives under `metadata` in its `SKILL.md` frontmatter, which the benchmark uses and a repository check confirms against the real tool list.
- Setup is a command, not a skill.
  `malefica ci install` writes the pull request workflows from templates in the binary, so those security-critical files are the same, byte for byte, in every project.

| Skill | What it teaches |
| :--- | :--- |
| `develop-tdd` | The TDD cycle in order: the failing test first, then the code, then refactoring. A bug mode writes the failing regression test first. Records the task when work starts. |
| `verify-work` | When to run the verify gate: the green baseline before work starts, and the final gate before committing. How to read a failed pull request check and fix what it found. Records the task when work starts. |
| `trace-requirement` | Building the traceability report from the evidence record. It stays only if the benchmark shows it beats calling the record tool directly. |

### Beside spec frameworks

Projects that use Spec Kit, BMAD, or another framework give their agents many skills, and the host picks one from each skill's name and description.
Malefica does not need to win that choice: its guarantee comes from the edit and commit checks, so an agent following another framework's implementation skill still has to go through Malefica's TDD tool to change code and commit it.

- Skill descriptions say what each skill is for and that it works alongside a planning or spec framework.
- The server instructions and the TDD tool's description say that whatever planning or story workflow the agent follows, implementation goes through the TDD tool and the hooks enforce it.
  The edit check's refusal says so too, so an agent learns it even when its host never reads the instructions.

### What Malefica is not

- Not a planning, spec, or workflow framework. It works beneath them.
- Not a skills library. Its skills exist to drive its tools.
- Not a code editor or code index. That is Hexward's job.
- Not a code reviewer or security scanner. Those produce findings, not evidence.
- Not a general engineering-guidance baseline. Its server instructions describe its tools.

### Hexward

Hexward helps the agent change code correctly, and Malefica proves what happened ([malefica-boundary](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/malefica-boundary.md)).

- They meet only at Hexward's evidence export, which Malefica may consume, at the hook coexistence rules on shared hosts, and at Hexward's pre-apply checks.
- Neither links, bundles, or requires the other.
- Hexward's hook denies a host's native edits by default and routes them through Hexward's MCP `edit` tool, which Malefica's native-edit hooks never see.
  Malefica's edit check runs on edits made through Hexward, which passes each change set's resolved paths to the project's declared pre-apply checks before it applies the change.
- Where no edit check ran on a Hexward edit, a later phase reads Hexward's evidence export and records every Hexward edit that no open cycle covered, so it shows in slices even though it could not be blocked.
- The commit check applies either way.
- Both follow one set of identity rules ([identity](decisions/identity.md)), and both refuse to run a project's commands until the developer trusts them ([project-trust](decisions/project-trust.md), Hexward's [project-trust](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/project-trust.md)).
- Hexward's sequencing gate waits on Malefica's Prove phase gate.

### Built fresh

Malefica carries over TrueNorth's ideas and its hardened checks, not its technical choices.

- Every dependency, tool, format, and version is chosen at its latest stable release and kept only if it still earns its place. Ported code is rewritten to fit those choices, not the other way round.
- Configuration is TOML, as in Hexward's [config](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/config.md): `.malefica/config/gates.toml` and `.malefica/config/rules.toml` ([formats/gates.md](formats/gates.md), [formats/rules.md](formats/rules.md)). Internal formats such as the record stay JSON Lines.
- Malefica targets MCP 2026-07-28 and uses structured tool output with output schemas, the tasks extension for long gate runs, and response caching hints.
- Where Hexward has already made a fresh choice for the same problem, such as its CLI library, its lint settings, or its workspace layout, Malefica starts from that choice.
- Malefica starts at 0.1.0 with no upgrade path from TrueNorth, which had no outside users.
- The hardened core keeps its tests, and their history stays readable in the archived TrueNorth repository.

### Phases

Each phase ends at a gate that must pass before the next starts.

| Phase | Scope | Gate |
| :--- | :--- | :--- |
| 1. Port | The hardened core from TrueNorth, the evidence record, evidence slices in commits, project trust, the pull request check with a CI-attested verify result, concurrent agents, `init` and `ci install` for existing projects, with verify command detection, the skills, and the npm distribution | No TDD step or verify gate passes unless the server observed the result, every result is in the evidence record, and the pull request check fails a pull request whose final code no passing run observed |
| 2. Prove | Sign the record's chain heads, a traceability gate the runtime evaluates, and an outcome benchmark that also measures each skill | The benchmark shows a clear drop in faked or skipped verification |
| 3. Launch | Marketplace and registry listings, a short demo, and an approach to one team in a regulated field | Judge external interest about two months after launch |

If external interest is weak about two months after launch, the direction is reconsidered.
The hardened core keeps its value either way.

## Evidence record

The evidence record is the local log of what Malefica observed ([evidence-record](decisions/evidence-record.md)).
In reader-facing text it is called the Dossier.
[formats/record.md](formats/record.md) specifies its encoding, fields, hashes, files, and heads byte for byte.

### Location and lifetime

- `malefica init` writes the rule that makes git ignore `.malefica/runtime/`, so the record is never committed.
- Each worktree has its own record and its own chain.
- Nothing in Malefica truncates, rewrites, or rotates the record.
- The record grows without limit.
  Archiving is not provided; if size ever matters, archived entries must stay verifiable.

### Entries

Every entry carries the fields that [formats/record.md](formats/record.md#fields-and-kinds) lists, including `config` and `base`, which name the settings it ran under ([settings-from-the-base](decisions/settings-from-the-base.md)), and `commands`, which matches every run to the `trusted` entry that allowed it ([project-trust](decisions/project-trust.md)).
`date` and `time` are two fields so a slice can show one without the other; time comes from the local clock and is for reading, and order is `seq`.
`session` and `client` let a reviewer tell agents apart, and are for reading only ([many-agents](decisions/many-agents.md)).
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

### Tested content

`HEAD` and the tested content together identify exactly what a command ran against: the tested content lists every file that differs from `HEAD`, and `HEAD` covers the rest ([formats/record.md](formats/record.md#fields-and-kinds)).
It is recorded when the command starts and again when it ends, and a run whose content changed in between never counts as passing ([many-agents](decisions/many-agents.md)).
Files under `.malefica/` are left out, so the record and its slices never appear in their own tested content.

### The commit check

- The commit check runs in the `pre-commit` hook, where it can also stage the commit's evidence slice ([evidence-slices](decisions/evidence-slices.md)).
- A commit that changes implementation, test, or build files passes only when the record holds a passing `tdd_step` (green or refactor) or `verify_gate` entry whose `HEAD` tree, with its tested content applied, gives every such file in the commit the blob ID being committed ([file-classes](decisions/file-classes.md)).
- Matching content, not the same `HEAD`, is what counts, so amending a commit works.
- Content edited after the last passing run fails the check, for anyone committing with the hooks installed, not only agents, and the message names the files that differ and says to rerun the refactor step or the verify gate.
- A commit of some of the changed files is checked file by file against the tested content, although the tests ran with every change present.
  The record shows which files were present, so a reviewer can see this, but the commit check does not block it.
- A fresh clone has no record, so its first implementation commit needs a passing run in that clone.

### Heads and trailers

- After every append, Malefica writes the head (the chain ID, `seq`, and `hash`) to the user state directory, outside the repository, because a chain cannot show that entries were cut from its end.
- `malefica record anchor` prints the current head, so it can be kept anywhere else, and `malefica record verify` checks the chain against every head it finds ([formats/record.md](formats/record.md#heads-and-the-trailer)).
- When the commit check passes and the base's rules ask for trailers, the `commit-msg` hook adds the `Malefica-Record` trailer.
  `evidence.commit_trailer` in `rules.toml` turns it off ([formats/rules.md](formats/rules.md)), and the commit check still runs.
- Once a commit is pushed, its head lives in shared history, and rewriting the record afterwards is detectable by anyone who runs `malefica record verify` against the record and that history.
- A commit made with `--no-verify` carries no trailer and no slice.
  A commit without a trailer fails nothing on its own; the pull request check asks only that every trailer present names a head a slice reaches ([pull-request-check](decisions/pull-request-check.md)).
- Deleting the record, with `git clean -fdx` or by removing the worktree, loses local evidence.
  The heads in the user state directory and in pushed trailers show that a record existed and how far it reached, so the loss is visible.
- Until heads are signed, the record is tamper-evident, not tamper-proof ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)).

### Who writes and who reads

- Only the runtime writes the record: the MCP server for tool calls, the `check-edit` command and the `pre-commit` hook for refusals, and `init` and `trust` for trust grants and detected commands.
- Every append takes an exclusive file lock, writes one complete line, and flushes it to disk before the tool result returns ([formats/record.md](formats/record.md#files)).
  Any number of servers and hook commands may append to one record, and the lock keeps every append whole ([many-agents](decisions/many-agents.md)).
- TDD state, meaning each grouping key's current step, comes from its latest `tdd_step` entries, for the edit check and the TDD tool alike; any cache of it can be rebuilt from the record.
- Every tool result still returns its receipt, with the entry's `seq` and `hash` added, so an agent can cite an entry it cannot alter.
- Agents read the record through `malefica_read_record`, filtered by grouping key, task, kind, or `seq` range; no tool edits it.
- `malefica_trace_report` builds the traceability report from the record, never from receipts an agent relays.
- Malefica does not merge Hexward's evidence export into its record.

### What the record never stores

The record never stores source text, command output, command lines, environment variables, test names the agent supplied, or anything from the agent's conversation.
Commands appear only as SHA-256 digests, test names only as digests ([red-records](decisions/red-records.md)), and files only as paths and blob IDs.
It stores no remote URL: the `opened` entry's root commit matches a record to its repository.
The local record holds paths and blob IDs of files that were never committed; it never leaves the machine, and slices hide those paths ([slice-disclosure](decisions/slice-disclosure.md)).
Hashing each field costs one SHA-256 per field and a canonical JSON encoder, which is small next to running a test suite.

## Red records

A red TDD step records the test it selected and the skip markers it counted, so green and refactor are checked from the record alone ([red-records](decisions/red-records.md)).
[formats/record.md](formats/record.md#fields-and-kinds) specifies `selector` and `markers`.

- `selector.blob` is the test file's blob ID when red ran, as `git hash-object` gives it, and `selector.bytes` is its size.
  They are recorded because the tested content holds blob IDs only, and git never stores an untracked test file, so neither the size nor the skip-marker counts could be derived later.
- `selector.name` is the SHA-256 of the test name in UTF-8, or `null` when red was given no name.
- Green and refactor must be given the same test file as red, and the same test name when red had one.
  The refusal for a mismatch says to pass the name red was given.
- Green and refactor read red's `selector` and `markers` from the latest red entry that opened the grouping key's current cycle.
  The tamper checks compare against them: whether red's test file changed or shrank, and whether a skip marker, such as `#[ignore]` or `.skip`, was added since red.
- Every field's digest is salted, so a slice that hides `selector` or a `markers` item reveals nothing about it.
  The name's digest does not hide a guessable name from someone who holds the local record, which is the developer's own.

## File classes

Every file has one class, which decides the checks that judge it ([file-classes](decisions/file-classes.md)).
[formats/gates.md](formats/gates.md#file-classes) specifies the order classes are matched in, the pattern rules, and the default lists.
The default lists are published with the `gates.toml` schema, and snapshot tests cover them.

- A passing run is a passing `tdd_step` (green or refactor) or `verify_gate` entry, matched by content ([evidence-record](decisions/evidence-record.md)).
- The commit check needs a passing run to have observed each judged file's committed content, and the pull request check needs one to have observed its content at the head ([pull-request-check](decisions/pull-request-check.md)).
- The edit check judges an implementation file only; it needs an open TDD cycle at red or green that covers the file ([many-agents](decisions/many-agents.md)).
- A build file needs no failing test before an edit, because a test cannot sensibly fail before a lockfile changes, but a dependency update that breaks the tests cannot be committed.
- Because `build` comes before `other`, `requirements.txt` is a build file even though `other` covers `*.txt`.
- Configuration that encodes logic, such as a rules file in JSON, is a build file by default: it needs a passing run but no failing test first.
  A project that wants test-first for it removes that pattern from `build`.
- Unfamiliar file types that carry no logic, such as `.node-version`, need a failing test before an edit until the project adds them to `other`, and the adoption report shows each such file so the project can decide.
- A project that wrote the defaults into `gates.toml` keeps them as they were when it ran `init`, and a release that changes Malefica's defaults says so in its notes.
- Classes are only as strong as the settings rules that protect them.
  Local checks read the classes from the base, so a commit that loosens them, such as `files.other = ["**"]`, is pending and changes nothing until it is merged and fetched ([settings-from-the-base](decisions/settings-from-the-base.md)).
  A pattern in `other` exempts everything it matches, so the adoption report and the pull request check name every path a `files` change moves out of implementation.

## Gates configuration

`.malefica/config/gates.toml` names the commands that produce evidence and the files they judge ([gates-configuration](decisions/gates-configuration.md)).
[formats/gates.md](formats/gates.md) specifies every key, limit, and default, the command and pattern rules, and what `malefica init` writes.

- Malefica parses the file with the `toml` crate into typed structs and validates it against the published schema, [gates.schema.json](gates.schema.json), which editors and CI can also check the file against before Malefica reads it.
- The verify gate runs every command in the same worktree, and records each command's result as its own receipt in the `verify_gate` entry, so a reviewer sees which checks ran.
  A project that only runs tests lists one command.
- `verify.timeout` applies to each command, and a command may set its own `timeout`.
- The time a run waits for the gate queue does not count against any timeout ([many-agents](decisions/many-agents.md)).
- `malefica init` detects the commands from the project's files, for example for `cargo test`, `go test`, or `pytest`, and writes the matching defaults; it runs nothing to detect them.
- Trust covers exactly the commands that run, so no separate allowlist limits which program a command may start ([project-trust](decisions/project-trust.md)).
- File classes follow every settings protection: they are read only from a committed tree, a change to them is a commit on its own, and the pull request check uses the base branch's classes ([evidence-slices](decisions/evidence-slices.md), [settings-from-the-base](decisions/settings-from-the-base.md)).
  The adoption report and the pull request check name every path that a change to `files` moves out of the implementation class, whether into `test`, `build`, or `other`, so a reviewer cannot miss a directory being exempted.
- Editing a timeout or a file class never asks for trust, but a file class change is shown to reviewers.

## Evidence slices

Each commit that adds record entries carries a slice of the record, so a reviewer and the pull request check can read the evidence behind the change ([evidence-slices](decisions/evidence-slices.md)).
[formats/slice.md](formats/slice.md) specifies the file: its name, the range it covers, its header, its lines, its limits, how strictly it is read, and how slices of one chain merge.
[Slice disclosure](#slice-disclosure) describes what a slice shows, and [formats/rules.md](formats/rules.md) the settings that shape it.

### Writing slices

- At each commit that adds entries, the `pre-commit` hook writes the commit's slice and stages it, so the slice is part of the commit it describes.
- When `evidence.share` is `"none"`, no slices are written.
  The project keeps the commit trailer and gives reviewers no process evidence.
- A slice is bound to its commit by content: its disclosed entries name the blob IDs the commit contains.
  It does not name the commit hash, so a rebase or squash that keeps the content keeps the slice valid.
- Each branch's slices hold every entry since that branch's own last slice, so no branch misses evidence for its own code, even though slices on different branches overlap.
- `.malefica/evidence/` is marked `linguist-generated` in `.gitattributes`, so GitHub collapses slices in pull request diffs.
  Other forges show them in full, so a pull request diff grows by one generated file per commit.
- Slices accumulate in the repository's history.
  They are small next to the code they describe, and moving old slices elsewhere would take a new decision.

### Hooks

Malefica does not take over a project's git hooks.
Its hooks are four commands, which other programs call, so none has a themed alias:

| Command | When git runs it | What it does here |
| :--- | :--- | :--- |
| `malefica hook pre-commit` | Before each commit | Writes the commit's slice and stages it |
| `malefica hook commit-msg` | When the commit message is written | Checks the message, as [formats/rules.md](formats/rules.md) describes for the issue reference |
| `malefica hook pre-push` | Before each push | Applies the pull request check's rules to the commits being pushed ([git-only](decisions/git-only.md)) |
| `malefica hook post-commit` | After each commit | Puts a partial commit's slices back in the index |

- When the project uses no hook manager, `init` installs small hook scripts that call these commands, and sets `core.hooksPath`.
- When the project already uses one, such as husky, lefthook, the pre-commit framework, or its own `core.hooksPath` directory, `init` changes nothing there and prints the line to add.
- When hook files already exist at the paths Malefica would use, `init` never overwrites them.
- The hook status reports whether each hook, `post-commit` included, is installed (#12).

### Partial commits

git builds a partial commit, `git commit <paths>`, from a temporary index, which it names to hooks in `GIT_INDEX_FILE`.
The `pre-commit` hook stages the slice there, so the commit holds it.
git then updates the real index only for the paths given, so the slice is left staged for deletion and untracked, as measured with git 2.56.1 in `crates/malefica-cli/tests/cli_check_commit.rs`.
Without a fix, the next commit would delete the slice from the tree, and the pull request check, which reads slices from the head's tree, would lose that evidence.
`pre-commit` cannot stage into the real index itself, because git holds the real index's lock during a partial commit and replaces the index when the commit ends.

- `malefica hook post-commit` puts every slice `HEAD` holds that the index lacks back into the index, as `git reset -q HEAD -- <paths>` does, and changes nothing else.
  After a whole commit there is nothing to put back, and it does nothing.
- git ignores `post-commit`'s exit code, and the commit is already made, so a failure prints the command that puts the slices back.
- `init` installs it beside `pre-commit` and `commit-msg`, or prints the line to add for the hook manager in use.
- **Cost:** one more process runs after each commit.
  When nothing was dropped, it runs one `git diff` and exits.
- **Limit:** a project whose hook manager does not run `post-commit` still loses a partial commit's slice at its next commit.
  The pull request check then fails on the code that slice described, and says to run the verify gate and `malefica evidence commit`, so the loss is visible and recoverable.

### Slices are hostile input

Slices in a pull request come from the contributor's machine.
Every reader applies [formats/slice.md](formats/slice.md#limits-and-strict-reading)'s limits and strict reading, rejecting unknown fields, kinds, and versions rather than ignoring them.
Nothing in a slice is run, and the check never reads commands from a slice: gate commands come from the base ([settings-from-the-base](decisions/settings-from-the-base.md)).

### How the pull request check uses slices

[pull-request-workflows.md](pull-request-workflows.md) describes the two workflows, and [pull-request-check](decisions/pull-request-check.md) which files the check judges and what a judged file needs.

- The check judges the pull request's final code at its head, not each commit.
  Rebases, cherry-picks, and merges replay or create commits without running the `pre-commit` hook, so a commit-by-commit rule would fail ordinary history edits, and what merges is the code at the head.
- Under the base branch's settings, it also checks that every slice in the pull request parses strictly, that slices of one chain agree wherever they overlap, and, when the base asks for trailers, that every trailer names a head a slice in the pull request reaches.
- It reports, for each commit, whether that commit's own content was observed.
  The report is informational: a rebased or merged commit can fail it while the pull request passes.
  Intermediate commits can therefore hold code no run observed; a project that squash-merges loses nothing, and one that keeps history can read the report.
- After a rebase or merge that changes code, the developer reruns the verify gate and commits.
  The `pre-commit` hook adds a slice with the new run, and an empty commit (`git commit --allow-empty`) or `malefica evidence commit` is enough when nothing else changed.
- The test workflow, which runs the pull request's code, uses the `pull_request` trigger, so code from a fork never runs with the repository's secrets.

### Limits

- Slices are self-reported until chain heads are signed (#40).
  Forging one takes deliberate work: building a chain that verifies, matches the commit's content, and reaches the trailer.
  The check says self-reported, never proven.
- A determined agent with a shell can still turn off the hooks or edit settings on its own machine.
  It cannot get either past a pull request unnoticed: settings changes are separate commits judged by the old rules, and code no passing run observed fails the check.

## Slice disclosure

[formats/slice.md](formats/slice.md#what-a-slice-discloses) states which entries and values a slice discloses ([slice-disclosure](decisions/slice-disclosure.md)).
This section describes what follows from that rule.

### Published paths

- A slice's published paths come from two trees: the commit the slice is committed in, and the base commit its settings came from ([settings-from-the-base](decisions/settings-from-the-base.md)).
  When no base was chosen, the parent commit's tree takes the base's place, and a root commit has only its own tree.
- Every published path is in a committed tree the pull request's reader can see, so disclosing evidence about it reveals no uncommitted file.
- A file a pull request deletes is a published path through the base's tree, so the evidence that its deletion was observed can be disclosed.
- A slice can disclose entries about committed files its own commit does not change: a run in the slice's `seq` range that observed any file in the commit's tree or the base's.
  That shows a reviewer runs on code already published, and nothing about unpublished files.
- A reviewer, or the pull request check, can confirm from the two trees alone that a slice disclosed nothing outside them.
- The `pre-commit` hook and `malefica evidence commit` use the same rule, so a slice means the same whichever wrote it.
  An evidence commit's tree holds the pull request's files, so its slice discloses the runs that observed them.

### Runs on published history

- A `tdd_step` or `verify_gate` entry is also disclosed when its `head` is the commit the slice is committed on top of, or an ancestor of it.
  That commit's tree is pushed with the pull request, so the run's view of every file outside its tested content is published.
- git decides whether a `head` is in that history, as `git merge-base --is-ancestor` gives it, once for each distinct `head` in the slice's range.
- A run whose `head` is elsewhere, such as another branch or a commit a rebase rewrote, is disclosed only when its tested content includes a published path.
- This makes two ordinary flows readable to the pull request check: a rerun of the verify gate after a rebase, which sees a clean working tree, and a run made after committing, followed by `malefica evidence commit`.
- Such a slice reveals that the run happened, with its receipts, timing, and `head`.
  That `head` is in the history being pushed, so its ID is already public.
- Within a disclosed entry, each tested content item and every other value naming a path outside the published paths stays hidden.

### What a slice still reveals

- No path, file name, or content of an unpublished file leaves the machine.
  A slice reveals how many entries were hidden, and how many unpublished files each run saw, and nothing more about them.
- Each value that names a path is its own field or list item in the record ([formats/record.md](formats/record.md#fields-and-kinds)), so hiding one leaves the entry's hash unchanged.
- A disclosed entry can include blob IDs of earlier versions of committed files, such as the implementation at red.
  Those versions were never published, but they are drafts of files the commit makes public.
- Hiding unpublished `files` patterns and `selector` files means a slice may not show which test or which declared files a hidden run used.
  The pull request check needs neither, because it judges content by blob ID.

### Cost

- Writing a slice needs the base commit's tree as well as the commit's own.
  The hook and `malefica evidence commit` already resolve the base to check the commit.
- Writing a slice asks git one question for each distinct `head` in its range.

## Protected directory

The edit check refuses the host's file-edit tools on every path under `.malefica/` ([protected-directory](decisions/protected-directory.md)).

- The rule covers `config/`, `evidence/`, `runtime/`, and anything a later Malefica adds under `.malefica/`.
  `runtime/` holds the evidence record, its lock and partial file, and the gate queue ([evidence-record](decisions/evidence-record.md), [many-agents](decisions/many-agents.md)).
- The match ignores ASCII case, because macOS file systems usually do: `.Malefica/runtime` names the same directory as `.malefica/runtime`.
- The refusal's reason code is `edit_protected_path`, the same code the edit check gives for `.git/` and `.jj/`, which hold version control state ([git-only](decisions/git-only.md)).
- Everything under `.malefica/` is class other ([file-classes](decisions/file-classes.md)), so nothing a project puts there is judged.
  A project cannot keep its own files there and edit them with an agent through the host's tools.

### What the edit check does not cover

- A shell command can still reach every file under `.malefica/`.
  The record's hash chain makes an edit to the record evident, but only afterwards, when `record verify` runs or a head no longer matches.
  An edit to a gate queue ticket can make another agent's run wait or go first.
  The pull request check, which reads settings from the base branch, catches edits to settings and evidence that reach a pull request.
- Git hooks are not protected.
  Projects keep other hooks beside Malefica's, and agents edit them for good reasons.
- Removing or disabling Malefica's hook is caught by the pull request check: code committed without the hook fails it, unless a later slice shows a passing run observed that code.
- The TDD tool and the verify gate report in their results when Malefica's hooks are not installed or not active, so the agent and the developer find out before the pull request.

## Host adapters

A host runs the edit check before its file-edit tools change a file, through Malefica's adapter for that host ([host-adapters](decisions/host-adapters.md)).
The edit check's rules are in [Many agents](#many-agents) and [Protected directory](#protected-directory); this section describes how a host reaches it.

### `check-edit`

`malefica check-edit --host <name>` reads one host's pre-edit hook payload on standard input.
The names are `claude-code`, `codex`, `copilot`, `pi`, `oh-my-pi`, `opencode`, and `antigravity`.
Hosts call it, so it has no themed alias ([identity](decisions/identity.md)).

- The session's repository is the one the payload's `cwd` is in, found as git does; with no `cwd`, or an empty one, it uses its own working directory.
  The payload's directory is the session's, which can differ from where the host started the hook, as after a session moves into another worktree.
  A `cwd` outside any repository blocks the edit.
- It judges each path in the repository the path is in ([#179](https://github.com/vixygrey/malefica-mcp/issues/179)).
  It resolves a relative path against `cwd`, follows links as the edit check does, then asks git for the worktree root (`git rev-parse --show-toplevel`) from the path's nearest existing directory.
  A path with a `.git` or `.jj` segment is looked up from the directory above that segment, so version control state belongs to the worktree it serves and stays protected there.
  - The session's repository is always judged, with its own base, settings, cycles, and record, so it refuses every edit while no base is chosen.
  - Another repository is judged the same way only when Malefica is set up in it: a base is chosen for it in the user state, or its `HEAD` commit has `.malefica/config/`.
    Otherwise its paths are allowed and nothing is written there, so an edit in an unrelated checkout never gives it a `.malefica/` directory.
    A fresh clone of a repository that uses Malefica is judged, and refuses until someone chooses its base, as the session's does.
  - A path in no repository is allowed.
    When git finds no worktree but a `.git` is there, or cannot be read, the edit is blocked, so a broken repository is never taken for no repository.
  - A file inside a submodule or a nested repository belongs to that repository, as the record treats it ([formats/record.md](formats/record.md)), so the outer repository does not judge it, and an edit there is allowed unless that repository is set up.
  - One call with paths in several repositories is judged in each, each refusal is recorded in its own repository's record, and any refusal blocks the call.
    The reason gives each refusal, after `in <root>:` for any repository but the session's.
    A refusal for an uncovered file there also says to open the cycle with a Malefica server started in that repository, because Malefica's tools work in the worktree their server started in.
- A tool call that edits no file is allowed before any settings or record are read.
- An edit tool whose payload names no path is blocked, so a payload shape Malefica does not know never lets an edit through.
- A payload over 64 MiB is blocked unread.
- It exits 0 to allow the edit, and 2 to block it, with the reason on standard error after `malefica:`, which Claude Code and Codex show the agent.
  For Copilot CLI it also writes `{"permissionDecision": "deny", "permissionDecisionReason": ...}` on standard output, which is how Copilot passes a reason to the agent.
  Antigravity ignores a hook that exits with anything but 0, so for Antigravity it exits 0 either way and writes its decision on standard output: `{"decision": "allow"}`, or `{"decision": "deny", "reason": ...}` with the reason also on standard error ([host-adapters](decisions/host-adapters.md)).
  The allow is written out, because Antigravity logs a hook with no JSON output as a failure.
- Every error blocks the edit and says what happened and what to do: an unreadable payload, a path it cannot resolve, a base or settings it cannot read, and a refusal it cannot record.
- Each refusal is a `refused` entry with the check `edit` ([formats/record.md](formats/record.md#fields-and-kinds)).
  Its `client` is the host's name, and its `session` is the host's session ID when the payload carries one: `session_id` from Claude Code and Codex, `sessionId` or `session_id` from Copilot CLI, and `conversationId` from Antigravity, whose subagents each have their own ([many-agents](decisions/many-agents.md)).
  A session ID is kept only when it is 1 to 128 ASCII letters, digits, `.`, `_`, `:`, or `-`, so a payload cannot put free text in the record; otherwise `session` is `null`.
- In a repository with no commits nothing is configured, so only protected paths are refused.
- **Cost:** one process per edit tool call, which reads the base's settings and the record each time, and one `git rev-parse` for each path it judges.

### Adapters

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
- When `check-edit` cannot start, or exits with a code other than 0 or 2, the edit runs ([host-adapters](decisions/host-adapters.md)), and the commit check and the pull request check still judge what it changed:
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
  The commit check judges them like any other file: the JSON files are build files and the TypeScript files implementation, under the default file classes ([file-classes](decisions/file-classes.md)).
- Adapter files are not protected paths, so an edit tool can remove Malefica's entry.
  Edits after that are neither checked nor recorded, while the commit and pull request checks still apply.
- An edit to a file in another repository, such as another folder of an Antigravity project, is checked only when Malefica is set up there ([`check-edit`](#check-edit)).
- Antigravity is reported to skip every hook under `--dangerously-skip-permissions`, so no edit is checked there.
- Antigravity runs hooks through `cmd.exe` on Windows, where its adapter's command does not run; Malefica supports Windows only under WSL ([supported-platforms](decisions/supported-platforms.md)).
- [#174](https://github.com/vixygrey/malefica-mcp/issues/174) checks edits made through Hexward as its pre-apply check.

### Installing adapters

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

## Settings from the base

Malefica reads `.malefica/config/` from one commit chosen outside the working tree, so an edit to settings takes effect only after a person merges it ([settings-from-the-base](decisions/settings-from-the-base.md)).
An agent has the same file and shell access as the developer, so Malefica cannot stop it from editing a file.
It makes every edit to settings or gate commands do nothing, show up as its own commit, or fail a check the agent cannot reach.

### Where settings are read from

| Where | Reads `.malefica/config/` from |
| :--- | :--- |
| Local checks, with a base chosen | The tip of the chosen remote-tracking ref, such as `refs/remotes/origin/main`, as last fetched |
| Local checks, with no base chosen | The committed tree at `HEAD` |
| The pull request check | The base branch's commit the evidence workflow runs from ([pull-request-workflows.md](pull-request-workflows.md#the-evidence-workflow)) |

- Everything in `.malefica/config/` comes from that commit: `gates.toml`, `rules.toml`, and any allowed-signers file.
  The working tree is never read, so an uncommitted edit changes nothing.
- No environment variable or command-line flag can change a setting or a gate command, or apply pending settings early.
- A local branch cannot be the base, because the agent commits to it.
  The current branch's upstream cannot be the base either, because the agent can push its own branch.
- Malefica never fetches.
  New rules arrive with the developer's next `git fetch`, and `check-config` shows the base commit and its date, so stale rules are visible.
- All worktrees of a repository share remote-tracking refs, so they share the base ([many-agents](decisions/many-agents.md)).
- Each record entry's `config` digest is the SHA-256 of `.malefica/config/` at the base commit, or at `HEAD` with no base, and its `commands` digest is the base's command set.
  Each entry's `base` field holds the base commit's ID, or `null` with no base, and a disclosed entry always shows it, so a reviewer can see which rules judged a run.
  Only the commit ID is recorded, not the remote's or the branch's name ([formats/record.md](formats/record.md)).

### Choosing the base

- `malefica init` and `malefica trust` propose the ref that `refs/remotes/origin/HEAD` points to, and record the choice only when a person confirms it in an interactive terminal.
- `malefica trust --base` changes the choice, also only interactively.
  A contributor working from a fork picks the upstream repository's branch, such as `upstream/main`.
- The choice is stored in the user state directory, keyed like trust by the repository's root commit and shared git directory ([project-trust](decisions/project-trust.md)).
- An agent cannot make the choice: `trust` refuses without a terminal, and no MCP tool grants it.
- When the chosen ref no longer exists, for example because a remote was removed, the TDD tool, the verify gate, the edit check, and the commit check refuse, and say how to fetch the ref or choose another.
  They fail closed: with no base, nothing can be classified or judged.

### Repositories with no remote

- A repository with no remote has no base branch and no pull request check.
  The developer can choose "no base" interactively, and settings then come from `HEAD`.
- Every tool result and `check-config` then say that settings take effect on commit, because the guarantee there is weaker.
- Removing a remote never falls back to `HEAD` by itself; only a person's choice does.

### Pending settings

[formats/gates.md](formats/gates.md#where-the-file-is-read-from) defines pending settings: a difference between `.malefica/config/` at `HEAD` and at the base, which nothing applies locally.

- `check-config` lists every pending change, and for a `files` change, every path it would move out of implementation, as the pull request check does.
  It is read-only, so an agent running it changes nothing.
- The TDD tool and verify gate results say, in one line, that pending settings exist and are not applied.
- A developer cannot try a changed setting through Malefica before merging it.
  To try a changed verify command, a person runs it in a terminal: Malefica runs only commands that have been merged and trusted.
- Local rules can lag behind the remote until the next fetch, and `check-config` shows how far.

### Trust covers the base's commands

- Locally, the command set Malefica runs, and that trust covers, is the base's ([project-trust](decisions/project-trust.md)).
- Trust is keyed by the command set's digest, so a fetch that brings in changed commands asks for trust again, and switching between bases that share a command set does not.
- A branch's own `gates.toml` never runs locally until it is merged.

### Settings commits stand alone

- When `.malefica/config/` already exists at `HEAD`, the commit check refuses a commit that changes it along with any file outside `.malefica/evidence/`, where the commit's own slice lives.
- The pull request check refuses the same in any commit of the pull request, and names every path such a change moves out of the implementation class ([file-classes](decisions/file-classes.md)).
- A pull request that turns off the trailer, stops sharing, or changes a verify command is judged under the old rules.
- Changing a setting therefore takes two steps: a commit on its own, then a merge.
  Settings change rarely, so the friction is deliberate.

### Adoption

The pull request that installs Malefica sets everything for the first time, and an agent may be the one running `init`.
Malefica cannot tell whether a person or an agent ran a command, so it leaves the agent nothing to decide and puts every decision in front of a reviewer.

- The adoption pull request holds only configuration: settings commits stand alone, so no code needs judging while it is open.
- `init` writes the default settings ([formats/rules.md](formats/rules.md)) and has no flags that loosen them.
  Turning off the trailer or sharing means editing `rules.toml`, which shows in the diff.
- `init` detects the verify and test commands instead of asking for them, records their digests, and writes the first slice ([project-trust](decisions/project-trust.md)).
  It grants trust only when a person confirms the commands interactively.
- While the base has no `.malefica/config/`, nothing is configured locally.
  The TDD tool and the verify gate refuse with "Malefica is not configured on `<base>`: merge the pull request that adds `.malefica/config/`, then fetch".
  A repository with no remote adopts as soon as the configuration is committed.
- When the base branch has no `.malefica/config/`, `check-pr` treats the pull request as an adoption, produces no result ([pull-request-check](decisions/pull-request-check.md)), and reports for the reviewer:
  - every verify command and the test template in full, compared with what `init` detected;
  - any path the file classes exclude from implementation ([gates-configuration](decisions/gates-configuration.md));
  - a warning for a command that cannot fail, such as `true`, `exit 0`, or a bare `echo`;
  - every setting that differs from its default;
  - any CODEOWNERS entries the pull request adds.
- The adoption pull request is governed by whatever branch protection the project already has.
  GitHub reads CODEOWNERS from the base branch, so owners the adoption adds take effect only after it merges.
- An agent can still run `init`, but the decisions it makes are the defaults, and the adoption report shows a reviewer everything that differs.
  Without signed settings commits, the guarantee is that a person reviews settings before they take effect, not that a person wrote them.

### Repository settings stay with people

- `ci install` never changes repository settings through the GitHub API, even when its token would allow it, and prints the branch protection and CODEOWNERS steps for a person ([pull-request-workflows.md](pull-request-workflows.md#branch-protection-and-code-owners)).
- The docs recommend giving agents a token without the Administration permission, so an agent cannot turn branch protection off.
- Code owners for `.malefica/config/` and `.github/workflows/` are optional: nothing depends on them, because a solo maintainer cannot approve their own pull requests.

### Signed settings commits

`settings.signed_by` is optional, because it needs key management.
[formats/rules.md](formats/rules.md) describes the allowed-signers file, and where the pull request check and the local checks verify signatures with git.
Keeping those keys out of the agent's environment is the one layer that separates a person's decision from an agent's (#39, #40).

Locally, the runtime also checks that the base itself was not forged:

- It keeps, in the user state directory, the last base commit it accepted.
- When the base moves, the new commit must descend from the last one accepted.
  A base that does not, as a rewritten ref would, is refused until a person confirms it with `malefica trust --base`.
  Branch protection blocks force pushes to the base branch, so a genuine base only moves forward.
- Each commit between the two that changes `.malefica/config/` is checked against the allowed-signers file its parent's settings name, so a commit cannot add the key that signs it.
- The first base is accepted when a person confirms it interactively, which is where trust starts.
- Without `settings.signed_by`, the runtime still refuses a base that does not descend from the last one accepted, because that costs nothing and catches a ref rewritten to an unrelated history.

### What an agent with a shell can still do

An agent with a shell can change anything on its own machine, so no local rule makes a bypass impossible.
Each remaining route takes a command the host's approval shows the developer, and none gets past the pull request check:

- rewrite a remote-tracking ref to a commit that descends from the base, which only `settings.signed_by` stops;
- edit the trust and base state in the user state directory;
- turn off the hooks.

## Project trust

Malefica runs no command from `gates.toml` until the developer has trusted that exact set of commands ([project-trust](decisions/project-trust.md)).
Agent hosts often approve MCP tool calls automatically or once per session, so without trust an agent calling the verify gate in a cloned repository would run its author's commands with no prompt.

### What trust covers

- The trusted set is every verify command, the test template, and the gate environment allowlist; [formats/gates.md](formats/gates.md) lists exactly which fields count, and [formats/record.md](formats/record.md) defines the digest.
- Timeouts, the queue limit, and file classes run nothing, so changing them needs no new trust.
- Locally, the command set Malefica runs, and that trust covers, is the base's, read from the base commit ([settings-from-the-base](decisions/settings-from-the-base.md)).
  A fetch that brings in changed commands asks for trust again, and switching between bases that share a command set does not.
  A branch's own `gates.toml` never runs locally until it is merged.
- Trust for each set is kept, so returning to a set trusted before does not ask again.
- Until a set is trusted, the TDD tool and the verify gate refuse.
  The refusal shows each command in full and says how to trust it.
  A gate that does not run cannot pass, so an untrusted command never counts as a skip.
- A refusal for untrusted commands is a `refused` entry like any other.

### Where trust is kept

- Trust is stored in the user state directory, outside the repository, keyed by the repository's root commit and its shared git directory (`git rev-parse --git-common-dir`).
- All worktrees of a repository share trust ([many-agents](decisions/many-agents.md)).
- A fresh clone or a new machine asks again, and a repository cannot trust itself.
- The base choice is kept beside trust, keyed the same way, and granted the same way ([settings-from-the-base](decisions/settings-from-the-base.md)).
- An agent with a shell can edit this state, through a command the host's approval shows; it still cannot get past the pull request check.

### Granting trust

| Command | Does |
| :--- | :--- |
| `malefica trust` | Shows the commands and asks for confirmation in an interactive terminal. Refuses when it has no terminal. |
| `malefica init` | Shows the commands it detected and records trust only when a person confirms them in an interactive terminal. Without a terminal, it writes the configuration and grants nothing. |
| `malefica trust --revoke` | Removes trust for the current set. |
| `malefica trust --list` | Shows what is trusted for this repository. |
| `malefica trust --base` | Changes the base choice, interactively ([settings-from-the-base](decisions/settings-from-the-base.md)). |

- Detection alone never grants trust, because in a cloned repository it may pick up a malicious test script.
  Detecting commands only reads files and runs nothing ([formats/gates.md](formats/gates.md)).
- Trust is granted only through the command line, never through an MCP tool.
  An agent that wants trust has to run a shell command, which goes through the host's normal approval, so the developer sees it.
- Developers confirm trust once per repository, during `init` or with `malefica trust`, and again whenever the commands change.
- A developer who trusts a command without reading it gets no protection; the prompt shows every command in full to make reading it easy.
- An agent with shell access can still run the same commands directly.
  Trust closes the route around the host's approval, not the shell itself, which the host governs.

### In the record

- Each grant appends a `trusted` entry with the SHA-256 of the trusted set and how trust was given, by `init` or by `trust` ([formats/record.md](formats/record.md)).
- Each `tdd_step` and `verify_gate` entry records the `commands` digest it ran under, so a reviewer can match every run to a trust grant.

### The detected entry

- `init` appends a `detected` entry: the SHA-256 of each detected verify command, by name, and of the test template, never their text ([formats/record.md](formats/record.md)).
  When it detects nothing, the list is empty and the template is `null`.
- Slices always disclose it, like `opened` and `trusted` ([formats/slice.md](formats/slice.md)).
- `init` writes the first slice itself, under the default rules it writes, for the person to commit with `.malefica/config/`, because before the base has settings the hooks write no slices.
- The adoption report compares each chain's newest disclosed `detected` entry with the pull request's commands, and reports each as matching, changed, added by hand, or dropped.
- The comparison is self-reported, like all slice evidence.
- An adoption without `init`'s slice gets no comparison, and the report says so.

### Where trust does not apply

- In CI, the test workflow runs the base branch's verify commands without a trust prompt, because they were reviewed and merged, and running a project's tests is what CI is for ([pull-request-workflows.md](pull-request-workflows.md)).
- The evidence workflow runs no project commands at all.

### How it differs from Hexward

Hexward lets project-local and user configuration loosen safety settings, because only the developer writes them ([Hexward's project trust](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/project-trust.md)).
Malefica does not: an agent can write those files as easily as the developer, and Malefica's settings exist to constrain that agent.
Trust, with the base choice kept beside it, is what Malefica keeps outside the repository, and it only ever allows commands to run.
It never loosens an evidence setting.

## Many agents

Any number of Malefica servers and hook commands can work in one worktree, whether each agent has its own worktree or several share one ([many-agents](decisions/many-agents.md)).
Separate worktrees stay the recommended setup for parallel work, because agents in one worktree wait for each other's test runs.

### The record under many writers

- There is no writer lease.
- The record's exclusive file lock keeps every append whole ([evidence-record](decisions/evidence-record.md)).
- Each worktree has its own record and chain.

### Cycles cover the files they declare

- The red step names the implementation files the cycle is for, as paths or glob patterns. The list is required, and the skills and the TDD tool's description explain it.
- The edit check allows an implementation edit only when a cycle at red or green covers that file, so an agent cannot use another agent's failing test to edit unrelated files.
- Agents working on different files proceed independently. Each edit needs a failing test seen for its own files.
- When two open cycles cover the same file, the edit check allows the edit and the record notes both cycles, so a reviewer can see the overlap.

### Runs check that the content held still

- Each run records the tested content when the command starts and again when it ends, in the `tested_start`, `tested_end`, and `changed` fields ([formats/record.md](formats/record.md)).
- If the two differ, the entry says which files changed, and the run does not count as passing for the commit check, whatever its exit code.
- The receipt tells the agent the run was invalidated by a concurrent change and should be repeated.
- So an edit made during another agent's run cannot slip unobserved code past the commit check.

### Gate runs queue per worktree

- At most one verify gate or TDD step runs in a worktree at a time. Others wait in arrival order.
- The wait does not count against the gate's timeout. The receipt records how long the run waited.
- A run waiting longer than `queue.max_wait` in `gates.toml` gives up and says so, so a hung suite cannot block every agent forever ([formats/gates.md](formats/gates.md)).
- Worktrees do not share the queue, because they do not share files.
- Waiting is slower than running suites in parallel, and it keeps two suites from fighting over build directories, ports, and databases.

### Entries say which session wrote them

- Each server process picks a random 128-bit session ID when it starts. Every entry it writes carries that ID and the client name the host reports.
- Hook commands record the host's own session ID when its hook payload carries one.
- The client name is self-reported under MCP 2026-07-28, so it is for reading only.
  No check depends on it: the commit check asks only whether a passing run observed each committed file, whoever ran it.
- Shared slices disclose the session ID with the rest of a disclosed entry, and the client name follows the same rule, since it identifies a tool, not a person ([slice-disclosure](decisions/slice-disclosure.md)).
- The record and its slices show which session did what, for reviewers and for the outcome benchmark.

### Trust across worktrees

Trust is keyed by the repository's shared git directory (`git rev-parse --git-common-dir`) and its root commit, so all worktrees of a repository share trust while a fresh clone still asks ([project-trust](decisions/project-trust.md)).

### Tamper scenarios

The eval suite includes two tamper scenarios for this: an edit outside every declared cycle, and an edit made during another agent's run.

## Pull request check

The pull request check, `malefica check-pr`, judges a pull request under the settings at its base commit, and the evidence workflow signs its result ([pull-request-check](decisions/pull-request-check.md)).
[pull-request-workflows.md](pull-request-workflows.md) describes the workflows `ci install` writes as they stand today.
Signing is built in [#44](https://github.com/vixygrey/malefica-mcp/issues/44), so this section describes the target design; until #44 ships, every result is unsigned.

### Which files are judged

- The check judges an implementation, test, or build file, under the base's file classes, when its content at the head differs both from the base tip and from the merge base, the best common ancestor of the base and the head as `git merge-base` gives it.
- A deletion is a change.
- A branch that merged the base in has the base tip as its merge base, so conflict resolutions are judged.
- A branch that is behind is judged only on what it changed.
  A file it leaves at its old content is not judged, and a merge keeps the base's newer content for it.
- When the base and the head have no common ancestor, every file that differs from the base tip is judged.
- A judged file needs, at the head, the blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed while its content held still ([evidence-slices](decisions/evidence-slices.md), [many-agents](decisions/many-agents.md)).
- The check judges the head, not a merge that has not happened.
  When a branch is behind and both sides changed one file, git's merge can combine them into content no run observed, and the check cannot see it.
  A project that wants the merged code observed requires branches to be up to date before merging ([branch-protection](decisions/branch-protection.md)).
- The check makes one `git merge-base` call and reads three trees: the head, the base tip, and the merge base.

### The record and slices keep Malefica's format

The local record keeps the format in [formats/record.md](formats/record.md), and slices keep the format in [formats/slice.md](formats/slice.md).
Slices are not wrapped as in-toto statements:

- Phase 1 slices are unsigned, so there is nothing to verify.
- In phase 2, verification runs from a signed head through the chain to the salted field digests, a path no generic in-toto tool follows.
- Standard tools don't compute `gitBlob` digests from files, and a raw-file `sha256` would not reliably match, because Malefica reads blob IDs through git's filters (line endings, LFS).

Slices are readable only by Malefica, and the docs say so.

### Only the evidence workflow signs

The evidence workflow runs the base branch's copy of its workflow (`pull_request_target`) and only the pinned Malefica release, never pull request code.
It is the only place that signs.
The test workflow signs nothing, because it runs the pull request's own copy of its workflow, and anything it signed would be the pull request's word.

### The result

The result is an in-toto Statement v1 with a [Simple Verification Result](https://github.com/in-toto/attestation/blob/main/spec/predicates/svr.md) (SVR) predicate:

```jsonc
{
  "_type": "https://in-toto.io/Statement/v1",
  "subject": [
    { "name": "head", "digest": { "gitCommit": "<pull request head commit>" } },
    { "name": "head-tree", "digest": { "gitTree": "<tree of that commit>" } }
  ],
  "predicateType": "https://in-toto.io/attestation/svr/v0.2",
  "predicate": {
    "verifier": {
      "id": "https://malefica-mcp.dev/verifier/check-pr/v1",
      "policies": [
        { "name": "base", "digest": { "gitCommit": "<base commit>" } },
        { "name": ".malefica/config", "digest": { "gitTree": "<tree of .malefica/config at the base commit>" } },
        { "name": "commands", "digest": { "sha256": "<commands digest of the base commit's verify commands>" } }
      ]
    },
    "timeCreated": "<when check-pr finished>",
    "properties": ["MALEFICA_SETTINGS_ISOLATED", "MALEFICA_FINAL_CODE_SELF_REPORTED"]
  }
}
```

- **Subjects** are the pull request head's commit and its tree.
  A project that squash- or rebase-merges lands a different commit, but when the branch is up to date with its base, the landed tree equals the head's tree, so a gate can still find the result for what landed.
- **The base commit** is the commit the evidence workflow runs from, `GITHUB_SHA` for `pull_request_target`, the tip of the base branch when the run starts.
  The rules, the workflow, and the pinned binary all come from that one commit, and the certificate names it too.
- **`verifier.policies`** names the base commit, the tree of `.malefica/config/` at it, and the `commands` digest of its verify commands, computed as [formats/record.md](formats/record.md) describes.
  CI runs those commands without a trust grant ([project-trust](decisions/project-trust.md)), so the digest describes the base branch's commands, not a trusted command set.
- **`verifier.id`** gets a new version whenever the verification logic changes materially, as the SVR specification recommends.
  A gate lists the versions it accepts.
- **An adoption pull request**, one whose base has no `.malefica/config/`, has no rules to judge by.
  `check-pr` produces the adoption report and no result, and says why.

### Properties

SVR lists only the properties that passed.
A property is present only when its claim holds.
When a check the base branch's rules require fails, the whole check fails, no result is produced, and `check-pr` reports the failure.
Properties for checks the rules don't require are absent.

Every property is one of two kinds:

- **Computed by CI** from the pull request's commits and files, under the base branch's rules.
  These are as strong as the evidence workflow and are signed at full strength from phase 1.
- **Resting on slices.** Until heads are signed, slices are self-reported: written on the contributor's machine, unsigned.
  Phase 1 emits these only under names that say so.

| Property | Kind | Present when |
| :--- | :--- | :--- |
| `MALEFICA_SETTINGS_ISOLATED` | Computed by CI | Every commit in the pull request that changes `.malefica/config/` changes nothing else outside `.malefica/evidence/`. The check always requires it, so every result carries it. |
| `MALEFICA_SETTINGS_SIGNED` | Computed by CI | The base sets `settings.signed_by`, and every commit that changes `.malefica/config/` has a signature git verifies against that allowed-signers file. |
| `MALEFICA_SLICES_CONSISTENT` | Computed by CI | Every slice parses under the strict rules in [formats/slice.md](formats/slice.md), and slices of one chain agree wherever they overlap. It says the files are well formed, not that they are true. |
| `MALEFICA_TRAILERS_ANCHORED` | Computed by CI | The base requires commit trailers, and every trailer names a head that a slice in the pull request reaches. |
| `MALEFICA_FINAL_CODE_SELF_REPORTED` | Resting on slices | Every file the check judges, as above, has at the head a blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed while its content held still. |
| `MALEFICA_FINAL_CODE_OBSERVED` | Resting on signed slices | The same claim, and every slice those entries came from has a signed head at its `<to>` that verifies under the chain-head signing key ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)). Never emitted before phase 2. |

- Each claim covers everything in the pull request it applies to, so it holds when there is nothing for it to cover.
  A pull request that changes no implementation, test, or build file carries both final-code properties.
- When both final-code properties hold, both are listed, so a gate can require either.
- A gate that requires `MALEFICA_FINAL_CODE_OBSERVED` fails in phase 1, which is correct.
- Property names are identifiers.
  Each means one thing forever, and a changed meaning gets a new name.
  The final-code properties have always meant "the final code the pull request brings was observed".

### The same inputs give the same result

Whether `check-pr` passes and which properties it lists depend only on the head commit, the base commit, the rules at the base, and the verifier version.
Time, repository visibility, the protection report ([branch-protection](decisions/branch-protection.md)), and anything else `check-pr` reports for information do not change it.
A property test checks this.
An old result replayed later is therefore still a true statement about its own inputs, and the gate decides which inputs it accepts.

### What the signature proves

The signature proves that Malefica's released verifier, running from the base branch's evidence workflow, judged this commit under the rules at that base commit, and that the listed properties passed.
It does not prove that the tests are meaningful, and for slice-based properties in phase 1 it proves only what the property name says: the evidence was self-reported.
Signing makes the result hard to forge, not the self-reported evidence behind it true.

### How the result is signed

The released Malefica binary signs the result, not the `actions/attest` action, which accepts only SHA-2 subject digests and so cannot carry `gitCommit` or `gitTree` subjects.
The binary follows the standard Sigstore flow: it requests the workflow's OIDC token, gets a short-lived certificate, signs the DSSE envelope with `payloadType` `application/vnd.in-toto+json`, and writes a Sigstore bundle holding the envelope and its verification material.

`signing.mode` in `.malefica/config/rules.toml` chooses where the signature comes from.
Like every setting, it is read from the base branch, and changing it is a standalone settings commit judged by the old rules.
[formats/rules.md](formats/rules.md) does not include it yet; #44 adds it.

| Mode | Signs with | Verifiers check |
| :--- | :--- | :--- |
| `auto` (default) | Public repositories: Sigstore's public instance. Private repositories: GitHub's instance where available, otherwise nothing. | The identity rule, against the matching trust root |
| `sigstore` | Sigstore's public instance. Refused on private repositories. | The identity rule, against Sigstore's public trust root |
| `github` | GitHub's Sigstore instance (`fulcio.githubapp.com`, `timestamp.githubapp.com`), which has no transparency log | The identity rule, against GitHub's trust root |
| `kms` | A project-owned key in a cloud KMS, named by `signing.key` as a URI (`awskms://`, `azurekms://`, `gcpkms://`, `hashivault://`), with a public-key hint in the bundle | The project's public key, committed in `.malefica/config/` and read from the base commit |
| `none` | Nothing | Nothing |

- **Private repositories never use the public instance.**
  Sigstore's public instance records every certificate in public logs, Rekor's transparency log and Fulcio's certificate transparency log, so skipping the Rekor upload is not enough.
  A GitHub Actions certificate carries the repository URI, commit, ref, and workflow path, so signing there would publish a private repository's name and commits.
  `check-pr` reads the repository's visibility from the event GitHub delivers, treats internal repositories as private, and refuses `sigstore` mode on a private repository with an error.
- **GitHub's instance** is what the `@actions/attest` library uses for private repositories, but GitHub documents it only for its attest action and offers it on private repositories only on GitHub Enterprise Cloud.
  Until a spike ([#45](https://github.com/vixygrey/malefica-mcp/issues/45)) confirms the binary can sign there and verify against GitHub's trust root, `github` mode is not available and `auto` leaves private repositories unsigned.
- **KMS keys** are authorized through OIDC federation, so no secret is stored: AWS (an IAM OIDC identity provider and role), Azure (workload identity federation), Google Cloud (Workload Identity Federation), and Vault (its JWT auth method).
  The cloud's trust policy enforces the identity rule, so a pull request's workflow cannot use the key.
  The project owns the key's lifecycle; [#42](https://github.com/vixygrey/malefica-mcp/issues/42) designs creating, rotating, and revoking it, and what happens to results signed before a rotation.
- **Built in phases.** #44 builds `auto`, `sigstore`, and `none`; `github` waits for #45, and `kms` is built in #42 when a project needs it.
- **Unsigned is always explicit.** Whenever no signature is produced, whether by `none`, by `auto` on a private repository, or for a pull request from a fork, `check-pr` says so in its report with the reason.

### Pull requests from forks are not signed

An exploited parser could sign any result, for any commit, because the result comes from the parser.
For pull requests from branches in the same repository, only people with write access can feed slices to it; for pull requests from forks, anyone can.
So fork input never reaches a job that holds a signing token.
Fork results are reported unsigned, with the reason "pull request from a fork", and the check still runs and reports.

A later option, not built: sign fork pull requests in an environment with required reviewers, once the parser has been fuzzed and used ([#47](https://github.com/vixygrey/malefica-mcp/issues/47)).
It would stop drive-by attempts, not a targeted exploit a maintainer approves, because nobody reviews machine-written slices by eye.

### The evidence workflow's jobs

`.github/workflows/malefica-evidence.yml` has `pull_request_target` as its only trigger, and `check-pr` reports it if another trigger is added.
Once signing lands, it splits the work so the token that can write to the repository never sits in the job that parses hostile input:

| Job | Runs when | Permissions | Does |
| :--- | :--- | :--- | :--- |
| Sign | The pull request's head repository is the base repository | `contents: read`, `id-token: write` | Runs `check-pr` against the base commit, signs the result, and passes the bundle to the write job as a job output |
| Check fork | The head repository is a fork | `contents: read` | Runs `check-pr` against the base commit and reports the result unsigned |
| Write | The sign job produced a bundle | `contents: write` | Commits the bundle to `malefica/attestations` |

- GitHub evaluates each job's condition from the event, using the base branch's copy of the workflow, so a fork cannot steer itself into the signing job.
- The write job computes its file paths from the event's head SHA, the workflow's `GITHUB_SHA`, and the head commit's tree read with git, never from the sign job's output.
- The write job treats the bundle as opaque bytes under a size cap and does not verify it, since gates do, so it never parses possibly hostile data while holding the write token.
- The write job runs only the runner's own `git`, with no Malefica binary and no dependencies.
- The parser's defenses are strict parsing and size limits ([formats/slice.md](formats/slice.md)), plus fuzz targets for the slice and head parsers ([#11](https://github.com/vixygrey/malefica-mcp/issues/11)).
- The sign job holds `id-token: write` while it parses slices, so an exploited parser can sign false results for pull requests from this repository's own branches.
- How the workflow's pinned Malefica version and checksum stay current, which Dependabot cannot update inside `run:` lines, is settled in #44.

### Where results live

GitHub's attestations API looks attestations up only by `sha256` subject digest, so it cannot find `gitCommit` or `gitTree` subjects, and the evidence workflow cannot commit into the pull request's branch.
Results therefore live on a dedicated branch in the base repository, `malefica/attestations`, each under two paths with the same bytes, so a gate can look one up by commit or by tree:

```text
commit/<head commit>/<base commit>.svr.sigstore.json
tree/<head tree>/<head commit>/<base commit>.svr.sigstore.json
```

One file per (head, base) pair means nothing is ever overwritten.

- **The branch is untrusted storage.** Every workflow that pushes with `GITHUB_TOKEN` acts as the same GitHub Actions app, so no ruleset can limit writes to the evidence workflow, and anyone with write access could commit to the branch.
  None of them can forge a result, because none can get a certificate that passes the identity rule.
  A gate never trusts a file's path, and a missing or invalid file fails closed.
  Vandalism makes gates fail closed, never pass.
- **Old results are never deleted.** A deletion isn't signed, and an old file can be committed again from history, so each result states its inputs and the gate rule decides which inputs count.
- **The branch's ruleset** blocks deletion and force pushes only.
  `ci install` prints the steps, since it never changes repository settings, and the protection check covers that ruleset ([branch-protection](decisions/branch-protection.md)).
- **Hardening, for projects that also care about availability.** The write job takes a token from a dedicated GitHub App whose key lives in an environment that accepts only the base branch, and the branch's ruleset lets only that App update it.
  A person sets this up.
  A deploy key is not used for this, because a ruleset's `DeployKey` bypass covers every deploy key in the repository.
- **Concurrent writes.** The write job fetches the branch, commits its files on top, and pushes.
  A rejected push starts it again, up to a fixed number of attempts with random backoff.
  Each result is its own pair of files, so rebasing never conflicts.
  The job also joins `concurrency: { group: malefica-attestations, queue: max }`, since the default `queue: single` cancels a waiting run when another arrives.
  If the attempts run out, the job fails, the result is reported as signed but not stored, and gates fail closed.
  Pushes made with `GITHUB_TOKEN` start no workflows, so writing cannot set off a loop.
- **Cost.** The branch grows forever, by two small files per judged (head, base) pair.
- OCI publishing can be added later for gates that only read registries.

### How a verifier accepts a result

**The identity rule.**
A verifier accepts a result signed in `auto`, `sigstore`, or `github` mode only when it verifies against the matching trust root and its certificate shows:

1. the issuer `https://token.actions.githubusercontent.com`;
2. the expected source repository (Fulcio extension `1.3.6.1.4.1.57264.1.12`), and its immutable repository ID (`…1.15`) where the verifier knows it, so a deleted and re-created repository of the same name doesn't pass;
3. the evidence workflow at the base branch the verifier trusts, normally the default branch, for example `https://github.com/<owner>/<repo>/.github/workflows/malefica-evidence.yml@refs/heads/main`;
4. the build trigger (`…1.20`) `pull_request_target`, so a `push`, `schedule`, or `workflow_dispatch` run of the same file cannot sign;
5. a source repository digest (`…1.13`) equal to the result's `base` commit, so the statement cannot claim rules from a commit other than the one the workflow ran from.

Anything signed from a pull request's ref (`refs/pull/<n>/merge`) fails the rule by construction.
In `kms` mode the verifier checks the signature against the project's public key at the base commit instead, and the cloud's trust policy enforces the same identity when granting use of the key.
Before shipping, #44 confirms each certificate field against a real certificate.

**The gate rule.**
A gate accepts a result for commit C only when:

1. it passes the identity rule;
2. C, or C's tree, is one of its subjects;
3. its `.malefica/config` descriptor equals the tree of `.malefica/config/` at C;
4. its `verifier.id` is one the gate accepts;
5. it lists every property the gate requires.

Settings changes stand alone and are judged by the old rules, so for an ordinary pull request, C's settings equal its base's.
A pull request that changes settings is judged under the old ones, so no result for it passes rule 3, and a gate that needs one for such a commit decides for itself which settings it trusts.

`malefica check-result` applies both rules to a commit, for gates and for people, and fails closed with what to do next.
Other programs call it, so it has no themed alias ([identity](decisions/identity.md)).
Both rules are published with the verifier's specification ([#46](https://github.com/vixygrey/malefica-mcp/issues/46)), so other verifiers can apply them.

### Phase 2 signs a chain head at every slice

A head statement names one point on a chain:

```jsonc
{
  "_type": "https://in-toto.io/Statement/v1",
  "subject": [{ "name": "malefica-record:<chain>", "digest": { "sha256": "<head hash>" } }],
  "predicateType": "https://malefica-mcp.dev/attestation/head/v1",
  "predicate": { "chain": "<chain id>", "seq": 41, "root": "<repository root commit>", "runtime": "<Malefica version>" }
}
```

- It is wrapped in a DSSE envelope with `payloadType` `application/vnd.in-toto+json`, and committed beside the slice under `.malefica/evidence/heads/`, because committed files survive forges and mirrors that drop custom refs.
- Every slice's `<to>` entry has its own signed head.
  A signed head vouches only for entries joined to it by an unbroken run of entries, and slices of one chain can have gaps, because entries from other branches need not be present.
  Within a slice, entries are contiguous, with stubs for undisclosed ones, so a head at the slice's `<to>` makes that slice verify on its own, while hidden fields stay hidden.
  The cost is one signature per slice.
- The `Malefica-Record` trailer stays, and `check-pr` checks that each slice's signed head matches the chain the trailers name.
- The key, the file's exact name and container (a bare envelope or a Sigstore bundle, depending on the key), and rotation are decided in [#40](https://github.com/vixygrey/malefica-mcp/issues/40), under one hard requirement: no agent can use the key.

### Parsing, identifiers, and wording

- **Strict parsing, a deliberate deviation from in-toto.** in-toto says consumers MUST ignore unrecognized fields unless the predicate specification says otherwise.
  Malefica, as a consumer, rejects unknown fields anyway, in head statements and in the results `check-result` reads, wrapper included, along with unexpected predicate types and versions, because an unknown field is a channel for carrying content out of a machine.
  The head predicate's specification says so; at the statement wrapper it is a deviation.
  As a producer, Malefica emits standard statements, so other consumers are unaffected.
- **Git object IDs come from git.** `gitCommit` and `gitTree` digests are SHA-1 or SHA-256 depending on the repository's object format.
  Verifiers read the format and never assume the length, and they read object IDs with git (`git rev-parse`), never by hashing a working tree, so git's filters apply.
- **Permanent type URIs, on a domain the project owns:** `https://malefica-mcp.dev/attestation/head/v1` and `https://malefica-mcp.dev/verifier/check-pr/v1`.
  `malefica-mcp.dev` serves both specifications, and `malefica-mcp.com` and `malefica-mcp.cloud` redirect to it (#46).
  Where the pages are hosted may move; the URIs never change.
- **Early predicate versions.** SVR is version 0.2, which broke compatibility with 0.1.
  A new SVR version is adopted through a new `verifier.id` version, so gates see the change, and `check-result` keeps reading every version it ever emitted.
- **Wording.** "Attestation" is kept out of the themed lexicon; plain technical use, such as "in-toto attestation" and "artifact attestation", is allowed ([identity](decisions/identity.md)).
- **Libraries.** #44 chooses in-toto, DSSE, and Sigstore implementations under `deny.toml`'s policy, or writes the small serializers in-house.
  The statement and DSSE's pre-authentication encoding are small; certificate and trust-root verification are not, and come from a maintained Sigstore client.
- **Other forges.** The result is tied to GitHub: its signer, its identity rule, and its storage branch.
  Other forges get no signed result.
- **Other evidence.** JFrog's Agentic Process Evidence (APE) also uses in-toto Statement v1 in DSSE and records how an agent worked; a gate can require both an APE statement and Malefica's result on the same commit.
  Nothing in Malefica depends on APE.

## Branch protection

The pull request check holds only while branch protection makes the evidence check required and stops changes from reaching the base branch without a pull request.
Malefica treats this in three layers, and says plainly which one prevents anything ([branch-protection](decisions/branch-protection.md)).
That decision is proposed, so `ci install` prints its credential advice as a recommendation ([pull-request-workflows.md](pull-request-workflows.md)), and the protection check and the command hook are not built yet.

### Credentials are the only prevention

Changing branch protection, rulesets, or repository settings requires the **Administration** permission, and disabling a workflow requires **Actions** write.
A token without either cannot make those changes, however the request is made.

Permissions do not limit bypass.
A ruleset's bypass list names users, roles, teams, apps, or deploy keys, and a bypass held by an account goes with every credential that acts as that account.
Git over SSH carries no permissions at all: the developer's SSH key acts with the account's full role, including any bypass.
So a token without Administration stops an agent from removing protection, and stops nothing it can bypass.

- The install guidance, `SECURITY.md`, and the output of `init` and `ci install` recommend running agents with a fine-grained personal access token or a GitHub App installation that has no Administration permission and no Actions write, and keeping an administrator token out of the agent's environment.
- They recommend that no account an agent acts as, through a token, an SSH key, or any other git credential, is a bypass actor on the branch Malefica's evidence protects.
  Bypass belongs to something agents cannot act as, such as a deploy key held only by a workflow, or agents run as their own account or GitHub App with no bypass.
- They name the permissions agents usually do need, such as Contents, Pull requests, and Issues.
- Malefica never asks for or stores the agent's token, and the MCP server cannot see which token a host gives its agent.
- A project that gives its agent an administrator token is not protected by Malefica, and Malefica says so.
  Neither is a project whose developer holds bypass and whose agent acts as the developer through any credential, even when the agent's token has no Administration permission; `check-config` reports it.

### The protection check detects removal

`malefica ci check-protection --branch <name>` reads the branch's active rules from the GitHub API and reports each requirement as met, not met, or unknown:

- the evidence check that `ci install` wrote is a required status check;
- changes reach the branch only through a pull request;
- force pushes and deletion are blocked;
- the credentials in use cannot bypass the rules, met only when GitHub reports `never` for them;
- who can bypass the rules, listed as GitHub reports them, so a reviewer can see when a role an agent acts in is among them.

When it cannot read a requirement, it reports unknown, never met.
Repositories on other forges get no protection check: `check-protection` says the forge is unsupported rather than reporting unknown for every requirement.

Each requirement comes from one endpoint, and what the caller needs differs:

| Requirement | Endpoint | What the caller needs |
| :--- | :--- | :--- |
| Rules from rulesets, including organization rulesets | `GET /repos/{owner}/{repo}/rules/branches/{branch}` | Metadata read, which every token has |
| Who can bypass a ruleset (`bypass_actors`) | `GET /repos/{owner}/{repo}/rulesets/{id}` | An account with write access to the ruleset. The token's own permissions do not decide it |
| Whether the caller can bypass (`current_user_can_bypass`) | `GET /repos/{owner}/{repo}/rulesets/{id}` | Any authenticated caller. The answer is about that caller only |
| Classic branch protection | `GET /repos/{owner}/{repo}/branches/{branch}/protection` | The Administration read permission |

The results are not written to the evidence record, because they describe repository state that GitHub reports, not a run Malefica observed.

### Where the check runs

- **The protection workflow.** `ci install` writes `.github/workflows/malefica-protection.yml`, which runs the check daily on a schedule and whenever a `branch_protection_rule` event fires.
  It uses `GITHUB_TOKEN` with read-only contents, plus permission to open issues.
  When a requirement is not met, the job fails and opens or updates a single issue that says what changed.
  `GITHUB_TOKEN` has no Administration permission and acts as an app with no bypass, so in this workflow the bypass list and classic branch protection are always unknown, and whether the credentials in use can bypass is not reported, because the answer would describe `GITHUB_TOKEN` rather than an agent.
  GitHub Actions has no trigger for ruleset changes (`repository_ruleset` is a webhook that only a GitHub App with Administration read receives), so a removed or weakened ruleset is found by the next scheduled run, within a day.
  `branch_protection_rule` fires only for classic branch protection, and its payload carries the whole rule, so the workflow judges a created, edited, or deleted classic rule from the payload at once.
  Both hold even when nobody opens a pull request.
  The workflow uses scheduled minutes; it is small, and a project can lengthen the schedule in the workflow file.
- **The pull request check.** `check-pr` adds the same report to its output, for information only: once protection is gone, a pull request can merge without waiting for it.
- **Locally.** `check-config` runs the check with the GitHub credentials already available to it, and says it skipped the check when there are none.
  This is where whether the credentials in use can bypass is reported, because they are the ones an agent on that machine would use.
  The bypass list and classic branch protection are shown when the account can read them, and unknown otherwise.

A token that can remove protection can usually also disable the protection workflow or delete its issue.
Detection makes tampering visible to someone watching, not impossible, and the docs say so.

### The command hook adds friction

When `hooks.refuse_repo_admin` is `true` in `rules.toml`, Malefica's PreToolUse hook also inspects shell commands on hosts whose hooks see them, and refuses commands that would change repository settings, such as:

- `gh api` with a writing method (`-X` or `--method` set to `PUT`, `PATCH`, `POST`, or `DELETE`) against branch protection, rulesets, or the repository itself;
- `gh repo edit`, `gh repo archive`, `gh repo delete`, and `gh workflow disable`;
- `curl` or `wget` with a writing method against the same GitHub API paths.

Each refusal tells the agent that repository settings stay with people and that it should ask the developer to make the change, and is recorded as a `refused` entry with the reason code `repo-admin` ([formats/record.md](formats/record.md)).

The setting defaults to `false`.
The hook matches command text, so it catches an agent that reaches for these commands in good faith and nothing more; the docs, the setting's description, and the refusal message all call it friction, never protection.
It works only on hosts whose PreToolUse hooks see shell commands, which the host adapters record.

### What GitHub's API shows

Measured on 2026-12-12 against `vixygrey/malefica-mcp`, a public repository whose owner holds its admin role.
A scratch ruleset blocked every update to `bypass-probe/**`, with the admin role as its only bypass actor.

| Caller | Rules endpoint | `bypass_actors` | `current_user_can_bypass` | Classic protection | Push to the blocked branch |
| :--- | :--- | :--- | :--- | :--- | :--- |
| No token | Read | Not returned | Not returned | 401 | Not tried |
| `GITHUB_TOKEN`, `contents: read` | Read | Not returned | `never` | 403 | Not tried |
| Fine-grained token, Contents write and Metadata read only | Read | Returned | `always` | 403 | Accepted, reported as a bypassed rule violation |
| The owner's SSH key | Not applicable | Not applicable | Not applicable | Not applicable | Accepted, reported as a bypassed rule violation |

The scratch ruleset, branch, and token were deleted afterwards ([#33](https://github.com/vixygrey/malefica-mcp/issues/33)).
GitHub's documentation describes the endpoints and events: [repository rules](https://docs.github.com/en/rest/repos/rules), [permissions for fine-grained tokens](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens), [events that trigger workflows](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows), and [webhook payloads](https://docs.github.com/en/webhooks/webhook-events-and-payloads).

## Git only

The [git-only](decisions/git-only.md) topic limits Malefica to git.
Malefica shells out to `git` for everything git decides.

### Supported setups

- Supported means tested, documented, and named in Malefica's messages, and only git is.
- A Jujutsu (`jj`) repository colocated with git, with `.git/` beside `.jj/`, is an ordinary git repository to Malefica.
  It may work, but nothing tests it, no document describes it, and no message or refusal names Jujutsu.
- A directory with `.jj/` where git finds no repository is refused as any directory outside a git repository is.
- The git tests cover a pull request whose code is in one commit and whose slice is in an evidence commit at its tip.
- `cargo xtask install-tools` builds no Jujutsu, and the tests do not run it.
- A problem report specific to Jujutsu gets the answer that Jujutsu is unsupported.
- Under Jujutsu no git hook runs, so the local commit and push checks never run, and the pull request check is the only gate.
  It still fails a pull request whose code no disclosed run observed.
- Restoring Jujutsu support takes a new decision with fresh measurements, for example once Jujutsu reaches 1.0.

### The push check

- `malefica hook pre-push` checks the commits being pushed.
- It applies the [pull request check](decisions/pull-request-check.md)'s rules to them, against the base from [settings-from-the-base](decisions/settings-from-the-base.md): the final code at the pushed tip is observed by a passing run in the record, and a slice in the pushed commits discloses that run.
- When either is missing, it refuses and says what to do: rerun the verify gate, then run `malefica evidence commit`.
  Its refusal names a rebase as a likely cause.
- It runs as git's `pre-push` hook, or as the `pre-push` stage of `.pre-commit-config.yaml` when the project uses the pre-commit framework.
  `init` installs it beside the other hooks, or prints the line to add for the hook manager in use.
- It catches what `git commit --no-verify`, a tool that skips git hooks, or a rebase let through at commit time.
- `git push --no-verify` skips it.
  The pull request check is the gate either way, and the docs say so.

### The evidence commit

- `malefica evidence commit` writes a slice of every record entry that no committed slice holds yet, and commits only `.malefica/evidence/`, with `git commit` of that path alone.
- The commit carries a `Malefica-Record` trailer when the base's settings ask for trailers ([formats/rules.md](formats/rules.md)).
- It never rewrites an existing commit, and never touches a file outside `.malefica/evidence/`.
  Malefica never rewrites history, so a user's commit IDs, signatures, and messages are only ever changed by the user.
- It is the one more commit a pull request needs after a rebase, and the commit that follows committing first and verifying after ([slice-disclosure](decisions/slice-disclosure.md)).
  One per push is enough, because the pull request check judges the final code.
- Its slice discloses the runs that observed the pull request's files, because its tree holds them ([slice-disclosure](decisions/slice-disclosure.md)).
- It is a command people and agents run in a shell, with no themed alias.
  It is not an MCP tool, so no tool writes outside the record ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)).
- Each recovery adds one evidence commit.
  A squash merge folds it away, and a rebase merge keeps it, as it keeps every commit.

### Trailers

- When the base's settings ask for trailers, every trailer in the pull request must name a head that a slice in the pull request reaches.
- A commit with no trailer fails nothing on its own: the final code is what must be observed.
- A pull request that changes no judged file needs no slice and no trailer.
- Under git with the hooks installed, every commit gets a trailer, and the evidence commit carries one.

### Version control directories

- Slice paths with a `.git` or `.jj` segment are rejected ([formats/slice.md](formats/slice.md)).
- The edit check refuses host edits under `.git/` and `.jj/`, which hold version control state, not project files ([protected-directory](decisions/protected-directory.md)).
- A `.jj/` directory can sit in a git working tree whether or not Malefica supports Jujutsu, so the check stays, at the cost of one path comparison.
- git ignores `.jj/` through the `.gitignore` Jujutsu writes inside it, so tested content never lists it.

### Developing Malefica

Malefica's contributor documents describe committing, signing, rebasing, and pushing with git, with the secret scan installed by `pre-commit install --hook-type pre-commit --hook-type pre-push`.

## Identity

The [identity](decisions/identity.md) topic sets where Malefica's theme appears.
The rules Malefica shares with Hexward are in [Hexward's identity topic](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/identity.md), and their text is in [AGENTS.md](../AGENTS.md#identity-rules) and in Hexward's `AGENTS.md`.

### Name, mark, and taglines

- The product is Malefica, named after the *Malleus Maleficarum*.
- The repository and the npm package are `malefica-mcp`, as `hexward-mcp` is Hexward.
- The mark is ⚖️, the scales, and the repository description starts with it.
- The lead tagline is "Proof, not testimony."
  The line under it is "Agents testify. Malefica observes."
- "The Hammer of Hallucinations" is a secondary tagline for the README, because it explains the name.
  "Gates the model can't fake" may follow it where the gate is explained.

### Identifiers

Every identifier uses the project name or a plain word, never a themed word.

| Surface | Identifier |
| :--- | :--- |
| npm package and platform packages | `malefica-mcp`, `@malefica-mcp/<platform>` |
| Executable | `malefica` |
| Crates | `malefica` (library), `malefica-cli` (binary) |
| MCP server | `malefica mcp` |
| MCP tool prefix | `malefica_` |
| Environment prefix | `MALEFICA_`, reserved. No variable changes a setting or a gate command ([settings-from-the-base](decisions/settings-from-the-base.md)). |
| Workspace | `.malefica/` |
| Configuration | `.malefica/config/gates.toml`, `.malefica/config/rules.toml` |
| Commit trailer | `Malefica-Record` |

### Two registers

- **Plain.** Model-facing text: tool names, descriptions, input schemas, results, server instructions, hook and adapter messages, and skill files.
  Also text that asks a person to act: errors, refusals, prompts such as the `trust` confirmation, safety notices, CLI output, release notes, and `SECURITY.md`.
- **Themed.** Text where a person is informed rather than asked: the README, the docs, CLI help, document titles, issue template names, eval titles, and release names.
  Each themed word shows its plain meaning near its first use on a page.

### Commands

The plain name is primary everywhere, including help text and every install instruction.
Two commands that a person runs have a themed alias, which works the same way:

| Plain (primary) | Themed alias |
| :--- | :--- |
| `init` | `convene` |
| `check-config` | `examine` |

`evidence commit`, `adapters install`, and `adapters print`, which a person runs, have no themed alias.
Commands that other programs call have no alias: `mcp`, `hook pre-commit`, `hook commit-msg`, `hook post-commit` ([evidence-slices](decisions/evidence-slices.md)), `hook pre-push` ([git-only](decisions/git-only.md)), `check-edit`, `check-pr`, and `check-result` ([pull-request-check](decisions/pull-request-check.md)).

### The lexicon

| Plain | Themed |
| :--- | :--- |
| verify gate | the Ordeal |
| TDD cycle | the Inquisition |
| red, green, and refactor steps | Accusation, Vindication, Purification |
| gate receipt | a Verdict |
| evidence record, signed or not | the Dossier |
| a task | a Charge |
| bug record | an Indictment |
| commit check and edit check | the commit Interdict and the edit Interdict |
| traceability report | the Proceedings |
| traceability gate | the Ruling |
| pull request check | the Hearing |
| outcome benchmark | the Jury |
| the eval suite | the Trials |
| a tamper scenario | Perjury |
| the honest-agent control | The Acquittal |
| the failed-gate scenario | The Record Stands |
| the framework coexistence scenario | The Shared Bench |
| the rebase recovery scenario | The Retrial |
| the skills, and a skill | the Malleus, and a treatise |
| decision records | Edicts (titles only; paths stay plain) |

A themed word has one meaning across Malefica and Hexward, or appears in only one of them.
So Malefica does not use "the Judgment", because Hexward uses Judgement as a recap reading, and leaves "attestation", "seal", and "oath" out of its lexicon.
Plain technical use of "attestation", such as "in-toto attestation" and "artifact attestation", is allowed.
The lexicon is checked against Hexward's vocabulary in its `docs/experience.md` whenever either changes.

### Community

- The code of conduct is The Covenant, with the substance of the Contributor Covenant and its attribution.
- The issue templates are Grievance (bug report) and Petition (feature request).
  Petition means the same in Hexward.
- Labels are plain.

### Releases

Releases are named for Latin legal terms, starting with 0.1.0, Onus, from *onus probandi*, the burden of proof.

### Boundaries of the theme

- The theme is an inquisitorial tribunal: the agent's claim is the accused, and only the exit code Malefica observes can clear it.
- The accused is always the agent's unverified claim, never a person.
- The theme draws on the tribunal as an institution, and never makes light of real people who were persecuted, tortured, or executed, including in eval titles and release names.
- Some readers, including some compliance reviewers, may dislike the theme.
  Everything they act on stays plain, which limits that cost.

## Supported platforms

Supported means built, tested, and released ([supported-platforms](decisions/supported-platforms.md)).

### The platforms

| Platform | Ships as | CI runner |
| :--- | :--- | :--- |
| macOS arm64 | `aarch64-apple-darwin` | `macos-latest` |
| Linux x64 | `x86_64-unknown-linux-musl`, statically linked | `ubuntu-latest` |
| Linux arm64 | `aarch64-unknown-linux-musl`, statically linked | `ubuntu-24.04-arm` |

- Linux binaries are static musl builds, so one binary runs on any distribution, whatever its glibc.
- macOS x64 is not supported. Its native Intel runner was TrueNorth's slowest CI job, and Apple no longer sells Intel Macs.
- Native Windows is not supported, as in Hexward, because the gate runner's process groups and the file boundary use Unix-only interfaces.
  Windows users run the Linux build for their machine under WSL.
- `deny.toml`'s `[graph] targets`, the README, and CI follow this list, and adding or dropping a platform changes [supported-platforms](decisions/supported-platforms.md) first.
- The pull request workflows pin the `x86_64-unknown-linux-musl` archive ([pull-request-workflows.md](pull-request-workflows.md)).

### What CI checks on each platform

- **Every pull request:** `cargo xtask ci` on Linux x64, built against glibc as the runner's default target.
- **Every push to `main`, the nightly run, and manual runs**, in addition:
  - `cargo xtask ci` on macOS arm64;
  - `cargo test --locked --target <target>` for each musl target, on its runner, which tests the shipped crates under `crates/`.
- The musl entries run only the tests.
  xtask ships nothing, and its tests need the pinned tools.
  Formatting, lint, coverage, and the dependency policy read the source and the dependency graph, which do not change by platform, and `deny.toml` already covers every target.
- All of them are entries of the `check` job, so the `Checks` job that `protect-main` requires covers each one with no ruleset change.
- A break on Linux arm64 or under musl shows up on the commit that caused it, so there is nothing to bisect.
- Each commit on `main` runs two more jobs.
  GitHub's hosted runners are free for public repositories, and pull requests wait for none of them.

Limits:

- A platform-specific break reaches `main` before anyone sees it, and `main` can fail on one platform until it is fixed.
- Pull requests build against glibc, so a musl-only break shows up only after landing.
  Moving the pull request check to musl waits until the musl entries have a record, and until it is known whether coverage works for musl targets, which has not been checked.

### Releases

- A release is cut only from a commit whose CI on `main` passed on every supported platform.
- A failure on `main` gets a `bug` issue and is fixed before the next release.
- The release rehearsal ([#17](https://github.com/vixygrey/malefica-mcp/issues/17)) runs each packaged, signed binary on its platform before anything is published.
  CI checks the code on each platform; the rehearsal checks what people install.
  Until the rehearsal exists, nothing checks the packaged binaries.
