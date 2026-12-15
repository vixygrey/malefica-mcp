<!-- markdownlint-disable MD013 -->

# AGENTS.md

Guidance for AI coding agents working in this repository.
People should start with the [README](README.md), [CONTRIBUTING.md](CONTRIBUTING.md), and the decision records in [docs/decisions/](docs/decisions/); this file is the short version for agents.

## What this project is

Malefica is a Rust MCP server, CLI, and host hook adapters that make agent-written code provably test-verified.
It runs a project's committed test commands itself, records what it observed in a hash-chained record that only it writes, blocks edits and commits that no observed test covers, and puts a redacted slice of its evidence beside every commit for reviewers.
It is a verification and provenance layer, **not** a workflow framework ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md)).

**Current status: the port is in progress.** The accepted decisions are in [docs/decisions/](docs/decisions/).
The workspace and its checks, the ported core, the evidence record, `gates.toml` with the gate runner and queue, and project trust with the verify gate have landed, as library code with the `record` and `trust` commands.
Nothing is wired to an agent host yet: the MCP tools, the hooks, `init`, evidence slices, and the pull request check are still to come.
The port from TrueNorth MCP runs through GitHub issues, tracked in [#3](https://github.com/vixygrey/malefica-mcp/issues/3), with [docs/port-checklist.md](docs/port-checklist.md) as their detailed reference. The checklist is deleted when the port is complete.

## Read before you change anything

| If you are changing... | Read first |
| :--- | :--- |
| Anything | [docs/vision.md](docs/vision.md), [ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md) |
| A design choice | The relevant record in [docs/decisions/](docs/decisions/) |
| The evidence record, slices, or the pull request check | [ADR-0002](docs/decisions/0002-evidence-record.md), [ADR-0003](docs/decisions/0003-evidence-slices.md), [docs/record-format.md](docs/record-format.md) |
| Branch protection checks, the protection workflow, or token guidance | [ADR-0008](docs/decisions/0008-branch-protection.md) |
| Signing, the pull request check's signed result, or `malefica/attestations` | [ADR-0009](docs/decisions/0009-in-toto-evidence.md) |
| File classes, or which files the edit, commit, and pull request checks judge | [ADR-0007](docs/decisions/0007-gates-configuration.md), [ADR-0011](docs/decisions/0011-file-classes.md), [ADR-0015](docs/decisions/0015-malefica-directory-protected.md), [docs/gates-format.md](docs/gates-format.md) |
| Anything that runs a project command | [ADR-0004](docs/decisions/0004-project-trust.md), [ADR-0007](docs/decisions/0007-gates-configuration.md), [ADR-0012](docs/decisions/0012-settings-from-the-base.md) |
| Where settings are read from, or the base branch | [ADR-0003](docs/decisions/0003-evidence-slices.md), [ADR-0012](docs/decisions/0012-settings-from-the-base.md) |
| Concurrency, cycles, or the gate queue | [ADR-0006](docs/decisions/0006-many-agents.md) |
| Git hooks, jj repositories, or the push check | [ADR-0003](docs/decisions/0003-evidence-slices.md), [ADR-0013](docs/decisions/0013-jujutsu-repositories.md) |
| Any user-facing text, CLI output, or tool result wording | [ADR-0005](docs/decisions/0005-identity.md), the [Identity rules](#identity-rules) below, and [.assets/BRAND.md](.assets/BRAND.md) |
| Code carried over from TrueNorth | [docs/port-checklist.md](docs/port-checklist.md) |

## Document hierarchy

Documents are layered; derived documents must never contradict their sources.

1. `docs/vision.md`: why. Changes rarely.
2. `docs/decisions/NNNN-*.md`: design decisions. **Never edit an accepted decision's substance.** Write a new record that supersedes it, and mark the old one `Superseded by ADR-NNNN`.
3. Everything else: the README, the docs, the port checklist, and the code.

Behavior changes start in the documents. Code follows.
When you change a source document, update every derived document **in the same change**.

## Writing style

- **One sentence per line** in prose, so diffs stay readable.
- Start every Markdown file with `<!-- markdownlint-disable MD013 -->`.
  `rumdl`, which lints the Markdown, honors it.
- State targets as targets and measurements as measurements. Never present an unmeasured figure as a result.
- Put costs and limitations next to the feature they belong to. Be candid about weak defenses, especially that the record is tamper-evident, not tamper-proof, until its heads are signed.
- Plain, direct language. Avoid "magic", "seamless", "simply", "just", and "AI-powered".
- Follow the lexicon in [ADR-0005](docs/decisions/0005-identity.md): every themed word (the Ordeal, the Inquisition, a Verdict, the Dossier, the Hearing) has a plain meaning nearby, and the [Identity rules](#identity-rules) below decide where the theme may appear.

## Identity rules

Where the theme may and may not appear is set for every room in the [Theme rules](https://github.com/vixygrey/vixygrey/blob/main/.assets/BRAND.md#theme-rules) of the estate's master guide; Malefica's stricter rules below, from [ADR-0005](docs/decisions/0005-identity.md), add to them.
Malefica shares these rules with Hexward ([ADR-0005](docs/decisions/0005-identity.md), Hexward ADR-0031).
Hexward's `AGENTS.md` carries the same rule text.
Change them in both repositories together.

1. Identifiers stay plain. Package, crate, executable, file, and directory names, configuration keys, environment variables, tool names, JSON fields, and error codes use the project name or a plain word, never a themed word.
2. Model-facing text stays plain. Tool names, tool descriptions, input schemas, tool results, resource contents, and hook messages contain no themed word.
3. Plain command names are primary. Help text, shell completions, and documents lead with the plain name, and a themed name is only an alias that works the same way.
4. Install and setup instructions use only the plain command name, because people copy them from registries and host documentation.
5. Commands that other programs call have no themed alias.
6. Labels are plain. Use the GitHub default name where one exists, so `good first issue` and `help wanted` keep working.
7. Text that asks a person to act is plain in every voice. Errors, approval prompts, and safety notices contain no themed word. A glyph may stay when it has an ASCII fallback and states nothing the text does not also state. A label on a value the person reads, not follows, may keep its themed name, as Hexward's true name does.
8. The theme lives where a person is informed rather than asked: status, feeds, recaps, idle messages, document titles, issue template names, and release names.
9. Every themed word has a plain meaning, shown near its first use on a page.
10. A themed word has one meaning across both projects, or appears in only one of them.
11. The theme never makes light of real people who were persecuted, tortured, or executed.

## Product rules that code must honor

These are design commitments, not preferences. Do not work around them.

- **Scope.** A feature belongs only if it produces, stores, checks, or presents evidence the server observed. Planning, design, and review features belong in other tools ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md)).
- **Only the runtime writes the record.** It is append-only and hash-chained, and no tool edits it ([ADR-0002](docs/decisions/0002-evidence-record.md)).
- **The record never stores** source text, command output, command lines, environment variables, or anything from the agent's conversation ([ADR-0002](docs/decisions/0002-evidence-record.md)).
- **Evidence binds to content.** A run counts only for the blob IDs it observed, and only if its content held still during the run ([ADR-0002](docs/decisions/0002-evidence-record.md), [ADR-0006](docs/decisions/0006-many-agents.md)).
- **Settings and gate commands come only from the base branch's committed tree**, locally and in the pull request check, so a settings change takes effect only after it merges. No environment variable or flag overrides them ([ADR-0003](docs/decisions/0003-evidence-slices.md), [ADR-0012](docs/decisions/0012-settings-from-the-base.md)).
- **No uncommitted file leaves the machine.** Slices disclose only what bears on the commit ([ADR-0003](docs/decisions/0003-evidence-slices.md)).
- **No project command runs until the developer trusts it.** Trust is granted only through the interactive command line, never through an MCP tool ([ADR-0004](docs/decisions/0004-project-trust.md)).
- **No tool grants trust, changes settings, or writes outside the record** ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md)).
- **Malefica never reads a project's spec files.** Traceability comes from requirement IDs on tasks ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md)).
- **Every refusal tells the agent what to do next**, because a host may never show the agent the server instructions ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md)).
- **Configuration is TOML only** ([ADR-0007](docs/decisions/0007-gates-configuration.md)).
- **Malefica and Hexward have separate jobs:** no code dependency either way. They meet at Hexward's evidence export, the hook coexistence rules, and the edit contract ([ADR-0001](docs/decisions/0001-verification-and-provenance-layer.md), Hexward ADR-0017).

## Rust checks

```sh
cargo xtask ci
```

That one command installs the pinned tools under `target/xtask-tools`, then runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny --locked check`, and `cargo xtask check`.
CI runs the same command, in `.github/workflows/ci.yml`, on every pull request and every push to `main`.

- Tool versions (`rumdl`, `cargo-deny`, `cargo-llvm-cov`, and `jj-cli` for the Jujutsu tests), and the Go toolchain the tests run, are written only in `xtask/tools.toml`.
  Never write one in a workflow, a script, or a document.
- Rust 2024 edition. `rust-toolchain.toml` pins the Rust release Malefica builds with, and Dependabot moves it to each new stable release.
  `Cargo.toml`'s `rust-version` is the oldest Rust Malefica supports; raise it only when the code needs a newer release.
- Property tests use `proptest` with at least 256 cases. Every tamper check and every hashing and disclosure rule has one.
- Every error is typed and carries what happened, why, and what to do next.
- No `unwrap()` or `expect()` outside tests, except for invariants documented in a comment.
- Everything a model reads is plain, terse, and structured. Tool results carry output schemas.
- Shell out to `git` for anything git decides (blob IDs, filters, signatures, trailers), so Malefica agrees with the user's git.

## Do it right the first time

Quality is not traded for speed or effort in this repository.
The correct solution is the only acceptable solution, however much work it takes.

- **No hacks, workarounds, or shortcuts.** Fix the root cause, not the symptom.
- **No deferred correctness.** Do not leave `TODO`, `FIXME`, or "temporary" code that papers over a known problem. If something is out of scope, it gets its own issue, and the current change stays correct without it.
- **Never silence a signal.** Do not disable, skip, or weaken tests, property tests, evals, lints, CI checks, or compiler warnings to get a change through. An `#[allow(...)]` needs a comment explaining why the lint is wrong in that exact place.
- **Never swallow errors.** No ignored `Result`s, empty catch-alls, or fallbacks that hide a failure.
- **No special cases to pass a test or an eval.** Tests verify behavior; code never detects or bends around them. In a product that catches cheating, this rule is the product.
- **Fix the design when the design is wrong.** If the right solution conflicts with a decision record, stop, write a new ADR first, then implement.
- **If the right fix is bigger than the task, say so.** Stop, explain what the correct solution requires, and get agreement to widen the scope. Do not ship a smaller workaround in its place.
- Effort, time, and the size of a diff are never reasons to choose a lesser solution. When in doubt, ask rather than compromise.

## Version control

Use [Jujutsu](https://jj-vcs.github.io/jj/) (`jj`) by default, and fall back to `git` only for what jj can't do.
The repository is colocated: `.jj/` and `.git/` sit side by side, so GitHub and every git tool see an ordinary git repository, and jj picks up anything done with `git` on its next command.
To make an existing clone colocated, run `jj git init --colocate` in it; this changes nothing on GitHub.
The rules below hold whichever tool makes the commit.

### Commands

| Step | jj (default) | git (fallback) |
| :--- | :--- | :--- |
| Start work from the latest `main` | `jj git fetch`, then `jj new main@origin` | `git fetch`, then `git switch -c <branch> origin/main` |
| Write the commit message | `jj describe -m "<message>"` | `git commit -m "<message>"` |
| Start the next commit | `jj new` | Stage and commit again |
| Name the branch | `jj bookmark create <branch> -r <commit>` | Named when created, above |
| Stay current with `main` | `jj git fetch`, then `jj rebase -o main@origin` | `git fetch`, then `git rebase origin/main` |
| Fold a fix into an earlier commit | `jj absorb`, or `jj squash --into <commit>` | `git commit --fixup <commit>`, then `git rebase --autosquash origin/main` |
| Push the branch | `jj push --bookmark <branch>` | `git push -u origin <branch>` |
| Find the commit that broke something | `jj bisect run --range <good>..<bad> -- <test command>` | `git bisect run <test command>` |

jj doesn't read git's configuration, so it needs your identity and signing key in its own (`jj config edit --user`):

```toml
[user]
name = "Your Name"
email = "you@example.com"  # the email GitHub verifies your signatures against

[signing]
behavior = "drop"  # don't sign while working: jj rewrites commits on almost every command
backend = "ssh"    # or "gpg"
key = "/path/to/your-signing-key.pub"

[revsets]
git-sign-on-push = "~signed() & mine()"

[working-copy]
eol-conversion = "input"  # store text with LF line endings, as .gitattributes asks git to
```

With this, `jj git push` signs every unsigned commit of yours before it leaves the machine, so every commit that reaches GitHub is signed.
Signing matters most in this repository: the `protect-main` ruleset rejects unsigned and unverified commits, and `land-check` refuses a pull request that has one, so a jj commit pushed without this configuration cannot land.
Commits made with git are signed by git's own settings, as before.
To check signatures locally, set `signing.backends.ssh.allowed-signers` to the same allowed-signers file as git's `gpg.ssh.allowedSignersFile`.
Push with `jj push`, never plain `jj git push`.
`jj push` is the estate's alias: it runs this repository's pre-push hooks from `.pre-commit-config.yaml`, which scan the commits being pushed for secrets with gitleaks, and then runs `jj git push` with the same arguments.
Hallow's jj configuration provides it; on a machine Hallow doesn't manage, copy it from Hallow's `dotfiles/.config/jj/conf.d/estate.toml`.
With git, install the hooks once, so they scan staged changes before each commit and the commits being pushed before each push: `pre-commit install --hook-type pre-commit --hook-type pre-push`.
`eol-conversion` applies only to files jj reads after it is set, so set it before creating or cloning a repository.

### Trunk-based development

- `main` is the trunk. It is always releasable: it builds, every test, property test, and eval passes, and the docs are consistent.
- All work happens on short-lived branches (bookmarks, in jj) cut from the latest `main`, merged back within a day or two.
- Name branches `<type>/<issue-number>-<short-slug>`, for example `feat/12-evidence-record` or `docs/15-trust-prompt`.
- Rebase on `main` to stay current; never merge `main` into a branch.
- Every change lands through a pull request.
  Only the head commit of a pull request that `land-check` accepted reaches `main`, pushed by the `Land` workflow as a fast-forward, as [Pull requests](#pull-requests) describes.
- Every commit is signed with a key on its author's GitHub account, whichever tool makes it.
  The `protect-main` ruleset rejects unsigned and unverified commits.
  jj signs only when configured to, as [Commands](#commands) shows.
- Unfinished capabilities stay unwired from user-facing surfaces (not registered as tools, commands, or config keys) until they are done.

### Issue before code

Every change, including documentation, starts with a GitHub issue.

1. **Open or find the issue first.** File it with the form that fits: Grievance (bug report), Petition (feature request), or Writ (planned work). It states the problem, why it matters, the acceptance criteria, and the ADRs it touches. A new feature cites the scope test.
2. **Agree on the approach** in the issue when the change involves a design choice, before writing code.
3. **Branch from `main`** using the issue number in the branch name.
4. **Link everything back:** commits reference the issue in a `Refs: #N` footer, and the pull request closes it with `Closes #N`.

If you cannot create or find an issue, stop and ask a human to create one. Do not start the work without it.
The one exception is Dependabot's update pull requests, which describe themselves.

### Atomic commits

- One logical change per commit. Every commit builds, passes lint, and passes all tests on its own, so bisecting always works.
- Documents and the code that implements them go in the same commit when they change together.
- Separate refactors from behavior changes: the refactor commit first, then the change.
- Fold fixes into the commit they belong to before opening a pull request, so no `wip` or `address review` commits reach `main`.
- Never commit `.malefica/runtime/`, secrets, credentials, or generated build output.
- Once Malefica can run on itself, this repository uses it: code changes go through its TDD tool, and its evidence slices and trailers are committed like any other project's.

### Conventional Commits

Follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/):

```text
<type>(<optional scope>): <imperative summary, lowercase, no period>

<body: what changed and why, wrapped at 72 columns>

Refs: #<issue>
```

- **Types:** `feat`, `fix`, `docs`, `test`, `refactor`, `perf`, `build`, `ci`, `chore`, `revert`, and `sec` for a change made for security, such as a fix for a vulnerability or a hardening.
- **Scopes:** a crate (`malefica`, `cli`), a component (`record`, `slices`, `trust`, `gates`, `hooks`, `adapters`), or a document area (`adr`, `evals`, `skills`).
- **Breaking changes:** add `!` after the type or scope, and a `BREAKING CHANGE:` footer describing the migration.

### Pull requests

- **Title:** a Conventional Commit summary.
- **Body:** `Closes #N`; what changed and why; the ADRs affected; how it was verified (tests, property tests, evals, lint, manual checks); any follow-up issues opened. The pull request template has a heading for each.
- **Size:** small enough to review in one sitting.
- **Land** through the `Land` workflow, which pushes the pull request's head commit to `main` as a fast-forward, so the commits keep their hashes and their authors' signatures:
  1. Rebase the branch on the current `main`, and wait for every required check to pass on its head commit.
  2. Start `Land` from `main`, in the Actions tab or with `gh workflow run land.yml --ref main -f pull-request=<number>`.
  3. Its `check` job runs `cargo xtask land-check <number>`, which refuses the pull request, saying what to do next, unless every rule on `main` holds for it.
  4. The maintainer approves the `push` job, which pushes the checked commit with the deploy key.
     GitHub marks the pull request merged and closes its issue.
- **Why a workflow.** The ruleset requires signed commits, and GitHub cannot sign the commits a rebase merge creates, while a squash merge would lose the atomic commits.
  A fast-forward push needs a bypass, and no person or role holds one, because a bypass held by an account goes with every credential that acts as it, SSH keys included ([ADR-0008](docs/decisions/0008-branch-protection.md)).
  Only deploy keys can bypass `protect-main`, and the only one is a secret of the `land` environment, which accepts jobs only from `main` and waits for the maintainer's approval.
- **The cost.** `land-check` stands in for every rule the deploy key bypasses, so it refuses any rule or setting it cannot verify, and a new rule on `main` blocks landing until `xtask/src/land.rs` verifies it.
  Anyone who can approve the `push` job, or add a deploy key, can still put a commit on `main`.
  Keep both with the maintainer.

### GitHub CLI

These `gh` commands run without asking first:

- every `gh issue` command except `gh issue delete` and `gh issue transfer`;
- `gh pr create`, `gh pr checkout`, `gh pr status`, `gh pr checks`, `gh pr view`, and `gh pr list`;
- `gh run list`, `gh run watch`, and `gh run view`.

Every other `gh` command needs the user's approval, each time, before it runs: for example `gh pr merge`, `gh pr edit`, `gh pr comment`, `gh issue delete`, `gh repo`, `gh release`, and `gh api`.
Say what the command will do and wait for a yes; approval for one command never covers the next.
In this repository that includes `gh workflow run land.yml`, which starts the `Land` workflow, and `cargo xtask land-check`, which calls `gh api` itself.

## When you're unsure

- If a request conflicts with an accepted decision, stop and say so instead of quietly diverging.
- If a feature might not pass the scope test, ask before building it.
- Prefer a smaller, complete change over a larger, partial one, but never a smaller incorrect one.
