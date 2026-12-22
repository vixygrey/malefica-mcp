<!-- markdownlint-disable MD013 -->

# The pull request workflows

`malefica ci install` writes two GitHub Actions workflows into a project, from templates in the binary.
This page says what each one does and why, for the people who review them.
[evidence-slices](decisions/evidence-slices.md) decides the pull request check, [pull-request-check](decisions/pull-request-check.md) the evidence workflow's jobs, and [#109](https://github.com/vixygrey/malefica-mcp/issues/109) the details below.

> **Not usable yet.** The workflows download a Malefica release, and there is none until [#17](https://github.com/vixygrey/malefica-mcp/issues/17) ships one.
> Until then `malefica ci install` refuses to run, because a development build has no release to pin, and the workflows have only been checked by `actionlint` and by tests, never run end to end.

## What `ci install` does

- It writes `.github/workflows/malefica-evidence.yml` and `.github/workflows/malefica-test.yml`.
- It never overwrites a file: a workflow that already exists is left as it is, and the command says so.
  It refuses to write through a symbolic link.
- Both workflows pin the release that wrote them, by version and by the SHA-256 of its `x86_64-unknown-linux-musl` archive, which GitHub's x64 Linux runners run ([supported-platforms](decisions/supported-platforms.md)).
  `ci install` reads that SHA-256 from the release's `SHA256SUMS`, downloaded over HTTPS with `curl`, and the pinned value is in the pull request that adds the workflows, for a reviewer to compare with the release page.
- Each workflow downloads exactly that archive and checks it with `sha256sum` before running it.
- It changes no repository setting.

The workflows judge pull requests only once they are merged into the base branch, because GitHub runs the base branch's copy of the evidence workflow.

## Branch protection and code owners

`ci install` changes no repository setting, so it prints the steps for a person to follow on the base branch: require the `malefica evidence` check, require a pull request before merging, and block force pushes and deletion.
It also prints [branch-protection](decisions/branch-protection.md)'s advice on the credentials agents work with, as a recommendation while that decision is proposed.

`ci install --codeowners <owner>...` also gives the named owners `/.malefica/config/` and `/.github/workflows/` in CODEOWNERS, as `@name`, `@org/team`, or an email address.

- It edits the CODEOWNERS file GitHub reads first, `.github/CODEOWNERS`, then `CODEOWNERS`, then `docs/CODEOWNERS`, or creates `.github/CODEOWNERS` when there is none.
  It is the only file `ci install` edits rather than creates.
- It appends its entries, under a comment, and changes no other line. A path that already has an entry keeps it.
- In CODEOWNERS the last matching entry wins, so the appended entries replace any broader rule's owners for those paths.
- GitHub reads CODEOWNERS from the base branch, and code owners count only when the base branch's rules require a code owner's review.
  Nothing in Malefica depends on them, because a solo maintainer cannot approve their own pull requests ([design](design/settings-from-the-base.md#repository-settings-stay-with-people)).

## The evidence workflow

It runs `malefica check-pr` on every pull request and reports the result as the `malefica evidence` check, which branch protection should require.

- **Its only trigger is `pull_request_target`**, so GitHub runs the base branch's copy of the file, and a pull request cannot change the check that judges it.
- **The pull request is read as data.** The job checks out the base commit, so the working tree holds no file from the pull request, then fetches the pull request's head commit as git objects only, which works for forks too.
- **No token while it reads hostile input.** The checkout stores no credentials. Only the step that fetches the head gets the workflow's token, through its environment, and nothing writes it to disk, so the step that parses the pull request's slices holds none.
- **The base commit is `GITHUB_SHA`**, the tip of the base branch when the run starts, as [pull-request-check](decisions/pull-request-check.md) requires.
- **The required check keeps its name.** A `check` job does the work, and a `malefica evidence` job passes only when it passed. When signing adds jobs ([#44](https://github.com/vixygrey/malefica-mcp/issues/44)), they sit beside `check`, and branch protection needs no change.
- **Every project's copy is the same apart from the release**, so do not edit it.
  To move to another release, delete the file and run that release's `malefica ci install`, in an ordinary pull request.

Its result is self-reported evidence: the contributor's machine wrote the slices, and nothing signs them yet.

## The test workflow

It runs the base branch's verify commands on the pull request's head with `malefica ci verify`, and reports the result as the `malefica test` check.

- It runs the pull request's code, so it uses the `pull_request` trigger, and a pull request can change the file.
  Its result is only as strong as the review of changes to it, and the evidence workflow never depends on it.
- It reads the verify commands from the base branch as fetched when the job runs, and runs them with no trust step, because they were reviewed and merged ([project-trust](decisions/project-trust.md)).
- **It is the project's to edit.** It relies on the runner image's preinstalled toolchains, and a comment marks where to add the steps the verify commands need, such as installing a toolchain or dependencies.

## Keeping the pins current

Every action in both workflows is pinned to a commit hash with its release in a comment, so Dependabot keeps a project's copies current once the project enables it for GitHub Actions.
In this repository, `cargo xtask check workflows` checks the templates with `actionlint`, and fails when one pins an action differently from this repository's own workflows, which Dependabot updates.
