<!-- markdownlint-disable MD013 -->

# ADR-0004: Malefica runs no project command until the developer trusts it

**Status:** Accepted, partly superseded by [ADR-0012](0012-settings-from-the-base.md): local runs trust the base's commands, so per-branch trust no longer applies to them, and the base choice is kept and granted like trust.
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0006](0006-many-agents.md), [Hexward ADR-0022](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/0022-project-trust.md)

## Context

The verify gate and the TDD steps run commands from the committed `.malefica/config/gates.toml`.
In a repository the developer wrote, those are the project's own test commands.
In a repository the developer just cloned, they are whatever its author committed.

Agent hosts usually ask the developer before an agent runs a shell command, but many approve MCP tool calls automatically or once per session.
An agent that calls the verify gate in an untrusted repository would then run arbitrary code with no prompt at all.
Malefica would become a way around the host's own command approval.

Hexward closed the same gap with project trust (Hexward ADR-0022).
Malefica adopts the same model.

## Decision

### Trust

- Malefica runs no command from `gates.toml` until the developer has trusted that exact set of commands.
- The trusted set is every verify command, the test template, and the gate environment allowlist (ADR-0007). Trust records the SHA-256 of that set. Timeouts, the queue limit, and file classes run nothing, so changing them needs no new trust.
- Trust is stored in the user state directory, outside the repository, keyed by the repository's root commit and its shared git directory (`git rev-parse --git-common-dir`). All worktrees of a repository share trust (ADR-0006), and a fresh clone asks again. A repository cannot trust itself.
- A change to any command or to the allowlist needs trust again. A branch whose `gates.toml` differs needs its own trust, and trust for each set is kept, so switching back does not ask again.
- Until a set is trusted, the TDD tool and the verify gate refuse. The refusal shows each command in full and says how to trust it. A gate that does not run cannot pass, so an untrusted command never counts as a skip.

### Granting trust

- `malefica trust` shows the commands and asks for confirmation in an interactive terminal. It refuses when it has no terminal.
- `malefica init` shows the commands it detected and records trust only when a person confirms them in an interactive terminal. In a cloned repository, detection may pick up a malicious test script, so detection alone never grants trust. Run without a terminal, `init` writes the configuration and grants nothing.
- Trust is granted only through the command line, never through an MCP tool. An agent that wants trust has to run a shell command, which goes through the host's normal approval, so the developer sees it.
- `malefica trust --revoke` removes trust for the current set. `malefica trust --list` shows what is trusted for this repository.

### In the record

- Each grant appends a `trusted` entry to the evidence record (ADR-0002) with the SHA-256 of the trusted set and how trust was given: by `init` or by `trust`.
- Each `tdd_step` and `verify_gate` entry records the `commands` digest it ran under (ADR-0002), so a reviewer can match every run to a trust grant.
- A refusal for untrusted commands is a `refused` entry like any other.

### Where trust does not apply

- In CI, the test workflow runs the base branch's verify commands (ADR-0003). Those commands were reviewed and merged, and running a project's tests is what CI is for, so `ci install`'s workflow runs them without a trust prompt.
- The evidence workflow runs no project commands at all.

### How it differs from Hexward

Hexward lets project-local and user configuration loosen safety settings, because only the developer writes them.
Malefica does not (ADR-0003, rule 2): an agent can write those files as easily as the developer, and Malefica's settings exist to constrain that agent.
Trust is the one decision Malefica keeps outside the repository, and it only ever allows commands to run. It never loosens an evidence setting.

## Consequences

- Cloning a repository and pointing an agent at it never runs that repository's commands through Malefica without the developer agreeing to them.
- An agent with shell access can still run the same commands directly. Trust closes the route around the host's approval, not the shell itself, which the host governs.
- Developers confirm trust once per repository, during `init` or with `malefica trust`, and again whenever the gate commands change.
- A developer who trusts a command without reading it gets no protection. The prompt shows every command in full to make reading it easy.
- Trust lives on one machine. A new clone or a new machine asks again, which is the point.
- The evidence record gains one entry kind, `trusted`.
