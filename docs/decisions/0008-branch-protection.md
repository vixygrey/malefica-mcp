<!-- markdownlint-disable MD013 -->

# ADR-0008: Malefica reports whether branch protection still guards the base branch

**Status:** Proposed
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0005](0005-identity.md)

## Context

Every guarantee in ADR-0003 ends at the base branch: settings changes are judged by the old rules, and code no passing run observed fails the pull request check.
Both hold only while branch protection makes the evidence job a required check and stops changes from reaching the base branch without a pull request.

Branch protection is a repository setting, and an agent can change it.
On a developer's machine, `gh auth login` usually stores a token that can administer the developer's own repositories. With that token an agent can turn protection off with one `gh api` call, and no file in the repository changes.

Malefica cannot stop that call.
It is a server the agent chooses to use, and a shell can reach the GitHub API through `gh`, `curl`, or a script that hides either.
ADR-0003 already keeps Malefica's own installer out of repository settings and recommends giving agents a token without the Administration permission. It does not say how anyone would notice if protection were removed anyway.

This passes the scope test in ADR-0001 because it checks the condition under which Malefica's evidence is enforced and reports what it found.

## Decision

Malefica treats this in three layers, and says plainly which one prevents anything.

### 1. The token is the only prevention

Changing branch protection, rulesets, or repository settings requires the **Administration** permission. Disabling a workflow requires **Actions** write.
A token without either cannot make those changes, however the request is made.

- The install guidance, `SECURITY.md`, and the output of `init` and `ci install` recommend running agents with a fine-grained personal access token or a GitHub App installation that has no Administration permission and no Actions write, and keeping an administrator token out of the agent's environment.
- They name the permissions agents usually do need, such as Contents, Pull requests, and Issues, so the advice is usable rather than just restrictive.
- Malefica never asks for, stores, or checks the agent's token. Which token a host gives its agent is outside what the server can observe.

### 2. A protection check detects removal

`malefica ci check-protection --branch <name>` reads the branch's active rules from the GitHub API and reports each requirement as met, not met, or unknown:

- the evidence job that `ci install` wrote is a required status check
- changes reach the branch only through a pull request
- force pushes and deletion are blocked
- who can bypass the rules, listed by name, so a reviewer can see when an agent's account or app is among them

It reads repository rulesets through GitHub's read-only rules endpoint, and classic branch protection where its token can read it.
When it cannot read a requirement, it reports unknown, never met. A check that passes because it could not see is the failure this decision exists to prevent.
The exact permissions each endpoint needs are to be confirmed against GitHub's current documentation when this is built, as ADR-0003 does for attestations.

The check runs in three places:

- **A third workflow.** `ci install` writes `malefica-protection.yml`, which runs the check daily on a schedule and whenever a `branch_protection_rule` event fires. It uses a read-only `GITHUB_TOKEN`, plus permission to open issues. When a requirement is not met, the job fails and opens or updates a single issue that says what changed. Whether a workflow can also be triggered by ruleset changes is to be confirmed when this is built. Until then, the schedule covers rulesets.
- **The pull request check.** `check-pr` adds the same report to its output, for information. It cannot be the safeguard: once protection is gone, a pull request can merge without waiting for it.
- **Locally.** `check-config` runs the check when GitHub credentials are available, and says it skipped the check when they are not.

The results are not written to the evidence record. They describe repository state that GitHub reports, not a run Malefica observed.

### 3. An optional hook adds friction

When `hooks.refuse_repo_admin` is `true` in `rules.toml`, Malefica's PreToolUse hook also inspects shell commands on hosts whose hooks see them.
It refuses commands that would change repository settings, such as:

- `gh api` with a writing method (`-X` or `--method` set to `PUT`, `PATCH`, `POST`, or `DELETE`) against branch protection, rulesets, or the repository itself
- `gh repo edit`, `gh repo archive`, `gh repo delete`, and `gh workflow disable`
- `curl` or `wget` with a writing method against the same GitHub API paths

Each refusal tells the agent that repository settings stay with people and that it should ask the developer to make the change, and is recorded as a `refused` entry with the reason code `repo-admin` (ADR-0002).

The setting defaults to `false`.
The hook matches command text, so it catches an agent that reaches for these commands in good faith and nothing more. The docs, the setting's description, and the refusal message all call it friction, never protection.

## Consequences

- A project that gives its agent an administrator token is not protected by Malefica, and Malefica says so instead of implying otherwise.
- A removed protection is found within a day, or at once for classic branch protection, even when nobody opens a pull request.
- A token that can remove protection can usually also disable the protection workflow or delete its issue. Detection makes tampering visible to someone watching. It does not make it impossible, and the docs say so.
- Repositories on other forges get no protection check until a later decision covers them. `check-protection` says the forge is unsupported rather than reporting unknown for every requirement.
- The protection workflow uses scheduled minutes. It is small, and a project can lengthen the schedule in the workflow file.
- The command hook works only on hosts whose PreToolUse hooks see shell commands. Which hosts those are is recorded with the host adapters, not here.
