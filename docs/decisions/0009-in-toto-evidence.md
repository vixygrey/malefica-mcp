<!-- markdownlint-disable MD013 -->

# ADR-0009: The pull request check's result is a signed in-toto statement, and phase 2 signs a chain head at every slice

**Status:** Accepted, partly superseded by [ADR-0018](0018-judge-what-the-pull-request-changed.md): the final-code properties cover the files the pull request changed.
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0004](0004-project-trust.md), [ADR-0005](0005-identity.md), [ADR-0007](0007-gates-configuration.md), [ADR-0008](0008-branch-protection.md)

## Context

ADR-0002 leaves phase 2 open: how chain heads are signed, and how a signature binds to a commit.
Signing each slice would break selective disclosure, because a signature covers every byte of its payload, so a slice could never hide a field again without losing it.

ADR-0003 has the CI test job sign its result with keyless attestations.
That job runs the pull request's code, and for the `pull_request` trigger GitHub runs the pull request's own copy of the workflow, so anything it signs is the pull request's word.
The result Malefica's guarantee rests on comes from the evidence job, which runs the base branch's copy of its workflow and no pull request code, and nothing signs it.

A standard format lets other tools use a signed result without knowing Malefica.
in-toto Statement v1 in a DSSE envelope, inside a Sigstore bundle, is what GitHub's artifact attestations and much of the supply-chain tooling already use.
No code exists yet, so settling the format now costs only documents.

## Decision

### 1. The record and slices keep Malefica's own format

The local record keeps ADR-0002's format, and slices keep ADR-0003's.
Slices are not wrapped as in-toto statements, because a wrapper would add nothing a standard tool could check:

- Phase 1 slices are unsigned, so there is nothing to verify.
- In phase 2, verification runs from a signed head through the chain to the salted field digests.
  That path is Malefica's own, and no generic in-toto tool follows it.
- Standard tools don't compute `gitBlob` digests from files, and a raw-file `sha256` would not reliably match, because Malefica reads blob IDs through git's filters (line endings, LFS).

A wrapper would therefore buy only routing by predicate type, at the cost of a second layer of parsing for hostile input.
Slices stay readable only by Malefica, and the docs say so.

### 2. The evidence workflow signs the pull request check's result

Only the evidence workflow signs.
It is the one place a signature means something: it runs the base branch's copy of its workflow (`pull_request_target`) and only the pinned Malefica release, never pull request code (ADR-0003).
The test job signs nothing.
This supersedes ADR-0003's statement that the test job signs its result with keyless attestations, and only that statement.
A signed in-toto `test-result` statement from the test job was rejected for the same reason: it would be the pull request's word, and a caveat in an ADR would not reach the gates that read it.

The result is an in-toto Statement v1 with a [Simple Verification Result](https://github.com/in-toto/attestation/blob/main/spec/predicates/svr.md) predicate:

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

- **Subjects.** The pull request head's commit and its tree.
  A project that squash- or rebase-merges lands a different commit, but when the branch is up to date with its base, the landed tree equals the head's tree, so a gate can still find the result for what landed.
- **The base commit** is the commit the evidence workflow itself runs from, `GITHUB_SHA` for `pull_request_target`, the tip of the base branch when the run starts.
  The rules, the workflow and the pinned binary therefore all come from one commit, and the certificate names it too (section 7).
- **`verifier.policies`** names that base commit, which is where the rules came from, the tree of `.malefica/config/` at it, and the `commands` digest of its verify commands, computed as ADR-0002 computes `commands`.
  CI runs those commands without a trust grant (ADR-0004), so this digest describes the base branch's commands, not a trusted command set.
- **`verifier.id`** gets a new version whenever the verification logic changes materially, as the SVR specification recommends.
  A gate lists the versions it accepts.
- **An adoption pull request**, one whose base has no `.malefica/config/`, has no rules to judge by.
  `check-pr` produces the adoption report (ADR-0003) and no result, and says why.

#### Properties

SVR lists only the properties that passed and has no field for failures.
A property is present only when its claim holds.
When a check the base branch's rules require fails, the whole check fails, no result is produced, and `check-pr` reports the failure itself.
Properties for checks the rules don't require are absent.

Gates read property names, not ADRs, so each name says how strong the evidence behind it is.
Every property is one of two kinds:

- **Computed by CI** from the pull request's commits and files, under the base branch's rules.
  These are as strong as the evidence workflow and are signed at full strength from phase 1.
- **Resting on slices.** Until heads are signed, slices are self-reported: written on the contributor's machine, unsigned (ADR-0003).
  Phase 1 emits these only under names that say so.

| Property | Kind | Present when |
| :--- | :--- | :--- |
| `MALEFICA_SETTINGS_ISOLATED` | Computed by CI | Every commit in the pull request that changes `.malefica/config/` changes nothing else outside `.malefica/evidence/`. The check always requires it, so every result carries it. |
| `MALEFICA_SETTINGS_SIGNED` | Computed by CI | The base sets `settings.signed_by`, and every commit that changes `.malefica/config/` has a signature git verifies against that allowed-signers file. |
| `MALEFICA_SLICES_CONSISTENT` | Computed by CI | Every slice parses under ADR-0003's strict rules, and slices of one chain agree wherever they overlap. It says the files are well formed, not that they are true. |
| `MALEFICA_TRAILERS_ANCHORED` | Computed by CI | The base requires commit trailers, and every trailer names a head that a slice in the pull request reaches. |
| `MALEFICA_FINAL_CODE_SELF_REPORTED` | Resting on slices | Every implementation and test file whose content at the head differs from the base has, at the head, a blob ID that a disclosed, passing `tdd_step` or `verify_gate` entry observed while its content held still (ADR-0003, ADR-0006). |
| `MALEFICA_FINAL_CODE_OBSERVED` | Resting on signed slices | The same claim, and every slice those entries came from has a signed head at its `<to>` that verifies under the key decision (#40). Never emitted before phase 2. |

- Each claim covers everything in the pull request it applies to, so it holds when there is nothing for it to cover.
  A pull request that changes no implementation or test file carries both final-code properties.
- When both final-code properties hold, both are listed, so a gate can require either.
- A gate that requires `MALEFICA_FINAL_CODE_OBSERVED` fails in phase 1.
  That is correct.
- Rejected: a separate `MALEFICA_HEADS_SIGNED` property, because a gate that forgot to require it would read weak evidence as strong, and emitting no slice-based properties until phase 2, because the CI-computed ones are already strong.
- Property names are identifiers.
  Each means one thing forever, and a changed meaning gets a new name.

#### The same inputs give the same result

`check-pr`'s result, meaning whether it passes and which properties it lists, depends only on the head commit, the base commit, the rules at the base, and the verifier version.
Time, repository visibility, the protection report (ADR-0008), and anything else `check-pr` reports for information do not change it.
A property test checks this.

That is what makes storage simple (section 6): an old result replayed later is still a true statement about its own inputs, and the gate decides which inputs it accepts.

#### What the signature proves

The signature proves that Malefica's released verifier, running from the base branch's evidence workflow, judged this commit under the rules at that base commit, and that the listed properties passed.
It does not prove that the tests are meaningful, and for slice-based properties in phase 1 it proves only what the property name says: the evidence was self-reported.

### 3. How the result is signed

The released Malefica binary signs the result, not the `actions/attest` action.
That action accepts only SHA-2 subject digests, so it cannot carry `gitCommit` or `gitTree` subjects.
The binary follows the standard Sigstore flow: it requests the workflow's OIDC token, gets a short-lived certificate, signs the DSSE envelope with `payloadType` `application/vnd.in-toto+json`, and writes a Sigstore bundle holding the envelope and its verification material.

`signing.mode` in `.malefica/config/rules.toml` chooses where the signature comes from.
Like every setting, it is read from the base branch, and changing it is a standalone settings commit judged by the old rules (ADR-0003).

| Mode | Signs with | Verifiers check |
| :--- | :--- | :--- |
| `auto` (default) | Public repositories: Sigstore's public instance. Private repositories: GitHub's instance where available, otherwise nothing. | The identity rule, against the matching trust root |
| `sigstore` | Sigstore's public instance. Refused on private repositories. | The identity rule, against Sigstore's public trust root |
| `github` | GitHub's Sigstore instance (`fulcio.githubapp.com`, `timestamp.githubapp.com`), which has no transparency log | The identity rule, against GitHub's trust root |
| `kms` | A project-owned key in a cloud KMS, named by `signing.key` as a URI (`awskms://`, `azurekms://`, `gcpkms://`, `hashivault://`), with a public-key hint in the bundle | The project's public key, committed in `.malefica/config/` and read from the base commit |
| `none` | Nothing | Nothing |

- **Private repositories never use the public instance.** Sigstore's public instance records every certificate in public logs: Rekor's transparency log, and Fulcio's certificate transparency log, so skipping the Rekor upload is not enough.
  A GitHub Actions certificate carries the repository URI, commit, ref, and workflow path, so signing there would publish a private repository's name and commits, which ADR-0003's privacy goal rules out.
  `check-pr` reads the repository's visibility from the event GitHub delivers, treats internal repositories as private, and refuses `sigstore` mode on a private repository with an error.
- **GitHub's instance** is used by the `@actions/attest` library for private repositories, through the same Sigstore protocol, but GitHub documents it only for its attest action and offers it on private repositories only on GitHub Enterprise Cloud.
  A spike (#45) confirms whether the binary can sign there and verify against GitHub's trust root.
  Until it does, `github` mode is not available and `auto` leaves private repositories unsigned.
- **KMS keys** are authorized through OIDC federation, so no secret is stored: AWS (an IAM OIDC identity provider and role), Azure (workload identity federation), Google Cloud (Workload Identity Federation), and Vault (its JWT auth method).
  The cloud's trust policy enforces the identity rule in section 7, so a pull request's workflow cannot use the key, which meets #40's requirement for CI signing.
  The project owns the key's lifecycle, and #42 designs creating, rotating, and revoking it, and what happens to results signed before a rotation.
- **Built in phases.** This ADR defines all five modes, and #44 builds `auto`, `sigstore`, and `none`.
  `github` waits for #45, and `kms` is built in #42 when a project needs it.
- **Unsigned is always explicit.** Whenever no signature is produced, whether by `none`, by `auto` on a private repository, or for a pull request from a fork, `check-pr` says so in its report with the reason, so a reviewer never mistakes "unsigned" for "verified".

### 4. Pull requests from forks are not signed

An exploited parser could sign any result, for any commit, whatever the job layout, because the result comes from the parser.
For pull requests from branches in the same repository, only people with write access can feed slices to it.
For pull requests from forks, anyone can.

So fork input never reaches a job that holds a signing token.
Fork results are reported unsigned, with the reason "pull request from a fork", and the check still runs and reports.
This keeps ADR-0003's position that forks get the check without a signature, for a new reason: the evidence workflow would receive a signing token for forks, and declines it.

A later option, named here and not built: sign fork pull requests in an environment with required reviewers, once the parser has been fuzzed and used (#47).
It would stop drive-by attempts, not a targeted exploit a maintainer approves, because nobody reviews machine-written slices by eye.

### 5. The evidence workflow's jobs

`ci install` writes the evidence workflow, `.github/workflows/malefica-evidence.yml`, with `pull_request_target` as its only trigger, and `check-pr` reports it if another trigger is added later.
It has three jobs, so the token that can write to the repository never sits in the job that parses hostile input:

| Job | Runs when | Permissions | Does |
| :--- | :--- | :--- | :--- |
| Sign | The pull request's head repository is the base repository | `contents: read`, `id-token: write` | Runs `check-pr` against the base commit, signs the result, and passes the bundle to the write job as a job output |
| Check fork | The head repository is a fork | `contents: read` | Runs `check-pr` against the base commit and reports the result unsigned |
| Write | The sign job produced a bundle | `contents: write` | Commits the bundle to `malefica/attestations` |

- GitHub evaluates each job's condition from the event, using the base branch's copy of the workflow, so a fork cannot steer itself into the signing job.
- The write job computes its file paths from the event's head SHA, the workflow's `GITHUB_SHA`, and the head commit's tree read with git, never from the sign job's output.
- It treats the bundle as opaque bytes under a size cap and does not verify it, since gates do.
  Parsing it there would mean handling possibly hostile data while holding the write token.
- It runs only the runner's own `git`, with no Malefica binary and no dependencies.
- Rejected: one job, where an exploit would also get a write token, and a third job only for signing, which would sign whatever the parser reports and so protect nothing more.
- The parser's own defenses are ADR-0003's strict parsing and size limits, plus fuzz targets for the slice and head parsers (#11).
- How the workflow's pinned Malefica version and checksum stay current, which Dependabot cannot update inside `run:` lines, is settled in #44.

### 6. Where results live

No standard home exists for attestations about commits.
GitHub's attestations API looks attestations up only by `sha256` subject digest, so it cannot find `gitCommit` or `gitTree` subjects, and the evidence workflow cannot commit into the pull request, whose branch is not its own and, for forks, not writable.

Results live on a dedicated branch in the base repository, `malefica/attestations`.
Each result is stored under two paths, with the same bytes, so a gate can look it up by commit or by tree:

```text
commit/<head commit>/<base commit>.svr.sigstore.json
tree/<head tree>/<head commit>/<base commit>.svr.sigstore.json
```

One file per (head, base) pair means nothing is ever overwritten.

- **The branch is untrusted storage.** Every workflow that pushes with `GITHUB_TOKEN` acts as the same GitHub Actions app, so no ruleset can limit writes to the evidence workflow, and anyone with write access could commit to the branch from a workflow on their own branch.
  None of them can forge a result, because none can get a certificate that passes the identity rule.
  The signature carries all the trust: a gate never trusts a file's path, and a missing or invalid file fails closed.
- **Deleting old results would not help.** The deletion isn't signed, and an old file can be committed again from history.
  That is why each result states its inputs (section 2), and why the gate rule (section 7) decides which inputs count.
- **The branch's ruleset** blocks deletion and force pushes only.
  `ci install` prints the steps, since it never changes repository settings, and ADR-0008's protection check covers that ruleset.
- **Hardening, for projects that also care about availability.** The write job takes a token from a dedicated GitHub App whose key lives in an environment that accepts only the base branch, and the branch's ruleset lets only that App update it.
  A person sets this up.
  A deploy key in a restricted environment was rejected: a ruleset's `DeployKey` bypass covers every deploy key in the repository, so it would also gain bypass on any branch protected for deploy keys.
- **Concurrent writes.** The write job fetches the branch, commits its files on top, and pushes.
  A rejected push starts it again, up to a fixed number of attempts with random backoff.
  Each result is its own pair of files, so rebasing never conflicts, and the loop is needed even when writers are serialized, because pushes can come from outside any group.
  The job also joins `concurrency: { group: malefica-attestations, queue: max }` to reduce contention, since the default `queue: single` cancels a waiting run when another arrives.
  If the attempts run out, the job fails, the result is reported as signed but not stored, and gates fail closed.
  Pushes made with `GITHUB_TOKEN` start no workflows, so writing cannot set off a loop.
- **Costs.** The repository grows by two small files per judged (head, base) pair.
- **Rejected:** an OCI artifact in GHCR, because package visibility is set separately from the repository, so a private repository could publish its results by accident; release assets, which are not per pull request; git notes, which many mirrors drop, as ADR-0003's committed slices avoid; workflow artifacts, which expire; deleting files after a failed run, which is replayable; and expiry by `timeCreated`, which is arbitrary.
  OCI publishing can be added later for gates that only read registries.

### 7. How a verifier accepts a result

**The identity rule.**
Keyless signing proves only that some workflow signed.
A verifier accepts a result signed in `auto`, `sigstore`, or `github` mode only when it verifies against the matching trust root and its certificate shows:

1. the issuer `https://token.actions.githubusercontent.com`;
2. the expected source repository (Fulcio extension `1.3.6.1.4.1.57264.1.12`), and its immutable repository ID (`…1.15`) where the verifier knows it, so a deleted and re-created repository of the same name doesn't pass;
3. the evidence workflow at the base branch the verifier trusts, normally the default branch, for example `https://github.com/<owner>/<repo>/.github/workflows/malefica-evidence.yml@refs/heads/main`;
4. the build trigger (`…1.20`) `pull_request_target`, because the same workflow file at the same ref could otherwise sign from a `push`, `schedule`, or `workflow_dispatch` run if such a trigger were ever added, and a run started by hand with chosen inputs would carry a valid identity;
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

Settings changes stand alone and are judged by the old rules (ADR-0003), so for an ordinary pull request, C's settings equal its base's.
A pull request that changes settings is judged under the old ones, so no result for it passes rule 3.
A gate that needs one for such a commit decides for itself which settings it trusts.

`malefica check-result` applies both rules to a commit, for gates and for people, and fails closed with what to do next.
It is called by other programs, so it has no themed alias (ADR-0005).
Both rules are published with the verifier's specification (#46), so other verifiers can apply them.

### 8. Phase 2 signs a chain head at every slice

A head statement names one point on a chain:

```jsonc
{
  "_type": "https://in-toto.io/Statement/v1",
  "subject": [{ "name": "malefica-record:<chain>", "digest": { "sha256": "<head hash>" } }],
  "predicateType": "https://malefica-mcp.dev/attestation/head/v1",
  "predicate": { "chain": "<chain id>", "seq": 41, "root": "<repository root commit>", "runtime": "<Malefica version>" }
}
```

- It is wrapped in a DSSE envelope with `payloadType` `application/vnd.in-toto+json`, and committed beside the slice under `.malefica/evidence/heads/`.
  Committed files survive forges and mirrors that drop custom refs.
- **Every slice's `<to>` entry has its own signed head.** A signed head vouches only for entries joined to it by an unbroken run of entries, and slices of one chain can have gaps between them, because entries from other branches need not be present (ADR-0003).
  Within a slice, entries are contiguous, with stubs for undisclosed ones, so a head at the slice's `<to>` makes that slice verify on its own, and one signature per slice makes every disclosed value in it verifiable while hidden fields stay hidden.
- Bridging gaps with stubs instead was rejected: it would put other branches' entries into this branch's history.
- The `Malefica-Record` trailer stays, and `check-pr` checks that each slice's signed head matches the chain the trailers name.
- This ADR decides the statement and the envelope.
  The key, the file's exact name and container (a bare envelope or a Sigstore bundle, depending on the key), and rotation are decided in ADR-0010 (#40), under one hard requirement: no agent can use the key.

### 9. Parsing, identifiers, and wording

- **Strict parsing, as a deliberate deviation from in-toto.** in-toto says consumers MUST ignore unrecognized fields unless the predicate specification says otherwise.
  Malefica, as a consumer, rejects unknown fields anyway, in head statements and in the results `check-result` reads, wrapper included, along with unexpected predicate types and versions.
  Head statements are hostile input in committed files, and an unknown field is a channel for carrying content out of a machine.
  The head predicate's specification says so, which covers the predicate.
  At the statement wrapper it is a deviation, named here.
  As a producer, Malefica emits standard statements, so other consumers are unaffected.
- **Git object IDs come from git.** `gitCommit` and `gitTree` digests are SHA-1 or SHA-256 depending on the repository's object format.
  Verifiers read the format and never assume the length, and they read object IDs with git (`git rev-parse`), never by hashing a working tree, so git's filters apply as they do for commits.
- **Permanent type URIs, on a domain the project owns.** A type URI is an identifier, and changing it breaks every consumer that matches on it, so it is chosen once: `https://malefica-mcp.dev/attestation/head/v1` and `https://malefica-mcp.dev/verifier/check-pr/v1`, following in-toto's own pattern.
  in-toto says a type URI SHOULD resolve to a human-readable description, so `malefica-mcp.dev` serves both specifications, and `malefica-mcp.com` and `malefica-mcp.cloud` redirect to it (#46).
  Where the pages are hosted may move.
  The URIs never change.
- **Early predicate versions.** SVR is version 0.2, and 0.2 broke compatibility with 0.1.
  A new SVR version is adopted through a new `verifier.id` version, so gates see the change, and `check-result` keeps reading every version it ever emitted.
- **Wording.** ADR-0005 keeps "attestation" out of the themed lexicon.
  Plain technical use, such as "in-toto attestation" and "artifact attestation", is allowed, as it already is in ADR-0003.
- **Crates.** #44 chooses in-toto, DSSE, and Sigstore implementations under `deny.toml`'s policy, or writes the small serializers in-house.
  The statement and DSSE's pre-authentication encoding are both small.
  Certificate and trust-root verification are not, and should come from a maintained Sigstore client.

### Related work

JFrog's Agentic Process Evidence (APE) also uses in-toto Statement v1 in DSSE.
It records how an agent worked (sessions, models, and tool calls) and has nothing for test runs.
A gate can require both an APE statement and Malefica's signed result on the same commit without either project knowing about the other.
Nothing in Malefica depends on APE.

## Consequences

- Gates that read in-toto can verify the result as is, with the identity rule telling them which signatures count and property names telling them how strong each claim is.
  They find the result at Malefica's documented location, because no standard one exists.
- Slices stay readable only by Malefica, by choice.
- In phase 1, the strongest signed claim about code is `MALEFICA_FINAL_CODE_SELF_REPORTED`, and it says so.
  Signing makes the result hard to forge, not the self-reported evidence behind it true.
- Phase 2 gets head signing without giving up selective disclosure, at the cost of one signature per slice.
- Private repositories are never signed through a public log.
  Until #45 or #42 lands, they get unsigned results, and `check-pr` says so.
- Pull requests from forks get unsigned results until #47.
- `malefica/attestations` grows forever, by two small files per judged (head, base) pair, and anyone with write access can vandalize it.
  Vandalism makes gates fail closed, never pass.
  The App hardening removes it for projects that need availability.
- A gate on a pull request that changes settings finds no result that passes the gate rule, and its maintainer decides which settings to trust.
- The result is tied to GitHub: its signer, its identity rule, and its storage branch.
  Other forges get no signed result until a later decision covers them.
- The evidence workflow holds `id-token: write` in a job that parses hostile input.
  An exploited parser can sign false results for pull requests from this repository's own branches.
  Strict parsing, size limits, and fuzzing are the defense, and fork input never reaches that job.
