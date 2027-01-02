<!-- markdownlint-disable MD013 -->
<!-- The masthead image deliberately comes before the title, so MD041 (first line must be a heading) does not apply to it. -->
<!-- markdownlint-disable-next-line MD041 -->
![Malefica, the inquest: a masthead Gildframe drew, with a set of scales before a full moon, weighing a blossom petal against a leaf-green gem, in a deep sage-green night sky, petals drifting, and the tagline: Proof, not testimony. Agents testify. Malefica observes.](.assets/malefica-masthead.png)

# ⚖️ Malefica

**Proof, not testimony.**
*Agents testify. Malefica observes.*

Malefica is a Rust MCP server and CLI that makes agent-written code provably test-verified.
It works beneath the agent you already use (Claude Code, Codex, Copilot CLI, OpenCode, Antigravity, or any client that speaks the Model Context Protocol) and the planning tools you already use (Spec Kit, OpenSpec, BMAD, or none), and adds what none of them can give a reviewer:

- **Observed, not reported.** Malefica runs your project's committed test commands itself and records the exit code it saw. An agent's "all tests pass" is testimony; Malefica's record is evidence.
- **Code only after a failing test.** On hosts with pre-tool hooks, an agent cannot edit implementation code until a test it wrote has been seen failing, and a commit is refused unless a passing run observed exactly the content being committed.
- **Evidence beside every commit.** Each commit carries a redacted slice of Malefica's record. A pull request check verifies it, so a reviewer can see what was tested without taking the agent's word for it.

Malefica runs locally, ships as one static binary, and never calls a model.

> **Status: early development.** Nothing is released yet.
> The port of the hardened core from TrueNorth MCP is in progress ([#3](https://github.com/vixygrey/malefica-mcp/issues/3), [docs/port-checklist.md](docs/port-checklist.md)), and the [decision records](docs/decisions/) say which designs are accepted and which are still proposed.
> Landed: the evidence record, `gates.toml`, project trust, the verify gate, TDD cycles, evidence slices, and the pull request check, with the `init`, `record`, `trust`, `check-pr`, `ci verify`, `ci install`, `hook`, `evidence commit`, `check-config`, `check-edit`, and `adapters` commands, and `malefica mcp`, which serves six of the eight tools.
> The commit hooks run the commit check and put a slice in each commit, the push hook applies the pull request check before a push, and `evidence commit` commits evidence after a rebase.
> The host adapters run the edit check before Claude Code, Codex, Copilot CLI, Pi, Oh My Pi, OpenCode, and Antigravity edit a file.
> `ci install` refuses to run until there is a release to pin ([docs/pull-request-workflows.md](docs/pull-request-workflows.md)).
> `init` sets a repository up: it writes the detected commands, installs the git hooks, and asks for the base and trust.
> Everything else described here, including the skills, the eval suite, signing, and releases, is intended behavior, and [the design](docs/design/README.md) marks each passage not built yet with `> **Target design, not built:** #N.`

## What it looks like

Adopting Malefica in a project you already have:

```text
$ malefica init
Ignore rule: added `.malefica/runtime/` to `.gitignore`, so the evidence record is never committed.
Detected Rust (`Cargo.toml`). Malefica runs these commands only after a person trusts them:
  verify rust-test: cargo test --locked
  verify rust-lint: cargo clippy --locked -- -D warnings
  test template: cargo test --locked {name}
Settings: wrote `.malefica/config/gates.toml` and `.malefica/config/rules.toml`, with Malefica's default file classes and rules.
Hooks: installed the pre-commit, commit-msg, post-commit, and pre-push hooks in /home/you/project/.git/malefica/hooks, and pointed `core.hooksPath` there.
Base branch [origin/main]:
Using origin/main at 3320e2213253 as the base.
The base has no settings yet. Once the ones above are merged unchanged and fetched, Malefica will run these commands [...]
Trust them? [y/N] y
Trusted. A `trusted` entry for 111138dcb642 is in the evidence record.
Evidence: wrote `.malefica/evidence/18ed69b1cc2538397536a92adc0ca308-0-2.jsonl`, which shows a reviewer what `malefica init` detected.
Next: commit any change to `.gitignore` on its own, then commit `.malefica/config/` and `.malefica/evidence/` together, with nothing else, because a settings commit stands alone.
```

What an agent sees when it skips the failing test:

```text
malefica: refused: src/billing/invoice.rs is not covered by an open TDD cycle. Write a failing test, then call malefica_tdd_cycle with step "red" and files ["src/billing/invoice.rs"].
```

What a reviewer sees on the pull request:

```text
Malefica evidence: pass
  4 implementation and test files changed; all 4 observed passing
    src/billing/invoice.rs     verify gate, entry 41 (test, lint)
    tests/invoice_discount.rs  TDD green, entry 38
  Evidence is self-reported by the contributor's runtime. CI reran the verify commands: pass.
  Result signed by the evidence workflow and stored on malefica/attestations.
```

The evidence workflow signs that result as an in-toto statement that gates can check without knowing Malefica, and every property in it says how strong its evidence is ([pull-request-check](docs/decisions/pull-request-check.md)).
Until chain heads are signed in phase 2, the evidence behind it is self-reported, and the signed result says so.

## How it fits

```mermaid
flowchart LR
    DEV[Developer] --> HOST[Agent host]
    HOST -- MCP tools --> MCP[malefica mcp]
    HOST -- edit hooks --> EDIT[malefica check-edit]
    GIT[git commit or push] -- hooks --> HOOK[malefica hook]
    MCP --> RECORD[(evidence record)]
    EDIT --> RECORD
    HOOK --> RECORD
    HOOK -- slice and trailer --> COMMIT[Commit]
    COMMIT --> PR[Pull request check]
```

The host keeps running the model, the conversation, and its sandbox.
Planning tools keep planning.
Malefica owns one thing underneath them: what was actually tested, and on which code.

## Install

Malefica is not released yet. When it is:

```sh
npm install -g malefica-mcp
```

```sh
brew install vixygrey/tap/malefica
```

Then, in your project, naming the agent hosts you use:

```sh
malefica init --host claude-code
malefica ci install
```

Point your agent host at `malefica mcp` as an MCP server.
`--host` installs the adapter that makes that host run the edit check before it edits a file; the hosts are `claude-code`, `codex`, `copilot`, `pi`, `oh-my-pi`, `opencode`, and `antigravity`, and `malefica adapters install` adds one later ([design](docs/design/host-adapters.md#host-adapters)).
Malefica supports macOS on Apple silicon and Linux on x64 and arm64, as static binaries that run on any distribution ([supported-platforms](docs/decisions/supported-platforms.md)). Native Windows comes later; use WSL until then.

## The tribunal

Malefica's documents use a tribunal theme, after the *Malleus Maleficarum*.
The accused is always the agent's unverified claim, never a person.
Each themed word has a plain meaning, and everything a model reads or a person must act on stays plain ([identity](docs/decisions/identity.md)).

| You'll read | It means |
| :--- | :--- |
| the Ordeal | the verify gate |
| the Inquisition | the TDD cycle: Accusation (red), Vindication (green), Purification (refactor) |
| a Verdict | a gate receipt |
| the Dossier | the evidence record |
| the Hearing | the pull request check |
| the Trials | the eval suite, which tries every way of cheating Malefica claims to stop |
| the Jury | the outcome benchmark |

## Roadmap at a glance

| Phase | What you get |
| :--- | :--- |
| **1. Port** | The hardened core, the evidence record, evidence slices in commits, project trust, concurrent agents, the pull request check, `init` and `ci install`, the skills, and npm and Homebrew releases |
| **2. Prove** | Signed chain heads, a traceability gate the runtime evaluates, and the Jury: a benchmark that shows whether faked or skipped verification drops |
| **3. Launch** | Registry listings, a short demo, and a first regulated team |

Each phase ends at a gate that must pass before the next starts ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).

## Malefica and Hexward

[Hexward](https://github.com/vixygrey/hexward-mcp), from the same author, helps the agent read and change code correctly.
Malefica records what was tested.
Each works on its own, and neither depends on the other.
Used together, each installs its own hooks without disturbing the other's, and Malefica checks edits made through Hexward too ([hexward-mcp#176](https://github.com/vixygrey/hexward-mcp/issues/176)).

## Documents

- [docs/vision.md](docs/vision.md): why Malefica exists and how we judge changes.
- [Edicts](docs/decisions/): one record per design decision.
- [docs/design/](docs/design/README.md): how each decision works.
- [docs/glossary.md](docs/glossary.md): the precise terms the documents use.
- [docs/threat-model.md](docs/threat-model.md): what Malefica protects, from whom, and which requirements counter each threat.
- [docs/data-inventory.md](docs/data-inventory.md): what Malefica reads, stores, or sends, where, for how long, and who can read it.
- [Specs](docs/specs/README.md): the requirements on each format other tools read, each with the test that shows it.
- [docs/formats/record-v1.md](docs/formats/record-v1.md): how evidence record entries are encoded and hashed, for anyone checking a record or a slice without Malefica.
- [docs/formats/gates.md](docs/formats/gates.md): the `gates.toml` format, including the file pattern rules and the default file classes, for editors, CI, and tools that apply them without Malefica.
- [docs/formats/rules.md](docs/formats/rules.md): the `rules.toml` format, for what evidence slices disclose, the commit trailer, signed settings commits, and the issue reference check.
- [docs/formats/slice-v1.md](docs/formats/slice-v1.md): the evidence slice format, what a slice discloses, and how slices are read and merged, for reviewers and tools that check them without Malefica.
- [docs/formats/vectors/](docs/formats/vectors/): test vectors for the record and slice formats, each with the result a reader must give it, for other implementations to check themselves against.
- [docs/pull-request-workflows.md](docs/pull-request-workflows.md): the evidence and test workflows that `malefica ci install` writes, for the people who review them.
- [docs/tooling.md](docs/tooling.md): what `cargo xtask` checks, how tool versions are pinned, and how fuzzing works, for contributors changing the repository's tooling.
- [docs/port-checklist.md](docs/port-checklist.md): how the hardened core moves over from TrueNorth MCP. Temporary: it is removed when the port is complete.
- [AGENTS.md](AGENTS.md): the rules for coding agents, and the short version for anyone.
- [AI-DECLARATION.md](AI-DECLARATION.md): how AI tools are used here, and who is accountable for what they produce.
- [CONTRIBUTING.md](CONTRIBUTING.md): how to take part.

## Origins

Malefica continues [TrueNorth MCP](https://github.com/vixygrey/truenorth-mcp), which is archived at 2.0.1.
TrueNorth was a general workflow runtime for coding agents.
By late 2026, free tools covered planning and spec workflows well, and the one part no other tool offered was evidence the server observed itself.
Malefica is built from scratch around that part ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT), at your option.

---

🌸 Malefica is part of [the estate](https://github.com/vixygrey), vixygrey's family of projects.
