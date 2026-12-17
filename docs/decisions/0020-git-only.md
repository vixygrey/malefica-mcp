<!-- markdownlint-disable MD013 -->

# ADR-0020: Malefica supports git only, and Jujutsu repositories are not a supported setup

**Status:** Accepted
**Date:** 2026-12-17, in UTC
**Refs:** [ADR-0003](0003-evidence-slices.md), [ADR-0006](0006-many-agents.md), [ADR-0013](0013-jujutsu-repositories.md), [ADR-0017](0017-slices-disclose-committed-paths.md), [ADR-0019](0019-disclose-runs-on-published-history.md), [#118](https://github.com/vixygrey/malefica-mcp/issues/118), [#120](https://github.com/vixygrey/malefica-mcp/issues/120)

## Context

ADR-0013 made colocated Jujutsu (`jj`) repositories a supported setup.
Its support rests on measurements of jj 0.48.0: jj runs no git hooks, git's `HEAD` is jj's `@-`, old commits survive under `refs/jj/keep/`, and jj stores line endings and filtered files differently from git.

- **jj has not reached 1.0.** Any of those behaviors can change in a release, so supporting jj means repeating ADR-0013's measurements for every jj release, and pinning and building `jj-cli` so the tests can run it.
- **Malefica only talks to git.** It shells out to `git` for everything git decides (AGENTS.md), and a jj repository works with it only because jj keeps a git repository beside its own store.
  Version control systems other than git are out of scope, and jj is supported only to the extent that it behaves like git.
- **Developing Malefica with jj has cost the project.** In commit `fbaa935`, a jj working-copy snapshot committed 5,676 files of fuzz build output and corpus, 47.8 MB, to `main`; #118 untracked them.
  AGENTS.md also requires this repository to use Malefica on itself once it can, which a tool Malefica checks only at push time weakens.

Several parts of ADR-0013 serve git users as much as jj users: a commit made with `git commit --no-verify` or by a tool that skips hooks, and a rebase, both leave a commit with no slice, as jj does.

## Decision

### 1. Malefica supports git only

- Supported means tested, documented, and named in Malefica's messages.
  Only git is.
- A colocated jj repository is an ordinary git repository to Malefica.
  It may work, but it is not supported: nothing tests it, no document describes it, and no message or refusal names jj.
- A directory with `.jj/` where git finds no repository is refused as any directory outside a git repository is.
  ADR-0013's jj-specific refusal is dropped.

### 2. The parts of ADR-0013 that serve git users stay

- **Section 2, `malefica hook pre-push`.** It catches what `--no-verify`, a tool that skips git hooks, or a rebase let through at commit time.
  It runs as git's `pre-push` hook, or as the `pre-push` stage of `.pre-commit-config.yaml`.
- **Section 3, `malefica evidence commit`.** It commits only `.malefica/evidence/`, with `git commit`.
  It is the one more commit ADR-0003 asks for after a rebase, and the commit that follows committing first and verifying after (ADR-0019).
- **Section 4, only the trailers present are checked.**
- **Section 8, `.jj/` is protected like `.git/`.** Slice paths under `.jj/` are rejected, and the edit check refuses host edits under it.
  A `.jj/` directory can sit in a git working tree whether or not Malefica supports jj, and it holds version control state, so the check costs one path comparison and stays.

### 3. The jj-only parts of ADR-0013 are dropped

- Section 1, colocated support and the refusal of other jj repositories.
- Section 5: the push check's refusal names a rebase as a likely cause, not jj's automatic rebase.
- Sections 6 and 7: git worktrees and `git checkout` are already covered by ADR-0006 and by evidence binding to content.
- The tests of jj repositories and the `jj-cli` pin.
  Their test of a pull request whose code is in one commit and whose slice is in an evidence commit at its tip moves to the git tests.

### 4. Malefica is developed with git

This repository's contributor documents describe committing, signing, rebasing, and pushing with git, with the secret scan installed by `pre-commit install --hook-type pre-commit --hook-type pre-push`.

### What this changes

- ADR-0013: superseded, except sections 2, 3, 4, and 8, and section 3 commits with `git commit` only.
- ADR-0003: `evidence commit` commits with git, and `init` prints no guidance for jj repositories.
- ADR-0017 and ADR-0019 name jj among the flows that motivated them.
  Their decisions stand, because the same flows happen under git: recovering from a rebase, and committing without the hook.

## Consequences

- Malefica's promise is exactly "git", and no jj release can break a supported setup.
- `cargo xtask install-tools` no longer builds jj, and the tests no longer run it.
- A team that uses jj loses a documented, tested path.
  Under jj no git hook runs, so the local commit and push checks never run, and the pull request check is the only gate.
  It still judges final code, so a pull request without evidence fails it.
- A jj user who reports a problem specific to jj gets an answer that jj is unsupported.
- Restoring jj support takes a new decision with fresh measurements, for example once jj reaches 1.0.

## Alternatives considered

- **Keep jj as an experimental setup.** Saying anything true about it would still need the tests and the `jj-cli` pin, so it would keep the re-auditing cost, while "experimental" invites people to rely on it without a promise.
- **Keep ADR-0013 as it is.** It ties Malefica's support to a tool that may change in any release, for users who could use git, which Malefica requires anyway.
- **Drop the `.jj/` path protection too.** It would remove the last mention of jj from the code, but an agent that edits `.jj/` can damage the repository's history, and the check costs almost nothing.
