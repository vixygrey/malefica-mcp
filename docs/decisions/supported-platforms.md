---
status: accepted
area: platforms
scope: repo
---

# Supported platforms

Malefica ships for macOS arm64 and for statically linked musl Linux on x64 and arm64, over glibc Linux builds.
One Linux binary runs on any distribution, and every platform passes CI on `main` before a release.
The cost is no native Windows or Intel Mac support, and pull requests test only glibc Linux.

## Decision

| Platform | Ships as | CI runner |
| :--- | :--- | :--- |
| macOS arm64 | `aarch64-apple-darwin` | `macos-latest` |
| Linux x64 | `x86_64-unknown-linux-musl` | `ubuntu-latest` |
| Linux arm64 | `aarch64-unknown-linux-musl` | `ubuntu-24.04-arm` |

- Supported means built, tested, and released; `deny.toml`, the README, and CI follow this list. Windows users run the Linux build under WSL.
- Every pull request runs `cargo xtask ci` on Linux x64 with glibc.
- Pushes to `main`, the nightly run, and manual runs add `cargo xtask ci` on macOS arm64 and `cargo test --locked --target <target>` on each musl target's runner.
- A release is cut only from a commit whose CI on `main` passed on every platform. The [design](../design/supported-platforms.md#supported-platforms) has the rest.

## Options considered

- **Static musl Linux binaries (chosen):** they run on any distribution, whatever its glibc.
- **glibc Linux binaries:** they need a glibc at least as new as the build machine's.

## Consequences

- A musl-only or platform-specific break shows up only after it lands, and `main` can fail on one platform until it is fixed.

## History

- 2026-12-17: first recorded, from [ADR-0021](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0021-supported-platforms.md) (#131).
- 2026-12-19: moved from ADR-0021 to this topic file (#152).
