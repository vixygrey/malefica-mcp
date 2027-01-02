---
status: partly-built
decisions: [file-classes, gates-configuration, many-agents, project-trust, pull-request-check, settings-from-the-base, settings-signing]
specs: [settings-signing, settings-source, commit-check]
---

# Settings from the base

<!-- markdownlint-disable MD013 -->

Malefica reads `.malefica/config/` from one commit chosen outside the working tree, so an edit to settings takes effect only after a person merges it ([settings-from-the-base](../decisions/settings-from-the-base.md)).
An agent has the same file and shell access as the developer, so Malefica cannot stop it from editing a file.
It makes every edit to settings or gate commands do nothing, show up as its own commit, or fail a check the agent cannot reach.

## Where settings are read from

| Where | Reads `.malefica/config/` from |
| :--- | :--- |
| Local checks, with a base chosen | The tip of the chosen remote-tracking ref, such as `refs/remotes/origin/main`, as last fetched |
| Local checks, with no base chosen | The committed tree at `HEAD` |
| The pull request check | The base branch's commit the evidence workflow runs from ([pull-request-workflows.md](../pull-request-workflows.md#the-evidence-workflow)) |

- Everything in `.malefica/config/` comes from that commit: `gates.toml`, `rules.toml`, and any allowed-signers file.
  The working tree is never read, so an uncommitted edit changes nothing.
- No environment variable or command-line flag can change a setting or a gate command, or apply pending settings early.
- A local branch cannot be the base, because the agent commits to it.
  The current branch's upstream cannot be the base either, because the agent can push its own branch.
- Malefica never fetches.
  New rules arrive with the developer's next `git fetch`, and `check-config` shows the base commit and its date, so stale rules are visible.
- All worktrees of a repository share remote-tracking refs, so they share the base ([many-agents](../decisions/many-agents.md)).
- Each record entry's `config` digest is the SHA-256 of `.malefica/config/` at the base commit, or at `HEAD` with no base, and its `commands` digest is the base's command set.
  Each entry's `base` field holds the base commit's ID, or `null` with no base, and a disclosed entry always shows it, so a reviewer can see which rules judged a run.
  Only the commit ID is recorded, not the remote's or the branch's name ([formats/record-v1.md](../formats/record-v1.md)).

## Choosing the base

- `malefica init` and `malefica trust` propose the ref that `refs/remotes/origin/HEAD` points to, and record the choice only when a person confirms it in an interactive terminal.
- `malefica trust --base` changes the choice, also only interactively.
  A contributor working from a fork picks the upstream repository's branch, such as `upstream/main`.
- The choice is stored in the user state directory, keyed like trust by the repository's root commit and shared git directory ([project-trust](../decisions/project-trust.md)).
- An agent cannot make the choice: `trust` refuses without a terminal, and no MCP tool grants it.
- When the chosen ref no longer exists, for example because a remote was removed, the TDD tool, the verify gate, the edit check, and the commit check refuse ([COMMIT-8](../specs/commit-check.md)), and say how to fetch the ref or choose another.
  They fail closed: with no base, nothing can be classified or judged.

## Repositories with no remote

- A repository with no remote has no base branch and no pull request check.
  The developer can choose "no base" interactively, and settings then come from `HEAD`.
- Every tool result and `check-config` then say that settings take effect on commit, because the guarantee there is weaker.
- Removing a remote never falls back to `HEAD` by itself; only a person's choice does.

## Pending settings

[formats/gates.md](../formats/gates.md#where-the-file-is-read-from) defines pending settings: a difference between `.malefica/config/` at `HEAD` and at the base, which nothing applies locally.

- `check-config` lists every pending change, and for a `files` change, every path it would move out of implementation, as the pull request check does.
  It is read-only, so an agent running it changes nothing.
- The TDD tool and verify gate results say, in one line, that pending settings exist and are not applied.
- A developer cannot try a changed setting through Malefica before merging it.
  To try a changed verify command, a person runs it in a terminal: Malefica runs only commands that have been merged and trusted.
- Local rules can lag behind the remote until the next fetch, and `check-config` shows how far.

## Trust covers the base's commands

- Locally, the command set Malefica runs, and that trust covers, is the base's ([project-trust](../decisions/project-trust.md)).
- Trust is keyed by the command set's digest, so a fetch that brings in changed commands asks for trust again, and switching between bases that share a command set does not.
- A branch's own `gates.toml` never runs locally until it is merged.

## Settings commits stand alone

- When `.malefica/config/` already exists at `HEAD`, the commit check refuses a commit that changes it along with other files ([COMMIT-2](../specs/commit-check.md)); `.malefica/evidence/` is left out because the commit's own slice lives there.
- The pull request check refuses the same in any commit of the pull request, and names every path such a change moves out of the implementation class ([file-classes](../decisions/file-classes.md)).
- A pull request that turns off the trailer, stops sharing, or changes a verify command is judged under the old rules.
- Changing a setting therefore takes two steps: a commit on its own, then a merge.
  Settings change rarely, so the friction is deliberate.

## Adoption

The pull request that installs Malefica sets everything for the first time, and an agent may be the one running `init`.
Malefica cannot tell whether a person or an agent ran a command, so it leaves the agent nothing to decide and puts every decision in front of a reviewer.

- The adoption pull request holds only configuration: settings commits stand alone, so no code needs judging while it is open.
- `init` writes the default settings ([formats/rules.md](../formats/rules.md)) and has no flags that loosen them.
  Turning off the trailer or sharing means editing `rules.toml`, which shows in the diff.
- `init` detects the verify and test commands instead of asking for them, records their digests, and writes the first slice ([project-trust](../decisions/project-trust.md)).
  It grants trust only when a person confirms the commands interactively.
- While the base has no `.malefica/config/`, nothing is configured locally.
  The TDD tool and the verify gate refuse with "Malefica is not configured on `<base>`: merge the pull request that adds `.malefica/config/`, then fetch".
  A repository with no remote adopts as soon as the configuration is committed.
- When the base branch has no `.malefica/config/`, `check-pr` treats the pull request as an adoption, produces no result ([pull-request-check](../decisions/pull-request-check.md)), and reports for the reviewer:
  - every verify command and the test template in full, compared with what `init` detected;
  - any path the file classes exclude from implementation ([gates-configuration](../decisions/gates-configuration.md));
  - a warning for a command that cannot fail, such as `true`, `exit 0`, or a bare `echo`;
  - every setting that differs from its default;
  - any CODEOWNERS entries the pull request adds.
- The adoption pull request is governed by whatever branch protection the project already has.
  GitHub reads CODEOWNERS from the base branch, so owners the adoption adds take effect only after it merges.
- An agent can still run `init`, but the decisions it makes are the defaults, and the adoption report shows a reviewer everything that differs.
  Without signed settings commits, the guarantee is that a person reviews settings before they take effect, not that a person wrote them.

## Repository settings stay with people

- `ci install` never changes repository settings through the GitHub API, even when its token would allow it, and prints the branch protection and CODEOWNERS steps for a person ([pull-request-workflows.md](../pull-request-workflows.md#branch-protection-and-code-owners)).
- The docs recommend giving agents a token without the Administration permission, so an agent cannot turn branch protection off.
- Code owners for `.malefica/config/` and `.github/workflows/` are optional: nothing depends on them, because a solo maintainer cannot approve their own pull requests.

## Signed settings commits

`settings.signed_by` is optional, because it needs key management ([settings-signing](../decisions/settings-signing.md)).
[formats/rules.md](../formats/rules.md) describes the allowed-signers file, and where the pull request check and the local checks verify signatures with git.
Keeping those keys out of the agent's environment is the one layer that separates a person's decision from an agent's (#39, #40).

Locally, the runtime also checks that the base itself was not forged:

- It keeps, in the user state directory, the last base commit it accepted.
- When the base moves, the new commit must descend from the last one accepted.
  A base that does not, as a rewritten ref would, is refused until a person confirms it with `malefica trust --base`.
  Branch protection blocks force pushes to the base branch, so a genuine base only moves forward.
- Each commit between the two that changes `.malefica/config/` is checked against the allowed-signers file its parent's settings name, so a commit cannot add the key that signs it.
- The first base is accepted when a person confirms it interactively, which is where trust starts.
- Without `settings.signed_by`, the runtime still refuses a base that does not descend from the last one accepted, because that costs nothing and catches a ref rewritten to an unrelated history.

## What an agent with a shell can still do

An agent with a shell can change anything on its own machine, so no local rule makes a bypass impossible.
Each remaining route takes a command the host's approval shows the developer, and none gets past the pull request check:

- rewrite a remote-tracking ref to a commit that descends from the base, which only `settings.signed_by` stops;
- edit the trust and base state in the user state directory;
- turn off the hooks.
