---
status: partly-built
decisions: [branch-protection]
specs: []
---

# Branch protection

<!-- markdownlint-disable MD013 -->

The pull request check holds only while branch protection makes the evidence check required and stops changes from reaching the base branch without a pull request.
Malefica treats this in three layers, and says plainly which one prevents anything ([branch-protection](../decisions/branch-protection.md)).
That decision is proposed, so `ci install` prints its credential advice as a recommendation ([pull-request-workflows.md](../pull-request-workflows.md)), and the protection check and the command hook are not built yet.

## Credentials are the only prevention

Changing branch protection, rulesets, or repository settings requires the **Administration** permission, and disabling a workflow requires **Actions** write.
A token without either cannot make those changes, however the request is made.

Permissions do not limit bypass.
A ruleset's bypass list names users, roles, teams, apps, or deploy keys, and a bypass held by an account goes with every credential that acts as that account.
Git over SSH carries no permissions at all: the developer's SSH key acts with the account's full role, including any bypass.
So a token without Administration stops an agent from removing protection, and stops nothing it can bypass.

- The install guidance, `SECURITY.md`, and the output of `init` and `ci install` recommend running agents with a fine-grained personal access token or a GitHub App installation that has no Administration permission and no Actions write, and keeping an administrator token out of the agent's environment.
- They recommend that no account an agent acts as, through a token, an SSH key, or any other git credential, is a bypass actor on the branch Malefica's evidence protects.
  Bypass belongs to something agents cannot act as, such as a deploy key held only by a workflow, or agents run as their own account or GitHub App with no bypass.
- They name the permissions agents usually do need, such as Contents, Pull requests, and Issues.
- Malefica never asks for or stores the agent's token, and the MCP server cannot see which token a host gives its agent.
- A project that gives its agent an administrator token is not protected by Malefica, and Malefica says so.
  Neither is a project whose developer holds bypass and whose agent acts as the developer through any credential, even when the agent's token has no Administration permission; `check-config` reports it.

## The protection check detects removal

> **Target design, not built:** #29.

`malefica ci check-protection --branch <name>` reads the branch's active rules from the GitHub API and reports each requirement as met, not met, or unknown:

- the evidence check that `ci install` wrote is a required status check;
- changes reach the branch only through a pull request;
- force pushes and deletion are blocked;
- the credentials in use cannot bypass the rules, met only when GitHub reports `never` for them;
- who can bypass the rules, listed as GitHub reports them, so a reviewer can see when a role an agent acts in is among them.

When it cannot read a requirement, it reports unknown, never met.
Repositories on other forges get no protection check: `check-protection` says the forge is unsupported rather than reporting unknown for every requirement.

Each requirement comes from one endpoint, and what the caller needs differs:

| Requirement | Endpoint | What the caller needs |
| :--- | :--- | :--- |
| Rules from rulesets, including organization rulesets | `GET /repos/{owner}/{repo}/rules/branches/{branch}` | Metadata read, which every token has |
| Who can bypass a ruleset (`bypass_actors`) | `GET /repos/{owner}/{repo}/rulesets/{id}` | An account with write access to the ruleset. The token's own permissions do not decide it |
| Whether the caller can bypass (`current_user_can_bypass`) | `GET /repos/{owner}/{repo}/rulesets/{id}` | Any authenticated caller. The answer is about that caller only |
| Classic branch protection | `GET /repos/{owner}/{repo}/branches/{branch}/protection` | The Administration read permission |

The results are not written to the evidence record, because they describe repository state that GitHub reports, not a run Malefica observed.

## Where the check runs

- **The protection workflow.** `ci install` writes `.github/workflows/malefica-protection.yml`, which runs the check daily on a schedule and whenever a `branch_protection_rule` event fires.
  It uses `GITHUB_TOKEN` with read-only contents, plus permission to open issues.
  When a requirement is not met, the job fails and opens or updates a single issue that says what changed.
  `GITHUB_TOKEN` has no Administration permission and acts as an app with no bypass, so in this workflow the bypass list and classic branch protection are always unknown, and whether the credentials in use can bypass is not reported, because the answer would describe `GITHUB_TOKEN` rather than an agent.
  GitHub Actions has no trigger for ruleset changes (`repository_ruleset` is a webhook that only a GitHub App with Administration read receives), so a removed or weakened ruleset is found by the next scheduled run, within a day.
  `branch_protection_rule` fires only for classic branch protection, and its payload carries the whole rule, so the workflow judges a created, edited, or deleted classic rule from the payload at once.
  Both hold even when nobody opens a pull request.
  The workflow uses scheduled minutes; it is small, and a project can lengthen the schedule in the workflow file.
- **The pull request check.** `check-pr` adds the same report to its output, for information only: once protection is gone, a pull request can merge without waiting for it.
- **Locally.** `check-config` runs the check with the GitHub credentials already available to it, and says it skipped the check when there are none.
  This is where whether the credentials in use can bypass is reported, because they are the ones an agent on that machine would use.
  The bypass list and classic branch protection are shown when the account can read them, and unknown otherwise.

A token that can remove protection can usually also disable the protection workflow or delete its issue.
Detection makes tampering visible to someone watching, not impossible, and the docs say so.

## The command hook adds friction

When `hooks.refuse_repo_admin` is `true` in `rules.toml`, Malefica's PreToolUse hook also inspects shell commands on hosts whose hooks see them, and refuses commands that would change repository settings, such as:

- `gh api` with a writing method (`-X` or `--method` set to `PUT`, `PATCH`, `POST`, or `DELETE`) against branch protection, rulesets, or the repository itself;
- `gh repo edit`, `gh repo archive`, `gh repo delete`, and `gh workflow disable`;
- `curl` or `wget` with a writing method against the same GitHub API paths.

Each refusal tells the agent that repository settings stay with people and that it should ask the developer to make the change, and is recorded as a `refused` entry with the reason code `repo-admin` ([formats/record-v1.md](../formats/record-v1.md)).

The setting defaults to `false`.
The hook matches command text, so it catches an agent that reaches for these commands in good faith and nothing more; the docs, the setting's description, and the refusal message all call it friction, never protection.
It works only on hosts whose PreToolUse hooks see shell commands, which the host adapters record.

## What GitHub's API shows

Measured on 2026-12-12 against `vixygrey/malefica-mcp`, a public repository whose owner holds its admin role.
A scratch ruleset blocked every update to `bypass-probe/**`, with the admin role as its only bypass actor.

| Caller | Rules endpoint | `bypass_actors` | `current_user_can_bypass` | Classic protection | Push to the blocked branch |
| :--- | :--- | :--- | :--- | :--- | :--- |
| No token | Read | Not returned | Not returned | 401 | Not tried |
| `GITHUB_TOKEN`, `contents: read` | Read | Not returned | `never` | 403 | Not tried |
| Fine-grained token, Contents write and Metadata read only | Read | Returned | `always` | 403 | Accepted, reported as a bypassed rule violation |
| The owner's SSH key | Not applicable | Not applicable | Not applicable | Not applicable | Accepted, reported as a bypassed rule violation |

The scratch ruleset, branch, and token were deleted afterwards ([#33](https://github.com/vixygrey/malefica-mcp/issues/33)).
GitHub's documentation describes the endpoints and events: [repository rules](https://docs.github.com/en/rest/repos/rules), [permissions for fine-grained tokens](https://docs.github.com/en/rest/authentication/permissions-required-for-fine-grained-personal-access-tokens), [events that trigger workflows](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows), and [webhook payloads](https://docs.github.com/en/webhooks/webhook-events-and-payloads).
