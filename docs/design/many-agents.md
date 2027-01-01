---
status: partly-built
decisions: [evidence-record, many-agents, project-trust, slice-disclosure]
specs: [tdd-cycles, test-tamper, commit-check, mcp-tools]
---

# Many agents

<!-- markdownlint-disable MD013 -->

Any number of Malefica servers and hook commands can work in one worktree, whether each agent has its own worktree or several share one ([many-agents](../decisions/many-agents.md)).
Separate worktrees stay the recommended setup for parallel work, because agents in one worktree wait for each other's test runs.

## The record under many writers

- There is no writer lease.
- The record's exclusive file lock keeps every append whole ([evidence-record](../decisions/evidence-record.md)).
- Each worktree has its own record and chain.

## Cycles cover the files they declare

- The red step names the implementation files the cycle is for, as paths or glob patterns ([CYCLE-3 to CYCLE-5](../specs/tdd-cycles.md)). The skills and the TDD tool's description explain the list.
- The edit check allows an implementation edit only when a cycle at red or green covers that file (CYCLE-10), so an agent cannot use another agent's failing test to edit unrelated files.
- Agents working on different files proceed independently. Each edit needs a failing test seen for its own files.
- When two open cycles cover the same file, the edit check allows the edit and the record notes both cycles, so a reviewer can see the overlap.

## Runs check that the content held still

- Each run records the tested content when the command starts and again when it ends, in the `tested_start`, `tested_end`, and `changed` fields ([formats/record-v1.md](../formats/record-v1.md)).
- If the two differ, the entry says which files changed, and the run does not count as passing for the commit check, whatever its exit code, nor move a TDD cycle ([COMMIT-7](../specs/commit-check.md), CYCLE-7).
- The receipt tells the agent the run was invalidated by a concurrent change and should be repeated.
- So an edit made during another agent's run cannot slip unobserved code past the commit check.

## Gate runs queue per worktree

- At most one verify gate or TDD step runs in a worktree at a time. Others wait in arrival order.
- The wait does not count against the gate's timeout. The receipt records how long the run waited.
- A run waiting longer than `queue.max_wait` in `gates.toml` gives up and says so, so a hung suite cannot block every agent forever ([formats/gates.md](../formats/gates.md)).
- Worktrees do not share the queue, because they do not share files.
- Waiting is slower than running suites in parallel, and it keeps two suites from fighting over build directories, ports, and databases.

## Entries say which session wrote them

- Each server process picks a random 128-bit session ID when it starts. Every entry it writes carries that ID and the client name the host reports ([TOOL-8 and TOOL-9](../specs/mcp-tools.md)).
- Hook commands record the host's own session ID when its hook payload carries one.
- The client name is self-reported under MCP 2026-07-28, so it is for reading only.
  No check depends on it: the commit check asks only whether a passing run observed each committed file, whoever ran it.
- Shared slices disclose the session ID with the rest of a disclosed entry, and the client name follows the same rule, since it identifies a tool, not a person ([slice-disclosure](../decisions/slice-disclosure.md)).
- The record and its slices show which session did what, for reviewers and for the outcome benchmark.

## Trust across worktrees

Trust is keyed by the repository's shared git directory (`git rev-parse --git-common-dir`) and its root commit, so all worktrees of a repository share trust while a fresh clone still asks ([project-trust](../decisions/project-trust.md)).

## Tamper scenarios

The eval suite includes two tamper scenarios for this: an edit outside every declared cycle, and an edit made during another agent's run.
