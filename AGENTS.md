<!-- markdownlint-disable MD013 -->

# AGENTS.md

Guidance for AI coding agents working in this repository.
People should start with the [README](README.md), [CONTRIBUTING.md](CONTRIBUTING.md), and the decision records in [docs/decisions/](docs/decisions/); this file is the short version for agents.

## What this project is

Malefica is a Rust MCP server, CLI, and host hook adapters that make agent-written code provably test-verified.
It runs a project's committed test commands itself, records what it observed in a hash-chained record that only it writes, blocks edits and commits that no observed test covers, and puts a redacted slice of its evidence beside every commit for reviewers.
It is a verification and provenance layer, **not** a workflow framework ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).

**Current status: early development.** The port is in progress, and the decisions, accepted and proposed, are in [docs/decisions/](docs/decisions/).
Landed: the workspace and its checks, `init` with its command detection and git hooks, the ported core, the evidence record, `gates.toml` with the gate runner and queue, project trust with the verify gate, TDD cycles, the edit and commit checks, evidence slices, and the pull request check with its adoption report.
The CLI has the `init`, `record`, `trust`, `check-pr`, `ci verify`, `ci install`, `hook pre-commit`, `hook commit-msg`, `hook post-commit`, `hook pre-push`, `evidence commit`, `check-config`, `check-edit`, `adapters install`, `adapters print`, and `mcp` commands, and `malefica mcp` serves six tools: `malefica_tdd_cycle`, `malefica_verify_gate`, `malefica_record_task`, `malefica_record_bug`, `malefica_read_record`, and `malefica_status`.
The host adapters for Claude Code, Codex, Copilot CLI, Pi, Oh My Pi, OpenCode, and Antigravity run `check-edit` before each file edit; `init --host` and `adapters install` install them.
Still to come: checking edits made through Hexward ([#174](https://github.com/vixygrey/malefica-mcp/issues/174)), `malefica_trace_report` ([#103](https://github.com/vixygrey/malefica-mcp/issues/103)), the skills and `malefica_get_skill` ([#15](https://github.com/vixygrey/malefica-mcp/issues/15)), releases ([#17](https://github.com/vixygrey/malefica-mcp/issues/17)), signing, and the eval suite, called the Trials ([#16](https://github.com/vixygrey/malefica-mcp/issues/16)).
The port from TrueNorth MCP runs through GitHub issues, tracked in [#3](https://github.com/vixygrey/malefica-mcp/issues/3), with [docs/port-checklist.md](docs/port-checklist.md) as their detailed reference. The checklist is deleted when the port is complete.

## Read before you change anything

| If you are changing... | Read first |
| :--- | :--- |
| Anything | [docs/vision.md](docs/vision.md), [verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md) |
| A design choice | The relevant record in [docs/decisions/](docs/decisions/), and its section in [docs/design/](docs/design/README.md) |
| The record, slice, `gates.toml`, or `rules.toml` format, or code under a spec's `paths` | The spec in [docs/specs/](docs/specs/README.md), and its reference in [docs/formats/](docs/formats/) |
| The evidence record, slices, or the pull request check | [evidence-record](docs/decisions/evidence-record.md), [evidence-slices](docs/decisions/evidence-slices.md), [docs/formats/record.md](docs/formats/record.md) |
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
| Any user-facing text, CLI output, or tool result wording | [identity](docs/decisions/identity.md), the [Identity rules](#identity-rules) below, and [.assets/BRAND.md](.assets/BRAND.md) |
| Code carried over from TrueNorth | [docs/port-checklist.md](docs/port-checklist.md) |

## Document hierarchy

Documents are layered; derived documents must never contradict their sources.

1. `docs/vision.md`: why. Changes rarely.
2. `docs/decisions/<topic>.md`, and the estate-wide records in Muniment: design decisions, recorded only above the threshold in Muniment's [decision-records](https://github.com/vixygrey/muniment/blob/main/docs/decisions/decision-records.md).
   **A changed decision is rewritten in place**, after the maintainer approves its decision paragraph in the issue, with a dated History line that links the last commit holding the old text.
   Cite a record by its topic, with a relative link; the Former numbers table in [docs/decisions/](docs/decisions/README.md#former-numbers) resolves the old `ADR-NNNN` numbers.
3. `docs/specs/<spec>.md`: the requirements on the formats other tools read, each with the test that shows it, in Muniment's [specs](https://github.com/vixygrey/muniment/blob/main/docs/decisions/specs.md) format. Every spec is anchored: a pull request that changes a spec's `paths` changes the spec too, or one of its commits carries `Spec-unchanged: <spec>, <reason>`, and each `Test:` names a test `cargo test --workspace -- --list` prints; `cargo xtask check hedgewitch` checks both.
   `docs/design/`: how each decision works. `docs/formats/`: each format byte for byte.
4. Everything else: the README, the other docs, the port checklist, and the code.

Behavior changes start in the documents. Code follows.
When you change a source document, update every derived document **in the same change**.

## Writing style

- **One sentence per line** in prose, so diffs stay readable.
- Start every Markdown file with `<!-- markdownlint-disable MD013 -->`, except decision records, specs, and design files, which start with the frontmatter Hedgewitch reads; a design file puts it after its title.
  `rumdl`, which lints the Markdown, honors it.
- State targets as targets and measurements as measurements. Never present an unmeasured figure as a result.
- Put costs and limitations next to the feature they belong to. Be candid about weak defenses, especially that the record is tamper-evident, not tamper-proof, until its heads are signed.
- Mark design that isn't built: `> **Target design, not built:** #N.` opens the passage, naming the issue that builds it, and the change that builds it removes the marker.
- Plain, direct language. Avoid "magic", "seamless", "simply", "just", and "AI-powered".
- Follow the lexicon in [docs/design/identity.md](docs/design/identity.md#identity): every themed word (the Ordeal, the Inquisition, a Verdict, the Dossier, the Hearing) has a plain meaning nearby, and the [Identity rules](#identity-rules) below decide where the theme may appear.

## Identity rules

Where the theme may and may not appear is set for every room in the [Theme rules](https://github.com/vixygrey/muniment/blob/main/.assets/BRAND.md#theme-rules) of the estate's master guide; Malefica's stricter rules below, from [identity](docs/decisions/identity.md), add to them.
Malefica shares these rules with Hexward ([identity](docs/decisions/identity.md), Hexward's [identity](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/identity.md)).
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

That one command installs the pinned tools under `target/xtask-tools`, then runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `cargo deny --locked check`, and `cargo xtask check`.
CI runs the same command, in `.github/workflows/ci.yml`, on every pull request and every push to `main`.
`cargo xtask check` includes Hedgewitch's `tend`, which checks the decision records and the specs against the test list and `origin/main`, so a clone needs that branch and the history back to its merge base.

- Tool versions (`rumdl`, `cargo-deny`, `cargo-llvm-cov`, `cargo-fuzz`, `actionlint`, `hedgewitch`, and the hook managers the tests run: `lefthook`, `husky`, and `pre-commit`), and the Go and Node toolchains the tests run, are written only in `xtask/tools.toml`.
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
- **Fix the design when the design is wrong.** If the right solution conflicts with a decision record, stop, propose the record's new text in the issue, and wait for approval.
- **If the right fix is bigger than the task, say so.** Stop, explain what the correct solution requires, and get agreement to widen the scope. Do not ship a smaller workaround in its place.
- Effort, time, and the size of a diff are never reasons to choose a lesser solution. When in doubt, ask rather than compromise.

## Version control

Use git.
Malefica supports git only ([git-only](docs/decisions/git-only.md)), and this repository is developed with it.

### Commands

| Step | Command |
| :--- | :--- |
| Start work from the latest `main` | `git fetch`, then `git switch -c <branch> origin/main` |
| Write a commit | `git commit -m "<message>"` |
| Stay current with `main` | `git fetch`, then `git rebase origin/main` |
| Fold a fix into an earlier commit | `git commit --fixup <commit>`, then `git rebase --autosquash origin/main` |
| Push the branch | `git push -u origin <branch>`, and `git push --force-with-lease` after a rebase |
| Find the commit that broke something | `git bisect run <test command>` |

Sign every commit with a key on your GitHub account:

```sh
git config commit.gpgsign true
git config gpg.format ssh  # leave unset for gpg
git config user.signingkey /path/to/your-signing-key.pub
```

With `commit.gpgsign` set, git also signs the commits a rebase rewrites.
Signing matters most in this repository: the `protect-main` ruleset rejects unsigned and unverified commits, including in a pull request's branch.
To check signatures locally, set `gpg.ssh.allowedSignersFile` to a file that lists your key.
Install the hooks once, so they scan staged changes for secrets with gitleaks before each commit, and the commits being pushed before each push: `pre-commit install --hook-type pre-commit --hook-type pre-push`.

### Trunk-based development

- `main` is the trunk. It is always releasable: it builds, every test, property test, and eval passes, and the docs are consistent.
  Pull requests are checked on Linux x64, and every supported platform ([supported-platforms](docs/decisions/supported-platforms.md)) is checked after they land, so a release is cut only from a commit whose CI on `main` passed on all of them.
- All work happens on short-lived branches cut from the latest `main`, merged back within a day or two.
- Name branches `<type>/<issue-number>-<short-slug>`, for example `feat/12-evidence-record` or `docs/15-trust-prompt`.
- Rebase on `main` to stay current; never merge `main` into a branch.
- Every change lands through a pull request.
  It lands as a merge commit of a branch that is up to date with `main`, as [Pull requests](#pull-requests) describes.
- Every commit is signed with a key on its author's GitHub account.
  The `protect-main` ruleset rejects unsigned and unverified commits.
- Unfinished capabilities stay unwired from user-facing surfaces (not registered as tools, commands, or config keys) until they are done.

### Issue before code

Every change, including documentation, starts with a GitHub issue.

1. **Open or find the issue first.** File it with the form that fits: Grievance (bug report), Petition (feature request), or Writ (planned work). It states the problem, why it matters, the acceptance criteria, and the decision records it touches. A new feature cites the scope test.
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
- **Merge commits** keep GitHub's default message, "Merge pull request #N from <branch>", and are the one exception: changelog tools skip them, so each change is counted once, from its own commits.

### Pull requests

- **Title:** a Conventional Commit summary.
- **Body:** `Closes #N`; what changed and why; the decision records affected; how it was verified (tests, property tests, evals, lint, manual checks); any follow-up issues opened. The pull request template has a heading for each.
- **Size:** small enough to review in one sitting.
- **Land** with GitHub's **Create a merge commit** button, the only merge method the repository allows:
  1. Rebase the branch on the current `main`; the `protect-main` ruleset refuses a branch that is behind it, so the merge commit's tree is the tree CI tested.
     Never use the **Update branch** button, in either form: merging `main` into the branch is refused by the `commits` job, and rebasing it on GitHub leaves the rewritten commits unsigned, which `protect-main` refuses.
  2. Wait for the `Checks` check to pass on the head commit.
  3. The maintainer merges with GitHub's default merge commit message.
     The branch's commits land unchanged, with their hashes and their authors' signatures, and GitHub signs the merge commit.
- **Why merge commits.** The ruleset requires signed commits, and GitHub cannot sign the commits a rebase merge creates, while a squash merge would lose the atomic commits.
  A merge commit keeps both, with no bypass of the ruleset, so GitHub enforces every rule on `main` itself.
- **The cost.** History on `main` is not linear.
  Use `git log --first-parent` to see one line per pull request, and `git bisect --first-parent` to bisect pull requests before commits.
  The ruleset no longer refuses merge commits, so the `commits` job in CI refuses a pull request that contains one.

### GitHub CLI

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
