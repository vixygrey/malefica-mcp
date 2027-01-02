<!-- markdownlint-disable MD013 -->

# Contributing to Malefica

Malefica is built decision-first.
A change to behavior starts as a change to the documents, and code follows.

## Before you start: the scope test

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed ([verification-and-provenance-layer](docs/decisions/verification-and-provenance-layer.md)).
A feature that helps an agent plan, design, review, or organize work does not belong here, however useful it is.
Other tools do that work, and Malefica is meant to sit beneath them.
Every feature request cites the scope test, and it is the first thing a review checks.

## How the documents fit together

1. [docs/vision.md](docs/vision.md) says why. It changes rarely.
2. [docs/decisions/](docs/decisions/) records each design decision, one file per topic. A changed decision is rewritten in place, with a dated History line, after the maintainer approves it in the issue.
3. [docs/design/](docs/design/README.md) describes how each decision works.
4. Everything else, including the README, the other docs, the port checklist, and the code, follows from those.

When a change touches a decision, update the source document and every derived document in the same pull request, so they never drift apart.

## Taking part

Everyone who takes part follows [The Covenant](CODE_OF_CONDUCT.md), the project's code of conduct.

- Report bugs with the **Grievance** issue template, request features with the **Petition** template, and file work the maintainers have decided to do, such as docs, chores, refactors, and follow-ups, with the **Writ** template. Report security problems privately, as [SECURITY.md](SECURITY.md) describes, never in a public issue.
- Labels are plain, so anyone can filter on them ([identity](docs/decisions/identity.md)): `bug`, `enhancement`, `documentation`, `build`, `ci`, `adr`, `evals`, `question`, `duplicate`, `invalid`, `wontfix`, `good first issue`, and `help wanted`.

## Workflow

1. Check what the change needs, as Muniment's [approval](https://github.com/vixygrey/muniment/blob/main/docs/decisions/approval.md) record sets out:

   | Change | What it needs |
   | :--- | :--- |
   | Wording that changes no meaning, or a dependency or tool update | A pull request |
   | A fix or refactor that keeps the intended behavior | A pull request, after an issue only if it needs discussion |
   | A new or changed requirement or decision record | An issue, its text approved there, then the pull request |

   An issue states the problem, why it matters, the acceptance criteria, and the decisions it touches.

2. Branch from the latest `main` as `<type>/<issue-number>-<short-slug>`, for example `feat/12-evidence-record`, and follow [Version control](#version-control).

3. Open a pull request from the template, and keep it rebased on `main`.

4. Once every required check passes on a branch that is up to date with `main`, the maintainer merges it with a merge commit.

[AGENTS.md](AGENTS.md) has the product rules, and they apply to people as much as to agents.

## Writing style

- One sentence per line in Markdown, so diffs show exactly what changed.
- Start every Markdown file with `<!-- markdownlint-disable MD013 -->`, except decision records, specs, and design files, which start with the frontmatter Hedgewitch reads; a design file puts it after its title.
- State targets as targets and results as results. Never present an unmeasured figure as a result.
- Name costs and limitations next to the feature they belong to, and be candid about weak defenses, such as that the record is tamper-evident, not tamper-proof, until its heads are signed.
- Mark design that isn't built: `> **Target design, not built:** #N.` opens the passage, and the change that builds it removes the marker.
- Plain, direct language. Avoid "magic", "seamless", "simply", "just", and "AI-powered".
- Everything a model reads, and everything that asks a person to act, is plain. The tribunal theme lives only where a person is informed, as the [identity rules](docs/identity-rules.md) set out, and every themed word in the [lexicon](docs/design/identity.md#the-lexicon) has a plain meaning nearby.

## Version control

Use git: Malefica supports git only ([git-only](docs/decisions/git-only.md)), and this repository is developed with it.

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
- **Body:** `Closes #N`; what changed and why; the decision records affected; the requirements affected; how it was verified (tests, property tests, evals, lint, manual checks); which AI tools helped and how, as [AI-DECLARATION.md](AI-DECLARATION.md) says, or "None."; any follow-up issues opened. The pull request template has a heading for each.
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

## Checks

One command runs every check, on a fresh clone too:

```sh
cargo xtask ci
```

It installs the pinned tools under `target/xtask-tools`, so it never replaces a tool you installed yourself, and then runs, in order:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny --locked check
cargo xtask check
```

`cargo xtask check` includes Hedgewitch's `tend`, which checks the decision records and specs and compares your committed change with `origin/main`, so fetch `main` first; in a shallow clone, run `git fetch --unshallow`.
After moving the repository to another directory, run `cargo clean` once, or the integration tests fail.
Continuous integration runs the same command, and the `Checks` check must pass before a pull request can merge.
[docs/tooling.md](docs/tooling.md) describes each check, the coverage and dependency rules, how tool versions are pinned, and how to run the fuzz targets.

## Tests and the Trials

- Every tamper check and every hashing and disclosure rule has a `proptest` property with at least 256 cases.
- Generated files, such as the workflows `malefica ci install` writes, have `insta` snapshot tests under `crates/malefica/src/snapshots/`. A change to a template fails its snapshot and writes a `.snap.new` file beside it: read it, and rename it over the `.snap` file when the change is the one you meant.
- The Trials drive the real packaged binary the way an agent would. Each tamper scenario must show Malefica refusing a specific way of cheating, and the control scenario must show an honest agent getting through.
- A change that weakens a check must come with the eval that proves the check still holds. Code never detects or bends around a test or an eval.

## Governance

Malefica is maintained by Grey Vixfen (`vixygrey`), who has the final say on what lands.

- Design decisions are made in the open, as decision records reviewed through pull requests. Anyone can propose one by opening an issue and then a pull request that adds the record.
- The maintainer accepts or declines each proposal with a stated reason, recorded in the issue or the record itself.
- The shared [identity rules](docs/identity-rules.md) change only together with Hexward's, in both repositories.
- If the project gains regular contributors, this section will describe how maintainers are added, through a decision record.
