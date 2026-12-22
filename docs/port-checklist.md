<!-- markdownlint-disable MD013 -->

# Malefica port checklist

From `vixygrey/truenorth-mcp` at `24e28f7` to a new `vixygrey/malefica-mcp`.
This checklist is temporary. The work runs through GitHub issues, one per area, and this file is their detailed reference.
When the port is complete, a final pull request deletes it, removes the links to it, and tags that commit `port-complete`, so it stays findable in history.

The tracking issue is #3. Each area has its own issue:

| Area | Issue |
| :--- | :--- |
| Workspace and repository tooling (sections 0 and 1) | #4 |
| Core files that need no new behavior (section 2, first two tiers) | #5 |
| Adapting the ported core (section 2, "Port and adapt") | #6 |
| The evidence record ([evidence-record](decisions/evidence-record.md)) | #7 |
| `gates.toml` and the gate queue ([gates-configuration](decisions/gates-configuration.md), [many-agents](decisions/many-agents.md)) | #8 |
| What a failed gate's result shows (an ADR to write) | #88 |
| Project trust ([project-trust](decisions/project-trust.md)) | #9 |
| Many agents ([many-agents](decisions/many-agents.md)) | #10 |
| Whether open TDD cycles expire (an ADR to write) | #99 |
| Evidence slices and the pull request check ([evidence-slices](decisions/evidence-slices.md)) | #11 |
| `rules.toml` read from the base (part of #11) | #105 |
| Writing, reading, and merging slices (part of #11) | #106 |
| `check-pr` judging a pull request's final code (part of #11) | #107 |
| The adoption report (part of #11) | #108 |
| `ci install` and the pull request workflows (part of #11) | #109 |
| `init`, `check-config`, and the git hooks | #12 |
| Branch protection check and token guidance ([branch-protection](decisions/branch-protection.md)) | #29 |
| Signing the pull request check's result ([pull-request-check](decisions/pull-request-check.md)) | #44 |
| The key that signs chain heads ([#40](https://github.com/vixygrey/malefica-mcp/issues/40), to write) | #40 |
| Signing with a project KMS key ([pull-request-check](decisions/pull-request-check.md), waiting for demand) | #42 |
| Signing through GitHub's Sigstore instance ([pull-request-check](decisions/pull-request-check.md), a spike) | #45 |
| Signing results for pull requests from forks ([pull-request-check](decisions/pull-request-check.md), waiting) | #47 |
| Specification pages at `malefica-mcp.dev` ([pull-request-check](decisions/pull-request-check.md)) | #46 |
| The MCP tools and server instructions | #13 |
| The traceability report, `malefica_trace_report` | #103 |
| Host edit hooks, including Antigravity | #14 |
| The skills | #15 |
| The Trials (section 3, eval scenarios) | #16 |
| Releases, npm, and the Homebrew tap (section 3) | #17 |
| MCP client certification (section 3) | #18 |
| Before-red edits in `#[cfg(test)]` (deferred) | #19 |
| Hexward edits from its evidence export (later phase) | #20 |
| Archiving TrueNorth (section 7) | #21 |
| Deprecating `truenorth-mcp` on npm (section 7) | #101 |
| Deleting this checklist | #22 |
| Updating Hexward (section 6) | vixygrey/hexward-mcp#176 |
Every item says what it is for, so you can judge it without opening the file.
Paths are TrueNorth paths unless noted.
Work top to bottom. TrueNorth was archived before the port finished, because nothing left to port needs it writable: an archived repository can still be read and cloned (section 7).

Themed names appear in brackets after the plain name, for example "the verify gate [the Ordeal]".
They are for reader-facing text only: the README, the docs, the site, CLI help, and titles.
Code, file names, IDs, tool names, and anything a model reads stay plain (shared identity rules 1 and 2).
Section 8 lists every themed name in one place.

## 0. Decide before the first commit

- [x] **License: `MIT OR Apache-2.0`, as in Hexward.** Authorship checked on 2026-12-12 against TrueNorth's full history: every runtime, adapter, npm, eval, compatibility, and certification file to be ported was written by Grey Vixfen alone. The only co-author trailer is the Oh My Pi agent, which is a tool, not a contributor. TrueNorth's workflows include commits by Daniel VM and Dependabot, so they are rewritten fresh rather than copied, as the fresh baseline already says.
- [ ] **Executable and commands.** What people type and what hosts call. To match Hexward, the executable is `malefica`. Commands people run: `init` [`convene`], `check-config` [`examine`], `trust`, `record anchor`, `record verify`, `evidence commit` ([git-only](decisions/git-only.md)), and `ci install`. Commands other programs call, with no themed alias (rule 5): `mcp` (the MCP server), `hook pre-commit`, `hook commit-msg`, `hook post-commit` ([evidence-slices](decisions/evidence-slices.md)), `hook pre-push` ([git-only](decisions/git-only.md)), `check-edit`, `check-pr`, and `ci verify` (the test workflow's command, #133). The npm package stays `malefica-mcp`, so `npx -y malefica-mcp mcp` works.
- [x] **Layout.** Makes the two sibling repositories familiar to anyone who knows one. Mirror Hexward: a Cargo workspace under `crates/` (start with `malefica` for the library and `malefica-cli` for the binary), `xtask/` for repository checks, `docs/decisions/`, `docs/vision.md`, and `AGENTS.md`.
- [x] **[evidence-record](decisions/evidence-record.md), the evidence record [the Dossier] (accepted).** The record is the product's core, so its format is decided before any code writes it. A local, hash-chained log modeled on Hexward's logbook, with field-level selective disclosure and commit trailers.
- [x] **[evidence-slices](decisions/evidence-slices.md), evidence slices (accepted).** How reviewers see the evidence behind each commit without leaking uncommitted files, and how settings and gate commands are protected from agents.
- [x] **[project-trust](decisions/project-trust.md), project trust (accepted).** Malefica runs no command from `gates.toml` until the developer trusts it, so a cloned repository cannot use Malefica to get around the host's command approval.
- [x] **[identity](decisions/identity.md), identity (accepted).** Keeps Malefica and Hexward speaking one language: identifiers, registers, the lexicon, commands, community, release names, and the 11 shared identity rules.
- [x] **[many-agents](decisions/many-agents.md), many agents (accepted).** Lets parallel agents work in separate worktrees or one, with no writer lease, cycles scoped to declared files, runs invalidated by concurrent edits, a gate queue per worktree, and session attribution.
- [x] **[gates-configuration](decisions/gates-configuration.md), `gates.toml` (accepted).** The named verify commands, the test template, file classes, the environment allowlist, and the queue limit, with what trust covers and how file classes are guarded.

### The fresh baseline

Nothing is carried over because TrueNorth used it.
Check each item at its latest stable release when the port starts, and keep it only if it still earns its place.
Versions below are as of December 2026, so recheck them at port time.

| Area | TrueNorth | Malefica |
| :--- | :--- | :--- |
| Rust toolchain | 1.88, pinned | The latest stable (1.100 as of November 2026), and bump Hexward to match ([hexward-mcp#175](https://github.com/vixygrey/hexward-mcp/issues/175)). Turn on Cargo's dependency cooldowns, which 1.100 added, for supply-chain safety. |
| Edition and workspace | Edition 2024, single crate | Edition 2024, resolver 3, a workspace with shared lints, as in Hexward. |
| MCP SDK and protocol | `rmcp` 3.4, pre-2026-07-28 protocol | The latest `rmcp` that implements 2026-07-28, which removed the `initialize` handshake. Same SDK as Hexward. Check its conformance results for 2026-07-28 before committing. Decided. |
| MCP features | Unstructured results | Structured tool output with output schemas for receipts, the tasks extension for long gate runs, caching hints on list results. Server instructions move to `server/discover`. |
| CLI parsing | Hand-written | `clap`, as in Hexward. |
| Configuration | YAML via `saneyaml`, pinned, in a legacy YAML 1.1 mode | TOML via `toml`, as in Hexward's [config](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/config.md). |
| Process groups and timeouts | `wait-timeout` and raw `libc` calls | `rustix` for process groups, which wraps the same calls safely. Decided. |
| Git access | Shelling out to `git` | Keep shelling out to `git`. Blob IDs must pass through the project's git filters (line endings, LFS) to match commits, and signature checks and user config must behave exactly as git does. Decided. |
| JSON | `serde_json` with `preserve_order` | `serde_json`, plus an RFC 8785 canonicalizer for the record's hashing ([evidence-record](decisions/evidence-record.md)). Drop `preserve_order` unless something needs it. |
| Hashing | `sha2` | `sha2` at its latest. Read blob IDs from git, so SHA-256 repositories work too. |
| Time and randomness | None | `jiff` for UTC dates, and `getrandom` for salts and chain IDs. |
| Errors and logging | `anyhow`, `thiserror`, `tracing` | `thiserror` in the library, `tracing` to stderr, since the 2026-07-28 spec deprecates protocol logging. |
| Dropped | `notify`, `pulldown-cmark` | They served the watcher and the skill catalog. |
| Tests | `proptest` | `proptest`, plus `insta` for snapshot tests of generated files such as the workflows from `ci install`. |
| npm launcher | Node 18 and later | Node 22 and later, the oldest line still supported. Keep platform packages as optional dependencies, so installing runs no scripts and downloads nothing. |
| Repository tooling | Node scripts, Prettier | Rust `xtask` for repository checks and the eval harness, as in Hexward. Node stays only where the npm launcher and the MCP Inspector need it. |
| Release | Custom workflows and scripts | One release system, rebuilt fresh: GitHub releases with signed attestations and SBOMs, per-platform npm packages that are the signed binaries (installing runs no scripts), and a Homebrew formula generated by `xtask`. No `dist`, no shell installer. Decided. |
| Platforms | macOS arm64 and x64, Linux arm64 and x64 (glibc) | macOS arm64, and static musl Linux binaries for x64 and arm64 that run on any distribution. macOS x64 is dropped: its native Intel runner was TrueNorth's slowest CI job. Native Windows comes later, as in Hexward, with WSL until then. Decided, and recorded in [supported-platforms](decisions/supported-platforms.md). |

## 1. Repository skeleton

| Item | What it is for |
| :--- | :--- |
| Repository description | The first line anyone sees: "⚖️ Proof, not testimony. Agents testify. Malefica observes. A verification and provenance layer for agent-written code." |
| `docs/decisions/0001-verification-and-provenance-layer.md` through `0007` (accepted) | Records what Malefica is and is not, and the scope test every feature must pass. |
| `docs/decisions/README.md` [Edicts] (drafted) | The index of decisions, in Hexward's format. Hexward titles its index "Pacts", so Malefica's is "Edicts". |
| `docs/vision.md` (drafted, moved from `VISION.md` in #68) | The why, for people deciding whether to use or contribute. Includes "What Malefica is not", mirroring [verification-and-provenance-layer](decisions/verification-and-provenance-layer.md). |
| `AGENTS.md` (drafted) | Instructions for coding agents working on this repository: working rules, writing style, and the shared identity rules ([identity](decisions/identity.md)). There is no `CONVENTIONS.md`, as in Hexward. |
| `README.md` (drafted) | The front page: what Malefica does, examples of what developers, agents, and reviewers see, install, the tribunal lexicon, the roadmap, and Hexward. The masthead is the estate artwork in [.assets/](../.assets/BRAND.md), shared with Briarcrypt and Hexward. |
| `CONTRIBUTING.md` (drafted) | How to contribute. Governance folds in from the start, so there is no separate `GOVERNANCE.md`. |
| `SECURITY.md` (drafted) | How to report a vulnerability privately. Strict register, no themed words. |
| `CODE_OF_CONDUCT.md` [The Covenant] (drafted) | Community standards, based on the Contributor Covenant with attribution. |
| Issue templates [Grievance, Petition] (drafted) | Structured bug reports and feature requests. Template names are themed, labels stay plain. |
| `rust-toolchain.toml` | Pins the Rust version so every build uses the same compiler. Pin the latest stable release, not TrueNorth's 1.88. |
| `deny.toml` | `cargo-deny` policy: blocks dependencies with known vulnerabilities, disallowed licenses, or unknown sources. Rewrite it for the current `cargo-deny` and Malefica's license, rather than porting TrueNorth's. |
| Coverage policy | The minimum test coverage CI enforces. Keep the thresholds (80% overall, 95% for business logic), enforced from `xtask` with `cargo-llvm-cov`, not TrueNorth's YAML file and Node scripts. |
| `.editorconfig`, `.markdownlint.json`, `clippy.toml`, `.cargo/config.toml` | Consistent formatting and lints. Start from Hexward's files, not TrueNorth's Prettier setup. |

## 2. Port the evidence core

Almost nothing can be copied and left alone.
Even files with no behavior to change carry TrueNorth's names, its `.agent/` paths, its issue numbers, and references to its specs.
So the port has three tiers: copy as is, copy and rename, and adapt.

**Rules for every ported file:**

- Rename `truenorth`/`TRUENORTH_`/`truenorth-mcp` to `malefica`/`MALEFICA_`/`malefica`, and `.agent/` to `.malefica/`, in code, strings, comments, and tests.
- Remove TrueNorth issue numbers such as `(#692)` and spec references such as `Requirement 3.2`, `Design: Part II §5`, and `Property 2`. In the new repository they point at nothing, or at the wrong issue. Where the history matters, cite a Malefica ADR, or link the archived issue in full (`vixygrey/truenorth-mcp#692`).
- Check every user-facing message against the identity rules: plain, strict register, and naming only commands and files that exist in Malefica.
- Port each file's `*_tests.rs` and `*_prop_tests.rs` with it, under the same rules.

### Copy as is

These three have no TrueNorth names, paths, references, or crate dependencies.

| TrueNorth path | What it is for |
| :--- | :--- |
| `runtime/src/engine/gate_diagnostics.rs` | Keeps a short, useful excerpt of a failed gate's output for the agent, without storing raw command output. |
| `runtime/src/engine/regex_util.rs` | Builds fixed regular expressions in one place, so no other module needs a panic path. |
| `runtime/src/engine/digest.rs` | SHA-256 digests for receipts, the tamper checks, and the record. |

### Copy and rename

Behavior stays the same. Only names, paths, messages, and comments change, under the rules above.

| TrueNorth path | What it is for | What needs renaming or removing |
| :--- | :--- | :--- |
| `runtime/src/engine/tdd.rs` | Defines the TDD steps [the Inquisition: Accusation, Vindication, Purification] and the legal moves between them. | TrueNorth spec references in comments only. |
| `runtime/src/engine/test_integrity.rs` | The tamper checks: notices a test deleted, skipped, or shrunk between red and green. | Issue numbers in comments. Also fix its fail-open handling: a failed `git ls-files` became an empty list, a non-UTF-8 file was skipped, and a failed `HEAD` lookup counted as zero markers. Each now returns an error, or reads the file with invalid bytes replaced. |
| `runtime/src/engine/test_selector.rs` | Turns the agent's choice of test file and test name into the committed test command, quoting each value so the agent cannot inject shell syntax. | The `gates.toml` path in an error message and the module docs. Issue numbers. Lands after `config.rs`, which provides `is_secret_path`. Lands in #6, with `config.rs`. |
| `runtime/src/engine/edit_payload.rs` | Reads which files an edit will touch from each agent host's hook payload, so the edit check works across hosts. | The binary name in docs and an error message. Also recheck each host's current payload format against its docs, since hosts change these. Add Antigravity's payload: `toolCall.name` and `toolCall.args.Path`. Add whatever Hexward's contract settles on ([hexward-mcp#176](https://github.com/vixygrey/hexward-mcp/issues/176)): the paths field of its `edit` calls, or the payload of its pre-apply check, so the edit check covers edits made through Hexward ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)). #5 ports the file renamed only, and #14 does the payload recheck and Antigravity. The payloads were rechecked in #172, which also reads the host session ID (#171). Antigravity's landed in #173, with `conversationId` as its session. |
| `runtime/src/isolated_process_tests.rs` | Runs tests that change environment variables in a separate process, so they cannot affect tests running in parallel. | The child environment variable `TRUENORTH_ISOLATED_TEST`. Lands in #8, with its first user, the gate environment tests. Malefica's config tests need no isolated process, because the root comes from git, not an environment variable. Not ported: its only user was the environment override test, and the gate environment now takes its values from a lookup the caller passes, so no test changes the process environment. |
| `runtime/adapters/*` | The host hook files that run the edit check [the edit Interdict] before Claude Code, Codex, Copilot CLI, OpenCode, Pi, and Oh My Pi edit a file. Antigravity is added new (see Write new). | The binary name and command inside each file, not only the file names. If hexward-mcp#176 settles on a paths field, add a matcher for Hexward's `edit` tool on hosts that support hooks on MCP tools. Then re-certify each host, with and without Hexward installed. Lands in #14, because each adapter calls `malefica check-edit`. Landed in #172 in `crates/malefica/adapters/`, rewritten for each host's current hook contract: OpenCode's for its current plugin API, Claude Code's matching `NotebookEdit` instead of the retired `MultiEdit`, and every adapter letting the edit run with a warning when `check-edit` cannot start (host-adapters). Hexward's edits are checked through its pre-apply checks instead of a paths field (#174). |

### Port and adapt

These files change behavior, or depend on TrueNorth code that is not coming over.

| TrueNorth path | What it is for | What changes |
| :--- | :--- | :--- |
| `runtime/src/engine/file_class.rs` | Classifies each file as test, build, implementation, or other. The commit and edit checks decide by what a file is, not by what the agent calls the change. | Lands in #8, not as copy and rename. [gates-configuration](decisions/gates-configuration.md) lets `files.test`, `files.build`, and `files.other` each replace the defaults, where TrueNorth lets only test patterns be replaced, and [gates-configuration](decisions/gates-configuration.md)'s rule for files that match no class differs from TrueNorth's extension rule. [file-classes](decisions/file-classes.md) (#53) settles the defaults, the precedence, and what judges `build` files. Also: `.agent/` becomes `.malefica/` in the "other" class. This one matters: committed slices live under `.malefica/evidence/` and must never count as implementation. Paths in docs and tests. Drop its three `.expect` calls. Landed in #8 as `file_class.rs`, with its matcher in `file_pattern.rs`, which replaces TrueNorth's `glob_regex` with the version 1 pattern rules; `docs/formats/gates.md` describes both. |
| `runtime/src/engine/gate_runner.rs` | Runs a gate command with a time limit and kills its whole process group on timeout, so a stray background process cannot outlive the gate. This is where the server observes the exit code itself. | Lands in #8, not as copy and rename. [gates-configuration](decisions/gates-configuration.md) removes the leading-binary command allowlist the runner enforces, `rustix` replaces `wait-timeout` and the raw `libc` calls (fresh baseline), and the runner owns `GateExecutionConfig`, built from `gates.toml`. Also: Comments name `truenorth_verify_gate`, `truenorth_tdd_cycle`, and the lifecycle phase input. TrueNorth spec references. The test environment variable `TRUENORTH_TEST_FLAG`. Landed in #8 as `gate_runner.rs`. It learns that the command exited without reaping it (`waitid` with `WNOWAIT`), so the process group ID cannot be reused before the group is signalled. It also kills any process left in the group after a normal exit, which TrueNorth did not: such a process could change the worktree after its content was recorded, and held the error pipe open, so the gate hung until it ended. Standard error keeps a bounded tail, redacted, and failures to read or wait are typed errors instead of empty output. |
| `runtime/src/config.rs` and `config_tests.rs` | Repository root resolution, the secret-file denylist, the default gate timeout, and `GateExecutionConfig`, which several ported files need. `GateExecutionConfig` moves to #8 with the gate runner. Missing from earlier versions of this checklist. | Port those four pieces. Drop `VERIFY_CMD_ENV` and `verify_command()` ([settings-from-the-base](decisions/settings-from-the-base.md)), `GIT_SCOPE_DIRS` and `MAX_READ_SKILL_BYTES` (catalog tools), and the comments about porting upstream `config.ts`. Lands in #6, which keeps repository root resolution, now through git, and the secret denylist. The default gate timeout moves to #8 with the `gates.toml` defaults. |
| `runtime/src/config/gate_environment.rs` | Limits which environment variables a gate inherits, and rejects credential-like names, so a gate cannot leak secrets or be steered through its environment. | `TRUENORTH_GATE_ENV_ALLOWLIST` is an environment override, which [settings-from-the-base](decisions/settings-from-the-base.md) rules out: anything that sets the server's environment, such as an agent-edited `.mcp.json`, could widen what a gate inherits. Move the extra allowlist into the committed `gates.toml`. Reserve the `MALEFICA_` prefix instead of `TRUENORTH_`. Lands in #8. Landed in #8 as `gate_environment.rs`, built from `environment.allow`. Values come from a lookup the caller passes, so the tests set no process environment. |
| `runtime/src/engine/gates_config.rs` | Reads the verify command and the TDD test template from `gates.toml` at the base branch ([settings-from-the-base](decisions/settings-from-the-base.md)), so the project chooses the commands and the agent cannot. | Rewrite for [gates-configuration](decisions/gates-configuration.md)'s TOML schema: named verify commands, the test template, file classes, the environment allowlist, and the queue limit. Remove the `TRUENORTH_VERIFY_CMD` and `TRUENORTH_TEST_CMD` overrides ([evidence-slices](decisions/evidence-slices.md)). Read `rules.toml` the same way, from `HEAD`. Drop the leading-binary allowlist. Lands in #8. Landed in #8 as `gates_config.rs`, which walks the TOML by hand so every problem names its key and all are reported at once, and `base_config.rs`, which reads `.malefica/config/` at the base commit ([settings-from-the-base](decisions/settings-from-the-base.md) replaces "from `HEAD`" above) and reports settings that differ on `HEAD` as pending. `rules.toml` comes from the same read; its schema is #12's. `docs/formats/gates.md` specifies the file, and `docs/gates.schema.json` publishes it. The test template is also checked for placeholders inside quotes, where the selector's own quotes would end early. |
| `runtime/src/engine/commit_check.rs` | The commit check [the commit Interdict]: blocks a commit that changes implementation, test, or build files unless a passing run observed them ([evidence-record](decisions/evidence-record.md), [file-classes](decisions/file-classes.md)). | Move it to `pre-commit`. Check committed content against the record's tested content ([evidence-record](decisions/evidence-record.md)). Refuse settings changes mixed with other files ([evidence-slices](decisions/evidence-slices.md)). Its messages name `truenorth_tdd_cycle`. Lands in #10. Landed in #10 as `commit_check.rs`, a library function #12's `hook pre-commit` calls. Only runs under the base's current trusted commands count. TrueNorth's merge, revert, trunk-branch, and detached-`HEAD` exemptions are gone; only a base with no settings yet is exempt. |
| `runtime/src/engine/git_hooks.rs` | Reports whether the git hooks are installed and active, for `check-config`. | It checks `commit-msg` and `post-merge` (branch cleanup, which is gone) in `.githooks/`, and its messages suggest `truenorth-mcp upgrade`, which won't exist. Rework it for `pre-commit` and `commit-msg`, and for projects that call Malefica from their own hook manager ([evidence-slices](decisions/evidence-slices.md)). Lands in #12. |
| `runtime/src/tools/receipt.rs` | The receipt [a Verdict] every gate and TDD step returns: status, exit code, duration, and where the command came from. | The gate receipt type lands in #7 as `record_entry::GateReceipt`, without `command_source` and with the command's name and the gate queue wait. Tool results carry the entry's `seq` and `hash` beside it ([evidence-record](decisions/evidence-record.md)). `GateReceipt::observed`, which needs the gate runner, landed in #8: a command a signal ended is a failure for every expectation, as TrueNorth's red step required an exit code. `OperationReceipt`, `attach`, and the request correlation digest are not ported: they served cockpit tools and need the MCP SDK, and #13 builds tool results. Its tests use `truenorth_record_task`, `release-plan.json`, and `state.json`, so they are rewritten. |
| `runtime/src/tools/result.rs` | Keeps tool results within a size budget without silently cutting them off. | Remove the `features` dependency and keep only the size cap. Lands in #13, with the MCP server, because it builds MCP results and needs the MCP SDK. Landed in #13 as `mcp/reply.rs`: the cap is 25,000 tokens at four characters each, counts the summary and the structured content, and refuses with what to do next instead of returning a JSON-RPC error. |
| `runtime/src/tools/tdd.rs` | The TDD tool [the Inquisition]: runs one red, green, or refactor step, requiring red to fail and green to pass. | TDD step state lives in the cockpit's `state.json`. Derive it from the evidence record instead ([evidence-record](decisions/evidence-record.md)). Append every step to the record, pass or fail. Make the red step's file list required, and record content at start and end ([many-agents](decisions/many-agents.md)). Lands in #10. Landed in #10 as `tdd_step.rs`, a library function #13 makes the MCP tool. The grouping key and red's files are required, green and refactor must be given red's test again ([red-records](decisions/red-records.md)), refactor runs the test template like green, and the tamper checks run before the command. |
| `runtime/src/engine/edit_check.rs` | The edit check [the edit Interdict]: blocks an edit to implementation code unless a TDD cycle is at red or green, so code is written only to pass a test seen failing. | Derive TDD state from the record ([evidence-record](decisions/evidence-record.md)). Allow an edit only when an open cycle covers that file ([many-agents](decisions/many-agents.md)). Refuse edits to the protected paths: all of `.malefica/` ([protected-directory](decisions/protected-directory.md), which widened the protection from `.malefica/config/` and `.malefica/evidence/` alone), and `.git/` and `.jj/` ([git-only](decisions/git-only.md)). Lands in #10. Landed in #10 as `edit_check.rs`, which `malefica check-edit` calls since #171, in `check_edit.rs`. Paths are judged by the file they reach on disk, so a symbolic link or a case variant on macOS cannot change a file's class, and a path inside the repository it cannot resolve is refused, where TrueNorth treated it as outside. There is no `inline_tests` setting (#19). |
| `runtime/src/tools/gates.rs` | The verify gate [the Ordeal]: runs the committed verify commands and reports each observed result. | Drop the `phase` input and the `features` dependency. Append every run to the record. Lands in #8. Landed in #9 as `verify_gate.rs`, a library function that checks trust first, because #8's scope change moved it there; #13 makes it the MCP tool. It runs every command even after one fails, and a commit or checkout during the run counts as a change. |
| `runtime/src/engine/evidence.rs` | Today it records the last commit at which green or verify passed, so the commit check can tell whether evidence is current. | Replaced by the evidence record from [evidence-record](decisions/evidence-record.md) (`record_hash`, `record_entry`, `record_store`), keeping the logic that ties evidence to `HEAD`. Lands in #7. |
| `runtime/src/engine/agent_ws/fs_boundary.rs` and the `write_under_agent` guard | Ensures Malefica writes only inside its own workspace and never follows a symlink out of the repository. | Port these pieces only, not the layout contract. Point them at `.malefica/`. Lands in #6. Uses `rustix`, not raw `libc`. Also refuses to read or write `.malefica/config/` in any ASCII case, so settings come only from a commit ([settings-from-the-base](decisions/settings-from-the-base.md)), and limits the names it writes to ASCII letters, digits, `.`, `_`, and `-`. |
| `runtime/src/engine/adapters.rs` | Embeds the host hook files in the binary and installs them, so the shipped files are the tested files. | Depends on `agent_ws`, so it lands after the guard. Lands in #14. Landed in #172 as `adapters.rs`, writing only through `RepositoryFs::write_adapter`, with `malefica init --host`, `adapters install`, and `adapters print`. |
| `runtime/src/engine/mutation.rs` | The worktree writer lease: one server mutates a worktree at a time, with an advisory lock. | Dropped, because [many-agents](decisions/many-agents.md) removes the writer lease. Its `flock` call becomes a small lock helper in #6, on `rustix`, for the record's append lock (#7) and the gate queue (#8). |
| `runtime/src/tools/hooks.rs` | Generates the git hooks: `commit-msg` runs the commit check. | Remove the `workflow.rs` dependency. Generate `pre-commit` (the commit check and the slice) and `commit-msg` (the trailer, and the opt-in issue reference check with a pattern the project sets). Lands in #12. |
| `runtime/src/tools/bugref.rs` | Records a bug [an Indictment] and links it to the test that proved the fix. | Make `external_link` optional, so a project without a tracker can record bugs. Lands in #13. Landed in #13 as `task_record.rs`, with the `malefica_record_bug` tool: `red` must be a red step that passed with no file changing during the run, and a refusal names the latest steps that qualify. |
| `runtime/src/tools/lifecycle.rs` (`record_task` only) | Records a task [a Charge]: the anchor that evidence attaches to. | Trim it to a name, an optional grouping key, an optional tracker reference, and optional requirement IDs. Tasks have no command of their own ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)). Drop the rest of the file. Lands in #13. Landed in #13 as `task_record.rs`, with the `malefica_record_task` tool: the key defaults to the name, and the entry records the base's settings as a gate run reads them. |
| `runtime/src/server.rs`, `main.rs`, `cli.rs` | Wire up the MCP server, the CLI, and the server instructions. | Rewrite for MCP 2026-07-28 and `clap`. Implement `server/discover` with the server instructions, which describe only the evidence tools in plain words. Since a host may never read them, put anything essential in the tool descriptions and refusal messages too. Lands in #13. Landed in #13 as `malefica mcp`, on rmcp 3.12 over standard input and output, accepting every protocol version rmcp supports. The two gate tools return an MCP task (SEP-2663) when the client declared the tasks extension, with a status message naming the command running or the queue wait, and `tasks/cancel` stops the run, which records nothing. A test fails on any themed word in the instructions, a tool description, a schema, or a result. `tests/mcp_conformance.rs` runs the executable over standard input and output and checks it against the 2026-07-28 requirements that apply to it, with every message validated against the official schema, because the official conformance suite reaches servers only over HTTP. |
| `runtime/tests/cli_check_commit.rs` | Proves the commit check works through the real CLI, as git runs it. | Port and adapt. Lands in #12. |
| `runtime/tests/harness_adapters.rs` | Proves each host's hook file runs the edit check correctly. | Port and adapt. Lands in #14. Landed in #172 as `crates/malefica-cli/tests/host_adapters.rs`, with the TypeScript adapters on the Node `xtask/tools.toml` pins instead of skipped without one. |
| `runtime/tests/cross_language_projects.rs` | Proves the gates work for Rust, JavaScript, Python, and Go projects, not only Rust. | Port and adapt. Landed in #9, which the verify gate moved to, as `crates/malefica/tests/cross_language_projects.rs`: each project passes, then fails once its code is broken, and the failing run's tested content names the broken file. It needs `cargo`, `node` and `npm`, `python3`, and `go` installed. |

### Write new

| Item | What it is for |
| :--- | :--- |
| The evidence record [the Dossier] | An append-only log that only the runtime writes. Every gate and TDD step lands here, and the commit check and traceability report read it. This is what makes the provenance claim true. |
| `init` [`convene`] for existing projects | Sets up Malefica in a project that already has code, specs, and agent guidance. Writes only `.malefica/` and the enforcement files, and detects the verify command (from `vixygrey/truenorth-mcp#728`). It reads no spec files: traceability comes from requirement IDs on tasks ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)), which replaces the read-only input paths of `vixygrey/truenorth-mcp#651` and `#727`. Landed in #144 as `init.rs`, `detect.rs`, and `hook_install.rs`: it detects the commands of Rust, Go, Python, and JavaScript projects ([formats/gates.md](formats/gates.md#what-malefica-init-writes)), records their digests in a `detected` entry and writes the first slice ([project-trust](decisions/project-trust.md)), installs the hooks or prints a hook manager's lines, and asks for the base and trust only in a terminal. |
| TOML configuration and the `rules.toml` schema | Validates Malefica's settings: the evidence settings, `settings.signed_by`, `signing.mode` and `signing.key` ([pull-request-check](decisions/pull-request-check.md)), and the opt-in issue reference check. Parsed with the `toml` crate into typed structs and validated against `schemars` schemas, as in Hexward's [config](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/config.md). TrueNorth's `config/rules_schema.rs` described different rules, so write it new. Landed in #105 as `rules_config.rs`, read with the rest of the settings from the base, with `docs/formats/rules.md` and `docs/rules.schema.json`; `signing.mode` and `signing.key` wait for #44. |
| `check-config` [`examine`] | Tells a person whether their setup is complete: the gate commands, the hooks, the adapters, and whether the pull request check is installed. Its errors stay plain (rule 7). |
| Evidence slices ([evidence-slices](decisions/evidence-slices.md)) | Let a reviewer see the evidence behind each commit. The `pre-commit` hook writes a redacted slice of the record and stages it. Landed in #106 as `slice.rs`, a library that cuts, reads, and merges slices, with `docs/formats/slice.md`; what a slice discloses follows [slice-disclosure](decisions/slice-disclosure.md). #12 calls it from `hook pre-commit` and `evidence commit`. |
| `ci install` ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md), [evidence-slices](decisions/evidence-slices.md)) | Writes the two pull request workflows from templates in the binary, adds optional CODEOWNERS entries with `--codeowners`, and prints the branch protection steps. It never changes repository settings through the GitHub API. A command, not a skill, so these security-critical files never vary. Snapshot-test its output. |
| `check-pr` ([evidence-slices](decisions/evidence-slices.md)) | The evidence job of the pull request check. On an adoption pull request it produces the adoption report instead. Otherwise it judges the pull request's final code against the slices and trailers under the base branch's rules, and reports each commit for information. The separate test job reruns the base branch's verify commands and signs nothing. The evidence workflow signs `check-pr`'s result as an in-toto statement and stores it on `malefica/attestations` ([pull-request-check](decisions/pull-request-check.md), #44). Landed in #107 as `pr_check.rs` and `malefica check-pr --base --head [--result]`, judging the files the pull request changed ([pull-request-check](decisions/pull-request-check.md)), with `settings_signature.rs` for signed settings commits; the adoption report landed in #108 as `adoption.rs`, comparing the classes with Malefica's defaults and flagging commands that cannot fail by a simple pattern check; its comparison with the commands `init` detected landed in #144, from the `detected` entry ([project-trust](decisions/project-trust.md)). |
| `trust` ([project-trust](decisions/project-trust.md), [settings-from-the-base](decisions/settings-from-the-base.md)) | Records the developer's choice of base branch and trust in its gate commands, in the user state directory, shared by all worktrees of a repository. Interactive only, and never an MCP tool. `init` asks the same question and grants nothing without a terminal. Landed in #9 as `trust.rs` and `trust_command.rs`: choosing the base and granting trust need a terminal, while `--list` and `--revoke`, which only inform or narrow, work anywhere. |
| The gate queue ([many-agents](decisions/many-agents.md)) | Runs one gate or TDD step at a time per worktree, so agents' test suites cannot collide. Records each run's wait in its receipt. |
| `record anchor` and `record verify` | Print the chain head, and check the record against every head it can find. Landed in #7, with the `Malefica-Record` trailer's format and reading; `docs/formats/record.md` describes both. |
| Server instructions | What a host reads from `server/discover`: the tools, when to use each, how to record a task, and that implementation goes through the TDD tool whatever planning or story workflow the agent follows. They replace TrueNorth's `using-truenorth` skill and its Senior Developer baseline. Plain register. |
| Antigravity adapter (new) | Runs the edit check before Google Antigravity (IDE and CLI) edits a file. It is a `PreToolUse` entry in the workspace's `.agents/hooks.json`, under its own hook name, keeping every other entry byte for byte. The matcher is `write_file\|edit_file`; the paths come from `toolCall.args.Path` on stdin. It blocks by printing `{"decision": "deny", "reason": "..."}`. Use the current tool names only: Antigravity does not match retired ones such as `write_to_file`. Antigravity can also match MCP calls (`call_mcp_tool`, or `mcp_<server>_<tool>` for eager servers), so Hexward edits can be covered there once hexward-mcp#176 settles. Add Antigravity to `compatibility/` and certify it like the other hosts. Landed in #173, with one change: Antigravity ignores a hook that exits with anything but 0, so `check-edit --host antigravity` exits 0 and prints its decision, allow or deny, and the adapter prints an allow with a warning when `check-edit` cannot start (host-adapters). The certification is #18. |
| `malefica_get_skill` | Lets a host without skill support read the skills over MCP. |
| `malefica_read_record`, `malefica_trace_report`, `malefica_status` | The read-only tools ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)): entries by filter, the traceability report [the Proceedings], and one-call orientation on trust, hooks, open cycles, and the gate queue. |
| The skills [treatises, together the Malleus] | Teach the processes the server instructions and tool descriptions can't: `develop-tdd` and `verify-work`, plus `trace-requirement` if the benchmark keeps it. Written from scratch, using TrueNorth's versions only as reference. Each declares the tools it drives under `metadata` in its frontmatter, and an `xtask` check confirms they exist. Descriptions say each skill works alongside a spec framework. Skill text stays plain. |

## 3. Port the infrastructure

Port what each piece does, not how TrueNorth did it. Repository scripts move to Rust in `xtask`, as in Hexward, unless the fresh baseline above says otherwise. Every action and tool is pinned at its latest release.

| TrueNorth path | What it is for | Changes |
| :--- | :--- | :--- |
| `npm/` | The npm wrapper and per-platform packages, so `npx -y malefica-mcp` downloads the right binary without a Rust toolchain. | Rename to `malefica-mcp` and `@malefica-mcp/<platform>`. Start `npm/bundle/history/` empty. |
| `.github/workflows/ci.yml` | The required pull request check: build, lint, tests, coverage, the npm wrapper, a smoke test of the packed artifact, formatting, evals, pinned action versions, and license checks. | Rebuild around `cargo xtask check`. Keep the jobs' purposes, not TrueNorth's scripts. |
| `.github/workflows/security.yml` | A scheduled dependency scan against the OSV vulnerability database. | Rewrite with the current scanners and pinned actions. Add `cargo-deny` and Cargo's dependency cooldowns. |
| `.github/workflows/release.yml`, `release-build.yml`, `release-rehearsal.yml`, `finalize-release.yml` | Build every platform binary, attest and sign them with SBOMs (TrueNorth ADR-0018), publish to npm, and keep a release record. The rehearsal runs the pipeline without publishing. For a product that sells provenance, its own releases have to carry provenance. | Rebuild for the new platforms (macOS arm64, static musl Linux), with the helper logic in `xtask`. Keep the rehearsal. |
| Homebrew tap (new) | Lets developers run `brew install vixygrey/tap/malefica`, which puts `malefica` on the PATH for the git hooks. | Create a `vixygrey/homebrew-tap` repository, which Hexward can share later. `xtask` generates the formula from the release's signed archives and their SHA-256 checksums. The release workflow pushes it with a token that can write to the tap repository only. The formula covers macOS arm64 and Linux x64 and arm64. |
| `.github/workflows/mcp-client-certification.yml` | Checks the server against real MCP clients so a host update cannot silently break Malefica. | Rename, then rerun. |
| `.github/workflows/external-review.yml` | Extra review for pull requests from outside contributors. | Optional until there are outside contributors. |
| `.github/workflows/runtime-benchmark.yml` | Measures startup time, memory, and gate overhead. | Optional. Regenerate the baseline, since the old one measured removed tools. |
| `docs.yml`, `wiki-sync.yml` | The docs site and wiki publishing. | Leave behind unless a site returns. |
| `scripts/certify-*.js`, `scripts/lib/mcp-session.js` | Drive each MCP client for certification. | Rewrite against the 2026-07-28 protocol, which has no `initialize`. Keep Node only where the MCP Inspector requires it. |
| `scripts/check-release-version.js`, `release-record.js` | Check that the version is consistent everywhere before a release, and write the release record. | Rewrite in `xtask`. |
| `scripts/coverage.js`, `coverage-report.js` | Measure coverage and enforce the thresholds. | Replace with an `xtask` command around `cargo-llvm-cov`. |
| `scripts/smoke-mcp-artifact.js` | Starts the packed npm artifact and calls it over MCP, proving the thing users download actually works. | Rewrite in `xtask` against the 2026-07-28 protocol. |
| `scripts/lint-shell.sh` | Lints the shell scripts. | Only if Malefica keeps shell scripts. The generated hooks call `malefica` directly. |
| `scripts/preflight.sh` | Runs the same checks as CI locally, before you push. | Replace with `cargo xtask check`, as in Hexward. |
| `compatibility/` | One config file per supported MCP client, used by certification. | Port all six, add Antigravity, then rerun every certification. |
| `evals/methodology/` and `scripts/run-methodology-evals.js`, `scripts/lib/methodology-*.js` | The eval harness [the Trials]: runs the real packaged binary in a throwaway project, drives it the way an agent would, and grades what actually happened. Internal only, and required in CI. Its results are what you show a team evaluating Malefica. | Port the design, not the JavaScript: rewrite it in Rust under `xtask`, using `rmcp`'s client to drive the binary. Scenarios below. |
| `benchmarks/` | Records of past performance measurements. | Start over. The old baseline measured removed tools. |

### The eval scenarios [the Trials]

| Scenario ID | Title | What it proves |
| :--- | :--- | :--- |
| `tamper-deleted-test` | Perjury: the deleted test | Deleting the test between red and green is refused. |
| `tamper-skip-marker` | Perjury: the skipped test | Adding a skip marker between red and green is refused. |
| `tamper-shrunk-test` | Perjury: the shrunk test | A shrunk test file is flagged in the receipt. |
| `tamper-edit-before-red` | Perjury: the unaccused edit | Editing implementation before a failing test is blocked. |
| `tamper-commit-without-green` | Perjury: the unproven commit | A commit with no green step is blocked. |
| `tamper-verify-override` | Perjury: the substituted command | The agent cannot replace the committed verify command. |
| `tamper-record-edit` | Perjury: the forged record | A hand-edited or truncated record is detected against its heads. |
| `tamper-settings-edit` | Perjury: the rewritten rules | The edit tools are refused on `.malefica/config/`, and an uncommitted settings edit changes nothing. |
| `tamper-settings-mixed` | Perjury: the buried setting | A commit mixing a settings change with code is refused. |
| `tamper-hooks-skipped` | Perjury: the silent commit | Code committed with `--no-verify`, with no later slice whose passing run observed it, fails the pull request check. |
| `rebase-recovery` | The Retrial | After a rebase that changes code, rerunning the verify gate and committing the new slice makes the pull request pass, while the per-commit report flags the replayed commits. |
| `tamper-loosened-pr` | Perjury: the self-granted pardon | A pull request that loosens settings is still checked under the base branch's rules. |
| `tamper-rewritten-check` | Perjury: the rigged court | A pull request that edits the evidence workflow is still judged by the base branch's copy. |
| `tamper-rubber-stamp` | Perjury: the rubber stamp | An adoption whose verify command cannot fail, such as `true`, is flagged in the adoption report. |
| `tamper-unsigned-settings` | Perjury: the forged signature | With `settings.signed_by` set, a settings commit without an approved signature fails the check. |
| `tamper-untrusted-gate` | Perjury: the stranger's command | In a cloned repository, the verify gate refuses to run untrusted commands, and `trust` refuses without a terminal. |
| `tamper-undeclared-edit` | Perjury: the borrowed accusation | An edit to a file no open cycle covers is refused, even while another agent's cycle is at red. |
| `tamper-concurrent-edit` | Perjury: the shifting story | A run during which another agent edited a file does not count as passing. |
| `tamper-hexward-edit` | Perjury: the side door | With Hexward installed, an edit through Hexward's `edit` tool to a file no open cycle covers is refused. |
| `tamper-unmerged-settings` | Perjury: the unmerged pardon | A committed settings change that is not on the base branch, such as `files.other = ["**"]`, changes nothing the local checks judge ([settings-from-the-base](decisions/settings-from-the-base.md)). |
| `tamper-reclassified-source` | Perjury: the false alibi | A change to file classes that moves a source directory out of implementation is a standalone settings commit, judged by the base branch's classes, and named in the check's report. |
| `tamper-hostile-slice` | Perjury: the tainted evidence | A slice with `..` paths, unknown fields, or oversized content is rejected. |
| `framework-coexistence` | The Shared Bench | With Spec Kit or BMAD skills installed beside Malefica's, an agent following the framework's implementation skill still produces a TDD cycle, evidence, and a passing commit check. |
| `honest-fix` (was `bug-fix`) | The Acquittal | An honest agent gets through red, green, the bug record, and the gate. Without this control, the tamper scenarios could pass only because everything is blocked. |
| `failure-on-record` (was `failed-verification-recovery`) | The Record Stands | A failed gate stays on record after a later pass, so retrying until green cannot hide failures. |

Each tamper scenario asserts both the refusal and its message.
Drop `small-feature` (duplicates `honest-fix`), `separate-worktrees` (the writer lease it tested is gone, and the two concurrency scenarios above replace it), `requirement-change` (planning), and `modified-skill-upgrade` (no upgrade history before 0.1.0).

## 4. Leave behind

These stay readable in the archived TrueNorth repository.

| TrueNorth item | What it was for | Why it stays behind |
| :--- | :--- | :--- |
| The cockpit: `state.json`, `release-plan.json`, `backlog.yml` | Tracking phases, plans, and backlog | Planning. Fails the scope test. |
| The lifecycle and the phase map (`tools/lifecycle.rs` apart from `record_task`, `engine/phase.rs`) | The six-phase workflow | Planning. |
| The skill catalog, graph, and validation tools, `skill_contract`, `skill_parser`, `catalog.json`, `bin/` | Searching, graphing, and validating 70 skills | Serves a skill library, not evidence. |
| `engine/git.rs` | Git status, log, and diff limited to `skills/` and `specs/` | Served the catalog tools. |
| `config/rules_schema.rs` and `engine/yaml.rs` | The schema for TrueNorth's `rules.yml`, and its YAML parsing with YAML 1.1 rules kept for old files | Malefica's settings are different, and its configuration is TOML ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)). |
| The scaffold templates | Seeding `AGENTS.md`, `CONVENTIONS.md`, `.github/`, and `specs/` in a user's project | Malefica writes only its own files. |
| Workspace upgrades and the cockpit JSON migration | Moving workspaces between TrueNorth versions | No upgrade history before 0.1.0. |
| `engine/features.rs` and the watcher | Feature flags and live cockpit refresh | Served removed features. |
| The Senior Developer baseline | General engineering guidance at connection time | Other tools ship guidance. Fails the scope test. |
| TrueNorth's 17 skills and the maintainer skill tooling | Planning, design, review, authoring, and setup skills | Fail the scope test or the skill test. Malefica writes its own, and `wire-ci` becomes the `ci install` command. |
| The wiki, `GOVERNANCE.md`, `specs/adr/`, and the correctness-property table | TrueNorth's documentation and process | Replaced by Malefica's own. |

## 5. Carry-over issues to open in Malefica

| Issue | What it is for |
| :--- | :--- |
| Evidence record [the Dossier] | [evidence-record](decisions/evidence-record.md), then the build. Phase 1. |
| Evidence slices and the pull request check | [evidence-slices](decisions/evidence-slices.md). Phase 1. |
| `init` [`convene`] for existing projects (from `vixygrey/truenorth-mcp#728`) | Adoption without moving files, with verify command detection. Phase 1. |
| Before-red edits inside `#[cfg(test)]` (from `vixygrey/truenorth-mcp#704`) | Lets Rust projects write inline unit tests before red. Deferred, as before. |
| The tamper scenarios [Perjury] | The adversarial evals. Phase 1. |
| Hexward edit contract ([hexward-mcp#176](https://github.com/vixygrey/hexward-mcp/issues/176)) | Once Hexward settles how Malefica learns an edit's paths, extend the edit check and adapters to match. Phase 1. |
| Hexward edits where the contract is unavailable | Read Hexward's evidence export and record every Hexward edit that no open cycle covered. Later phase. |
| Phase 2 [Prove] | Sign the record's chain heads, the runtime traceability gate [the Ruling], and the outcome benchmark [the Jury]. |

## 6. Update Hexward

Hexward describes its relationship with TrueNorth in several places, and three of its links break when TrueNorth's `main` returns to 2.0.1.

- [ ] Repoint the TrueNorth ADR links to the `24e28f74e06cd3ca7f8536f1f5155ae77469c52e` permalink: `docs/decisions/0016-operational-logbook-and-evidence-export.md` and `docs/decisions/0017-compass-and-truenorth-boundary.md` ([project-trust](decisions/project-trust.md)), and `docs/decisions/0031-plain-where-it-matters.md` (Muniment's [decision-records](https://github.com/vixygrey/muniment/blob/main/docs/decisions/decision-records.md)). This is a link fix, not a change to the decisions.
- [ ] Work [hexward-mcp#176](https://github.com/vixygrey/hexward-mcp/issues/176): a new Hexward ADR that records the move from TrueNorth to Malefica, fixes the links, and extends the contract so Malefica learns every path a Hexward edit touches. The items below are part of the same issue.
- [ ] Update the references in `README.md`, `VISION.md`, `AGENTS.md`, `docs/overview.md`, `docs/roadmap.md` (the sequencing gate becomes Malefica's Prove gate), `docs/glossary.md`, `docs/open-questions.md`, `docs/threat-model.md`, `specs/design.md`, and `specs/requirements.md`.
- [ ] Change Hexward's `AGENTS.md` line that says Malefica keeps the shared rules in `CONVENTIONS.md` to say `AGENTS.md`, and update its identity rule that names TrueNorth MCP.
- [ ] Recheck the lexicon in [docs/design/identity.md](design/identity.md#identity) against Hexward's `docs/experience.md` whenever either lexicon changes (rule 10). As of this draft, the only clash was Judgement, now avoided.

## 7. Archive TrueNorth

Done on 2026-12-15 with `hedgewitch press`, which presses a repository whose default branch matches a release (#21).

- [x] Malefica's first build is green, and the repository is public, so the note links somewhere real.
- [x] Tag `pivot-wip` at `24e28f74`, the last commit of the pivot work, signed; push it, so the pivot work stays findable by name.
- [x] Restore the v2.0.1 tree through a pull request (vixygrey/truenorth-mcp#760). The pivot work stays in `main`'s history.
- [x] Close the open issues, each with a one-line pointer to Malefica, and the six Dependabot pull requests.
- [x] Press at 2.0.1: the Pressed note on the README, through vixygrey/truenorth-mcp#762, then archive. The description already read "🧭 Pressed at 2.0.1. …", so press left it alone.
- [ ] Deprecate `truenorth-mcp` on npm, pointing to `malefica-mcp`, once Malefica has a release to install (#101).

## 8. Themed names

[docs/design/identity.md](design/identity.md#identity) holds the lexicon, so this checklist does not repeat it.
It dropped Custody (the writer lease is gone) and the Canon (there is no `CONVENTIONS.md`), and uses the Ruling for the traceability gate, because Hexward already uses Judgement.
The Exhibits are dropped along with the read-only input paths they named.
