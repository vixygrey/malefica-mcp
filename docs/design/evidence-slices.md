---
status: built
decisions: [evidence-slices, git-only, pull-request-check, rules-configuration, settings-from-the-base]
specs: [slice-format, slice-merge, commit-hooks]
---

# Evidence slices

<!-- markdownlint-disable MD013 -->

Each commit that adds record entries carries a slice of the record, so a reviewer and the pull request check can read the evidence behind the change ([evidence-slices](../decisions/evidence-slices.md)).
[formats/slice-v1.md](../formats/slice-v1.md) specifies the file: its name, the range it covers, its header, its lines, its limits, how strictly it is read, and how slices of one chain merge.
[Slice disclosure](slice-disclosure.md#slice-disclosure) describes what a slice shows, and [formats/rules.md](../formats/rules.md) the settings that shape it.

## Writing slices

- At each commit that adds entries, the `pre-commit` hook writes the commit's slice and stages it, so the slice is part of the commit it describes ([HOOK-3](../specs/commit-hooks.md)).
- When `evidence.share` is `"none"`, no slices are written ([rules-configuration](../decisions/rules-configuration.md)).
  The project keeps the commit trailer and gives reviewers no process evidence.
- A slice is bound to its commit by content: its disclosed entries name the blob IDs the commit contains.
  It does not name the commit hash, so a rebase or squash that keeps the content keeps the slice valid.
- Each branch's slices hold every entry since that branch's own last slice, so no branch misses evidence for its own code, even though slices on different branches overlap.
- `.malefica/evidence/` is marked `linguist-generated` in `.gitattributes`, so GitHub collapses slices in pull request diffs.
  Other forges show them in full, so a pull request diff grows by one generated file per commit.
- Slices accumulate in the repository's history.
  They are small next to the code they describe, and moving old slices elsewhere would take a new decision.

## Hooks

Malefica does not take over a project's git hooks.
Its hooks are four commands, which other programs call, so none has a themed alias:

| Command | When git runs it | What it does here |
| :--- | :--- | :--- |
| `malefica hook pre-commit` | Before each commit | Writes the commit's slice and stages it |
| `malefica hook commit-msg` | When the commit message is written | Checks the message, as [formats/rules.md](../formats/rules.md) describes for the issue reference |
| `malefica hook pre-push` | Before each push | Applies the pull request check's rules to the commits being pushed ([git-only](../decisions/git-only.md)) |
| `malefica hook post-commit` | After each commit | Puts a partial commit's slices back in the index |

- When the project uses no hook manager, `init` installs small hook scripts that call these commands, and sets `core.hooksPath`.
- When the project already uses one, such as husky, lefthook, the pre-commit framework, or its own `core.hooksPath` directory, `init` changes nothing there and prints the line to add.
- When hook files already exist at the paths Malefica would use, `init` never overwrites them.
- The hook status reports whether each hook, `post-commit` included, is installed (#12).

## Partial commits

git builds a partial commit, `git commit <paths>`, from a temporary index, which it names to hooks in `GIT_INDEX_FILE`.
The `pre-commit` hook stages the slice there, so the commit holds it (HOOK-3).
git then updates the real index only for the paths given, so the slice is left staged for deletion and untracked, as measured with git 2.56.1 in `crates/malefica-cli/tests/cli_check_commit.rs`.
Without a fix, the next commit would delete the slice from the tree, and the pull request check, which reads slices from the head's tree, would lose that evidence.
`pre-commit` cannot stage into the real index itself, because git holds the real index's lock during a partial commit and replaces the index when the commit ends.

- `malefica hook post-commit` puts back every slice `HEAD` holds that the index lacks, as `git reset -q HEAD -- <paths>` does ([HOOK-10](../specs/commit-hooks.md)).
  After a whole commit there is nothing to put back, and it does nothing.
- git ignores `post-commit`'s exit code, and the commit is already made, so a failure prints the command that puts the slices back (HOOK-11).
- `init` installs it beside `pre-commit` and `commit-msg`, or prints the line to add for the hook manager in use.
- **Cost:** one more process runs after each commit.
  When nothing was dropped, it runs one `git diff` and exits.
- **Limit:** a project whose hook manager does not run `post-commit` still loses a partial commit's slice at its next commit.
  The pull request check then fails on the code that slice described, and says to run the verify gate and `malefica evidence commit`, so the loss is visible and recoverable.

## Slices are hostile input

Slices in a pull request come from the contributor's machine.
Every reader applies [formats/slice-v1.md](../formats/slice-v1.md#limits-and-strict-reading)'s limits and strict reading, rejecting unknown fields, kinds, and versions rather than ignoring them.
Nothing in a slice is run, and the check never reads commands from a slice: gate commands come from the base ([settings-from-the-base](../decisions/settings-from-the-base.md)).

## How the pull request check uses slices

[pull-request-workflows.md](../pull-request-workflows.md) describes the two workflows, and [pull-request-check](../decisions/pull-request-check.md) which files the check judges and what a judged file needs.

- The check judges the pull request's final code at its head, not each commit.
  Rebases, cherry-picks, and merges replay or create commits without running the `pre-commit` hook, so a commit-by-commit rule would fail ordinary history edits, and what merges is the code at the head.
- Under the base branch's settings, it also checks that every slice in the pull request parses strictly, that slices of one chain agree wherever they overlap, and, when the base asks for trailers, that every trailer names a head a slice in the pull request reaches.
- It reports, for each commit, whether that commit's own content was observed.
  The report is informational: a rebased or merged commit can fail it while the pull request passes.
  Intermediate commits can therefore hold code no run observed; a project that squash-merges loses nothing, and one that keeps history can read the report.
- After a rebase or merge that changes code, the developer reruns the verify gate and commits.
  The `pre-commit` hook adds a slice with the new run, and an empty commit (`git commit --allow-empty`) or `malefica evidence commit` is enough when nothing else changed.
- The test workflow, which runs the pull request's code, uses the `pull_request` trigger, so code from a fork never runs with the repository's secrets.

## Limits

- Slices are self-reported until chain heads are signed (#40).
  Forging one takes deliberate work: building a chain that verifies, matches the commit's content, and reaches the trailer.
  The check says self-reported, never proven.
- A determined agent with a shell can still turn off the hooks or edit settings on its own machine.
  It cannot get either past a pull request unnoticed: settings changes are separate commits judged by the old rules, and code no passing run observed fails the check.
