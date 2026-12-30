<!-- markdownlint-disable MD013 -->

# Repository tooling

The details behind `cargo xtask ci`, for contributors changing the checks, the pinned tools, or the fuzz targets.
[CONTRIBUTING.md](../CONTRIBUTING.md#checks) has the short version.

## Checks

After moving the repository to another directory, run `cargo clean` once.
Cargo reuses the builds from the old directory, and the integration tests' compiled-in path to `malefica` still names it, so they fail.

Continuous integration runs `cargo xtask ci` and reports the dependency policy again as its own `deny` check.
Pull requests run it on Linux x64 only, so they wait on no other runner.
Every push to `main`, a nightly run, and a manual run also check every platform [supported-platforms](decisions/supported-platforms.md) supports: `cargo xtask ci` on macOS arm64, and `cargo test` as the static musl builds Linux users get, on x64 and arm64.
A failure on `main` on any platform gets a `bug` issue and is fixed before the next release, which is cut only from a commit that passed on all of them.
The `Checks` check must pass before a pull request can merge.
It passes only when every `check` job, `commits`, `deny`, and `fuzz` passed, so a new job is required as soon as `Checks` needs it.
The `commits` job refuses a pull request that contains a merge commit.
Run a single step on its own with `cargo xtask check links`, `markdown`, `workflows`, `toolchain`, `hedgewitch`, `coverage`, or `deny`, after `cargo xtask install-tools` has installed the tools.
`cargo xtask check` also runs Markdown lint with [rumdl](https://github.com/rvben/rumdl), the internal link check, Hedgewitch's `tend`, and test coverage.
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
Dependabot doesn't hold Rust releases back for that cooldown, so a toolchain pull request is merged only once its release is seven days old, as Muniment's [dependency-cooldown](https://github.com/vixygrey/muniment/blob/main/docs/decisions/dependency-cooldown.md) record says.
It cannot update `xtask/tools.toml`, so a weekly job runs `cargo xtask outdated-tools`, which fails when a pin is behind a release that has cleared the dependency cooldown.
`xtask/tools.toml` also pins `actionlint`, which `cargo xtask check workflows` runs on every workflow and on the templates `malefica ci install` writes, with its shellcheck and pyflakes integrations off, so its findings never depend on what else is installed.
`cargo xtask install-tools` builds it with `go install` and the `go` on `PATH`, so installing the tools needs Go.
`xtask/tools.toml` also pins the Go toolchain the verify gate's cross-language tests run, which CI installs with `actions/setup-go`, and the Node they and other tests run, which CI installs with `actions/setup-node`.
The host adapter tests, `crates/malefica-cli/tests/host_adapters.rs`, load the TypeScript adapters in that Node, which must strip TypeScript types itself; the cross-language tests and the `init` test that shows detection runs nothing run its `npm`.
The cross-language tests also need `python3` on `PATH`, as the CI runners have it.
`cargo xtask outdated-tools` compares the Node pin with Node's long-term support releases, so the pin never moves to a current or pre-release line.
The hook manager tests, `crates/malefica-cli/tests/hook_managers.rs`, run Malefica's hooks from husky, lefthook, and the pre-commit framework, at the versions `xtask/tools.toml` pins ([#144](https://github.com/vixygrey/malefica-mcp/issues/144)).
lefthook is a Go program, pinned and built like `actionlint`.
husky and pre-commit are pinned under `[downloads]` by version and the SHA-256 of one release file: husky's npm tarball, which has no dependencies, and pre-commit's zip application, which bundles its own.
`cargo xtask install-tools` fetches each with curl over HTTPS only and keeps it only when the digest matches, so a changed release file fails the install instead of running.
They run on the system's `node` and `python3`.
Without them the hook manager tests fail and say to run `cargo xtask install-tools lefthook husky pre-commit`, which the musl entries in CI run before their tests.
When `cargo xtask outdated-tools` reports a newer husky or pre-commit, update its `sha256` with its `version`.

`cargo xtask check hedgewitch` runs [Hedgewitch](https://github.com/vixygrey/hedgewitch)'s `tend` on the decision records and the specs ([#182](https://github.com/vixygrey/malefica-mcp/issues/182)).
It checks the records' format, length, and index, the specs' format, and every link into them, as Muniment's [decision-records](https://github.com/vixygrey/muniment/blob/main/docs/decisions/decision-records.md) and [specs](https://github.com/vixygrey/muniment/blob/main/docs/decisions/specs.md) require.
Every spec is anchored, so it also gets two inputs:

- The test list, from `cargo test --workspace --locked -- --list --format terse`, so every `Test:` must name a test the workspace has.
- The base, `origin/main`, so a change since the merge base that touches a spec's `paths` must touch the spec too.
  `tend` compares commits, so it judges committed changes, not uncommitted ones.
  The check fails, saying what to fetch, when the clone has no `origin/main` or not enough history to reach the merge base, and CI's `check` job fetches the whole history for it.

Its problems fail the check, and its warnings, such as a vague word with no number nearby, are printed without failing it, as `tend` treats them.
It also prints `tend`'s summary line, such as `17 decision records and 4 specs, all in order.`, after the warnings, whether the check passes or fails, so the log shows what was checked ([#186](https://github.com/vixygrey/malefica-mcp/issues/186)).
Each line is prefixed `hedgewitch: `, and the problems follow as findings, with the other checks', at the end.
Hedgewitch is not on crates.io yet, and its releases have Linux binaries only, while `cargo xtask ci` also runs on macOS.
So `xtask/tools.toml` pins it under `[git-tools]` by release and by the full commit its release tag names, and `cargo xtask install-tools` builds it with `cargo install --git --rev --locked`.
`cargo xtask outdated-tools` reports a newer release, a tag that no longer names the pinned commit, and the day it reaches crates.io, when the pin moves to `[tools]`.

## Fuzzing

`fuzz/` holds fuzz targets for the parsers that read hostile input, starting with evidence slices.
`cargo xtask fuzz` runs each for 60 seconds, or `cargo xtask fuzz <seconds>` for longer, with the `cargo-fuzz` and the nightly Rust that `xtask/tools.toml` pins; it installs the nightly with rustup, and nothing else builds with it.
CI's `fuzz` job runs it on every pull request, and the weekly workflow for 15 minutes a target.
When a target fails, it says where libFuzzer saved the input: copy it to `fuzz/regressions/<target>/`, fix the code, and commit both.
`cargo test` replays every seed and regression input with the stable compiler, so a fixed failure stays fixed.
`fuzz/` is its own workspace, so `cargo deny` and coverage do not cover it, and it ships nothing.
