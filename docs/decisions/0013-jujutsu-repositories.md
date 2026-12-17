<!-- markdownlint-disable MD013 -->

# ADR-0013: Colocated Jujutsu repositories are supported, with the commit check also at push time

**Status:** Accepted, partly superseded by [ADR-0020](0020-git-only.md): Malefica supports git only. Sections 2, 3, 4, and 8 stay, and section 3 commits with `git commit` only.
**Date:** 2026-12-14, in UTC
**Refs:** [#41](https://github.com/vixygrey/malefica-mcp/issues/41), [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0005](0005-identity.md), [ADR-0006](0006-many-agents.md), [ADR-0012](0012-settings-from-the-base.md), [Quickening ADR-0013](https://github.com/vixygrey/quickening/blob/main/docs/decisions/0013-secret-scanning.md)

## Context

Malefica's evidence model is built on git: hooks, `HEAD`, worktrees, and `git rev-parse`.
More developers run coding agents on Jujutsu (`jj`), usually colocated with git, and the maintainer's estate uses jj by default.
Issue #41 listed the places where jj might break Malefica's assumptions.

Measured on 2026-12-13 and 2026-12-14 with jj 0.48.0 and git 2.56.1, on macOS:

- **jj runs no git hooks.** With logging `pre-commit`, `commit-msg`, `prepare-commit-msg`, `post-commit`, `pre-push`, `reference-transaction`, and `post-rewrite` hooks installed, none ran during `jj git init --colocate`, `jj commit`, `jj describe`, a working-copy snapshot, or a `jj git push` that reached the remote.
  jj 0.48 has no hook system of its own.
  Quickening ADR-0013 found the same.
- **The estate has a push-time hook point.** Its `jj push` alias runs the `pre-push` stage of the repository's `.pre-commit-config.yaml` over the commits being pushed, then runs `jj git push`.
  git runs the same stage when the hooks are installed with `pre-commit install --hook-type pre-push`.
- **In a colocated repository, git's `HEAD` is jj's `@-`**, the parent of the working-copy commit.
  `git diff HEAD` shows the working copy's changes, and files jj has not snapshotted yet show as untracked.
  So the tested content (ADR-0002) is right with or without a snapshot.
  git ignores `.jj/`, through the `.gitignore` jj writes inside it.
- **jj 0.48 colocates by default.** `jj git init` creates `.git/`.
  Only `jj git init --no-colocate` makes a repository without one, where git finds no repository.
  `jj git colocation enable` converts it.
- **A second workspace is a git worktree.** `jj workspace add` in a colocated repository creates a git worktree, listed by `git worktree list`, whose `.git` file points into the first workspace's `.git/`.
  `git rev-parse --git-common-dir` there names that directory, so trust is shared as ADR-0004 decides.
- **Trailers survive jj.** A `Malefica-Record` trailer written with `jj describe` reads back with git's trailer parsing.
- **Old commits stay readable.** After `jj describe` gave a commit a new ID, the old commit was kept under `refs/jj/keep/`, and it was still readable after `jj util gc --expire=now` and `git gc --prune=now`.
- **jj can commit one path alone.** `jj commit .malefica/evidence -m <message>` made a new commit holding only that directory, on top of the previous one, and left every other change in the working copy.
- **Line endings and filters differ from git's.** jj stores CRLF files and clean-filtered files as they are, unless `working-copy.eol-conversion = "input"` was set before the files were read, and it never runs clean filters (#41's measurement).
  #12 already warns about this and documents it.

ADR-0003 already judges a pull request's final code, not each commit, because rebases replay commits without hooks.
After a rebase it asks for one more commit that adds a slice with the new run.
ADR-0002 and ADR-0003 disagree on trailers: ADR-0002 says a commit with no trailer fails "when the base branch requires them", while ADR-0003 checks only that every trailer present names a head a slice reaches.

## Decision

### 1. Colocated repositories are supported, and others are refused

- Malefica supports a jj repository when it is colocated, with `.git/` beside `.jj/`, from Phase 1.
- In a directory with `.jj/` where git finds no repository, every command refuses: "this jj repository is not colocated with git, and Malefica needs git; run `jj git colocation enable`".
- Everything ADR-0002, ADR-0003, ADR-0004, ADR-0006, and ADR-0012 asks git applies unchanged, because jj keeps an ordinary git repository and working tree beside its own.
  Only git's hooks do not run, which sections 2 and 3 handle.

### 2. The commit check also runs before a push

- A new hook command, `malefica hook pre-push`, checks the commits being pushed.
- It applies the pull request check's rules from ADR-0003 to them, against the base from ADR-0012: the final code at the pushed tip is observed by a passing run in the record, and a slice in the pushed commits discloses that run.
- When either is missing, it refuses and says what to do: rerun the gate, then `malefica evidence commit`.
- It runs as the `pre-push` stage of `.pre-commit-config.yaml`, which the estate's `jj push` and git's installed `pre-push` hook both run, and as a plain `pre-push` hook when the project uses no hook manager.
- Under git, it catches what `--no-verify` let through at commit time.
  Under jj, it is the only local check on commits.

### 3. Under jj, evidence goes in a commit of its own

- A new command, `malefica evidence commit`, writes a slice of every record entry that no committed slice holds yet, and commits only `.malefica/evidence/`, with a `Malefica-Record` trailer when the base's settings ask for trailers.
- It commits with the tool the repository uses: `jj commit .malefica/evidence` in a jj repository, and `git commit` of that path alone otherwise.
- It never rewrites an existing commit, and it never touches a file outside `.malefica/evidence/`.
- The evidence commit is ADR-0003's "one more commit after a rebase", made by Malefica instead of by an empty `git commit`.
  One per push is enough, because the pull request check judges final code.
- It is a command people and agents run in a shell.
  It is not an MCP tool, so ADR-0001's rule that no tool writes outside the record still holds.

### 4. Only the trailers present are checked

- This settles ADR-0002 and ADR-0003 in ADR-0003's favor.
- When the base's settings ask for trailers, every trailer in the pull request must name a head that a slice in the pull request reaches.
- A commit with no trailer fails nothing on its own: the final code is what must be observed, and a pull request that changes no judged file needs no slice and no trailer.
- Under git with the hooks installed, every commit still gets a trailer.
  Under jj, the evidence commit carries one.

### 5. Rebases jj makes need no new mechanism

- jj rebases descendants whenever an ancestor changes, without asking.
- A rebase that changes the final code leaves it unobserved, so the push check refuses it, and its message names jj's automatic rebase as a likely cause.
- The fix is the one ADR-0003 gives: rerun the verify gate, then `malefica evidence commit`.
- A rebase that keeps the content keeps the evidence valid, because slices bind to blob IDs, not commit IDs (ADR-0003).

### 6. Each jj workspace is a worktree

- ADR-0006's rules for worktrees apply to each jj workspace: its own record in its own `.malefica/runtime/`, its own gate queue, and its own chain.
- Trust and the base choice are shared through the common git directory, as for git worktrees.

### 7. jj's operation log adds no gap

- `jj undo` and `jj op restore` change files without running any command Malefica watches, as `git checkout` does.
- Evidence binds to content, so a restore that changes code leaves it unobserved, and one that restores observed content leaves it observed.
  #10 adds a test for it.

### 8. `.jj/` is protected like `.git/`

- Slice paths under `.jj/` are rejected, as paths under `.git/` are (ADR-0003's strict rules).
- The edit check refuses host edits under `.jj/` and `.git/`, which hold version control state, not project files.
- Tested content never lists `.jj/`, because git ignores it.

### What this changes

- ADR-0002: a commit without a trailer no longer fails the pull request check on its own.
  Section 4 replaces "the pull request check fails it when the base branch requires them".
- ADR-0003: the hooks gain `malefica hook pre-push`, and `init` installs or prints it beside the other two.
  In a jj repository, `init` prints the `.pre-commit-config.yaml` entry and says to push through something that runs `pre-push` hooks.
  Slice paths under `.jj/` are rejected.
- ADR-0005: `evidence commit` joins the commands people run, with no themed alias, and `hook pre-push` joins the commands other programs call.

## Consequences

- A team can use jj and still get evidence that the pull request check accepts.
- Local enforcement under jj is weaker than under git.
  The commit check runs only at push, and only when the push goes through something that runs `pre-push` hooks, such as the estate's `jj push`.
  Plain `jj git push` skips it, the same gap as `git push --no-verify`.
  The pull request check is the gate either way, and the docs say so.
- The edit check and the TDD and verify tools are unaffected, because host hooks and MCP tools do not depend on git hooks.
- A jj user outside the estate needs the pre-commit framework or a `pre-push` script to get the local check.
  `init` says how.
- Pushes from jj add one evidence commit each.
  A squash merge folds it away.
  A rebase merge keeps it, as it keeps every commit.
- Malefica never rewrites history, so a user's commit IDs, signatures, and descriptions are only ever changed by the user.
- A jj repository that is not colocated cannot use Malefica until it is converted.

## Alternatives considered

- **Rewrite the outgoing commits to add a slice and a trailer to each.** This keeps one slice per commit under jj, but Malefica would rewrite history, change commit IDs, and rebase the working copy an agent is editing.
  The pull request check judges final code, so per-commit slices buy nothing it uses.
- **No slices for commits made with jj.** This is simplest, but jj users could never meet a base branch that requires evidence.
- **Record `HEAD`'s tree ID in each entry**, so content matching survives a pruned commit.
  It was measured as unneeded: jj keeps old commits under `refs/jj/keep/` through garbage collection, and a reworded commit keeps its tree.
- **Wait for jj to run hooks.** jj 0.48 has no hook system, and #41 cannot wait for one.
- **Support repositories that are not colocated, by reading jj's store.** This would mean a second implementation of everything Malefica asks git, while AGENTS.md requires shelling out to git for anything git decides, so that Malefica agrees with the user's git.
