<!-- markdownlint-disable MD013 -->

# ADR-0006: Many agents can work in one repository, and evidence still binds to what each run saw

**Status:** Accepted
**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0004](0004-project-trust.md)

## Context

Developers now run several coding agents at once, often through agent multiplexers such as Herdr.
The work takes two shapes:

- **One agent per worktree.** Each agent has its own git worktree and branch, and their work meets in pull requests.
- **Several agents in one worktree.** An orchestrator delegates to helpers, or one agent writes tests while another writes code.

TrueNorth handled neither well.
Its writer lease let one server own a worktree and refused every other server's tools.
The lease existed to keep TrueNorth's cockpit files consistent, and Malefica has no cockpit.
The record's own file lock (ADR-0002) already keeps concurrent appends whole.

Removing the lease exposes four hazards when agents share a worktree:

1. **Shared unlocking.** The edit check allows an implementation edit whenever any TDD cycle is at red or green, so one agent's failing test would let every agent edit any file.
2. **Content changing mid-run.** If one agent edits a file while another agent's tests run, the result describes neither version of the code.
3. **Colliding test runs.** Two test suites running at once can fight over build directories, ports, and databases, and produce failures that belong to neither.
4. **Unclear authorship.** A reviewer cannot tell which agent produced which entry.

ADR-0004's first draft also keyed trust by the worktree's path, so each worktree would have asked for trust again.

## Decision

### No writer lease

- Any number of Malefica servers and hook commands can work in one worktree.
- Appends stay whole through the record's exclusive file lock (ADR-0002).
- Each worktree still has its own record and chain.

### Cycles cover the files they declare

- The red step names the implementation files the cycle is for, as paths or glob patterns. The list is required.
- The edit check allows an implementation edit only when a cycle at red or green covers that file.
- Agents working on different files proceed independently. Each edit needs a failing test seen for its own files.
- When two open cycles cover the same file, the edit check allows the edit and the record notes both cycles, so a reviewer can see the overlap.

### Runs check that the content held still

- Each run records the tested content when the command starts and again when it ends.
- If the two differ, the entry says which files changed, and the run does not count as passing for the commit check, whatever its exit code.
- The receipt tells the agent the run was invalidated by a concurrent change and should be repeated.

### Gate runs queue per worktree

- At most one verify gate or TDD step runs in a worktree at a time. Others wait in arrival order.
- The wait does not count against the gate's timeout. The receipt records how long the run waited.
- A run waiting longer than a limit set in `gates.toml` gives up and says so, so a hung suite cannot block every agent forever.
- Worktrees do not share the queue, because they do not share files.

### Entries say which session wrote them

- Each server process picks a random 128-bit session ID when it starts. Every entry it writes carries that ID and the client name the host reports.
- Hook commands record the host's own session ID when its hook payload carries one.
- The client name is self-reported under MCP 2026-07-28, so it is for reading only. No check depends on it. The commit check asks only whether a passing run observed each committed file, whoever ran it.
- Shared slices disclose the session ID with the rest of a disclosed entry. The client name follows the same rule, since it identifies a tool, not a person.

### Trust is per repository, not per worktree

ADR-0004 keys trust by the repository's shared git directory (`git rev-parse --git-common-dir`) and its root commit, instead of the worktree's path.
All worktrees of a repository share trust, while a fresh clone still asks.

## Consequences

- Parallel agents work without refusals, in separate worktrees or in one.
- An agent cannot ride on another agent's failing test to edit unrelated files.
- An edit made during another agent's run can no longer slip unobserved code past the commit check.
- Agents in one worktree wait for each other's test runs. That is slower than running them in parallel, and it is why separate worktrees stay the recommended setup for parallel work.
- The red step needs one more input, the files the cycle covers. Skills and the TDD tool's description explain it.
- The record and its slices show which session did what, which helps reviewers and the outcome benchmark.
- Two tamper scenarios join the eval suite: an edit outside every declared cycle, and an edit made during another agent's run.
