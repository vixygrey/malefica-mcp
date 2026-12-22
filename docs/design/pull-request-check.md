---
status: partly-built
decisions: [branch-protection, evidence-slices, many-agents, project-trust, pull-request-check]
areas: []
---

# Pull request check

<!-- markdownlint-disable MD013 -->

The pull request check, `malefica check-pr`, judges a pull request under the settings at its base commit, and the evidence workflow signs its result ([pull-request-check](../decisions/pull-request-check.md)).
[pull-request-workflows.md](../pull-request-workflows.md) describes the workflows `ci install` writes as they stand today.
Until signing ships, every result is unsigned; [signing the result](pull-request-signing.md#what-the-signature-proves) describes it.

## Which files are judged

- The check judges an implementation, test, or build file, under the base's file classes, when its content at the head differs both from the base tip and from the merge base, the best common ancestor of the base and the head as `git merge-base` gives it.
- A deletion is a change.
- A branch that merged the base in has the base tip as its merge base, so conflict resolutions are judged.
- A branch that is behind is judged only on what it changed.
  A file it leaves at its old content is not judged, and a merge keeps the base's newer content for it.
- When the base and the head have no common ancestor, every file that differs from the base tip is judged.
- A judged file needs, at the head, the blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed while its content held still ([evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md)).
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

The result is an in-toto Statement v1 with a [Simple Verification Result](https://github.com/in-toto/attestation/blob/main/spec/predicates/svr.md) (SVR) predicate:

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

- **Subjects** are the pull request head's commit and its tree.
  A project that squash- or rebase-merges lands a different commit, but when the branch is up to date with its base, the landed tree equals the head's tree, so a gate can still find the result for what landed.
- **The base commit** is the commit the evidence workflow runs from, `GITHUB_SHA` for `pull_request_target`, the tip of the base branch when the run starts.
  The rules, the workflow, and the pinned binary all come from that one commit, and the certificate names it too.
- **`verifier.policies`** names the base commit, the tree of `.malefica/config/` at it, and the `commands` digest of its verify commands, computed as [formats/record.md](../formats/record.md) describes.
  CI runs those commands without a trust grant ([project-trust](../decisions/project-trust.md)), so the digest describes the base branch's commands, not a trusted command set.
- **`verifier.id`** gets a new version whenever the verification logic changes materially, as the SVR specification recommends.
  A gate lists the versions it accepts.
- **An adoption pull request**, one whose base has no `.malefica/config/`, has no rules to judge by.
  `check-pr` produces the adoption report and no result, and says why.

## Properties

SVR lists only the properties that passed.
A property is present only when its claim holds.
When a check the base branch's rules require fails, the whole check fails, no result is produced, and `check-pr` reports the failure.
Properties for checks the rules don't require are absent.

Every property is one of two kinds:

- **Computed by CI** from the pull request's commits and files, under the base branch's rules.
  These are as strong as the evidence workflow and are signed at full strength from phase 1.
- **Resting on slices.** Until heads are signed, slices are self-reported: written on the contributor's machine, unsigned.
  Phase 1 emits these only under names that say so.

| Property | Kind | Present when |
| :--- | :--- | :--- |
| `MALEFICA_SETTINGS_ISOLATED` | Computed by CI | Every commit in the pull request that changes `.malefica/config/` changes nothing else outside `.malefica/evidence/`. The check always requires it, so every result carries it. |
| `MALEFICA_SETTINGS_SIGNED` | Computed by CI | The base sets `settings.signed_by`, and every commit that changes `.malefica/config/` has a signature git verifies against that allowed-signers file. |
| `MALEFICA_SLICES_CONSISTENT` | Computed by CI | Every slice parses under the strict rules in [formats/slice.md](../formats/slice.md), and slices of one chain agree wherever they overlap. It says the files are well formed, not that they are true. |
| `MALEFICA_TRAILERS_ANCHORED` | Computed by CI | The base requires commit trailers, and every trailer names a head that a slice in the pull request reaches. |
| `MALEFICA_FINAL_CODE_SELF_REPORTED` | Resting on slices | Every file the check judges, as above, has at the head a blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed while its content held still. |
| `MALEFICA_FINAL_CODE_OBSERVED` | Resting on signed slices | The same claim, and every slice those entries came from has a signed head at its `<to>` that verifies under the chain-head signing key ([#40](https://github.com/vixygrey/malefica-mcp/issues/40)). Never emitted before phase 2. |

- Each claim covers everything in the pull request it applies to, so it holds when there is nothing for it to cover.
  A pull request that changes no implementation, test, or build file carries both final-code properties.
- When both final-code properties hold, both are listed, so a gate can require either.
- A gate that requires `MALEFICA_FINAL_CODE_OBSERVED` fails in phase 1, which is correct.
- Property names are identifiers.
  Each means one thing forever, and a changed meaning gets a new name.
  The final-code properties have always meant "the final code the pull request brings was observed".

## The same inputs give the same result

Whether `check-pr` passes and which properties it lists depend only on the head commit, the base commit, the rules at the base, and the verifier version.
Time, repository visibility, the protection report ([branch-protection](../decisions/branch-protection.md)), and anything else `check-pr` reports for information do not change it.
A property test checks this.
An old result replayed later is therefore still a true statement about its own inputs, and the gate decides which inputs it accepts.
