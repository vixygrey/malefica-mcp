<!-- markdownlint-disable MD013 -->

# AGENTS.md

Guidance for AI coding agents working in this repository.
People should start with the [README](README.md), [CONTRIBUTING.md](CONTRIBUTING.md), and the decision records in [docs/decisions/](docs/decisions/); this file is the short version for agents.

## What this project is

Malefica is a Rust MCP server, CLI, and host hook adapters that make agent-written code provably test-verified.
It runs a project's committed test commands itself, records what it observed in a hash-chained record that only it writes, blocks edits and commits that no observed test covers, and puts a redacted slice of its evidence beside every commit for reviewers.
It is a verification and provenance layer, **not** a workflow framework ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).

**Current status: early development.** The [README](README.md) says what has landed and what is still to come.

## Read before you change anything

| If you are changing... | Read first |
| :--- | :--- |
| Anything | [docs/vision.md](docs/vision.md), [verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md) |
| Terminology, or a term the documents use precisely | [docs/glossary.md](docs/glossary.md) |
| A security property, or what Malefica doesn't protect | [docs/threat-model.md](docs/threat-model.md) |
| What Malefica reads, stores, or sends, where, or for how long | [docs/data-inventory.md](docs/data-inventory.md) |
| A design choice | The relevant record in [docs/decisions/](docs/decisions/), and its section in [docs/design/](docs/design/README.md) |
| The record, slice, `gates.toml`, or `rules.toml` format, or code under a spec's `paths` | The spec in [docs/specs/](docs/specs/README.md), and its reference in [docs/formats/](docs/formats/) |
| The evidence record, slices, or the pull request check | [evidence-record](docs/decisions/evidence-record.md), [evidence-slices](docs/decisions/evidence-slices.md), [docs/formats/record-v1.md](docs/formats/record-v1.md) |
| The workflows `ci install` writes, or their templates | [evidence-slices](docs/decisions/evidence-slices.md), [pull-request-check](docs/decisions/pull-request-check.md), [docs/pull-request-workflows.md](docs/pull-request-workflows.md) |
| Branch protection checks, the protection workflow, or token guidance | [branch-protection](docs/decisions/branch-protection.md) |
| Signing, the pull request check's signed result, or `malefica/attestations` | [pull-request-check](docs/decisions/pull-request-check.md) |
| File classes, or which files the edit, commit, and pull request checks judge | [gates-configuration](docs/decisions/gates-configuration.md), [file-classes](docs/decisions/file-classes.md), [protected-directory](docs/decisions/protected-directory.md), [docs/formats/gates.md](docs/formats/gates.md) |
| Anything that runs a project command | [project-trust](docs/decisions/project-trust.md), [gates-configuration](docs/decisions/gates-configuration.md), [settings-from-the-base](docs/decisions/settings-from-the-base.md) |
| Where settings are read from, or the base branch | [evidence-slices](docs/decisions/evidence-slices.md), [settings-from-the-base](docs/decisions/settings-from-the-base.md) |
| Concurrency, cycles, or the gate queue | [many-agents](docs/decisions/many-agents.md) |
| Supported platforms, release targets, or what CI checks on each | [supported-platforms](docs/decisions/supported-platforms.md) |
| Git hooks, the push check, or `evidence commit` | [evidence-slices](docs/decisions/evidence-slices.md), [git-only](docs/decisions/git-only.md) |
| `check-edit`, the host adapters, or their installer | [host-adapters](docs/decisions/host-adapters.md), [many-agents](docs/decisions/many-agents.md), [protected-directory](docs/decisions/protected-directory.md) |
| Any user-facing text, CLI output, or tool result wording | [identity](docs/decisions/identity.md), the [identity rules](docs/identity-rules.md) shared with Hexward, and [.assets/BRAND.md](.assets/BRAND.md) |
| Code carried over from TrueNorth | [docs/port-checklist.md](docs/port-checklist.md) |
| Commits, branches, or pull requests | [CONTRIBUTING.md](CONTRIBUTING.md#version-control) |

## Document hierarchy

Documents are layered, and a derived document never contradicts its source.

1. `docs/vision.md`: why.
2. `docs/decisions/<topic>.md`, and the estate-wide records in Muniment: the decisions, rewritten in place with a dated History line once the issue approves the new text. Cite a record by its topic with a relative link; the [Former numbers](docs/decisions/README.md#former-numbers) table resolves old `ADR-NNNN` numbers.
3. `docs/specs/<spec>.md`: each requirement with the test that shows it, in Muniment's [specs](https://github.com/vixygrey/muniment/blob/main/docs/decisions/specs.md) format. Every spec is anchored: a change to a spec's `paths` touches the spec, or a commit carries `Spec-unchanged: <spec>, <reason>`. `docs/design/` says how each decision works, and `docs/formats/` gives each format byte for byte.
4. Everything else, the code included.

Change the source first, and every derived document in the same change.
Write as [CONTRIBUTING.md](CONTRIBUTING.md#writing-style) says, with one sentence per line.

## What a change needs

| Change | What it needs |
| :--- | :--- |
| Wording that changes no meaning, or a dependency or tool update | A pull request |
| A fix or refactor that keeps the intended behavior | A pull request, after an issue only if it needs discussion |
| A new or changed requirement or decision record | An issue, its text approved there, then the pull request |

This is Muniment's [approval](https://github.com/vixygrey/muniment/blob/main/docs/decisions/approval.md) record.
File an issue with the form that fits: Grievance, Petition, or Writ.
Start no code before an approval the change needs.

## Product rules that code must honor

These are design commitments, not preferences. Do not work around them.

- **Scope.** A feature belongs only if it produces, stores, checks, or presents evidence the server observed. Planning, design, and review features belong in other tools ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).
- **Only the runtime writes the record.** It is append-only and hash-chained, and no tool edits it ([evidence-record](docs/decisions/evidence-record.md)).
- **The record never stores** source text, command output, command lines, environment variables, or anything from the agent's conversation ([evidence-record](docs/decisions/evidence-record.md)).
- **Evidence binds to content.** A run counts only for the blob IDs it observed, and only if its content held still during the run ([evidence-record](docs/decisions/evidence-record.md), [many-agents](docs/decisions/many-agents.md)).
- **Settings and gate commands come only from the base branch's committed tree**, locally and in the pull request check, so a settings change takes effect only after it merges. No environment variable or flag overrides them ([evidence-slices](docs/decisions/evidence-slices.md), [settings-from-the-base](docs/decisions/settings-from-the-base.md)).
- **No uncommitted file leaves the machine.** Slices disclose only what bears on the commit ([evidence-slices](docs/decisions/evidence-slices.md)).
- **No project command runs until the developer trusts it.** Trust is granted only through the interactive command line, never through an MCP tool ([project-trust](docs/decisions/project-trust.md)).
- **No tool grants trust, changes settings, or writes outside the record** ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).
- **Malefica never reads a project's spec files.** Traceability comes from requirement IDs on tasks ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).
- **Every refusal tells the agent what to do next**, because a host may never show the agent the server instructions ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).
- **Configuration is TOML only** ([gates-configuration](docs/decisions/gates-configuration.md)).
- **Malefica and Hexward have separate jobs:** no code dependency either way. They meet at Hexward's evidence export, the hook coexistence rules, and the edit contract ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md), Hexward's [malefica-boundary](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/malefica-boundary.md)).

## Rust checks

```sh
cargo xtask ci
```

CI runs the same command; [docs/tooling.md](docs/tooling.md) describes each check.
`cargo xtask check` compares the change with `origin/main`, so fetch it first.
These rules are not all checked:

- Tool and toolchain versions are written only in `xtask/tools.toml` and `rust-toolchain.toml`, never in a workflow, a script, or a document.
- Raise `rust-version` only when the code needs a newer Rust.
- Every tamper check and every hashing and disclosure rule has a `proptest` property with at least 256 cases.
- Every error is typed and says what happened, why, and what to do next.
- No `unwrap()` or `expect()` outside tests, except for an invariant a comment documents.
- Everything a model reads is plain, terse, and structured, and tool results carry output schemas.
- Shell out to `git` for anything git decides, such as blob IDs, filters, signatures, and trailers.

## Do it right the first time

The correct solution is the only acceptable one, however much work it takes.

- Fix the root cause. No hacks, workarounds, or `TODO` that papers over a known problem; out-of-scope work gets its own issue.
- Never silence a signal: no skipped or weakened tests, evals, lints, or checks. An `#[allow(...)]` says why the lint is wrong there.
- Never swallow an error.
- Code never detects or bends around a test or an eval. In a product that catches cheating, this rule is the product.
- If the right fix conflicts with a decision record, stop, propose the record's new text in the issue, and wait for approval.
- If the right fix is bigger than the task, say so and get agreement, rather than ship a smaller workaround.

## Version control

[CONTRIBUTING.md](CONTRIBUTING.md#version-control) has the full rules. The ones agents break most:

- Branch from the latest `origin/main` as `<type>/<issue-number>-<short-slug>`, and rebase on it; never merge `main` into a branch, or use GitHub's **Update branch** button.
- Sign every commit. `main` refuses unsigned ones, and `--no-verify` is never used.
- One logical change per commit, each one building and passing on its own, as a [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/) with a `Refs: #N` footer.
- Never commit `.malefica/runtime/`, secrets, or build output.
- A pull request's body follows the template, with "None." under a heading rather than deleting it, and its AI assistance section says which AI tools wrote or changed content and how, as [AI-DECLARATION.md](AI-DECLARATION.md) sets out. The maintainer merges.

## GitHub CLI

These `gh` commands run without asking first:

- every `gh issue` command except `gh issue delete` and `gh issue transfer`;
- `gh pr create`, `gh pr checkout`, `gh pr status`, `gh pr checks`, `gh pr view`, and `gh pr list`;
- `gh run list`, `gh run watch`, and `gh run view`.

Every other `gh` command needs the user's approval, each time, before it runs: for example `gh pr merge`, `gh pr edit`, `gh pr comment`, `gh issue delete`, `gh repo`, `gh release`, and `gh api`.
Say what the command will do and wait for a yes; approval for one command never covers the next.

## When you're unsure

- If a request conflicts with an accepted decision, stop and say so instead of quietly diverging.
- If a feature might not pass the scope test, ask before building it.
- Prefer a smaller, complete change over a larger, partial one, but never a smaller incorrect one.
