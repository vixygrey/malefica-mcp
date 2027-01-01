---
reviewed: 2026-12-31
---

<!-- markdownlint-disable MD013 -->

# Threat model

What Malefica protects, from whom, and which requirements in [docs/specs/](specs/README.md) counter each threat, in the format Muniment's [threat-model](https://github.com/vixygrey/muniment/blob/main/docs/decisions/threat-model.md) sets out.
A threat that no requirement counters says Accepted, with the reason, who accepted it, and when to look again; one countered only in part cites what counters it and names the gap in its strength.
A threat's type is security when someone could change what Malefica records or decides, or run or reach what they shouldn't, and privacy when something leaves the machine or the record that shouldn't.
A strength starts with Strong, Partial, Weak, or None, then says what qualifies it; it judges the protection, and no test checks it.
Issue numbers are Malefica's, and Grey is its maintainer.
[SECURITY.md](../SECURITY.md) says how to report a way around any of these.

## Assets

- **The evidence record's integrity:** the entries of `.malefica/runtime/evidence.jsonl` say what Malefica observed, and nothing else ([evidence-record](decisions/evidence-record.md)).
- **The evidence in slices:** the committed slices that reviewers and the pull request check read ([evidence-slices](decisions/evidence-slices.md)).
- **The settings and gate commands:** `.malefica/config/` at the base, which decides what runs and what each check requires ([settings-from-the-base](decisions/settings-from-the-base.md)).
- **Trust grants:** the command sets a person has trusted, in the user state directory ([project-trust](decisions/project-trust.md)).
- **The developer's machine:** the environment, credentials, and secret files a gate could reach, and the commands it runs.
- **Unpublished files:** the names and content of files no commit or base publishes ([slice-disclosure](decisions/slice-disclosure.md)).
- **The pull request result:** the properties `check-pr` lists and the evidence workflow signs, and the CI secrets of the repository it runs in ([pull-request-check](decisions/pull-request-check.md)).

## Adversaries and trust boundaries

Adversaries:

- **The agent:** writes code and calls Malefica's tools, and may claim work it did not do, edit tests to pass, or edit Malefica's own files. It may have a shell as well as the host's edit tools.
- **A pull request author:** controls every file in the pull request, its slices and settings changes included, and may be an agent.
- **A hostile repository:** a clone whose committed `gates.toml` or test scripts run harmful commands.
- **Someone with local access:** can rewrite files in the worktree and the user state directory outside Malefica.
- **A reader of slices:** anyone who can read the repository, who learns what slices disclose.

Trust boundaries:

- **Host tool call to `check-edit`:** the host's payload is untrusted input ([edit-check](specs/edit-check.md)).
- **MCP tool call to the server:** tool arguments come from the agent, and no tool grants trust or changes settings ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)).
- **Working tree to the base's committed tree:** settings and gate commands cross only by a merge that is then fetched ([settings-source](specs/settings-source.md)).
- **Interactive terminal to trust:** only whoever answers the interactive prompt grants trust, meant to be a person, and no MCP tool can ([project-trust](specs/project-trust.md)).
- **The local machine to the repository:** only what a slice discloses leaves the machine ([slice-disclosure](specs/slice-disclosure.md)).
- **A pull request to `check-pr`:** every slice and file in it is hostile input ([slice-format](specs/slice-format.md)).

## Threats

| ID | Threat | Type | Countered by | Strength |
| :--- | :--- | :--- | :--- | :--- |
| THREAT-1 | The agent edits an implementation file through a host edit tool with no failing test asking for it. | security | CYCLE-10, CYCLE-11, EDIT-3, EDIT-6, EDIT-11 | Partial: host edit tools only; a shell write skips it, and THREAT-6 covers the result. |
| THREAT-2 | The agent uses another cycle's failing test to edit files that test does not cover. | security | CYCLE-3, CYCLE-4, CYCLE-9, CYCLE-10 | Strong; overlapping cycles are allowed and named, not refused. |
| THREAT-3 | The agent rewrites the record, settings, slices, or gate queue through a host edit tool. | security | Accepted: the edit check refuses every path under `.malefica/`, but no requirement states it until the edit check's paths join a spec (#184); by Grey; review by 2027-12-31 | Partial: the code refuses it, untraced until #184, and a shell write still reaches the files. |
| THREAT-4 | The agent makes a path in the wrong repository, a link, or a `.git` directory escape the edit check. | security | EDIT-4, EDIT-5, EDIT-7, EDIT-8, EDIT-9, EDIT-10 | Strong for the paths a payload names. |
| THREAT-5 | The agent swaps, deletes, or skips red's test between red and green, so green passes without the test that failed. | security | TAMPER-1, TAMPER-2, TAMPER-3, TAMPER-4, ENTRY-4, ENTRY-5 | Partial: skip markers are known for Rust, JavaScript, TypeScript, and Python only; a test weakened without one is only reported. |
| THREAT-6 | Code no passing run observed reaches the base, written through a shell or committed with hooks skipped. | security | FINAL-1, FINAL-2, FINAL-3, FINAL-4, RESULT-6 | Partial: holds at the pull request check; the local commit check has no spec yet (#184), and the evidence is self-reported (THREAT-13). |
| THREAT-7 | A run counts for content that changed while it ran, such as another agent's edit. | security | RUN-3, CYCLE-7, INPUT-3, INPUT-5, FINAL-4 | Strong for content git would commit; files git ignores are not tested content. |
| THREAT-8 | The agent loosens the gates or rules, or changes a gate command, so its own change is judged by weaker settings. | security | SOURCE-1, SOURCE-3, SOURCE-5, SOURCE-6, RESULT-3, RESULT-7, RESULT-15 | Strong until a person merges the settings change. |
| THREAT-9 | A settings change merges without the people the project names approving it. | security | RESULT-4, RESULT-8, SIGNING-1, SIGNING-2, SIGNING-3, SIGNING-4, SIGNING-5, SIGNING-6, SIGNING-7, SIGNING-8 | Partial: only where the base sets `settings.signed_by`. |
| THREAT-10 | An environment variable or flag overrides a setting or gate command. | security | SOURCE-6, GATES-9 | Strong; `MALEFICA_` names are reserved and never inherited. |
| THREAT-11 | A hostile repository's commands run as soon as an agent is pointed at it. | security | RUN-6, RUN-7, TRUST-1, TRUST-5, TRUST-6, TRUST-7, GATES-10, GATES-23, INPUT-2 | Strong through Malefica; a person who trusts without reading is not protected. |
| THREAT-12 | The agent grants trust to a command set itself. | security | TRUST-3, TRUST-4, TRUST-6 | Partial: holds for MCP tools; an agent with a terminal it controls can answer the prompt. |
| THREAT-13 | A contributor commits slices that claim runs that never happened. | security | Accepted: slices are self-reported until chain heads are signed with a key no agent can use (#40); by Grey; review by 2027-12-31 | Weak: tamper-evident, not tamper-proof. |
| THREAT-14 | Someone edits, reorders, or forges entries in the record. | security | RECORD-1, RECORD-7, RECORD-8, RECORD-19, RECORD-20, RECORD-22, ENTRY-1, ENTRY-2 | Strong for entries before the last head kept in the user state directory or a commit trailer; later ones can be rewritten whole. |
| THREAT-15 | Someone cuts entries from the end of the record. | security | STORE-3, HEAD-1, HEAD-2, HEAD-4, HEAD-5, RESULT-10 | Strong back to the last head in the user state directory or a trailer. |
| THREAT-16 | A hostile slice in a pull request exhausts, misleads, or runs code in the reader. | security | SLICE-11, SLICE-12, SLICE-13, SLICE-14, SLICE-21, SLICE-22, SLICE-23, MERGE-1, RESULT-9 | Strong; fuzzing covers the slice reader. |
| THREAT-17 | A slice discloses the name, blob ID, or content of a file no commit publishes. | privacy | DISCLOSE-1, DISCLOSE-4, DISCLOSE-10, DISCLOSE-11, ENTRY-3 | Strong; a hidden list still shows how many items it had. |
| THREAT-18 | A reader confirms a guess about a hidden value from its digest. | privacy | STORE-1, RECORD-7, RECORD-21 | Strong while the operating system's random source does. |
| THREAT-19 | The record stores command text, test names, or other text an agent or project supplied. | privacy | INPUT-1, ENTRY-2, ENTRY-4 | Strong for command text and test names, kept only as digests. |
| THREAT-20 | The agent selects a secret file, or one outside the repository, as the test file, to read or run it. | security | SELECT-1, SELECT-2, SELECT-3, SELECT-4, SELECT-5 | Strong for the names SELECT-5 treats as secret. |
| THREAT-21 | A test file or name injects shell into the test template. | security | RUN-5, GATES-8, SELECT-1, SELECT-6 | Strong. |
| THREAT-22 | A gate leaks the developer's credentials to a project command through its environment. | security | RUN-4, GATES-9 | Strong for credential-like names; a name allowed on purpose is passed. |
| THREAT-23 | An oversized or malformed host payload makes `check-edit` hang, crash, or allow. | security | EDIT-2, EDIT-3, EDIT-11 | Strong; every error blocks. |
| THREAT-24 | The host adapter lets an edit run because `check-edit` is missing or cannot start. | security | Accepted: a broken binary must never stop a host's editing, and THREAT-6 still covers the result ([host-adapters](decisions/host-adapters.md)); by Grey; review by 2027-12-31 | None when `PATH` is broken, which skips the edit check. |
| THREAT-25 | The agent runs the project's commands directly in a shell. | security | Accepted: trust closes the route around the host's approval, not the shell, which only the host can limit ([project-trust](decisions/project-trust.md)); by Grey; review by 2027-12-31 | None against the shell. |
| THREAT-26 | The agent spoofs the session ID or client name in the record. | security | Accepted: they are self-reported and for reading only, never used to decide anything ([many-agents](decisions/many-agents.md)); by Grey; review by 2027-12-31 | None; nothing relies on them. |
| THREAT-27 | A token an agent holds removes branch protection, so unchecked code merges. | security | Accepted: only credentials prevent it, and the protection report is not specified yet (#29); by Grey; review by 2027-12-31 | Weak until the report runs. |

## Out of scope

- A compromised Malefica binary, toolchain, operating system, or user account.
- Git, the host, and GitHub behaving other than they document.
- Whether a project's tests are good: Malefica shows that a test ran and failed then passed, not that it tests the right thing.
- The checks of Hexward, the estate's separate MCP server for code navigation and edits, which [its own threat model](https://github.com/vixygrey/hexward-mcp/blob/main/docs/threat-model.md) covers.
- Denial of service by the developer against their own machine.
