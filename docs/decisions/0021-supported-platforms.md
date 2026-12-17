<!-- markdownlint-disable MD013 -->

# ADR-0021: Malefica ships for macOS arm64 and static musl Linux, and every platform passes CI before a release

**Status:** Accepted
**Date:** 2026-12-17, in UTC
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [#17](https://github.com/vixygrey/malefica-mcp/issues/17), [#22](https://github.com/vixygrey/malefica-mcp/issues/22), [#122](https://github.com/vixygrey/malefica-mcp/issues/122), [#123](https://github.com/vixygrey/malefica-mcp/issues/123), [#131](https://github.com/vixygrey/malefica-mcp/issues/131)

## Context

Malefica's platforms were decided only in section 0 of `docs/port-checklist.md`, which #22 deletes once the port is complete.
The README, `deny.toml`'s `[graph] targets`, and the release builds of #17 all rely on that list, and #122 showed it can be changed by an issue alone.

CI checked less than the list promised.
Read from `.github/workflows/ci.yml` on `main` at `e33486c`:

- Pull requests ran `cargo xtask ci` on `ubuntu-latest`, which is Linux x64 with glibc.
- Pushes to `main`, the nightly run, and manual runs added `macos-latest`, which is macOS arm64 (#123).
- Nothing built or tested Linux arm64, and nothing built or tested a musl binary, the form every Linux user gets.

A musl build is not only a packaging difference.
The gate runner starts every project command through the standard library's `Command` with `process_group(0)` (`crates/malefica/src/gate_runner.rs`), and the standard library implements process spawning on top of the C library, so glibc and musl builds take different paths at the point where Malefica observes an exit code.
Few differences are expected, but none had been checked.
Malefica's git hooks call the binary directly, so a broken build on a platform breaks every commit there.

GitHub hosts arm64 Linux runners (`ubuntu-24.04-arm`) beside its x64 ones, at the same size, checked against [GitHub's runner reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) on 2026-12-17.
Their image has the Node.js, npm, and Python the cross-language tests need, and Go comes from `actions/setup-go` as on the other runners.

## Decision

### 1. The supported platforms

| Platform | Ships as | CI runner |
| :--- | :--- | :--- |
| macOS arm64 | `aarch64-apple-darwin` | `macos-latest` |
| Linux x64 | `x86_64-unknown-linux-musl`, statically linked | `ubuntu-latest` |
| Linux arm64 | `aarch64-unknown-linux-musl`, statically linked | `ubuntu-24.04-arm` |

- Linux binaries are static musl builds, so one binary runs on any distribution, whatever its glibc.
- macOS x64 is not supported. Its native Intel runner was TrueNorth's slowest CI job, and Apple no longer sells Intel Macs.
- Native Windows is not supported yet, as in Hexward. The gate runner's process groups and the file boundary use Unix-only interfaces. Windows users run the Linux build for their machine under WSL.
- Supported means built, tested, and released. Adding or dropping a platform takes a new decision that supersedes this one, and `deny.toml`, the README, and CI follow it.

### 2. What CI checks on each platform

- **Every pull request:** `cargo xtask ci` on Linux x64, built against glibc as the runner's default target.
- **Every push to `main`, the nightly run, and manual runs**, in addition:
  - `cargo xtask ci` on macOS arm64;
  - `cargo test --locked --target <target>` for each musl target, on its runner, which tests the shipped crates under `crates/`. xtask ships nothing, and its tests need the pinned tools.
- The musl entries run only the tests.
  Formatting, lint, coverage, and the dependency policy read the source and the dependency graph, which do not change by platform, and `deny.toml` already covers every target.
- All of them are entries of the `check` job, so the `Checks` job that `protect-main` requires covers each one with no ruleset change.

### 3. Releases

- A release is cut only from a commit whose CI on `main` passed on every platform in section 1.
- A failure on `main` gets a `bug` issue and is fixed before the next release.
- #17's release rehearsal runs each packaged, signed binary on its platform before anything is published.
  CI checks the code on each platform; the rehearsal checks what people install.

## Consequences

- A break on Linux arm64 or under musl shows up on the commit that caused it, so there is nothing to bisect.
- Each commit on `main` runs two more jobs. GitHub's hosted runners are free for public repositories, and pull requests wait for none of them.
- A platform-specific break reaches `main` before anyone sees it, as on macOS since #123. `main` can then fail on one platform until it is fixed, and no release is cut from it.
- Pull requests still build against glibc, so a musl-only break shows up only after landing.
  Moving the pull request check to musl is left until the musl entries have a record, and until it is known whether coverage works for musl targets; that was not checked for this decision.
- Until #17's rehearsal exists, nothing checks the packaged binaries.
- Windows users depend on WSL.

## Alternatives considered

- **The release rehearsal alone.** It leaves Linux arm64 and musl unchecked until #17 exists, checks far less than the test suite, and finds a break at release time, possibly many commits after it landed.
- **Dropping Linux arm64**, as #122 once proposed for macOS. Hosted arm64 runners make it cheap to keep.
- **`cargo xtask ci` on every platform.** It repeats checks that do not change by platform, and installs the pinned tools on each runner.
- **Testing musl on pull requests now.** It may lose the coverage check, which was not measured for musl targets, so it waits for evidence.
- **glibc Linux binaries.** They need a glibc at least as new as the build machine's, so older distributions cannot run them.
