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

### 1. Credentials are the only prevention

Changing branch protection, rulesets, or repository settings requires the **Administration** permission. Disabling a workflow requires **Actions** write.
A token without either cannot make those changes, however the request is made.

Permissions do not limit bypass.
A ruleset's bypass list names users, roles, teams, apps, or deploy keys, and a bypass held by an account goes with every credential that acts as that account.
A fine-grained token with only Contents write and Metadata read pushed past a ruleset whose bypass list held its owner's role (measured, see [What GitHub's API shows](#what-githubs-api-shows)).
Git over SSH carries no permissions at all: the developer's SSH key acts with the account's full role, including any bypass.
So a token without Administration stops an agent from removing protection, and stops nothing it can bypass.

- The install guidance, `SECURITY.md`, and the output of `init` and `ci install` recommend running agents with a fine-grained personal access token or a GitHub App installation that has no Administration permission and no Actions write, and keeping an administrator token out of the agent's environment.
- They recommend that no account an agent acts as, through a token, an SSH key, or any other git credential, is a bypass actor on the branch Malefica's evidence protects.
  Bypass belongs to something agents cannot act as, such as a deploy key held only by a workflow, or agents run as their own account or GitHub App with no bypass.
- They name the permissions agents usually do need, such as Contents, Pull requests, and Issues, so the advice is usable rather than just restrictive.
- Malefica never asks for or stores the agent's token, and the MCP server cannot see which token a host gives its agent.
  `check-config` uses only the GitHub credentials already available to the process that runs it, and reports what GitHub says about them.

### 2. A protection check detects removal

`malefica ci check-protection --branch <name>` reads the branch's active rules from the GitHub API and reports each requirement as met, not met, or unknown:

- the evidence job that `ci install` wrote is a required status check
- changes reach the branch only through a pull request
- force pushes and deletion are blocked
- the credentials in use cannot bypass the rules, met only when GitHub reports `never` for them
- who can bypass the rules, listed as GitHub reports them, so a reviewer can see when a role an agent acts in is among them

Each requirement comes from one endpoint, and what the caller needs differs:

| Requirement | Endpoint | What the caller needs |
| :--- | :--- | :--- |
| Rules from rulesets, including organization rulesets | `GET /repos/{owner}/{repo}/rules/branches/{branch}` | Metadata read, which every token has |
| Who can bypass a ruleset (`bypass_actors`) | `GET /repos/{owner}/{repo}/rulesets/{id}` | An account with write access to the ruleset. The token's own permissions do not decide it |
| Whether the caller can bypass (`current_user_can_bypass`) | `GET /repos/{owner}/{repo}/rulesets/{id}` | Any authenticated caller. The answer is about that caller only |
| Classic branch protection | `GET /repos/{owner}/{repo}/branches/{branch}/protection` | The Administration read permission |

When it cannot read a requirement, it reports unknown, never met. A check that passes because it could not see is the failure this decision exists to prevent.

The check runs in three places:

- **A third workflow.** `ci install` writes `malefica-protection.yml`, which runs the check daily on a schedule and whenever a `branch_protection_rule` event fires. It uses `GITHUB_TOKEN` with read-only contents, plus permission to open issues.
  When a requirement is not met, the job fails and opens or updates a single issue that says what changed.
  `GITHUB_TOKEN` has no Administration permission and acts as an app with no bypass, so in this workflow the bypass list and classic branch protection are always unknown, and whether the credentials in use can bypass is not reported, because the answer would describe `GITHUB_TOKEN` rather than an agent.
  GitHub Actions has no trigger for ruleset changes: `repository_ruleset` is a webhook, and only a GitHub App with Administration read receives it.
  Rulesets are covered by the schedule.
  `branch_protection_rule` fires only for classic branch protection, and its payload carries the whole rule, so the workflow judges a created, edited, or deleted classic rule from the payload at once.
- **The pull request check.** `check-pr` adds the same report to its output, for information. It cannot be the safeguard: once protection is gone, a pull request can merge without waiting for it.
- **Locally.** `check-config` runs the check with the GitHub credentials available to it, and says it skipped the check when there are none.
  This is where whether the credentials in use can bypass is reported, because they are the ones an agent on that machine would use.
  The bypass list and classic branch protection are shown when the account can read them, and unknown otherwise.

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

### What GitHub's API shows

Measured on 2026-12-12 against `vixygrey/malefica-mcp`, a public repository whose owner holds its admin role.
A scratch ruleset blocked every update to `bypass-probe/**`, with the admin role as its only bypass actor.

| Caller | Rules endpoint | `bypass_actors` | `current_user_can_bypass` | Classic protection | Push to the blocked branch |
| :--- | :--- | :--- | :--- | :--- | :--- |
| No token | Read | Not returned | Not returned | 401 | Not tried |
| `GITHUB_TOKEN`, `contents: read` | Read | Not returned | `never` | 403 | Not tried |
| Fine-grained token, Contents write and Metadata read only | Read | Returned | `always` | 403 | Accepted, reported as a bypassed rule violation |
| The owner's SSH key | Not applicable | Not applicable | Not applicable | Not applicable | Accepted, reported as a bypassed rule violation |

The scratch ruleset, branch, and token were deleted afterwards (#33).
GitHub's documentation describes the endpoints and events: [repository rules](https://docs.github.com/en/rest/repos/rules), [permissions for fine-grained tokens](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens), [events that trigger workflows](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows), and [webhook payloads](https://docs.github.com/en/webhooks/webhook-events-and-payloads).

## Consequences

- A project that gives its agent an administrator token is not protected by Malefica, and Malefica says so instead of implying otherwise.
- A project whose developer holds bypass, and whose agent acts as the developer through any credential, is not protected either, even when the agent's token has no Administration permission.
  `check-config` reports it.
- A removed or weakened ruleset is found by the next scheduled run, within a day.
  A created, edited, or deleted classic rule is found at once, from the event payload.
  Both hold even when nobody opens a pull request.
- The workflow never sees who can bypass.
  That is reported only where credentials that can read it are present, which is the developer's machine.
- A token that can remove protection can usually also disable the protection workflow or delete its issue. Detection makes tampering visible to someone watching. It does not make it impossible, and the docs say so.
- Repositories on other forges get no protection check until a later decision covers them. `check-protection` says the forge is unsupported rather than reporting unknown for every requirement.
- The protection workflow uses scheduled minutes. It is small, and a project can lengthen the schedule in the workflow file.
- The command hook works only on hosts whose PreToolUse hooks see shell commands. Which hosts those are is recorded with the host adapters, not here.
