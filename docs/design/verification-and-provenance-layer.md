---
status: partly-built
decisions: [evidence-record, evidence-slices, gates-configuration, git-only, host-adapters, identity, many-agents, project-trust, verification-and-provenance-layer]
specs: [commit-check, commit-refusals, commit-hooks, mcp-tools, tool-results]
---

# Verification and provenance layer

<!-- markdownlint-disable MD013 -->

Malefica proves that a change was test-verified, and does not prescribe how an agent plans, designs, reviews, or organizes work ([verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)).
The repository and package are `malefica-mcp`, and the product is Malefica, as `hexward-mcp` is Hexward.

## The scope test

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed.
A feature that helps an agent plan, design, review, or organize work fails the test, even when it improves outcomes.
A new feature cites the test in its issue.

## The evidence record and the commit check

- Every TDD step and verify gate appends its receipt, pass or fail, with the commit it ran at, the content it ran against, and the task when the call names one ([evidence-record](../decisions/evidence-record.md)).
- Refused edits and commits are recorded too ([REFUSE-4](../specs/commit-refusals.md) for commits).
- The commit check accepts a commit only when a passing run observed the content being committed ([COMMIT-4](../specs/commit-check.md)).
- The traceability report is built from the record, never from receipts an agent relays.
- Each commit that adds entries carries a redacted slice of the record, so reviewers see the evidence behind it ([evidence-slices](../decisions/evidence-slices.md)).
- `.malefica/config/gates.toml` holds the commands that produce evidence and the files they judge ([gates-configuration](../decisions/gates-configuration.md)).
- The record is unsigned. Until its chain heads are signed ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)), a process with write access to the repository can forge it.

## Tasks and trackers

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
  The `commit-msg` hook adds the record's trailer ([HOOK-4 to HOOK-6](../specs/commit-hooks.md)) and, only when the project opts in, checks for an issue reference matching an ID pattern the project sets.
- A project without a tracker can use every check.
  A team that needs commits tied to tickets, as change control in regulated fields often does, turns on the reference check.

## Tools

Malefica's MCP server has eight tools, each with one job.
The rules for the six built so far are the [mcp-tools spec](../specs/mcp-tools.md)'s TOOL-1 to TOOL-12 and the [tool-results spec](../specs/tool-results.md)'s REPLY-1 to REPLY-10, and TOOL-1 lists them:

| Tool | Job | Changes anything |
| :--- | :--- | :--- |
| `malefica_tdd_cycle` | Runs one red, green, or refactor step. The red step names the implementation files its cycle covers ([many-agents](../decisions/many-agents.md)). | Appends to the record |
| `malefica_verify_gate` | Runs the committed verify commands and reports each result ([gates-configuration](../decisions/gates-configuration.md)). | Appends to the record |
| `malefica_record_task` | Records a task: a name, an optional grouping key, an optional tracker reference, and optional requirement IDs. | Appends to the record |
| `malefica_record_bug` | Records a bug and links it to the red step of its regression test. The tracker link is optional. | Appends to the record |
| `malefica_read_record` | Returns entries filtered by grouping key, kind, or `seq` range, a page at a time (REPLY-8, REPLY-9); filtering by task is [#262](https://github.com/vixygrey/malefica-mcp/issues/262). | No |
| `malefica_status` | Reports trust for the current gate commands, whether Malefica's hooks are active, the open cycles and the files they cover, and the gate queue, so an agent can orient itself in one call (REPLY-10). | No |

- The read-only tools carry the read-only annotation, so hosts can approve them without asking (TOOL-3).
- Long gate runs use the MCP tasks extension where the host supports it (TOOL-10).
- Results are structured, with output schemas (TOOL-2, REPLY-1), and every receipt includes its record entry's `seq` and `hash` (REPLY-6).
- No tool grants trust, changes settings, or writes outside the record (TOOL-6, [project-trust](../decisions/project-trust.md), [evidence-slices](../decisions/evidence-slices.md)).

> **Target design, not built:** #103.

| Tool | Job | Changes anything |
| :--- | :--- | :--- |
| `malefica_trace_report` | Builds the traceability report from the record, grouped by requirement ID and by task. | No |

> **Target design, not built:** #15.

| Tool | Job | Changes anything |
| :--- | :--- | :--- |
| `malefica_get_skill` | Returns a shipped skill, for hosts without skill support. | No |

## What Malefica writes

Malefica writes only:

- its own workspace under `.malefica/`, including the evidence slices it commits;
- one ignore rule and one `.gitattributes` line for that workspace;
- its git hooks (`pre-commit`, `commit-msg`, `pre-push`, and `post-commit`) and the `core.hooksPath` setting that enables them, only when the project uses no hook manager; otherwise `init` prints the lines to add to the project's own hooks ([evidence-slices](../decisions/evidence-slices.md), [git-only](../decisions/git-only.md));
- the opt-in host adapters, only when a person runs `init --host` or `adapters install` ([host-adapters](../decisions/host-adapters.md));
- the pull request workflows, when `malefica ci install` writes them, and CODEOWNERS entries only when asked with `--codeowners` ([pull-request-workflows.md](../pull-request-workflows.md)).

Outside the repository, it writes only to the user state directory: the record's chain heads ([evidence-record](../decisions/evidence-record.md)) and trust decisions ([project-trust](../decisions/project-trust.md)).

It reads nothing of a project's specs or guidance; traceability comes from the requirement IDs on tasks.
`init` works in an existing project and never overwrites or moves a file it does not own.

## Server instructions and skills

- The server instructions describe Malefica's tools and when to use them.
  Under MCP 2026-07-28 they arrive in the `server/discover` result, which a host may skip, so anything an agent must know also appears in the tool descriptions and in every refusal message ([REPLY-4](../specs/tool-results.md)).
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

## Beside spec frameworks

Projects that use Spec Kit, BMAD, or another framework give their agents many skills, and the host picks one from each skill's name and description.
Malefica does not need to win that choice: its guarantee comes from the edit and commit checks, so an agent following another framework's implementation skill still has to go through Malefica's TDD tool to change code and commit it.

- Skill descriptions say what each skill is for and that it works alongside a planning or spec framework.
- The server instructions and the TDD tool's description say that whatever planning or story workflow the agent follows, implementation goes through the TDD tool and the hooks enforce it.
  The edit check's refusal says so too, so an agent learns it even when its host never reads the instructions.

## What Malefica is not

- Not a planning, spec, or workflow framework. It works beneath them.
- Not a skills library. Its skills exist to drive its tools.
- Not a code editor or code index. That is Hexward's job.
- Not a code reviewer or security scanner. Those produce findings, not evidence.
- Not a general engineering-guidance baseline. Its server instructions describe its tools.

## Hexward

Hexward helps the agent change code correctly, and Malefica proves what happened ([malefica-boundary](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/malefica-boundary.md)).

- They meet only at Hexward's evidence export, which Malefica may consume, at the hook coexistence rules on shared hosts, and at Hexward's pre-apply checks.
- Neither links, bundles, or requires the other.
- Hexward's hook denies a host's native edits by default and routes them through Hexward's MCP `edit` tool, which Malefica's native-edit hooks never see.
  Malefica's edit check runs on edits made through Hexward, which passes each change set's resolved paths to the project's declared pre-apply checks before it applies the change.

> **Target design, not built:** #20.

- Where no edit check ran on a Hexward edit, a later phase reads Hexward's evidence export and records every Hexward edit that no open cycle covered, so it shows in slices even though it could not be blocked.
- The commit check applies either way.
- Both follow one set of identity rules ([identity](../decisions/identity.md)), and both refuse to run a project's commands until the developer trusts them ([project-trust](../decisions/project-trust.md), Hexward's [project-trust](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/project-trust.md)).
- Hexward's sequencing gate waits on Malefica's Prove phase gate.

## Built fresh

Malefica carries over TrueNorth's ideas and its hardened checks, not its technical choices.

- Every dependency, tool, format, and version is chosen at its latest stable release and kept only if it still earns its place. Ported code is rewritten to fit those choices, not the other way round.
- Configuration is TOML, as in Hexward's [config](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/config.md): `.malefica/config/gates.toml` and `.malefica/config/rules.toml` ([formats/gates.md](../formats/gates.md), [formats/rules.md](../formats/rules.md)). Internal formats such as the record stay JSON Lines.
- Malefica targets MCP 2026-07-28 and uses structured tool output with output schemas, the tasks extension for long gate runs, and response caching hints.
- Where Hexward has already made a fresh choice for the same problem, such as its CLI library, its lint settings, or its workspace layout, Malefica starts from that choice.
- Malefica starts at 0.1.0 with no upgrade path from TrueNorth, which had no outside users.
- The hardened core keeps its tests, and their history stays readable in the archived TrueNorth repository.

## Phases

Each phase ends at a gate that must pass before the next starts.

| Phase | Scope | Gate |
| :--- | :--- | :--- |
| 1. Port | The hardened core from TrueNorth, the evidence record, evidence slices in commits, project trust, the pull request check with a CI-attested verify result, concurrent agents, `init` and `ci install` for existing projects, with verify command detection, the skills, and the npm distribution | No TDD step or verify gate passes unless the server observed the result, every result is in the evidence record, and the pull request check fails a pull request whose final code no passing run observed |
| 2. Prove | Sign the record's chain heads, a traceability gate the runtime evaluates, and an outcome benchmark that also measures each skill | The benchmark shows a clear drop in faked or skipped verification |
| 3. Launch | Marketplace and registry listings, a short demo, and an approach to one team in a regulated field | Judge external interest about two months after launch |

If external interest is weak about two months after launch, the direction is reconsidered.
The hardened core keeps its value either way.
