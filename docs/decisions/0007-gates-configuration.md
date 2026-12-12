<!-- markdownlint-disable MD013 -->

# ADR-0007: `gates.toml` names the commands that produce evidence and the files they judge

**Status:** Accepted
**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0004](0004-project-trust.md), [ADR-0006](0006-many-agents.md)

## Context

Every gate Malefica runs comes from `.malefica/config/gates.toml`.
ADR-0003 protects the file, ADR-0004 decides when its commands may run, and ADR-0006 adds a queue whose wait limit belongs here, but no decision defines what the file holds.
TrueNorth's `gates.yml` held one verify command, a test template, and test-path globs. Its environment allowlist came from an environment variable, and a separate allowlist limited which binary a command could start.

Two parts of the file matter more than they look:

- **Commands.** Regulated teams often want more than tests as evidence, such as lint, type checks, or a security scan.
- **File classes.** They decide what counts as implementation. Reclassifying a source directory as "other" would exempt it from the edit check, the commit check, and the pull request check.

## Decision

### The file

```toml
version = 1

[verify]
timeout = "10m"

[[verify.command]]
name = "test"
run = "cargo test --locked"

[[verify.command]]
name = "lint"
run = "cargo clippy --locked -- -D warnings"

[test]
template = "cargo test --locked {name}"
timeout = "5m"

[files]
test = ["tests/**", "**/*_test.rs"]
build = ["Cargo.toml", "Cargo.lock", "build.rs"]
other = ["docs/**", "*.md"]

[environment]
allow = ["DATABASE_HOST"]

[queue]
max_wait = "15m"
```

- `version` is the schema version.
- `verify.command` is a named list. The verify gate runs every command in order, in the same worktree, and passes only when all of them pass. Each command's result is recorded separately in the `verify_gate` entry, so a reviewer sees which checks ran. A project that only runs tests lists one command.
- `verify.timeout` applies to each command. A command may set its own `timeout`.
- `test.template` is the command a TDD step runs. It must contain `{file}` or `{name}`, so it runs only the selected test.
- `files.test`, `files.build`, and `files.other` replace Malefica's defaults for those classes. `other` covers files no check judges, such as documentation. Everything else outside `.malefica/` is implementation.
- `environment.allow` adds variable names a gate may inherit, on top of a small default set. Credential-like names are rejected.
- `queue.max_wait` is how long a run waits for the per-worktree gate queue before giving up (ADR-0006). The wait does not count against any timeout.

The file is parsed with the `toml` crate into typed structs and validated against a published schema. Unknown keys, unknown versions, and invalid values are rejected with the key and the reason, and nothing is partially applied.

`init` detects the commands from the project, for example `cargo test`, `npm test`, `pytest`, or `go test`, and writes the matching defaults.

### What trust covers

Trust (ADR-0004) covers everything that decides what runs: every `verify.command`, `test.template`, and `environment.allow`.
Changing any of them needs trust again.
Timeouts, the queue limit, and file classes run nothing, so changing them does not.

### What is dropped

TrueNorth's leading-binary allowlist is gone.
It only checked the first word of a command run through a shell, so it was never a boundary, and trust now covers the exact commands.

### File classes are guarded

File classes follow every settings protection in ADR-0003: they are read only from the committed tree, a change to them is a commit on its own, and the pull request check uses the base branch's classes.
On top of that, the adoption report and the pull request check name every path that a change to `files` moves out of the implementation class, whether into `test`, `build`, or `other`, so a reviewer cannot miss a directory being exempted.

## Consequences

- A project can make lint, type checks, or a security scan part of its evidence, and the record shows each one.
- A verify gate with several commands takes as long as all of them. Projects choose what the gate covers, and fast checks belong in Hexward's feedback commands or the host, not here (Hexward ADR-0017).
- Editing a timeout or a file class never asks for trust, but a file class change is called out to reviewers.
- The schema is published, so editors and CI can validate the file before Malefica reads it.
