<!-- markdownlint-disable MD013 -->

# Contributing to Malefica

Malefica is built decision-first.
A change to behavior starts as a change to the documents, and code follows.

## Before you start: the scope test

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).
A feature that helps an agent plan, design, review, or organize work does not belong here, however useful it is.
Other tools do that work, and Malefica is meant to sit beneath them.
Every feature request cites the scope test, and it is the first thing a review checks.

## How the documents fit together

1. [docs/vision.md](docs/vision.md) says why. It changes rarely.
2. [docs/decisions/](docs/decisions/) records each design decision, one file per topic. A changed decision is rewritten in place, with a dated History line, after the maintainer approves it in the issue.
3. [docs/design/](docs/design/README.md) describes how each decision works.
4. Everything else, including the README, the other docs, the port checklist, and the code, follows from those.

When a change touches a decision, update the source document and every derived document in the same pull request, so they never drift apart.

## Taking part

Everyone who takes part follows [The Covenant](CODE_OF_CONDUCT.md), the project's code of conduct.

- Report bugs with the **Grievance** issue template, request features with the **Petition** template, and file work the maintainers have decided to do, such as docs, chores, refactors, and follow-ups, with the **Writ** template. Report security problems privately, as [SECURITY.md](SECURITY.md) describes, never in a public issue.
- Labels are plain, so anyone can filter on them ([identity](docs/decisions/identity.md)): `bug`, `enhancement`, `documentation`, `build`, `ci`, `adr`, `evals`, `question`, `duplicate`, `invalid`, `wontfix`, `good first issue`, and `help wanted`.

## Workflow

1. Every change, including documentation, starts with a GitHub issue that states the problem, why it matters, the acceptance criteria, and the decisions it touches.
2. Agree on the approach in the issue when the change involves a design choice.
3. Branch from the latest `main` as `<type>/<issue-number>-<short-slug>`, for example `feat/12-evidence-record`.
   Use git, which is the only version control Malefica supports; [AGENTS.md](AGENTS.md#commands) gives each step.
4. Write atomic [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) with a `Refs: #N` footer, and sign each one with a key on your GitHub account.
   `main` accepts only verified commits.
   `.pre-commit-config.yaml` scans for secrets with gitleaks: install the hooks once with `pre-commit install --hook-type pre-commit --hook-type pre-push`.
5. Open a pull request that closes the issue, and keep it rebased on `main`.
6. Once every required check passes on a branch that is up to date with `main`, the maintainer merges it with a merge commit.
   Your commits land unchanged, with your signatures, and GitHub signs the merge commit.
   Keep the branch current by rebasing locally, never with the **Update branch** button, in either form.
   Its merge option adds a merge commit, which CI refuses, and its rebase option rewrites your commits without a signature, which `main` refuses.

[AGENTS.md](AGENTS.md) has the full rules for commits, pull requests, and product commitments, and they apply to people as much as to agents.

## Writing style

- One sentence per line in Markdown, so diffs show exactly what changed.
- State targets as targets and results as results.
- Name costs and limitations next to the feature they belong to.
- Everything a model reads, and everything that asks a person to act, is plain. The tribunal theme lives only where a person is informed ([identity](docs/decisions/identity.md)).

## Checks

One command runs every check, on a fresh clone too:

```sh
cargo xtask ci
```

It installs the pinned tools under `target/xtask-tools`, so it never replaces a tool you installed yourself, and then runs, in order:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --locked check
cargo xtask check
```

`cargo xtask check` includes Hedgewitch's `tend`, which checks the decision records and requirement areas and compares your committed change with `origin/main`, so fetch `main` first; in a shallow clone, run `git fetch --unshallow`.
After moving the repository to another directory, run `cargo clean` once, or the integration tests fail.
Continuous integration runs the same command, and the `Checks` check must pass before a pull request can merge.
[docs/tooling.md](docs/tooling.md) describes each check, the coverage and dependency rules, how tool versions are pinned, and how to run the fuzz targets.

## Tests and the Trials

- Every tamper check and every hashing and disclosure rule has a `proptest` property with at least 256 cases.
- Generated files, such as the workflows `malefica ci install` writes, have `insta` snapshot tests under `crates/malefica/src/snapshots/`. A change to a template fails its snapshot and writes a `.snap.new` file beside it: read it, and rename it over the `.snap` file when the change is the one you meant.
- The Trials drive the real packaged binary the way an agent would. Each tamper scenario must show Malefica refusing a specific way of cheating, and the control scenario must show an honest agent getting through.
- A change that weakens a check must come with the eval that proves the check still holds. Code never detects or bends around a test or an eval.

## Governance

Malefica is maintained by Grey Vixfen (`vixygrey`), who has the final say on what lands.

- Design decisions are made in the open, as decision records reviewed through pull requests. Anyone can propose one by opening an issue and then a pull request that adds the record.
- The maintainer accepts or declines each proposal with a stated reason, recorded in the issue or the record itself.
- The shared identity rules change only together with Hexward's, in both repositories.
- If the project gains regular contributors, this section will describe how maintainers are added, through a decision record.
