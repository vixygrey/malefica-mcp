---
status: built
decisions: [supported-platforms]
specs: []
---

# Supported platforms

<!-- markdownlint-disable MD013 -->

Supported means built, tested, and released ([supported-platforms](../decisions/supported-platforms.md)).

## The platforms

| Platform | Ships as | CI runner |
| :--- | :--- | :--- |
| macOS arm64 | `aarch64-apple-darwin` | `macos-latest` |
| Linux x64 | `x86_64-unknown-linux-musl`, statically linked | `ubuntu-latest` |
| Linux arm64 | `aarch64-unknown-linux-musl`, statically linked | `ubuntu-24.04-arm` |

- Linux binaries are static musl builds, so one binary runs on any distribution, whatever its glibc.
- macOS x64 is not supported. Its native Intel runner was TrueNorth's slowest CI job, and Apple no longer sells Intel Macs.
- Native Windows is not supported, as in Hexward, because the gate runner's process groups and the file boundary use Unix-only interfaces.
  Windows users run the Linux build for their machine under WSL.
- `deny.toml`'s `[graph] targets`, the README, and CI follow this list, and adding or dropping a platform changes [supported-platforms](../decisions/supported-platforms.md) first.
- The pull request workflows pin the `x86_64-unknown-linux-musl` archive ([pull-request-workflows.md](../pull-request-workflows.md)).

## What CI checks on each platform

- **Every pull request:** `cargo xtask ci` on Linux x64, built against glibc as the runner's default target.
- **Every push to `main`, the nightly run, and manual runs**, in addition:
  - `cargo xtask ci` on macOS arm64;
  - `cargo test --locked --target <target>` for each musl target, on its runner, which tests the shipped crates under `crates/`.
- The musl entries run only the tests.
  xtask ships nothing, and its tests need the pinned tools.
  Formatting, lint, coverage, and the dependency policy read the source and the dependency graph, which do not change by platform, and `deny.toml` already covers every target.
- All of them are entries of the `check` job, so the `Checks` job that `protect-main` requires covers each one with no ruleset change.
- A break on Linux arm64 or under musl shows up on the commit that caused it, so there is nothing to bisect.
- Each commit on `main` runs two more jobs.
  GitHub's hosted runners are free for public repositories, and pull requests wait for none of them.

Limits:

- A platform-specific break reaches `main` before anyone sees it, and `main` can fail on one platform until it is fixed.
- Pull requests build against glibc, so a musl-only break shows up only after landing.
  Moving the pull request check to musl waits until the musl entries have a record, and until it is known whether coverage works for musl targets, which has not been checked.

## Releases

- A release is cut only from a commit whose CI on `main` passed on every supported platform.
- A failure on `main` gets a `bug` issue and is fixed before the next release.
- The release rehearsal ([#17](https://github.com/vixygrey/malefica-mcp/issues/17)) runs each packaged, signed binary on its platform before anything is published.
  CI checks the code on each platform; the rehearsal checks what people install.
  Until the rehearsal exists, nothing checks the packaged binaries.
