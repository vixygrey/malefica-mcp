<!-- markdownlint-disable MD013 -->

# Glossary

The precise terms the decision records, the [specs](specs/README.md), the [design](design/README.md), and the [formats](formats/) use, in the format Muniment's [glossary](https://github.com/vixygrey/muniment/blob/main/docs/decisions/glossary.md) sets out.
Each entry gives the term, its name in the record or settings where it has one, and its meaning, with the record or reference that sets it.
Themed names, such as the Dossier for the evidence record, and their plain meanings are in the [lexicon](design/identity.md#the-lexicon).

## Evidence

- **Evidence record** (`evidence.jsonl`): the local, append-only, hash-chained file of entries that only Malefica's runtime writes, one for each worktree, at `.malefica/runtime/evidence.jsonl` ([evidence-record](decisions/evidence-record.md)).
- **Entry**: one line of the evidence record, holding `seq`, `prev`, `hash`, and `fields` ([formats/record-v1.md](formats/record-v1.md#lines)).
- **Kind** (`kind`): what an entry records: `opened`, `tdd_step`, `verify_gate`, `refused`, `task`, `bug`, `trusted`, or `detected` ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).
- **Field**: one named value of an entry, either disclosed or hidden; a list is stored one item per field, named by its position ([formats/record-v1.md](formats/record-v1.md#field-names)).
- **Disclosed field**: a field that shows its `salt` and `value` ([formats/record-v1.md](formats/record-v1.md#lines)).
- **Hidden field**: a field that shows only its `digest`, so a slice can leave its value out and the entry still verifies ([formats/record-v1.md](formats/record-v1.md#lines)).
- **Salt** (`salt`): 128 random bits, written as 32 lowercase hexadecimal characters, drawn fresh for every field of every entry, so a digest cannot confirm a guess about its value ([formats/record-v1.md](formats/record-v1.md#hashes)).
- **Field digest** (`digest`): the SHA-256 of the canonical JSON of a field's salt, name, and value ([formats/record-v1.md](formats/record-v1.md#hashes)).
- **Entry hash** (`hash`): the SHA-256 of the canonical JSON of an entry's field digests, `prev`, and `seq`, so hiding a field leaves it unchanged ([formats/record-v1.md](formats/record-v1.md#hashes)).
- **Canonical JSON**: JSON as RFC 8785 writes it, so every entry, digest input, and hash input has exactly one byte form ([formats/record-v1.md](formats/record-v1.md#canonical-json)).
- **Chain**: entries in which each `seq` is one more than the one before and each `prev` is the hash of the one before ([formats/record-v1.md](formats/record-v1.md#chains)).
- **Chain ID** (`chain`): the 32 random lowercase hexadecimal characters that name one record's chain, written in its `opened` entry ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).
- **Chain head**: a chain ID, `seq`, and hash that name one entry, kept in the user state directory and in commit trailers, so a record cut short or rewritten shows ([evidence-record](decisions/evidence-record.md)).
  Not: record head.
- **Record trailer** (`Malefica-Record`): the commit trailer that carries a chain head ([formats/record-v1.md](formats/record-v1.md#heads-and-the-trailer)).
- **Tamper-evident**: changes to the record can be seen, but not prevented: until chain heads are signed, someone with local access can rewrite every entry after the last head that left the machine ([evidence-record](decisions/evidence-record.md)).
- **Gate receipt**: what one command of a gate did: its name, status, expected exit, exit code, duration, wait, and the SHA-256 of the command, never the command itself ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).
- **Tested content** (`tested_start`, `tested_end`): every file that differs from `HEAD`, with the blob ID git would commit for it, taken when a run starts and when it ends ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).
- **Blob ID**: the object ID git gives a file's content, through the project's filters, as `git add` stores it; evidence binds to it, never to a commit hash ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).
- **Held still**: a run's tested content was the same at its end as at its start; a run whose content changed lists the files in `changed` and never counts as passing ([many-agents](decisions/many-agents.md)).
- **Observed**: a passing run recorded the content's blob ID in its tested content, which is the only way a file's content counts as tested ([evidence-record](decisions/evidence-record.md)).
- **Session ID** (`session`): the writing server's random 128-bit ID, or a hook's host session ID, self-reported and for reading only ([many-agents](decisions/many-agents.md)).
- **Task** (`task`): an evidence anchor naming a grouping key, a tracker reference, and requirement IDs; Malefica keeps no plan or status for it ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)).
- **Bug record** (`bug`): an entry linking a bug ID to the red step of its regression test ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).

## Slices

- **Evidence slice**: a redacted part of the evidence record committed with the code it describes, as `.malefica/evidence/<chain>-<from>-<to>.jsonl` ([evidence-slices](decisions/evidence-slices.md)).
- **Header**: a slice's first line, naming its version, chain, range, root commit, and settings digest ([formats/slice-v1.md](formats/slice-v1.md#lines)).
- **Stub**: an entry in a slice with every field hidden, which keeps the chain unbroken and shows only that an entry was there and its field names ([formats/slice-v1.md](formats/slice-v1.md#lines)).
- **Published path**: a path in the tree of the commit a slice is committed in, or in the tree of the base its settings came from; nothing about any other path leaves the machine ([slice-disclosure](decisions/slice-disclosure.md)).
  Not: published file.
- **Disclose**: to show an entry or field in a slice rather than hide it, under the rules of [slice-disclosure](decisions/slice-disclosure.md).
- **Self-reported**: written by the contributor's machine and signed by nothing, as slices are until chain heads are signed ([evidence-slices](decisions/evidence-slices.md)).
- **Evidence commit**: a commit that `malefica evidence commit` makes of `.malefica/evidence/` alone, for commits that skipped git's hooks ([git-only](decisions/git-only.md)).

## Gates and cycles

- **Gate**: a run of project commands that Malefica starts itself and records: the verify gate or a TDD step ([gates-configuration](decisions/gates-configuration.md)).
- **Verify gate** (`verify_gate`): a run of every verify command in order, passing only when all pass and the tested content held still ([gates-configuration](decisions/gates-configuration.md)).
- **Verify command** (`verify.command`): one named command in `gates.toml` that the verify gate runs ([formats/gates.md](formats/gates.md)).
- **Test template** (`test.template`): the command a TDD step runs, holding `{file}` or `{name}` for the selected test ([gates-configuration](decisions/gates-configuration.md)).
- **TDD step** (`tdd_step`): one run of the test template as red, green, or refactor ([red-records](decisions/red-records.md)).
- **Red**: the step that must see the selected test fail, and that names the implementation files its cycle covers ([many-agents](decisions/many-agents.md)).
- **Green**: the step that must see red's test pass ([red-records](decisions/red-records.md)).
- **Refactor**: the step after green that must see red's test still pass, and closes the cycle ([red-records](decisions/red-records.md)).
- **TDD cycle**: the steps with one grouping key in a worktree's record; it is open at red or green ([many-agents](decisions/many-agents.md)).
- **Grouping key** (`key`): the string that ties a cycle's steps, and a task, together ([formats/record-v1.md](formats/record-v1.md#fields-and-kinds)).
- **Cover**: a cycle covers a path when one of red's files is that path, or a pattern that matches it ([many-agents](decisions/many-agents.md)).
- **Test selector** (`selector`): the test file and test name digest a red step selected, which green and refactor must repeat ([red-records](decisions/red-records.md)).
- **Skip marker**: text that skips a test or runs one test alone, such as `#[ignore` or `.only(`, matched by file extension as [test-tamper](specs/test-tamper.md) lists, counted at red and checked at green and refactor ([red-records](decisions/red-records.md)).
- **Tamper check**: the checks at green and refactor that red's test file is still there, unchanged, and gained no skip marker ([red-records](decisions/red-records.md)).
- **Gate queue**: the order in which gates in one worktree wait to run, one at a time, up to `queue.max_wait` ([many-agents](decisions/many-agents.md)).

## Checks

- **Edit check**: the check that runs before a host's file-edit tool call, through `malefica check-edit`, and refuses an edit to an implementation file no open cycle covers, or any edit under `.malefica/`, `.git/`, or `.jj/` ([host-adapters](decisions/host-adapters.md)).
- **Host adapter**: the hook entry that makes a host run `malefica check-edit` before each file-edit tool call ([host-adapters](decisions/host-adapters.md)).
- **Commit check**: the check the `pre-commit` hook runs, accepting a commit only when a passing run observed its judged files' content ([evidence-record](decisions/evidence-record.md)).
- **Push check**: the check `malefica hook pre-push` runs, applying the pull request check to the commits being pushed ([git-only](decisions/git-only.md)).
- **Pull request check** (`check-pr`): the check that judges the files a pull request changed against the evidence in its slices, and writes a result the evidence workflow signs ([pull-request-check](decisions/pull-request-check.md)).
- **Judged file**: a file a check requires evidence for: an implementation, test, or build file, and for the pull request check one that differs from both the base tip and the merge base ([pull-request-check](decisions/pull-request-check.md)).
- **Property**: a named claim in the pull request check's result, such as `MALEFICA_SLICES_CONSISTENT`, listed only when it holds, whose name says how strong its evidence is ([pull-request-check](decisions/pull-request-check.md)).
- **Refusal** (`refused`): a check or tool declining to act, recorded as a `refused` entry with a reason code ([evidence-record](decisions/evidence-record.md)).

## File classes

- **File class**: how the checks treat a path: implementation, test, build, or other, the first that matches ([file-classes](decisions/file-classes.md)).
- **Implementation file**: a path no class list matches; the edit check needs an open cycle to cover it, and the commit and pull request checks need a passing run to have observed it ([file-classes](decisions/file-classes.md)).
- **Test file**: a path in `files.test`; the edit check does not judge it, and the commit and pull request checks need a passing run to have observed it ([file-classes](decisions/file-classes.md)).
- **Build file**: a path in `files.build`, judged as a test file is ([file-classes](decisions/file-classes.md)).
- **Other file**: a path in `files.other`, or under `.malefica/`, that no check judges ([file-classes](decisions/file-classes.md)).
- **Protected directory**: `.malefica/`, every path of which the edit check refuses to a host's file-edit tools ([protected-directory](decisions/protected-directory.md)).

## Settings and trust

- **Settings**: the files under `.malefica/config/`, `gates.toml` and `rules.toml` among them, read only from a commit ([settings-from-the-base](decisions/settings-from-the-base.md)).
- **Base**: the remote-tracking ref a person chose, such as `refs/remotes/origin/main`, whose tip as last fetched the local checks read settings from ([settings-from-the-base](decisions/settings-from-the-base.md)).
- **Pending settings**: settings at `HEAD` that differ from the base's, which apply only after they merge and are fetched ([settings-from-the-base](decisions/settings-from-the-base.md)).
- **Settings digest** (`config`): the SHA-256 of each settings file's path and content at the base commit, or at `HEAD` when no base was chosen ([formats/record-v1.md](formats/record-v1.md#the-settings-digest)).
- **Command set**: everything in `gates.toml` that decides what runs: the verify commands, the test template, and the environment names a gate inherits ([project-trust](decisions/project-trust.md)).
- **Command set digest** (`commands`): the SHA-256 of the command set's canonical JSON, to which trust is bound ([formats/record-v1.md](formats/record-v1.md#the-command-set-digest)).
- **Trust**: a person's interactive approval, through `malefica init` or `malefica trust`, of one command set for one repository, without which no project command runs ([project-trust](decisions/project-trust.md)).
- **User state directory**: the per-user directory outside the repository that holds trust, the chosen base, and chain heads ([formats/record-v1.md](formats/record-v1.md#files)).
