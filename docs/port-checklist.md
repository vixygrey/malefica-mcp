<!-- markdownlint-disable MD013 -->

# Malefica port checklist

From `vixygrey/truenorth-mcp` at `24e28f7` to a new `vixygrey/malefica-mcp`.
This checklist is temporary. The work runs through GitHub issues, one per area, and this file is their detailed reference.
When the port is complete, a final pull request deletes it, removes the links to it, and tags that commit `port-complete`, so it stays findable in history.

The tracking issue is #3. Each area still open has its own issue:

| Area | Issue |
| :--- | :--- |
| What a failed gate's result shows (an ADR to write) | #88 |
| Whether open TDD cycles expire (an ADR to write) | #99 |
| Branch protection check and token guidance ([branch-protection](decisions/branch-protection.md)) | #29 |
| Signing the pull request check's result ([pull-request-check](decisions/pull-request-check.md)) | #44 |
| The key that signs chain heads ([#40](https://github.com/vixygrey/malefica-mcp/issues/40), to write) | #40 |
| Signing with a project KMS key ([pull-request-check](decisions/pull-request-check.md), waiting for demand) | #42 |
| Signing through GitHub's Sigstore instance ([pull-request-check](decisions/pull-request-check.md), a spike) | #45 |
| Signing results for pull requests from forks ([pull-request-check](decisions/pull-request-check.md), waiting) | #47 |
| Specification pages at `malefica-mcp.dev` ([pull-request-check](decisions/pull-request-check.md)) | #46 |
| The traceability report, `malefica_trace_report` | #103 |
| Host edit hooks, including Antigravity | #14 |
| The skills | #15 |
| The Trials (section 3, eval scenarios) | #16 |
| Releases, npm, and the Homebrew tap (section 3) | #17 |
| MCP client certification (section 3) | #18 |
| Before-red edits in `#[cfg(test)]` (deferred) | #19 |
| Hexward edits from its evidence export (later phase) | #20 |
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

The other decisions here are made, and landed in #4.

- [ ] **Executable and commands.** What people type and what hosts call. To match Hexward, the executable is `malefica`. Commands people run: `init` [`convene`], `check-config` [`examine`], `trust`, `record anchor`, `record verify`, `evidence commit` ([git-only](decisions/git-only.md)), and `ci install`. Commands other programs call, with no themed alias (rule 5): `mcp` (the MCP server), `hook pre-commit`, `hook commit-msg`, `hook post-commit` ([evidence-slices](decisions/evidence-slices.md)), `hook pre-push` ([git-only](decisions/git-only.md)), `check-edit`, `check-pr`, and `ci verify` (the test workflow's command, #133). The npm package stays `malefica-mcp`, so `npx -y malefica-mcp mcp` works.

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

Done in #4.

## 2. Port the evidence core

Almost nothing can be copied and left alone.
Even files with no behavior to change carry TrueNorth's names, its `.agent/` paths, its issue numbers, and references to its specs.
So the port has three tiers: copy as is, copy and rename, and adapt.

**Rules for every ported file:**

- Rename `truenorth`/`TRUENORTH_`/`truenorth-mcp` to `malefica`/`MALEFICA_`/`malefica`, and `.agent/` to `.malefica/`, in code, strings, comments, and tests.
- Remove TrueNorth issue numbers such as `(#692)` and spec references such as `Requirement 3.2`, `Design: Part II §5`, and `Property 2`. In the new repository they point at nothing, or at the wrong issue. Where the history matters, cite a Malefica ADR, or link the archived issue in full (`vixygrey/truenorth-mcp#692`).
- Check every user-facing message against the identity rules: plain, strict register, and naming only commands and files that exist in Malefica.
- Port each file's `*_tests.rs` and `*_prop_tests.rs` with it, under the same rules.

### Copy as is, copy and rename, and port and adapt

Done in #5 and #6.

### Write new

| Item | What it is for |
| :--- | :--- |
| The evidence record [the Dossier] | An append-only log that only the runtime writes. Every gate and TDD step lands here, and the commit check and traceability report read it. This is what makes the provenance claim true. |
| `init` [`convene`] for existing projects | Sets up Malefica in a project that already has code, specs, and agent guidance. Writes only `.malefica/` and the enforcement files, and detects the verify command (from `vixygrey/truenorth-mcp#728`). It reads no spec files: traceability comes from requirement IDs on tasks ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)), which replaces the read-only input paths of `vixygrey/truenorth-mcp#651` and `#727`. Landed in #144 as `init.rs`, `detect.rs`, and `hook_install.rs`: it detects the commands of Rust, Go, Python, and JavaScript projects ([formats/gates.md](formats/gates.md#what-malefica-init-writes)), records their digests in a `detected` entry and writes the first slice ([project-trust](decisions/project-trust.md)), installs the hooks or prints a hook manager's lines, and asks for the base and trust only in a terminal. |
| TOML configuration and the `rules.toml` schema | Validates Malefica's settings: the evidence settings, `settings.signed_by`, `signing.mode` and `signing.key` ([pull-request-check](decisions/pull-request-check.md)), and the opt-in issue reference check. Parsed with the `toml` crate into typed structs and validated against `schemars` schemas, as in Hexward's [config](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/config.md). TrueNorth's `config/rules_schema.rs` described different rules, so write it new. Landed in #105 as `rules_config.rs`, read with the rest of the settings from the base, with `docs/formats/rules.md` and `docs/rules.schema.json`; `signing.mode` and `signing.key` wait for #44. |
| `check-config` [`examine`] | Tells a person whether their setup is complete: the gate commands, the hooks, the adapters, and whether the pull request check is installed. Its errors stay plain (rule 7). |
| Evidence slices ([evidence-slices](decisions/evidence-slices.md)) | Let a reviewer see the evidence behind each commit. The `pre-commit` hook writes a redacted slice of the record and stages it. Landed in #106 as `slice.rs`, a library that cuts, reads, and merges slices, with `docs/formats/slice-v1.md`; what a slice discloses follows [slice-disclosure](decisions/slice-disclosure.md). #12 calls it from `hook pre-commit` and `evidence commit`. |
| `ci install` ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md), [evidence-slices](decisions/evidence-slices.md)) | Writes the two pull request workflows from templates in the binary, adds optional CODEOWNERS entries with `--codeowners`, and prints the branch protection steps. It never changes repository settings through the GitHub API. A command, not a skill, so these security-critical files never vary. Snapshot-test its output. |
| `check-pr` ([evidence-slices](decisions/evidence-slices.md)) | The evidence job of the pull request check. On an adoption pull request it produces the adoption report instead. Otherwise it judges the pull request's final code against the slices and trailers under the base branch's rules, and reports each commit for information. The separate test job reruns the base branch's verify commands and signs nothing. The evidence workflow signs `check-pr`'s result as an in-toto statement and stores it on `malefica/attestations` ([pull-request-check](decisions/pull-request-check.md), #44). Landed in #107 as `pr_check.rs` and `malefica check-pr --base --head [--result]`, judging the files the pull request changed ([pull-request-check](decisions/pull-request-check.md)), with `settings_signature.rs` for signed settings commits; the adoption report landed in #108 as `adoption.rs`, comparing the classes with Malefica's defaults and flagging commands that cannot fail by a simple pattern check; its comparison with the commands `init` detected landed in #144, from the `detected` entry ([project-trust](decisions/project-trust.md)). |
| `trust` ([project-trust](decisions/project-trust.md), [settings-from-the-base](decisions/settings-from-the-base.md)) | Records the developer's choice of base branch and trust in its gate commands, in the user state directory, shared by all worktrees of a repository. Interactive only, and never an MCP tool. `init` asks the same question and grants nothing without a terminal. Landed in #9 as `trust.rs` and `trust_command.rs`: choosing the base and granting trust need a terminal, while `--list` and `--revoke`, which only inform or narrow, work anywhere. |
| The gate queue ([many-agents](decisions/many-agents.md)) | Runs one gate or TDD step at a time per worktree, so agents' test suites cannot collide. Records each run's wait in its receipt. |
| `record anchor` and `record verify` | Print the chain head, and check the record against every head it can find. Landed in #7, with the `Malefica-Record` trailer's format and reading; `docs/formats/record-v1.md` describes both. |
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

Done on 2026-12-15 with `hedgewitch press`, which presses a repository whose default branch matches a release (#21). One step is left:

- [ ] Deprecate `truenorth-mcp` on npm, pointing to `malefica-mcp`, once Malefica has a release to install (#101).

## 8. Themed names

[docs/design/identity.md](design/identity.md#identity) holds the lexicon, so this checklist does not repeat it.
It dropped Custody (the writer lease is gone) and the Canon (there is no `CONVENTIONS.md`), and uses the Ruling for the traceability gate, because Hexward already uses Judgement.
The Exhibits are dropped along with the read-only input paths they named.
