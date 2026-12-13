<!-- markdownlint-disable MD013 -->

# ADR-0012: Local checks read settings from the base branch, not HEAD

**Status:** Accepted
**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0004](0004-project-trust.md), [ADR-0006](0006-many-agents.md), [ADR-0007](0007-gates-configuration.md), [ADR-0011](0011-file-classes.md)

## Context

ADR-0003's first settings rule has the runtime read `.malefica/config/` from the committed tree at `HEAD`.
Its fifth rule has the pull request check read settings from the base branch instead, so a pull request is judged by the rules it would merge into.

The two disagree on a developer's machine.
One standalone commit that changes settings takes effect there at once.
An agent with a shell can commit `files.other = ["**"]`, a looser verify command, or a disabled trailer, and from then on the local edit and commit checks hold it to nothing.
The pull request check still judges the change under the old rules and names what it exempts (ADR-0007, ADR-0011), so it cannot merge unnoticed.
But the local checks are what hold an agent to TDD while it works, and one ordinary-looking commit switches them off for the rest of the session.

An agent with a shell can change anything on its own machine, so no local rule makes a bypass impossible.
This decision aims lower and is honest about it: the ordinary route stops working, and every route that is left takes an unusual command that the host's command approval shows the developer, and still cannot get past the pull request check.

## Decision

### 1. The base is a remote-tracking ref

Local checks read `.malefica/config/` from the tip of a remote-tracking ref, such as `refs/remotes/origin/main`, as it was last fetched.

- A local branch cannot be the base, because the agent commits to it.
- The current branch's upstream cannot be the base, because the agent can push its own branch.
- Malefica never fetches.
  New rules arrive with the developer's next `git fetch`, and `check-config` shows the base commit and its date, so stale rules are visible.
- All worktrees of a repository share remote-tracking refs, so they share the base (ADR-0006).

Everything in `.malefica/config/` comes from the base: `gates.toml`, `rules.toml`, and any allowed-signers file.

### 2. The developer chooses the base, and it is kept with trust

The base is a decision kept outside the repository, like trust (ADR-0004).

- `malefica init` and `malefica trust` propose the ref that `refs/remotes/origin/HEAD` points to, and record the choice only when a person confirms it in an interactive terminal.
- `malefica trust --base` changes the choice, also only interactively.
  A contributor working from a fork picks the upstream repository's branch, such as `upstream/main`.
- The choice is stored in the user state directory, keyed like trust by the repository's root commit and shared git directory.
- An agent cannot make the choice, because `trust` refuses without a terminal and no MCP tool grants it.
- When the chosen ref no longer exists, for example because a remote was removed, the TDD tool, the verify gate, the edit check, and the commit check refuse, and say how to fetch the ref or choose another.
  They fail closed: with no base, nothing can be classified or judged.

### 3. A repository with no remote can choose `HEAD`, and says so

A repository with no remote has no base branch and no pull request check.
The developer can choose "no base" interactively, and settings then come from `HEAD`, as ADR-0003 first decided.
Every tool result and `check-config` then say that settings take effect on commit, because the guarantee there is weaker and Malefica states it.
Removing a remote never falls back to `HEAD` by itself: only a person's choice does.

### 4. Settings that differ on HEAD are pending

When `.malefica/config/` at `HEAD` differs from the base, the difference is pending, and nothing applies it locally.

- `check-config` lists every pending change, and for a `files` change, every path it would move out of implementation, as the pull request check does.
  It is read-only, so an agent running it changes nothing.
- The TDD tool and verify gate results say, in one line, that pending settings exist and are not applied, so an agent is not confused by rules it cannot see working.
- No flag or environment variable applies pending settings early (ADR-0003, rule 2).
- To try a changed verify command before merging it, a person runs it in a terminal.
  Malefica runs only commands that have been merged and trusted.

### 5. Trust covers the base's commands

Locally, the command set Malefica runs, and that trust covers, is the base's.
Trust keeps working as ADR-0004 decides, keyed by the command set's digest, so a fetch that brings in changed commands asks for trust again, and switching between bases that share a command set does not.
ADR-0004's statement that a branch whose `gates.toml` differs needs its own trust no longer applies to local runs, because a branch's own `gates.toml` never runs locally until it is merged.

### 6. Adoption waits for the merge

While the base has no `.malefica/config/`, nothing is configured locally.
The TDD tool and the verify gate refuse with "Malefica is not configured on `<base>`: merge the pull request that adds `.malefica/config/`, then fetch".
That pull request holds only configuration, because settings commits stand alone (ADR-0003, rule 3), so no code needs judging while it is open.
A repository with no remote uses `HEAD`, as section 3 says, and adopts as soon as the configuration is committed.

### 7. The record names the base

- Each entry's `config` digest is the SHA-256 of `.malefica/config/` at the base commit, or at `HEAD` when the developer chose no base.
  Its `commands` digest is the base's command set.
- Each entry gains a `base` field: the base commit's ID, or `null` when there is no base.
  It is always shown in a disclosed entry, beside `config` and `commands`, so a reviewer can see which rules a run was judged by.
  Only the commit ID is recorded, not the remote's or the branch's name.

### 8. Signed settings protect the base locally too

When the base's `rules.toml` sets `settings.signed_by`, the runtime also checks that the base itself was not forged:

- It keeps, in the user state directory, the last base commit it accepted.
- When the base moves, the new commit must descend from the last one accepted.
  A base that moves to a commit that does not descend from it, as a rewritten ref would, is refused until a person confirms it with `malefica trust --base`.
  Branch protection blocks force pushes to the base branch, so a genuine base only moves forward.
- Every commit between the two that changes `.malefica/config/` must carry a signature that git verifies against the allowed-signers file named by its parent's settings, whenever its parent's settings set `settings.signed_by`.
  Checking against the parent means a commit cannot add the key that signs it.
- The first base is accepted when a person confirms it interactively (section 2).
  That confirmation is where trust starts, as it is for trust itself.
- Signatures are verified by git, so Malefica agrees with the developer's git (`AGENTS.md`).

Without `settings.signed_by`, the runtime still refuses a base that does not descend from the last one accepted, because that costs nothing and catches a ref rewritten to an unrelated history.

### What is superseded

- ADR-0003, rule 1: the runtime reads `.malefica/config/` from the committed tree at the base commit, never from the working tree, and from `HEAD` only when the developer chose no base.
  Its adoption step "commit the configuration first" becomes "merge the configuration first".
  Its table of fields always shown in a disclosed entry gains `base`.
- ADR-0002: the `config` field describes the base commit's settings, and entries gain the `base` field.
- ADR-0004: per-branch trust no longer applies to local runs, and the base choice is stored and granted like trust.

Rules 2 to 6 of ADR-0003 are unchanged.
Settings commits still stand alone, the edit check still refuses edits to `.malefica/config/`, and the pull request check still reads the base branch's settings.

## Consequences

- An ordinary commit that loosens settings no longer changes how the local checks judge anything, locally or in CI.
  A settings change takes effect in one place, after a person merges it, and on each machine after its next fetch.
- A developer cannot try a changed setting through Malefica before merging it.
  `check-config` shows what would change, and a changed verify command can be run by hand.
- Adopting Malefica needs the adoption pull request merged before gates run, except in a repository with no remote.
- Developers make one more interactive choice, the base, at `init`, which is usually the suggested `origin/main`.
- A repository with no remote keeps ADR-0003's original rule, with a weaker guarantee that every result states.
- What an agent with a shell can still do, each through a command the host's approval shows: rewrite a remote-tracking ref to a commit that descends from the base, which only `settings.signed_by` stops; edit the trust and base state in the user state directory; or turn off the hooks.
  None of them gets past the pull request check.
- Signed settings commits become useful locally, not only in the pull request check.
  They separate a person's decision from an agent's once the agent cannot reach a signing key (#39, #40).
- Local rules can lag behind the remote until the next fetch, and `check-config` shows how far.
- The record gains one field, `base`.
