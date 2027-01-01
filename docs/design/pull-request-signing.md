---
status: planned
decisions: [branch-protection, identity, pull-request-check]
specs: []
---

# Signing the pull request result

> **Target design, not built:** #44.

<!-- markdownlint-disable MD013 -->

## What the signature proves

The signature proves that Malefica's released verifier, running from the base branch's evidence workflow, judged this commit under the rules at that base commit, and that the listed properties passed.
It does not prove that the tests are meaningful, and for slice-based properties in phase 1 it proves only what the property name says: the evidence was self-reported.
Signing makes the result hard to forge, not the self-reported evidence behind it true.

## How the result is signed

The released Malefica binary signs the result, not the `actions/attest` action, which accepts only SHA-2 subject digests and so cannot carry `gitCommit` or `gitTree` subjects.
The binary follows the standard Sigstore flow: it requests the workflow's OIDC token, gets a short-lived certificate, signs the DSSE envelope with `payloadType` `application/vnd.in-toto+json`, and writes a Sigstore bundle holding the envelope and its verification material.

`signing.mode` in `.malefica/config/rules.toml` chooses where the signature comes from.
Like every setting, it is read from the base branch, and changing it is a standalone settings commit judged by the old rules.
[formats/rules.md](../formats/rules.md) does not include it yet; #44 adds it.

| Mode | Signs with | Verifiers check |
| :--- | :--- | :--- |
| `auto` (default) | Public repositories: Sigstore's public instance. Private repositories: GitHub's instance where available, otherwise nothing. | The identity rule, against the matching trust root |
| `sigstore` | Sigstore's public instance. Refused on private repositories. | The identity rule, against Sigstore's public trust root |
| `github` | GitHub's Sigstore instance (`fulcio.githubapp.com`, `timestamp.githubapp.com`), which has no transparency log | The identity rule, against GitHub's trust root |
| `kms` | A project-owned key in a cloud KMS, named by `signing.key` as a URI (`awskms://`, `azurekms://`, `gcpkms://`, `hashivault://`), with a public-key hint in the bundle | The project's public key, committed in `.malefica/config/` and read from the base commit |
| `none` | Nothing | Nothing |

- **Private repositories never use the public instance.**
  Sigstore's public instance records every certificate in public logs, Rekor's transparency log and Fulcio's certificate transparency log, so skipping the Rekor upload is not enough.
  A GitHub Actions certificate carries the repository URI, commit, ref, and workflow path, so signing there would publish a private repository's name and commits.
  `check-pr` reads the repository's visibility from the event GitHub delivers, treats internal repositories as private, and refuses `sigstore` mode on a private repository with an error.
- **GitHub's instance** is what the `@actions/attest` library uses for private repositories, but GitHub documents it only for its attest action and offers it on private repositories only on GitHub Enterprise Cloud.
  Until a spike ([#45](https://github.com/vixygrey/malefica-mcp/issues/45)) confirms the binary can sign there and verify against GitHub's trust root, `github` mode is not available and `auto` leaves private repositories unsigned.
- **KMS keys** are authorized through OIDC federation, so no secret is stored: AWS (an IAM OIDC identity provider and role), Azure (workload identity federation), Google Cloud (Workload Identity Federation), and Vault (its JWT auth method).
  The cloud's trust policy enforces the identity rule, so a pull request's workflow cannot use the key.
  The project owns the key's lifecycle; [#42](https://github.com/vixygrey/malefica-mcp/issues/42) designs creating, rotating, and revoking it, and what happens to results signed before a rotation.
- **Built in phases.** #44 builds `auto`, `sigstore`, and `none`; `github` waits for #45, and `kms` is built in #42 when a project needs it.
- **Unsigned is always explicit.** Whenever no signature is produced, whether by `none`, by `auto` on a private repository, or for a pull request from a fork, `check-pr` says so in its report with the reason.

## Pull requests from forks are not signed

An exploited parser could sign any result, for any commit, because the result comes from the parser.
For pull requests from branches in the same repository, only people with write access can feed slices to it; for pull requests from forks, anyone can.
So fork input never reaches a job that holds a signing token.
Fork results are reported unsigned, with the reason "pull request from a fork", and the check still runs and reports.

> **Target design, not built:** #47.

A later option: sign fork pull requests in an environment with required reviewers, once the parser has been fuzzed and used ([#47](https://github.com/vixygrey/malefica-mcp/issues/47)).
It would stop drive-by attempts, not a targeted exploit a maintainer approves, because nobody reviews machine-written slices by eye.

## The evidence workflow's jobs

`.github/workflows/malefica-evidence.yml` has `pull_request_target` as its only trigger, and `check-pr` reports it if another trigger is added.
Once signing lands, it splits the work so the token that can write to the repository never sits in the job that parses hostile input:

| Job | Runs when | Permissions | Does |
| :--- | :--- | :--- | :--- |
| Sign | The pull request's head repository is the base repository | `contents: read`, `id-token: write` | Runs `check-pr` against the base commit, signs the result, and passes the bundle to the write job as a job output |
| Check fork | The head repository is a fork | `contents: read` | Runs `check-pr` against the base commit and reports the result unsigned |
| Write | The sign job produced a bundle | `contents: write` | Commits the bundle to `malefica/attestations` |

- GitHub evaluates each job's condition from the event, using the base branch's copy of the workflow, so a fork cannot steer itself into the signing job.
- The write job computes its file paths from the event's head SHA, the workflow's `GITHUB_SHA`, and the head commit's tree read with git, never from the sign job's output.
- The write job treats the bundle as opaque bytes under a size cap and does not verify it, since gates do, so it never parses possibly hostile data while holding the write token.
- The write job runs only the runner's own `git`, with no Malefica binary and no dependencies.
- The parser's defenses are strict parsing and size limits ([formats/slice-v1.md](../formats/slice-v1.md)), plus fuzz targets for the slice and head parsers ([#11](https://github.com/vixygrey/malefica-mcp/issues/11)).
- The sign job holds `id-token: write` while it parses slices, so an exploited parser can sign false results for pull requests from this repository's own branches.
- How the workflow's pinned Malefica version and checksum stay current, which Dependabot cannot update inside `run:` lines, is settled in #44.

## Where results live

GitHub's attestations API looks attestations up only by `sha256` subject digest, so it cannot find `gitCommit` or `gitTree` subjects, and the evidence workflow cannot commit into the pull request's branch.
Results therefore live on a dedicated branch in the base repository, `malefica/attestations`, each under two paths with the same bytes, so a gate can look one up by commit or by tree:

```text
commit/<head commit>/<base commit>.svr.sigstore.json
tree/<head tree>/<head commit>/<base commit>.svr.sigstore.json
```

One file per (head, base) pair means nothing is ever overwritten.

- **The branch is untrusted storage.** Every workflow that pushes with `GITHUB_TOKEN` acts as the same GitHub Actions app, so no ruleset can limit writes to the evidence workflow, and anyone with write access could commit to the branch.
  None of them can forge a result, because none can get a certificate that passes the identity rule.
  A gate never trusts a file's path, and a missing or invalid file fails closed.
  Vandalism makes gates fail closed, never pass.
- **Old results are never deleted.** A deletion isn't signed, and an old file can be committed again from history, so each result states its inputs and the gate rule decides which inputs count.
- **The branch's ruleset** blocks deletion and force pushes only.
  `ci install` prints the steps, since it never changes repository settings, and the protection check covers that ruleset ([branch-protection](../decisions/branch-protection.md)).
- **Hardening, for projects that also care about availability.** The write job takes a token from a dedicated GitHub App whose key lives in an environment that accepts only the base branch, and the branch's ruleset lets only that App update it.
  A person sets this up.
  A deploy key is not used for this, because a ruleset's `DeployKey` bypass covers every deploy key in the repository.
- **Concurrent writes.** The write job fetches the branch, commits its files on top, and pushes.
  A rejected push starts it again, up to a fixed number of attempts with random backoff.
  Each result is its own pair of files, so rebasing never conflicts.
  The job also joins `concurrency: { group: malefica-attestations, queue: max }`, since the default `queue: single` cancels a waiting run when another arrives.
  If the attempts run out, the job fails, the result is reported as signed but not stored, and gates fail closed.
  Pushes made with `GITHUB_TOKEN` start no workflows, so writing cannot set off a loop.
- **Cost.** The branch grows forever, by two small files per judged (head, base) pair.
- OCI publishing can be added later for gates that only read registries.

## How a verifier accepts a result

**The identity rule.**
A verifier accepts a result signed in `auto`, `sigstore`, or `github` mode only when it verifies against the matching trust root and its certificate shows:

1. the issuer `https://token.actions.githubusercontent.com`;
2. the expected source repository (Fulcio extension `1.3.6.1.4.1.57264.1.12`), and its immutable repository ID (`…1.15`) where the verifier knows it, so a deleted and re-created repository of the same name doesn't pass;
3. the evidence workflow at the base branch the verifier trusts, normally the default branch, for example `https://github.com/<owner>/<repo>/.github/workflows/malefica-evidence.yml@refs/heads/main`;
4. the build trigger (`…1.20`) `pull_request_target`, so a `push`, `schedule`, or `workflow_dispatch` run of the same file cannot sign;
5. a source repository digest (`…1.13`) equal to the result's `base` commit, so the statement cannot claim rules from a commit other than the one the workflow ran from.

Anything signed from a pull request's ref (`refs/pull/<n>/merge`) fails the rule by construction.
In `kms` mode the verifier checks the signature against the project's public key at the base commit instead, and the cloud's trust policy enforces the same identity when granting use of the key.
Before shipping, #44 confirms each certificate field against a real certificate.

**The gate rule.**
A gate accepts a result for commit C only when:

1. it passes the identity rule;
2. C, or C's tree, is one of its subjects;
3. its `.malefica/config` descriptor equals the tree of `.malefica/config/` at C;
4. its `verifier.id` is one the gate accepts;
5. it lists every property the gate requires.

Settings changes stand alone and are judged by the old rules, so for an ordinary pull request, C's settings equal its base's.
A pull request that changes settings is judged under the old ones, so no result for it passes rule 3, and a gate that needs one for such a commit decides for itself which settings it trusts.

`malefica check-result` applies both rules to a commit, for gates and for people, and fails closed with what to do next.
Other programs call it, so it has no themed alias ([identity](../decisions/identity.md)).
Both rules are published with the verifier's specification ([#46](https://github.com/vixygrey/malefica-mcp/issues/46)), so other verifiers can apply them.

## Phase 2 signs a chain head at every slice

A head statement names one point on a chain:

```jsonc
{
  "_type": "https://in-toto.io/Statement/v1",
  "subject": [{ "name": "malefica-record:<chain>", "digest": { "sha256": "<head hash>" } }],
  "predicateType": "https://malefica-mcp.dev/attestation/head/v1",
  "predicate": { "chain": "<chain id>", "seq": 41, "root": "<repository root commit>", "runtime": "<Malefica version>" }
}
```

- It is wrapped in a DSSE envelope with `payloadType` `application/vnd.in-toto+json`, and committed beside the slice under `.malefica/evidence/heads/`, because committed files survive forges and mirrors that drop custom refs.
- Every slice's `<to>` entry has its own signed head.
  A signed head vouches only for entries joined to it by an unbroken run of entries, and slices of one chain can have gaps, because entries from other branches need not be present.
  Within a slice, entries are contiguous, with stubs for undisclosed ones, so a head at the slice's `<to>` makes that slice verify on its own, while hidden fields stay hidden.
  The cost is one signature per slice.
- The `Malefica-Record` trailer stays, and `check-pr` checks that each slice's signed head matches the chain the trailers name.
- The key, the file's exact name and container (a bare envelope or a Sigstore bundle, depending on the key), and rotation are decided in [#40](https://github.com/vixygrey/malefica-mcp/issues/40), under one hard requirement: no agent can use the key.

## Parsing, identifiers, and wording

- **Strict parsing, a deliberate deviation from in-toto.** in-toto says consumers MUST ignore unrecognized fields unless the predicate specification says otherwise.
  Malefica, as a consumer, rejects unknown fields anyway, in head statements and in the results `check-result` reads, wrapper included, along with unexpected predicate types and versions, because an unknown field is a channel for carrying content out of a machine.
  The head predicate's specification says so; at the statement wrapper it is a deviation.
  As a producer, Malefica emits standard statements, so other consumers are unaffected.
- **Git object IDs come from git.** `gitCommit` and `gitTree` digests are SHA-1 or SHA-256 depending on the repository's object format.
  Verifiers read the format and never assume the length, and they read object IDs with git (`git rev-parse`), never by hashing a working tree, so git's filters apply.
- **Permanent type URIs, on a domain the project owns:** `https://malefica-mcp.dev/attestation/head/v1` and `https://malefica-mcp.dev/verifier/check-pr/v1`.
  `malefica-mcp.dev` serves both specifications, and `malefica-mcp.com` and `malefica-mcp.cloud` redirect to it (#46).
  Where the pages are hosted may move; the URIs never change.
- **Early predicate versions.** SVR is version 0.2, which broke compatibility with 0.1.
  A new SVR version is adopted through a new `verifier.id` version, so gates see the change, and `check-result` keeps reading every version it ever emitted.
- **Wording.** "Attestation" is kept out of the themed lexicon; plain technical use, such as "in-toto attestation" and "artifact attestation", is allowed ([identity](../decisions/identity.md)).
- **Libraries.** #44 chooses in-toto, DSSE, and Sigstore implementations under `deny.toml`'s policy, or writes the small serializers in-house.
  The statement and DSSE's pre-authentication encoding are small; certificate and trust-root verification are not, and come from a maintained Sigstore client.
- **Other forges.** The result is tied to GitHub: its signer, its identity rule, and its storage branch.
  Other forges get no signed result.
- **Other evidence.** JFrog's Agentic Process Evidence (APE) also uses in-toto Statement v1 in DSSE and records how an agent worked; a gate can require both an APE statement and Malefica's result on the same commit.
  Nothing in Malefica depends on APE.
