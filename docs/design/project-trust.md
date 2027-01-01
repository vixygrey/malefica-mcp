---
status: built
decisions: [many-agents, project-trust, settings-from-the-base]
specs: [project-trust]
---

# Project trust

<!-- markdownlint-disable MD013 -->

Malefica runs no command from `gates.toml` until the developer has trusted that exact set of commands ([project-trust](../decisions/project-trust.md)).
Agent hosts often approve MCP tool calls automatically or once per session, so without trust an agent calling the verify gate in a cloned repository would run its author's commands with no prompt.
The rules are the [project-trust spec](../specs/project-trust.md)'s TRUST-1 to TRUST-15; this page keeps how trust works and why.

## What trust covers

- The trusted set is every verify command, the test template, and the gate environment allowlist; [formats/gates.md](../formats/gates.md) lists exactly which fields count, and [formats/record-v1.md](../formats/record-v1.md) defines the digest.
- Timeouts, the queue limit, and file classes run nothing, so changing them needs no new trust.
- Locally, the command set Malefica runs, and that trust covers, is the base's, read from the base commit ([settings-from-the-base](../decisions/settings-from-the-base.md)).
  A fetch that brings in changed commands asks for trust again, and switching between bases that share a command set does not.
  A branch's own `gates.toml` never runs locally until it is merged.
- Trust for each set is kept, so returning to a set trusted before does not ask again.
- Until a set is trusted, the TDD tool and the verify gate refuse, showing each command in full, and record the refusal (TRUST-1, [RUN-7](../specs/gate-runs.md)).
  A gate that does not run cannot pass, so an untrusted command never counts as a skip.

## Where trust is kept

- Trust is stored in the user state directory, outside the repository, keyed by the repository's root commit and its shared git directory (`git rev-parse --git-common-dir`), so all worktrees share it ([many-agents](../decisions/many-agents.md)) and a fresh clone or a new machine asks again (TRUST-10).
- A repository cannot trust itself.
- The base choice is kept beside trust, keyed the same way, and granted the same way ([settings-from-the-base](../decisions/settings-from-the-base.md)).
- An agent with a shell can edit this state, through a command the host's approval shows; it still cannot get past the pull request check.

## Granting trust

| Command | Does |
| :--- | :--- |
| `malefica trust` | Shows the commands and asks for confirmation in an interactive terminal (TRUST-4, TRUST-6). |
| `malefica init` | Shows the commands it detected and records trust only when a person confirms them in an interactive terminal (TRUST-5, TRUST-6). |
| `malefica trust --revoke` | Removes trust for the current set. |
| `malefica trust --list` | Shows what is trusted for this repository. |
| `malefica trust --base` | Changes the base choice, interactively ([settings-from-the-base](../decisions/settings-from-the-base.md)). |

- Detection alone never grants trust, because in a cloned repository it may pick up a malicious test script.
  Detecting commands only reads files and runs nothing ([formats/gates.md](../formats/gates.md)).
- Trust is granted only through the command line, never through an MCP tool (TRUST-3).
  An agent that wants trust has to run a shell command, which goes through the host's normal approval, so the developer sees it.
- Developers confirm trust once per repository, during `init` or with `malefica trust`, and again whenever the commands change.
- A developer who trusts a command without reading it gets no protection; the prompt shows every command in full to make reading it easy.
- An agent with shell access can still run the same commands directly.
  Trust closes the route around the host's approval, not the shell itself, which the host governs.

## In the record

- Each grant appends a `trusted` entry with the SHA-256 of the trusted set and how trust was given (TRUST-8, [formats/record-v1.md](../formats/record-v1.md)).
- Each `tdd_step` and `verify_gate` entry records the `commands` digest it ran under, so a reviewer can match every run to a trust grant.

## The detected entry

- `init` appends a `detected` entry: the SHA-256 of each detected verify command, by name, and of the test template, never their text ([formats/record-v1.md](../formats/record-v1.md)).
  When it detects nothing, the list is empty and the template is `null`.
- Slices always disclose it, like `opened` and `trusted` ([formats/slice-v1.md](../formats/slice-v1.md)).
- `init` writes the first slice itself, under the default rules it writes, for the person to commit with `.malefica/config/`, because before the base has settings the hooks write no slices.
- The adoption report compares each chain's newest disclosed `detected` entry with the pull request's commands, and reports each as matching, changed, added by hand, or dropped.
- The comparison is self-reported, like all slice evidence.
- An adoption without `init`'s slice gets no comparison, and the report says so.

## Where trust does not apply

- In CI, the test workflow runs the base branch's verify commands without a trust prompt, because they were reviewed and merged, and running a project's tests is what CI is for ([pull-request-workflows.md](../pull-request-workflows.md)).
- The evidence workflow runs no project commands at all.

## How it differs from Hexward

Hexward lets project-local and user configuration loosen safety settings, because only the developer writes them ([Hexward's project trust](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/project-trust.md)).
Malefica does not: an agent can write those files as easily as the developer, and Malefica's settings exist to constrain that agent.
Trust, with the base choice kept beside it, is what Malefica keeps outside the repository, and it only ever allows commands to run.
It never loosens an evidence setting.
