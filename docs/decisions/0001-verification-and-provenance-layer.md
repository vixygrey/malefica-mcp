<!-- markdownlint-disable MD013 -->

# ADR-0001: Malefica is a verification and provenance layer, not a workflow framework

**Status:** Accepted
**Refs:** [TrueNorth ADR-0023](https://github.com/vixygrey/truenorth-mcp/blob/24e28f74e06cd3ca7f8536f1f5155ae77469c52e/specs/adr/0023-verification-and-provenance-focus.md), [Hexward ADR-0017](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/0017-compass-and-truenorth-boundary.md)

## Context

Malefica continues [TrueNorth MCP](https://github.com/vixygrey/truenorth-mcp), by the same author, which is archived at its 2.0.1 release.
TrueNorth was a general workflow runtime for coding agents: a six-phase lifecycle, methodology profiles, a domain ontology, skill tiers, a project cockpit, and a 70-skill library.

A review of TrueNorth in December 2026 found the engineering sound and the positioning weak.
Spec Kit, OpenSpec, BMAD, and GSD already cover planning and spec workflows for free.
Agent Skills became a shared standard, so a skill library alone does not set a product apart.
The part no workflow framework offered was evidence: TrueNorth's server ran the test command itself and observed the exit code, so the agent could not fake a passing gate.

TrueNorth then hardened that guarantee.
The project commits the gate commands, so the agent no longer chooses them.
Every TDD step runs the tests.
Tamper checks catch a test deleted or skipped between red and green.
Commit and edit checks block code that no observed test drove.

TrueNorth ADR-0023 set out to strip TrueNorth down to that core.
Stripping it down removed only the features the ADR named, and planning and workflow code it did not name survived.
The runtime's evidence core was about a quarter of its code.
Eleven of its seventeen MCP tools served the skill library.
Its provenance report was written by the agent from receipts the server never stored.
Building the product from the core outward costs less than removing everything around it, so Malefica starts as a new repository.

## Decision

Malefica is a verification and provenance layer for agent-written code.
It proves that a change was test-verified.
It does not prescribe how an agent plans, designs, reviews, or organizes work, and it sits underneath spec frameworks and agent hosts instead of competing with them.
The repository and package are `malefica-mcp`, and the product is Malefica, as `hexward-mcp` is Hexward.

### The scope test

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed.
A feature that helps an agent plan, design, review, or organize work fails the test, even when it improves outcomes.
Other tools already do that work.
A new feature cites this test in its issue.

### The evidence record

Malefica's evidence lives in a record that only the runtime writes.

- Every TDD step and verify gate appends its receipt, pass or fail, with the commit it ran at, the content it ran against, and the task when the call names one. Refused edits and commits are recorded too.
- The commit check accepts a commit only when a passing run observed the content being committed.
- The traceability report is built from the record, never from receipts an agent relays.
- Each commit that adds entries carries a redacted slice of the record, so reviewers see the evidence behind it from the first release.
- The record starts unsigned. Signing its chain heads is the next phase, and until then a process with write access to the repository can forge it.

ADR-0002 sets the record's format and location. ADR-0003 sets how slices are shared and how the settings that control them are protected. ADR-0007 defines `gates.toml`, the commands that produce evidence and the files they judge.

### Tasks and trackers

A task is an evidence anchor: a name, an optional grouping key, an optional tracker reference, and optional requirement IDs.
Every task is verified by the project's committed, trusted gate. A task has no command of its own, so nothing untrusted is ever recorded as if it would run.
Malefica keeps no plans, priorities, statuses, or release indexes.

Requirement IDs are strings the agent copies from whatever spec tool the project uses, such as Spec Kit, OpenSpec, or BMAD. Malefica never reads or parses spec files. The traceability report groups evidence by requirement ID, so regulated teams get requirement-to-evidence traceability from any framework.

Malefica records a reference to an external tracker when the project has one, and never requires one.
Provenance rests on the evidence record and Malefica's task names, not on IDs typed into commit messages.

- The `pre-commit` hook runs the commit check. The `commit-msg` hook adds the record's trailer and, only when the project opts in, checks for an issue reference matching an ID pattern the project sets.
- A bug can be recorded without an external link.

### Tools

Malefica's MCP server has eight tools, each with one job:

| Tool | Job | Changes anything |
| :--- | :--- | :--- |
| `malefica_tdd_cycle` | Runs one red, green, or refactor step. The red step names the implementation files its cycle covers (ADR-0006). | Appends to the record |
| `malefica_verify_gate` | Runs the committed verify commands and reports each result (ADR-0007). | Appends to the record |
| `malefica_record_task` | Records a task: a name, an optional grouping key, an optional tracker reference, and optional requirement IDs. | Appends to the record |
| `malefica_record_bug` | Records a bug and links it to the red step of its regression test. The tracker link is optional. | Appends to the record |
| `malefica_read_record` | Returns entries filtered by task, grouping key, kind, or `seq` range. | No |
| `malefica_trace_report` | Builds the traceability report from the record, grouped by requirement ID and by task. | No |
| `malefica_status` | Reports trust for the current gate commands, whether Malefica's hooks are active, the open cycles and the files they cover, and the gate queue, so an agent can orient itself in one call. | No |
| `malefica_get_skill` | Returns a shipped skill, for hosts without skill support. | No |

- The read-only tools carry the read-only annotation, so hosts can approve them without asking.
- Long gate runs use the MCP tasks extension where the host supports it.
- Results are structured, with output schemas, and every receipt includes its record entry's `seq` and `hash`.
- No tool grants trust, changes settings, or writes outside the record (ADR-0003, ADR-0004).

### What Malefica writes

Malefica writes only:

- its own workspace under `.malefica/`, including the evidence slices it commits
- one ignore rule and one `.gitattributes` line for that workspace
- two small git hooks and the `core.hooksPath` setting that enables them, only when the project uses no hook manager. Otherwise `init` prints the line to add to the project's own hooks.
- the opt-in host hook adapters
- the pull request workflows, when `malefica ci install` writes them, and CODEOWNERS entries only when asked with `--codeowners`

Outside the repository, it writes only to the user state directory: the record's chain heads (ADR-0002) and trust decisions (ADR-0004).

It reads nothing of a project's specs or guidance. Traceability comes from the requirement IDs on tasks.
`init` works in an existing project and never overwrites or moves a file it does not own.

### Skills

Malefica's server instructions describe its tools and when to use them.
Under MCP 2026-07-28 they arrive in the `server/discover` result, which a host may skip, so anything an agent must know also appears in the tool descriptions and in every refusal message.
Skills exist only for processes those channels cannot teach well.

A skill earns its place only when agents use Malefica's tools correctly more often with the skill than with the tool descriptions and server instructions alone.
Calling a tool is not enough.
The benchmark measures each skill, and a skill that does not clear the bar is removed.

Malefica starts with these:

| Skill | What it teaches |
| :--- | :--- |
| `develop-tdd` | The TDD cycle in order: the failing test first, then the code, then refactoring. A bug mode writes the failing regression test first. Records the task when work starts. |
| `verify-work` | When to run the verify gate: the green baseline before work starts, and the final gate before committing. How to read a failed pull request check and fix what it found. Records the task when work starts. |
| `trace-requirement` | Building the traceability report from the evidence record. It stays only if the benchmark shows it beats calling the record tool directly. |

Setup is a command, not a skill.
`malefica ci install` writes the pull request workflows from templates in the binary, so those security-critical files are the same, byte for byte, in every project.

The skills are written new for Malefica and carry no inherited text.
A new skill needs the scope test and a benchmark result that clears the bar above.

Skills have no separate contract file.
Each skill declares the Malefica tools it drives under `metadata` in its `SKILL.md` frontmatter, which the benchmark uses and a repository check confirms against the real tool list.

### Beside spec frameworks

Projects that use Spec Kit, BMAD, or another framework give their agents many skills, and the host picks one from each skill's name and description.
Malefica does not need to win that choice.
Its guarantee comes from the edit and commit checks, so an agent following another framework's implementation skill still has to go through Malefica's TDD tool to change code and commit it.

- Skill descriptions say what each skill is for and that it works alongside a planning or spec framework, so it complements their skills instead of competing with them.
- The server instructions and the TDD tool's description say that whatever planning or story workflow the agent follows, implementation goes through the TDD tool and the hooks enforce it. The edit check's refusal says so too, so an agent learns it even when its host never reads the instructions.

### What Malefica is not

- Not a planning, spec, or workflow framework. It works beneath them.
- Not a skills library. Its skills exist to drive its tools.
- Not a code editor or code index. That is Hexward's job.
- Not a code reviewer or security scanner. Those produce findings, not evidence.
- Not a general engineering-guidance baseline. Its server instructions describe its tools.

### Hexward

Hexward ADR-0017 records the contract between the two projects. Malefica takes it over from TrueNorth, extended for edits as below ([hexward-mcp#176](https://github.com/vixygrey/hexward-mcp/issues/176)).
Hexward helps the agent change code correctly, and Malefica proves what happened.
They meet only at Hexward's evidence export, which Malefica may consume, and at the hook coexistence rules on shared hosts.
Neither links, bundles, or requires the other.
Edits are where the two meet most often.
Hexward's hook denies a host's native edits by default and routes them through Hexward's MCP `edit` tool, which Malefica's native-edit hooks never see.
So, as Hexward ADR-0017 allows:

- Malefica runs the edit check on edits made through Hexward. Some of those edits, such as symbol edits and codemod applies, only get their file paths when Hexward resolves them, so Hexward's next ADR decides how Malefica learns every path: from a documented field in each `edit` call, which Malefica's adapters read on hosts that support hooks on MCP tools, or from a pre-apply check command that Hexward runs with the resolved paths. Either becomes part of the versioned contract.
- Where neither is available, a later phase reads Hexward's evidence export and records every Hexward edit that no open cycle covered, so it shows in slices even though it could not be blocked.
- The commit check applies either way.

Both follow one set of identity rules, which ADR-0005 records.
Both also refuse to run a project's commands until the developer trusts them (ADR-0004, Hexward ADR-0022).

### Built fresh

Malefica carries over TrueNorth's ideas and its hardened checks, not its technical choices.
Many of those were made for compatibility with bigpowers or with TrueNorth's own history, and were never revisited.

- Every dependency, tool, format, and version is chosen again when the port starts, at its latest stable release, and kept only if it still earns its place. Ported code is rewritten to fit those choices, not the other way round.
- Configuration is TOML, as in Hexward ADR-0014: `.malefica/config/gates.toml` and `.malefica/config/rules.toml`. Internal formats such as the record stay JSON Lines.
- Malefica targets the current MCP specification, 2026-07-28, and uses what it offers where it helps: structured tool output with output schemas, the tasks extension for long gate runs, and response caching hints.
- Where Hexward has already made a fresh choice for the same problem, such as its CLI library, its lint settings, or its workspace layout, Malefica starts from that choice.
- The checklist that drives the port lists each decision.

### Phases

Each phase ends at a gate that must pass before the next starts.

| Phase | Scope | Gate |
| :--- | :--- | :--- |
| 1. Port | The hardened core from TrueNorth, the evidence record, evidence slices in commits, project trust, the pull request check with a CI-attested verify result, concurrent agents, `init` and `ci install` for existing projects, with verify command detection, the skills, and the npm distribution | No TDD step or verify gate passes unless the server observed the result, every result is in the evidence record, and the pull request check fails a pull request whose final code no passing run observed |
| 2. Prove | Sign the record's chain heads, a traceability gate the runtime evaluates, and an outcome benchmark that also measures each skill | The benchmark shows a clear drop in faked or skipped verification |
| 3. Launch | Marketplace and registry listings, a short demo, and an approach to one team in a regulated field | Judge external interest about two months after launch |

## Consequences

- Malefica starts at 0.1.0 with no upgrade path from TrueNorth. TrueNorth had no outside users, so none is needed.
- The hardened core keeps its tests, and their history stays readable in the archived TrueNorth repository.
- With no inherited skill text, Malefica owes no upstream license notice. The archived TrueNorth repository keeps the bigpowers credit.
- A project without a tracker can use every check. A team that needs commits tied to tickets, as change control in regulated fields often does, turns on the reference check.
- Hexward's references to TrueNorth move to Malefica, and its sequencing gate waits on Malefica's Prove gate instead of TrueNorth's phase 3.
- If external interest is weak about two months after launch, the direction is reconsidered. The hardened core keeps its value either way.
