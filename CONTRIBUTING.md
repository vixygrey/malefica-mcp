<!-- markdownlint-disable MD013 -->

# Contributing to Malefica

Malefica is built decision-first.
A change to behavior starts as a change to the documents, and code follows.

## Before you start: the scope test

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md)).
A feature that helps an agent plan, design, review, or organize work does not belong here, however useful it is.
Other tools do that work, and Malefica is meant to sit beneath them.
Every feature request cites the scope test, and it is the first thing a review checks.

## How the documents fit together

1. [docs/vision.md](docs/vision.md) says why. It changes rarely.
2. [docs/decisions/](docs/decisions/) records each design decision. An accepted decision changes only through a new record that supersedes it.
3. Everything else, including the README, the docs, the port checklist, and the code, follows from those two.

When a change touches a decision, update the source document and every derived document in the same pull request, so they never drift apart.

## Taking part

Everyone who takes part follows [The Covenant](CODE_OF_CONDUCT.md), the project's code of conduct.

- Report bugs with the **Grievance** issue template, request features with the **Petition** template, and file work the maintainers have decided to do, such as docs, chores, refactors, and follow-ups, with the **Writ** template. Report security problems privately, as [SECURITY.md](SECURITY.md) describes, never in a public issue.
- Labels are plain, so anyone can filter on them ([ADR-0005](docs/decisions/0005-identity.md)): `bug`, `enhancement`, `documentation`, `build`, `ci`, `adr`, `evals`, `question`, `duplicate`, `invalid`, `wontfix`, `good first issue`, and `help wanted`.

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
- Everything a model reads, and everything that asks a person to act, is plain. The tribunal theme lives only where a person is informed ([ADR-0005](docs/decisions/0005-identity.md)).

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

After moving the repository to another directory, run `cargo clean` once.
Cargo reuses the builds from the old directory, and the integration tests' compiled-in path to `malefica` still names it, so they fail.

Continuous integration runs `cargo xtask ci` and reports the dependency policy again as its own `deny` check.
Pull requests run it on Linux x64 only, so they wait on no other runner.
Every push to `main`, a nightly run, and a manual run also check every platform [ADR-0021](docs/decisions/0021-supported-platforms.md) supports: `cargo xtask ci` on macOS arm64, and `cargo test` as the static musl builds Linux users get, on x64 and arm64.
A failure on `main` on any platform gets a `bug` issue and is fixed before the next release, which is cut only from a commit that passed on all of them.
The `Checks` check must pass before a pull request can merge.
It passes only when every `check` job, `commits`, `deny`, and `fuzz` passed, so a new job is required as soon as `Checks` needs it.
The `commits` job refuses a pull request that contains a merge commit.
Run a single step on its own with `cargo xtask check links`, `markdown`, `workflows`, `toolchain`, `coverage`, or `deny`, after `cargo xtask install-tools` has installed the tools.
`cargo xtask check` also runs Markdown lint with [rumdl](https://github.com/rvben/rumdl), the internal link check, and test coverage.
The Trials, the eval suite, join it once [#16](https://github.com/vixygrey/malefica-mcp/issues/16) builds them.
`rumdl` reads `.markdownlint.json` and the `<!-- markdownlint-disable MD013 -->` comment, so the Markdown rules are the markdownlint rules.
Coverage runs the tests under `cargo-llvm-cov` and requires 80% of lines overall and 95% of lines in business logic, which is everything under `crates/malefica/src/`.
Test files (`*_tests.rs`, `*_prop_tests.rs`, and `tests/`) are left out of both figures, and inline `#[cfg(test)]` modules count as code.
`cargo deny` applies `deny.toml`: no known vulnerabilities or yanked crates, only the MIT, Apache-2.0, and Unicode-3.0 licenses, apart from Zlib for `foldhash`, which reaches test builds alone, and crates.io as the only source.
It fetches the advisory database, so it is a step of `cargo xtask ci` rather than of `cargo xtask check`.
Every action in a workflow is pinned to a commit hash, and `cargo xtask check` fails if a workflow sets a tool version itself.
`cargo xtask check` also fails when a tracked file matches an ignore rule, which means it is generated or private, and names the command that untracks it.
`rust-toolchain.toml` pins the Rust release Malefica builds with, and `rust-version` in `Cargo.toml` is the oldest Rust it supports, raised only when the code needs a newer release.
`cargo xtask check` fails when the pin is not an exact release, or when `rust-version` is newer than the pin, which could not build the code.
`xtask/tools.toml` is the only place a tool version is written, and xtask runs only the copies it installed, refusing one at a different version.
Dependabot updates Cargo dependencies, GitHub Actions, and the Rust toolchain through `.github/dependabot.yml`, with a seven day cooldown that matches Cargo's.
It cannot update `xtask/tools.toml`, so a weekly job runs `cargo xtask outdated-tools`, which fails when a pin is behind a release that has cleared the dependency cooldown.
`xtask/tools.toml` also pins `actionlint`, which `cargo xtask check workflows` runs on every workflow and on the templates `malefica ci install` writes, with its shellcheck and pyflakes integrations off, so its findings never depend on what else is installed. `cargo xtask install-tools` builds it with `go install` and the `go` on `PATH`, so installing the tools needs Go.
`xtask/tools.toml` also pins the Go toolchain the verify gate's cross-language tests run, which CI installs with `actions/setup-go`; those tests also need `node` and `npm` and `python3` on `PATH`, as the CI runners have them.

`fuzz/` holds fuzz targets for the parsers that read hostile input, starting with evidence slices.
`cargo xtask fuzz` runs each for 60 seconds, or `cargo xtask fuzz <seconds>` for longer, with the `cargo-fuzz` and the nightly Rust that `xtask/tools.toml` pins; it installs the nightly with rustup, and nothing else builds with it.
CI's `fuzz` job runs it on every pull request, and the weekly workflow for 15 minutes a target.
When a target fails, it says where libFuzzer saved the input: copy it to `fuzz/regressions/<target>/`, fix the code, and commit both.
`cargo test` replays every seed and regression input with the stable compiler, so a fixed failure stays fixed.
`fuzz/` is its own workspace, so `cargo deny` and coverage do not cover it, and it ships nothing.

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
