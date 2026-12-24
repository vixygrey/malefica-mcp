---
status: partly-built
decisions: [branch-protection, evidence-slices, many-agents, project-trust, pull-request-check]
areas: [pull-request-result, final-code, result-statement]
---

# Pull request check

<!-- markdownlint-disable MD013 -->

The pull request check, `malefica check-pr`, judges a pull request under the settings at its base commit, and the evidence workflow signs its result ([pull-request-check](../decisions/pull-request-check.md)).
[pull-request-workflows.md](../pull-request-workflows.md) describes the workflows `ci install` writes as they stand today.
Until signing ships, every result is unsigned; [signing the result](pull-request-signing.md#what-the-signature-proves) describes it.

## Which files are judged

[final-code](../requirements/final-code.md) sets out which files are judged (FINAL-1, FINAL-2) and when a judged file's final code counts as observed (FINAL-3, FINAL-4).
What follows explains how those rules play out.

- Comparing with the merge base as well as the base tip means:
  - A branch that merged the base in has the base tip as its merge base, so conflict resolutions are judged.
  - A branch that is behind is judged only on what it changed.
    A file it leaves at its old content is not judged, and a merge keeps the base's newer content for it.
- The evidence for a judged file comes from runs that held still, so content edited during a run is never vouched for ([evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md)).
- The check judges the head, not a merge that has not happened.
  When a branch is behind and both sides changed one file, git's merge can combine them into content no run observed, and the check cannot see it.
  A project that wants the merged code observed requires branches to be up to date before merging ([branch-protection](../decisions/branch-protection.md)).
- The check makes one `git merge-base` call and reads three trees: the head, the base tip, and the merge base.

## The record and slices keep Malefica's format

The local record keeps the format in [formats/record.md](../formats/record.md), and slices keep the format in [formats/slice.md](../formats/slice.md).
Slices are not wrapped as in-toto statements:

- Phase 1 slices are unsigned, so there is nothing to verify.
- In phase 2, verification runs from a signed head through the chain to the salted field digests, a path no generic in-toto tool follows.
- Standard tools don't compute `gitBlob` digests from files, and a raw-file `sha256` would not reliably match, because Malefica reads blob IDs through git's filters (line endings, LFS).

Slices are readable only by Malefica, and the docs say so.

## Only the evidence workflow signs

The evidence workflow runs the base branch's copy of its workflow (`pull_request_target`) and only the pinned Malefica release, never pull request code.
It is the only place that signs.
The test workflow signs nothing, because it runs the pull request's own copy of its workflow, and anything it signed would be the pull request's word.

## The result

The result is an in-toto Statement v1 with a [Simple Verification Result](https://github.com/in-toto/attestation/blob/main/spec/predicates/svr.md) (SVR) predicate, as [result-statement](../requirements/result-statement.md) sets out (STATEMENT-1 to STATEMENT-6):

```jsonc
{
  "_type": "https://in-toto.io/Statement/v1",
  "subject": [
    { "name": "head", "digest": { "gitCommit": "<pull request head commit>" } },
    { "name": "head-tree", "digest": { "gitTree": "<tree of that commit>" } }
  ],
  "predicateType": "https://in-toto.io/attestation/svr/v0.2",
  "predicate": {
    "verifier": {
      "id": "https://malefica-mcp.dev/verifier/check-pr/v1",
      "policies": [
        { "name": "base", "digest": { "gitCommit": "<base commit>" } },
        { "name": ".malefica/config", "digest": { "gitTree": "<tree of .malefica/config at the base commit>" } },
        { "name": "commands", "digest": { "sha256": "<commands digest of the base commit's verify commands>" } }
      ]
    },
    "timeCreated": "<when check-pr finished>",
    "properties": ["MALEFICA_SETTINGS_ISOLATED", "MALEFICA_FINAL_CODE_SELF_REPORTED"]
  }
}
```

- **Subjects** are the pull request head's commit and its tree (STATEMENT-2).
  A project that squash- or rebase-merges lands a different commit, but when the branch is up to date with its base, the landed tree equals the head's tree, so a gate can still find the result for what landed.
- **The base commit** is the commit the evidence workflow runs from, `GITHUB_SHA` for `pull_request_target`, the tip of the base branch when the run starts.
  The rules, the workflow, and the pinned binary all come from that one commit, and the certificate names it too.
- **`verifier.policies`** names the base commit, the tree of `.malefica/config/` at it, and the `commands` digest of its verify commands (STATEMENT-3), computed as [formats/record.md](../formats/record.md) describes.
  CI runs those commands without a trust grant ([project-trust](../decisions/project-trust.md)), so the digest describes the base branch's commands, not a trusted command set.
- **`verifier.id`** gets a new version whenever a change would alter what passes or what is listed (STATEMENT-4, STATEMENT-5), as the SVR specification recommends.
  A gate lists the versions it accepts.
- **An adoption pull request**, one whose base has no `.malefica/config/`, has no rules to judge by.
  `check-pr` produces the adoption report and no result, and says why (RESULT-16).

## Properties

The result lists the properties that hold, and [pull-request-result](../requirements/pull-request-result.md) sets out when each is required and when it holds, with [final-code](../requirements/final-code.md) for the final-code property.
A required property that doesn't hold fails the whole check, no result is produced, and `check-pr` reports the failure.

Every property is one of two kinds:

- **Computed by CI** from the pull request's commits and files, under the base branch's rules.
  These are as strong as the evidence workflow and are signed at full strength from phase 1.
- **Resting on slices.** Until heads are signed, slices are self-reported: written on the contributor's machine, unsigned.
  Phase 1 emits these only under names that say so.

| Property | Kind | Requirement |
| :--- | :--- | :--- |
| `MALEFICA_SETTINGS_ISOLATED` | Computed by CI | RESULT-3, RESULT-7 |
| `MALEFICA_SETTINGS_SIGNED` | Computed by CI | RESULT-4, RESULT-8 |
| `MALEFICA_SLICES_CONSISTENT` | Computed by CI | RESULT-3, RESULT-9 |
| `MALEFICA_TRAILERS_ANCHORED` | Computed by CI | RESULT-5, RESULT-10 |
| `MALEFICA_FINAL_CODE_SELF_REPORTED` | Resting on slices | RESULT-6, FINAL-3, FINAL-4 |
| `MALEFICA_FINAL_CODE_OBSERVED` | Resting on signed slices | RESULT-13: never listed in phase 1 |

- `MALEFICA_SLICES_CONSISTENT` says the slices are well formed and agree, not that they are true.
- `MALEFICA_FINAL_CODE_SELF_REPORTED` judges the files [Which files are judged](#which-files-are-judged) names.
  When the slices can't be merged, no evidence is read from them, so it fails whenever there is a file to judge.
- `check-pr` reads every property's evidence from the pull request's commits and slices, and runs nothing they hold.
- Phase 2 plans `MALEFICA_FINAL_CODE_OBSERVED`: the same claim, with every slice those entries came from having a signed head at its `<to>` that verifies under the chain-head signing key ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)).
  When both final-code properties hold, both are listed, so a gate can require either, and a gate that requires `MALEFICA_FINAL_CODE_OBSERVED` fails in phase 1, which is correct.
  The final-code properties have always meant "the final code the pull request brings was observed" (RESULT-14).

## The same inputs give the same result

Whether `check-pr` passes and which properties it lists depend only on the head commit, the base commit, the rules at the base, and the verifier ID, `verifier.id` (RESULT-15).
Time, repository visibility, the protection report ([branch-protection](../decisions/branch-protection.md)), and anything else `check-pr` reports for information do not change it.
An old result replayed later is therefore still a true statement about its own inputs, and the gate decides which inputs it accepts.
