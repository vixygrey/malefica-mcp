<!-- markdownlint-disable MD013 -->

# ADR-0003: Evidence travels with each commit as a redacted slice, judged by the base branch's rules

**Status:** Accepted, partly superseded by [ADR-0009](0009-in-toto-evidence.md): the test job no longer signs its result, and pull requests from forks stay unsigned for a new reason.
It is also partly superseded by [ADR-0011](0011-file-classes.md): the pull request check also judges build files.
[ADR-0012](0012-settings-from-the-base.md) partly supersedes it too: rule 1 reads settings from the base branch, not `HEAD`, and adoption waits for the merge.
So does [ADR-0013](0013-jujutsu-repositories.md): the hooks gain `hook pre-push`, `evidence commit` adds slices under jj, and slice paths under `.jj/` are rejected.
[ADR-0020](0020-git-only.md) partly supersedes it too: `evidence commit` commits with git, and `init` prints no guidance for jj repositories.
[ADR-0022](0022-post-commit-keeps-slices.md) partly supersedes it too: the hooks gain `hook post-commit`, which keeps a partial commit's slices in the index.
[ADR-0023](0023-detected-entry.md) partly supersedes "Adoption": `init` records what it detected in a `detected` entry, not the `opened` entry, and writes the first slice itself.
[ADR-0015](0015-malefica-directory-protected.md) partly supersedes rule 4: the edit check protects all of `.malefica/`, not only `config/` and `evidence/`.
[ADR-0017](0017-slices-disclose-committed-paths.md) partly supersedes "What a slice shows": an entry is disclosed when it bears on a path the slice's commit or the base publishes, not only a file in the commit, and every value that holds a path follows the same rule.
[ADR-0018](0018-judge-what-the-pull-request-changed.md) partly supersedes "The pull request check": it judges the files the pull request changed, those that differ at the head from both the base tip and the merge base.
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [ADR-0002](0002-evidence-record.md), [ADR-0004](0004-project-trust.md), [ADR-0006](0006-many-agents.md)

## Context

ADR-0002 keeps the evidence record local and anchors its head in commit trailers.
A trailer proves that a record existed and how far it reached, but a reviewer cannot see the entries behind it.
Malefica's claim is that a reviewer can tell whether a change was test-verified, so reviewers need the evidence from the first release, not from phase 2.

Sharing evidence raises three problems:

- **Privacy.** The record lists paths and blob IDs of files that were never committed. A file name can leak on its own, and a blob ID lets anyone confirm a guess about a file's whole content. Timestamps show when someone works. In a public repository, anything pushed stays public even after a later commit removes it.
- **Untrusted input.** Evidence in a pull request comes from the contributor's machine. CI must treat it as hostile input, and until signing arrives, reviewers must not read it as proof.
- **Settings an agent can edit.** The settings that control sharing and the commit trailer live in the repository, where an agent can edit them. An agent cannot be stopped from editing a file. The design has to make sure an edit never takes effect silently.

ADR-0002's selective disclosure makes the privacy problem solvable: a slice can hide a field and still verify.

## Decision

### Slices

- At each commit that adds entries, the `pre-commit` hook writes a slice of the record and stages it as `.malefica/evidence/<chain>-<from>-<to>.jsonl`, where `<from>` and `<to>` are the first and last `seq` it covers.
- A slice covers every entry since the previous slice of the same chain in the committed tree. One worktree's chain runs across all its branches, so slices on different branches can overlap: branch A's slice might cover entries 10 to 20 while branch B's next slice covers 10 to 30. That is deliberate. Each branch's slices hold every entry since its own last slice, so no branch can miss evidence for its own code.
- Verification merges a chain's slices by `seq`. Where slices overlap, the same `seq` must carry the same hash, and a disclosed copy of an entry is used over a stub. Gaps are allowed, since entries from other branches need not be present.
- Unique names mean slices never conflict in a merge.
- A slice is bound to its commit by content: its disclosed entries name the blob IDs the commit contains. It does not name the commit hash, so a rebase or squash that keeps the content keeps the slice valid.
- The first line is a header: the schema version, the chain ID, the repository's root commit, the `seq` range, and the settings digest. Every later line is one entry.
- `.malefica/evidence/` is marked `linguist-generated` in `.gitattributes`, so GitHub collapses slices in pull request diffs.

### What a slice shows

An entry is **disclosed** when it bears on the commit: a `tdd_step` or `verify_gate` entry whose tested content includes a file in the commit, a `task` or `bug` entry those entries refer to, and a `refused` entry about a file in the commit.
`trusted` entries are always disclosed, so a reviewer can match runs to trust grants. `opened` entries are disclosed too, since the slice header already carries their chain ID and root commit.
Every other entry is a **stub**: `seq`, `prev`, `hash`, and its field digests, with no values. Stubs keep the chain unbroken and show only how many entries there were.

Within a disclosed entry:

| Field | Shown |
| :--- | :--- |
| `v`, `kind`, `config`, `commands`, `session`, `client`, receipts, exit codes, durations, command digests | Always |
| Tested content for files in the commit: path and blob ID | Always. The commit publishes them anyway. |
| Tested content for files not in the commit | Never. Digest only, so neither the path nor the content leaks. |
| `date` | Unless `evidence.time` is `none` |
| `time` | Only when `evidence.time` is `full` |
| A refusal's reason code | Unless `evidence.refusals` is `check-only` |

### Settings

The evidence settings live in `.malefica/config/rules.toml`. The defaults are the most private choice that still answers a reviewer's question.

| Setting | Values | Default |
| :--- | :--- | :--- |
| `evidence.share` | `commit`, `none` | `commit` |
| `evidence.time` | `date`, `full`, `none` | `date` |
| `evidence.refusals` | `reasons`, `check-only` | `reasons` |
| `evidence.commit_trailer` | `true`, `false` | `true` |
| `settings.signed_by` | A path to an SSH allowed-signers file, or none | none |
| `commits.require_reference` | `true`, `false` | `false` |
| `commits.reference_pattern` | A regular expression for issue or ticket IDs | `#[0-9]+` or `[A-Z][A-Z0-9]+-[0-9]+` |

### Protecting settings and gate commands

An agent has the same file and shell access as the developer, so Malefica cannot stop it from editing a file.
It makes sure that every edit to settings or gate commands either does nothing, shows up as its own commit, or fails a check the agent cannot reach:

1. **Committed only.** The runtime reads `.malefica/config/` from the committed tree at `HEAD`, never from the working tree. An uncommitted edit changes nothing.
2. **No overrides.** No environment variable or command-line flag can change a setting or a gate command. This drops TrueNorth's `TRUENORTH_VERIFY_CMD` and `TRUENORTH_TEST_CMD`, which any file that sets the server's environment, such as `.mcp.json`, could set.
3. **Settings commits stand alone.** When `.malefica/config/` already exists at `HEAD`, the commit check refuses a commit that changes it along with any other file outside `.malefica/evidence/`, where the commit's own slice lives. A changed setting cannot hide in a feature commit.
4. **Protected paths.** The edit check refuses the host's file-edit tools on `.malefica/config/` and `.malefica/evidence/`. Malefica owns those directories, so an agent has no reason to edit them. A shell command can still reach them, which is why rule 5 exists.
   Git hooks are not protected. Projects keep other hooks beside Malefica's, and agents edit them for good reasons. Removing or disabling Malefica's hook is caught by rule 5 instead: code committed without the hook fails the pull request check unless a later slice shows a passing run observed it. The TDD tool and the verify gate also report in their results when Malefica's hooks are not installed or not active, so the agent and developer find out before the pull request.
5. **The base branch decides.** The pull request check reads settings and gate commands from the branch the pull request merges into, not from the pull request. A pull request that turns off the trailer, stops sharing, or changes a verify command is checked under the old rules. The change takes effect only after a reviewer merges it.
6. **The check cannot be rewritten by the pull request it judges.** GitHub normally runs a pull request's own copy of a workflow, so a pull request could rewrite a check to always pass. The evidence job therefore runs from the base branch's copy of the workflow (see "The pull request check" below). Teams can add CODEOWNERS entries for `.malefica/config/` and `.github/workflows/` and require a code owner's review. `malefica ci install --codeowners` adds them, but nothing depends on them, because a solo maintainer cannot approve their own pull requests.

### Adoption

The base branch rule protects settings once Malefica is installed.
The pull request that installs it sets everything for the first time, and an agent may be the one running `init`.
Malefica cannot tell whether a person or an agent ran a command, so it leaves the agent nothing to decide and puts every decision in front of a reviewer before it takes effect.

- **Safe defaults only.** `init` writes the defaults in the table above and has no flags that loosen them. Turning off the trailer or sharing means editing `rules.toml`, which shows in the diff.
- **Detected commands.** `init` detects the verify and test commands instead of asking for them, and records what it detected in the `opened` entry of the record. It grants trust only when a person confirms them interactively (ADR-0004).
- **Commit the configuration first.** Malefica reads settings and gate commands only from the committed tree, so gates cannot run until `.malefica/config/` is committed. `init` says so, and the adoption commit is the first thing to make.
- **An adoption report.** When the base branch has no `.malefica/config/`, `check-pr` treats the pull request as an adoption. It reports every decision for the reviewer: every verify command and the test template in full, with a warning when they differ from what `init` detected, any path the file classes exclude from implementation (ADR-0007), a warning for a command that cannot fail (such as `true`, `exit 0`, or a bare `echo`), every setting that differs from its default, and any CODEOWNERS entries the pull request adds. The adoption pull request is governed by whatever branch protection the project already has. GitHub reads CODEOWNERS from the base branch, so owners added by the adoption take effect only after it merges.
- **Repository settings stay with people.** `ci install` never changes repository settings through the GitHub API, even when its token would allow it. It prints the branch protection and CODEOWNERS steps for a person to follow. The docs recommend giving agents a token without the Administration permission, so an agent cannot turn branch protection off either.
- **Signed settings commits (optional).** When `settings.signed_by` names an allowed-signers file, every commit that changes `.malefica/config/` must be signed by a key in that file, and `check-pr` verifies the signature with git. The file comes from the base branch, like every other setting. Keeping those keys out of the agent's environment is the one layer that separates a person's decision from an agent's. It is optional because it needs key management.

### Hooks beside other tools

Malefica does not take over a project's git hooks.
Its hooks are two commands, `malefica hook pre-commit` and `malefica hook commit-msg`.

- When the project uses no hook manager, `init` installs small `pre-commit` and `commit-msg` scripts that call them, and sets `core.hooksPath`.
- When the project already uses one, such as husky, lefthook, the pre-commit framework, or its own `core.hooksPath` directory, `init` changes nothing there and prints the line to add, the way Hexward handles host hooks (Hexward ADR-0017).
- When the project's existing hook files already exist at the paths Malefica would use, `init` never overwrites them.

### The pull request check

`malefica ci install` writes two workflows from templates in the binary, because a workflow has one set of triggers and the two jobs need different ones. It never overwrites an existing file, and it prints the branch protection steps.

The **evidence job** runs `malefica check-pr --base <ref>`.
It uses the `pull_request_target` trigger, so GitHub runs the base branch's copy of its workflow file, which the pull request cannot change.
It reads the pull request's commits and slices only as data: it runs a released Malefica binary, never code or scripts from the pull request, and has no secrets.
`ci install` writes the Malefica version and that release's SHA-256 into the workflow. The job downloads exactly that release and checks the checksum before running it. Upgrading the version is an ordinary pull request.
It judges the pull request's final code, not each commit.
Rebases, cherry-picks, and merges replay or create commits without running the `pre-commit` hook, so a commit-by-commit rule would fail ordinary history edits.
What merges is the code at the pull request's head, so that is what must be observed.

Under the base branch's settings, it checks that:

- every implementation and test file whose content at the pull request's head differs from the base branch's tip has, at the head, the blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed, in that entry's `HEAD` tree or its tested content, and that entry's content did not change during the run (ADR-0006)
- every slice in the pull request parses under the strict rules below, slices of one chain agree wherever they overlap, and every trailer, when the base requires them, names a head that a slice in the pull request reaches
- every commit that changes `.malefica/config/` changes nothing else outside `.malefica/evidence/`, and the check names every path such a change moves out of the implementation class (ADR-0007)

Comparing against the base branch's tip, not the point where the branch started, means code brought in by merging the base branch is not judged again, while conflict resolutions are.
The check also reports, for each commit, whether its own content was observed. That report is informational: a rebased or merged commit can fail it while the pull request passes.

After a rebase or merge that changes code, the developer reruns the verify gate and commits. The `pre-commit` hook adds a slice with the new run, and an empty commit (`git commit --allow-empty`) is enough when nothing else changed.

The **test job** runs the base branch's verify commands on the pull request's head and reports the result.
It uses the `pull_request` trigger, because it runs the pull request's code. A pull request can change this job's workflow file, so its result is only as strong as the review of that change. The evidence job never depends on it.
On pull requests from the same repository, the test job signs a statement of that result with GitHub's keyless artifact attestations, the same mechanism Malefica's releases use. Pull requests from forks get the check without the attestation, because forks get no signing token.

The two jobs report the two kinds of evidence separately: **self-reported** for slices, which the contributor's runtime wrote and nothing signs yet, and **attested by CI** for the signed result.

### Strict parsing

Slices are hostile input:

- Each slice is limited in size and entry count, with the limits in the published schema.
- Paths must be repository-relative and normalized. Absolute paths, `..`, and paths under `.git/` are rejected.
- Unknown fields, kinds, and schema versions are rejected, not ignored.
- Nothing in a slice is executed, and the check never reads commands from a slice.
- Only the evidence job uses `pull_request_target`, and it never checks out the pull request into a place where anything runs it. The test job, which runs pull request code, uses `pull_request`, so fork code never runs with repository secrets.

## Consequences

- Reviewers see the evidence behind every pull request from the first release, with a per-commit report beside it. Phase 2 narrows to signing local chain heads, the runtime traceability gate, and the outcome benchmark.
- No path, file name, or content of an uncommitted file ever leaves the machine. Shared slices reveal how many entries were hidden and how many uncommitted files each run saw, and nothing more about them.
- Disclosed entries can include blob IDs of earlier versions of committed files, such as the implementation at red. Those versions were never published, but they are drafts of files the commit makes public.
- Until phase 2, slices are self-reported. Forging one takes deliberate work: building a chain that verifies, matches the commit's content, and reaches the trailer. The check says self-reported, never proven.
- A determined agent with a shell can still turn off the hooks or edit settings on its own machine. It cannot get either past a pull request unnoticed: settings changes are separate commits judged by the old rules, and code no passing run observed fails the check.
- Intermediate commits can contain code no run observed, as long as the pull request's final code was observed. The per-commit report shows where. A project that squash-merges loses nothing, and one that keeps history can read the report.
- An agent can still run `init`, but the decisions it makes are the defaults, and the adoption report shows a reviewer everything that differs. Without signed settings commits, the guarantee is that a person reviews settings before they take effect, not that a person wrote them.
- Changing a setting takes two steps: a commit on its own, then a merge. Settings change rarely, so the friction is deliberate.
- GitHub's keyless attestations have been limited to public repositories and to private repositories on GitHub Enterprise. Check the current limits when building the test workflow. Where attestation is unavailable, the test job still reports its result, unsigned, and says so.
- A project that sets `evidence.share` to `none` keeps the trailer and the CI attestation, and gives reviewers no process evidence.
- Pull request diffs grow by one generated file per commit, collapsed by default on GitHub. Other forges show them in full.
- Evidence files accumulate in the repository's history. They are small next to the code they describe, and a later decision can move old slices elsewhere if size ever matters.
