---
status: built
decisions: [git-only, protected-directory, pull-request-check, settings-from-the-base, slice-disclosure, verification-and-provenance-layer]
specs: [commit-hooks, push-check, evidence-commit]
---

# Git only

<!-- markdownlint-disable MD013 -->

The [git-only](../decisions/git-only.md) topic limits Malefica to git.
Malefica shells out to `git` for everything git decides.

## Supported setups

- Supported means tested, documented, and named in Malefica's messages, and only git is.
- A Jujutsu (`jj`) repository colocated with git, with `.git/` beside `.jj/`, is an ordinary git repository to Malefica.
  It may work, but nothing tests it, no document describes it, and no message or refusal names Jujutsu.
- A directory with `.jj/` where git finds no repository is refused as any directory outside a git repository is.
- The git tests cover a pull request whose code is in one commit and whose slice is in an evidence commit at its tip.
- `cargo xtask install-tools` builds no Jujutsu, and the tests do not run it.
- A problem report specific to Jujutsu gets the answer that Jujutsu is unsupported.
- Under Jujutsu no git hook runs, so the local commit and push checks never run, and the pull request check is the only gate.
  It still fails a pull request whose code no disclosed run observed.
- Restoring Jujutsu support takes a new decision with fresh measurements, for example once Jujutsu reaches 1.0.

## The push check

- `malefica hook pre-push` checks the commits being pushed, as the [push-check spec](../specs/push-check.md)'s PUSH-1 to PUSH-11 say.
- It applies the [pull request check](../decisions/pull-request-check.md)'s rules to each pushed branch's commit, against the base from [settings-from-the-base](../decisions/settings-from-the-base.md) (PUSH-1, PUSH-2): the final code at the pushed tip is observed by a passing run in the record, and a slice in the pushed commits discloses that run.
- When either is missing, it refuses and says what to do (PUSH-7).
  Its refusal names a rebase as a likely cause.
- It runs as git's `pre-push` hook, or as the `pre-push` stage of `.pre-commit-config.yaml` when the project uses the pre-commit framework, whose stage passes the commits to judge with `--to` and `--from` (PUSH-10).
  `init` installs it beside the other hooks, or prints the line to add for the hook manager in use.
- It catches what `git commit --no-verify`, a tool that skips git hooks, or a rebase let through at commit time.
- `git push --no-verify` skips it.
  The pull request check is the gate either way, and the docs say so.

## The evidence commit

- `malefica evidence commit` writes a slice of every record entry that no committed slice holds yet, and commits it in a new commit of its own, as the [evidence-commit spec](../specs/evidence-commit.md)'s EVIDENCE-1 and EVIDENCE-2 say.
- The commit carries a `Malefica-Record` trailer when the base's settings ask for trailers (EVIDENCE-3, [formats/rules.md](../formats/rules.md)).
- It never rewrites an existing commit, and never touches a file outside `.malefica/evidence/`.
  Malefica never rewrites history, so a user's commit IDs, signatures, and messages are only ever changed by the user.
- It is the one more commit a pull request needs after a rebase, and the commit that follows committing first and verifying after ([slice-disclosure](../decisions/slice-disclosure.md)).
  One per push is enough, because the pull request check judges the final code.
- Its slice discloses the runs that observed the pull request's files, because its tree holds them ([slice-disclosure](../decisions/slice-disclosure.md)).
- It is a command people and agents run in a shell, with no themed alias.
  It is not an MCP tool, so no tool writes outside the record ([verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md)).
- Each recovery adds one evidence commit.
  A squash merge folds it away, and a rebase merge keeps it, as it keeps every commit.

## Trailers

- When the base's settings ask for trailers, every trailer in the pull request must name a head that a slice in the pull request reaches.
- A commit with no trailer fails nothing on its own: the final code is what must be observed.
- A pull request that changes no judged file needs no slice and no trailer.
- Under git with the hooks installed, `commit-msg` sets the trailer as [HOOK-4 to HOOK-6](../specs/commit-hooks.md) say, and the evidence commit carries one ([EVIDENCE-3](../specs/evidence-commit.md)).
  Whether a commit with no staged slice should carry one too is [#250](https://github.com/vixygrey/malefica-mcp/issues/250).

## Version control directories

- Slice paths with a `.git` or `.jj` segment are rejected ([formats/slice-v1.md](../formats/slice-v1.md)).
- The edit check refuses host edits under `.git/` and `.jj/`, which hold version control state, not project files ([protected-directory](../decisions/protected-directory.md)).
- A `.jj/` directory can sit in a git working tree whether or not Malefica supports Jujutsu, so the check stays, at the cost of one path comparison.
- git ignores `.jj/` through the `.gitignore` Jujutsu writes inside it, so tested content never lists it.

## Developing Malefica

Malefica's contributor documents describe committing, signing, rebasing, and pushing with git, with the secret scan installed by `pre-commit install --hook-type pre-commit --hook-type pre-push`.
