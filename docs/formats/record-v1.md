<!-- markdownlint-disable MD013 -->

# The evidence record format

This page specifies, byte for byte, how evidence record entries are encoded and hashed, so that anyone can check a record or an evidence slice without Malefica.
[evidence-record](../decisions/evidence-record.md) decides what the record holds and why.
This page adds the encoding that the decision leaves open, and does not change the decision.
In reader-facing text the record is the Dossier.

## Canonical JSON

Every encoding below is canonical JSON as [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) defines it, the JSON Canonicalization Scheme.
It writes object keys sorted by their UTF-16 code units, with no whitespace, and with one fixed spelling for each string and number.

Canonical JSON writes every number as an IEEE 754 double.
Two integers above 2^53 can therefore share one spelling (9007199254740993 is written as 9007199254740992), and so can two decimals.
So that every value has exactly one spelling, record values hold no fractional or exponent numbers, and every integer lies between -9007199254740991 and 9007199254740991.
Malefica refuses to write any other number, and refuses to read one.

## Lines

The record is a JSON Lines file: one entry per line, each line ending in a newline.
Each line is the canonical JSON of one entry, and nothing else.
A line in any other form, with extra whitespace, other key order, or another spelling of a string or number, is refused, so each entry has exactly one byte form.

An entry has four keys:

| Key      | Value                                                                             |
| :------- | :-------------------------------------------------------------------------------- |
| `seq`    | The entry's sequence number: 0 for the first entry, then one more for each entry. |
| `prev`   | The previous entry's `hash`, or `null` for entry 0.                               |
| `hash`   | The entry's hash, defined below.                                                  |
| `fields` | An object from each field name to the field.                                      |

A field is one of two objects:

- **Disclosed:** `{"salt": "<salt>", "value": <value>}`. The local record discloses every field.
- **Hidden:** `{"digest": "<digest>"}`. An evidence slice hides the fields it does not disclose ([evidence-slices](../decisions/evidence-slices.md)).

Salts are 32 lowercase hexadecimal characters: 128 random bits, drawn fresh for every field of every entry.
Digests and hashes are 64 lowercase hexadecimal characters: a SHA-256.

## Field names

A field name is lowercase ASCII letters, digits, and `_`, starting with a letter.
A list is stored one item per field, named by the item's position after a dot, with no leading zeros: `tested_start.0`, `tested_start.1`, and so on.

Items are named by position, never by their content, because a hidden field still shows its name.
A path used as a name would leak the path of a file that a slice hides.
The number of items in a list stays visible when they are hidden, and so does the set of field names an entry has.

## Fields and kinds

Every entry has these fields:

| Field | Value |
| :--- | :--- |
| `v` | The schema version, `1`. |
| `kind` | One of the kinds below. |
| `date` | The UTC date of the append, as `YYYY-MM-DD`. |
| `time` | The UTC time of day of the append, to the second, as `HH:MM:SSZ`. It is for reading. Order is `seq`. |
| `config` | The digest of the settings the entry ran under (below), or `null` when that commit has no settings. |
| `commands` | The SHA-256 of the trusted command set in force ([project-trust](../decisions/project-trust.md)), or `null` when none is. |
| `base` | The base commit the settings came from ([settings-from-the-base](../decisions/settings-from-the-base.md)), or `null` when no base was chosen. |
| `session` | The writing server's random session ID, or a hook's host session ID ([many-agents](../decisions/many-agents.md)), or `null`. |
| `client` | The client name the host reports, or `null`. |

Each kind adds its own fields.
A field marked as a list is stored one item per field, as described under "Field names".
An empty list has no fields.

| Kind | Fields |
| :--- | :--- |
| `opened` | `chain`: 32 lowercase hexadecimal characters, the record's random chain ID. `runtime`: the Malefica version. `root`: the repository's root commit, or `null` before the first commit. |
| `tdd_step` | `step`: `red`, `green`, or `refactor`. `key`: the cycle's grouping key. `files` (list): the paths the cycle covers. `receipt`: a gate receipt. `test_file`: what the tamper check observed about red's test file, or `null`. `selector`: on red, the test it selected, `{"blob": <blob ID>, "bytes": <size>, "file": <path>, "name": <SHA-256 of the test name, or null>}`, where `blob` and `bytes` describe the test file when red ran; `null` on green and refactor ([red-records](../decisions/red-records.md)). `markers` (list): on red, `{"path": <path>, "count": <count>}` for each file it scanned for skip markers, sorted by path; empty on green and refactor. `head`: `HEAD`, or `null` before the first commit. `tested_start` and `tested_end` (lists): the tested content when the command started and ended. `changed` (list): the paths whose content changed while the command ran. |
| `verify_gate` | `receipts` (list): one gate receipt for each named verify command. `head`, `tested_start`, `tested_end`, and `changed`, as for `tdd_step`. |
| `refused` | `check`: `edit`, `commit`, `tamper`, or `trust`. `paths` (list): the paths involved. `reason`: the reason code. |
| `task` | `name`. `key`: the task's grouping key. `tracker`: the tracker reference, or `null`. `requirements` (list): the requirement IDs. |
| `bug` | `bug`: the bug ID. `link`: the tracker link, or `null`. `red`: the `seq` of the regression test's red step. |
| `trusted` | `granted`: the SHA-256 of the trusted command set. `source`: `init` or `trust`. |
| `detected` | What `malefica init` detected ([project-trust](../decisions/project-trust.md)). `verify` (list): `{"command": <SHA-256 of the command>, "name": <its name in gates.toml>}` for each verify command, in the order `init` wrote them. `test`: the SHA-256 of the test template, or `null` when `init` detected nothing. |

Each digest in a `detected` entry is the SHA-256 of the command's UTF-8 text, exactly as `gates.toml` holds it, as a gate receipt's `command` is, so the adoption report can compare them with the commands a pull request adds.
The commands themselves are never recorded.

A **gate receipt** is an object: `name`, the command's name in `gates.toml`; `status`, `pass`, `failure`, or `timeout`; `expectation`, `zero` or `nonzero`, where `nonzero` passes on any exit code except 0, 126, and 127, the codes the shell gives a command it could not run; `exit_code`, or `null` when the command was killed; `duration_ms`; `waited_ms`, the time spent waiting for the gate queue; and `command`, the SHA-256 of the exact command.
The command itself is never recorded.
In a `verify_gate` entry, the first receipt's `waited_ms` is how long the run waited for the gate queue, and every later receipt's is `0`, because the run waits once, before its first command.

A **tested content** item is an object: `path`, relative to the repository root, and `blob`, the ID git would commit for the path, or `null` for a deleted file.
The tested content lists every file that differs from `HEAD`, or from the empty tree before the first commit: tracked changes, staged or not, and untracked files that are not ignored.
Files under `.malefica/` are left out, and a rename is a deletion and an addition.
The ID comes from git:

- For a regular file, it is what `git hash-object` gives, through the project's filters, as `git add` stores it.
- For a symbolic link, it is the blob ID of the link's target text, which is what git commits.
- For a submodule or nested repository, it is the commit it has checked out. One with no commit is left out, because git cannot commit it.

The test file evidence is an object: `path`, `exists`, `changed`, `shrank`, `red_bytes`, and `current_bytes`.

Commit and blob IDs are full git object IDs, in the repository's object format.

### The settings digest

`config` is the SHA-256 of the canonical JSON of an object from each file's path below `.malefica/config/` to the SHA-256 of that file's bytes, at the base commit, or at `HEAD` when no base was chosen.
For example, settings with only `gates.toml` holding `version = 1` and a newline give the SHA-256 of `{"gates.toml":"<SHA-256 of those 12 bytes>"}`.

### The command set digest

`commands`, and a `trusted` entry's `granted`, are the SHA-256 of the canonical JSON of the trusted command set ([project-trust](../decisions/project-trust.md)): everything in `gates.toml` that decides what runs.
It is an object with five keys:

| Key | Value |
| :--- | :--- |
| `environment` | Every environment variable name a gate inherits: the built-in names and `environment.allow`, sorted by byte value, without duplicates. |
| `kind` | `"malefica.commands"`. |
| `test` | `test.template`. |
| `verify` | One object per `verify.command`, in file order, each with `name` and `run`. |
| `version` | `1`. |

Timeouts, the queue limit, and file classes run nothing, so they are left out, and changing them changes no digest.
Renaming, reordering, or changing a command, or the test template, or the names a gate inherits, does.
A Malefica release that changes the built-in names therefore asks for trust again, and says so in its notes.
The digest is not salted, because the commands are public in the committed `gates.toml`.

For example, this `gates.toml`:

```toml
version = 1

[[verify.command]]
name = "test"
run = "cargo test --locked"

[[verify.command]]
name = "lint"
run = "cargo clippy --locked -- -D warnings"

[test]
template = "cargo test --locked {name}"
```

gives this command set, with the built-in names `PATH`, `HOME`, `TMPDIR`, `TMP`, and `TEMP`:

```json
{"environment":["HOME","PATH","TEMP","TMP","TMPDIR"],"kind":"malefica.commands","test":"cargo test --locked {name}","verify":[{"name":"test","run":"cargo test --locked"},{"name":"lint","run":"cargo clippy --locked -- -D warnings"}],"version":1}
```

whose SHA-256, the `commands` digest, is `01fb6e01335391bf8068f8f5dcc355478dc632f6e4da2a93ce481f3afbdd0375`.

### The root commit

`root` is the commit reached by following first parents from `HEAD` back to a commit with no parents: `git rev-list --first-parent --max-parents=0 HEAD`.
A repository can have several roots when other histories were merged in.
The first-parent root stays the same as long as the main line of history does.

### Reading entries

Malefica reads an entry back strictly, so each entry has one meaning:

- The local record discloses every field, so a hidden field in the local record is refused.
- A list's positions run from 0 without gaps, and a list is never stored as one field holding an array.
- A field that the kind does not have is refused, and so is a version other than `1`.

## Hashes

A field's **digest** is the SHA-256 of the canonical JSON of the three-item array `[salt, name, value]`.
The salt stops anyone who sees only a digest from confirming a guess about the value.

An entry's **hash** is the SHA-256 of the canonical JSON of this object:

```text
{"digests": {<name>: <digest>, ...}, "prev": <prev>, "seq": <seq>}
```

`digests` holds the digest of every field, disclosed or hidden.
Canonical JSON sorts its keys, which gives [evidence-record](../decisions/evidence-record.md)'s order by field name.
For a hidden field, the verifier uses the digest the line gives.
For a disclosed field, it computes the digest from the salt, name, and value.
Hiding a field therefore leaves the entry's hash unchanged.

## Chains

A record verifies when its entries form one chain:

1. The first entry has `seq` 0 and `prev` `null`.
2. Each later entry's `seq` is one more than the one before it, and its `prev` is the hash of the one before it.
3. Each entry's `hash` equals the hash computed from its fields, `prev`, and `seq`.

Part of a record, such as an evidence slice, may start at any entry.
Its first entry has `prev` `null` only when its `seq` is 0, and rules 2 and 3 hold from there.

A chain cannot show that entries were cut from its end.
[evidence-record](../decisions/evidence-record.md) covers that with chain heads recorded outside the repository and in commit trailers.
Until heads are signed, the record is tamper-evident, not tamper-proof: someone with local access can rewrite every entry written after the last head that left the machine.

## Refusal codes

A reader refuses a record that breaks a rule above, and Malefica names the rule with one of these codes.
A listed code never changes.

| Code | The record is refused because |
| :--- | :--- |
| `LINE_MALFORMED` | A line is not UTF-8 JSON in an entry's shape ([Lines](#lines)). |
| `NUMBER_UNSAFE` | A value or `seq` holds a fraction, an exponent, or an integer outside -9007199254740991 to 9007199254740991 ([Canonical JSON](#canonical-json)). |
| `FIELD_NAME` | A field name breaks the naming rule ([Field names](#field-names)). |
| `SALT` | A salt is not 32 lowercase hexadecimal characters. |
| `DIGEST` | A digest, `hash`, or `prev` is not 64 lowercase hexadecimal characters. |
| `LINE_NOT_CANONICAL` | A line is an entry, but not its canonical JSON ([Lines](#lines)). |
| `CHAIN_SEQ` | An entry's `seq` is not 0 for the first entry, or one more than the one before ([Chains](#chains)). |
| `CHAIN_PREV` | An entry's `prev` is not `null` for the first entry, or the hash of the one before ([Chains](#chains)). |
| `CHAIN_HASH` | An entry's `hash` is not the one computed from it ([Hashes](#hashes)). |
| `FIELD_HIDDEN` | The local record hides a field ([Reading entries](#reading-entries)). |
| `LIST_BROKEN` | A list's positions do not run from 0 without gaps, or a list is one field holding an array ([Reading entries](#reading-entries)). |
| `ENTRY_VERSION` | An entry's `v` is missing or is not `1` ([Reading entries](#reading-entries)). |
| `ENTRY_SHAPE` | An entry's fields are not its kind's: one is missing, one the kind does not have is there, or a value is not in its shape ([Fields and kinds](#fields-and-kinds)). |
| `NOT_OPENED` | The first entry is not an `opened` entry ([Files](#files)). |

## Test vectors

[vectors/record-v1/manifest.json](vectors/record-v1/manifest.json) lists records beside it with the result a reader must give each, in the form Hedgewitch's vectors spec sets out.
A `valid` record reads back to exactly its bytes, and its `hashes` map each entry's `seq`, in decimal, to its `hash`.
A `refused` record breaks one rule, and its `reason` is that rule's code from [Refusal codes](#refusal-codes); where the change also breaks a rule later in the table, such as a fraction, whose entry's `hash` cannot match it either, the reason is the earlier rule's.
Malefica's tests read every vector, and a vector in a tagged release is never edited, renamed, or deleted.

## Files

| File | What it holds |
| :--- | :--- |
| `.malefica/runtime/evidence.jsonl` | The record of one worktree. Git ignores `.malefica/runtime/`. |
| `.malefica/runtime/evidence.lock` | The lock every append takes, so appends from any number of processes stay whole. It is never written. |
| `.malefica/runtime/evidence.partial` | Partial last lines that a crash left, each followed by a newline. |
| `<state dir>/heads/<chain>.json` | The chain head: `{"chain": <chain ID>, "hash": <hash>, "seq": <seq>}` in canonical JSON, then a newline. |

The user state directory is `~/Library/Application Support/malefica` on macOS.
Elsewhere it is `$XDG_STATE_HOME/malefica`, or `~/.local/state/malefica` when `XDG_STATE_HOME` is unset or not an absolute path.
Its directories are readable only by the user, and so are its files.

Each append, under the lock:

1. Moves a partial last line, if there is one, to `evidence.partial`, and cuts the record back to its last complete line.
   Only bytes that never formed an entry are cut.
2. Writes the `opened` entry first when the record is empty, so only an append ever writes one.
3. Checks that the record still holds the entry its stored head names, with that hash.
   If it does not, the record was cut short or rewritten, and the append refuses rather than overwrite the head that shows it.
4. Writes the new entry as one line and syncs the file.
5. Writes the new head.

A crash between steps 4 and 5 leaves the head one entry behind, which still matches the record.

## Heads and the trailer

A head is written as its chain ID, `seq`, and hash, separated by single spaces, with no leading zeros in `seq`: `<chain> <seq> <hash>`.
`malefica record anchor` prints the current head in this form, after checking the record against its stored head.
When the commit check passes and the base's rules ask for trailers, the `commit-msg` hook adds a head to the commit as a trailer.
When the base shares slices, it names the last entry of this record that the commit's staged slices hold, so the trailer always names a head the commit's own slices reach, even when another run was recorded after `pre-commit` cut them; otherwise it names the record's last entry.
A trailer already in the message is replaced, so amending a commit leaves one:

```text
Malefica-Record: <chain> <seq> <hash>
```

Only the trailer block, the message's last paragraph, holds trailers, as git reads them.

`malefica record verify` checks the record and then every head it finds: the head in the user state directory, each head given with `--head`, and each `Malefica-Record` trailer in commits reachable from `HEAD`.
It reports the first entry that fails, and for each head whether the record holds that entry with that hash, holds another hash there, ends before it, or breaks before it.
Each worktree, clone, and developer writes its own record, so a trailer that names another chain is counted and not checked.
A head given with `--head` is one a person asked about, so one that names another chain fails, and so does a trailer that is not a head.
It exits 0 when everything matches, 1 when it finds tampering, and 2 when it cannot check.

## Example

This entry has three fields, with the salts `11…11`, `22…22`, and `33…33`:

```text
{"fields":{"client":{"salt":"11111111111111111111111111111111","value":"example-client"},"kind":{"salt":"22222222222222222222222222222222","value":"opened"},"v":{"salt":"33333333333333333333333333333333","value":1}},"hash":"5fb98b68ea04683af05f92047e02e8110753fa20aaa257589942b35e803d4652","prev":null,"seq":0}
```

The field digests are the SHA-256 of these arrays:

| Field    | Digest input                                                     | Digest                                                             |
| :------- | :--------------------------------------------------------------- | :----------------------------------------------------------------- |
| `client` | `["11111111111111111111111111111111","client","example-client"]` | `49c8b3ccbb36a98703c529e7df9798e308bab18db36fa937321cc0e6848b3c64` |
| `kind`   | `["22222222222222222222222222222222","kind","opened"]`           | `024c14ebb4fff81f6bd92f56c98c718419087ef5269aa21fd3c910c2481a3cca` |
| `v`      | `["33333333333333333333333333333333","v",1]`                     | `12f9866cff4266bd03e0073ea167aef417436d751a3f6d5db58a5240af243c7e` |

The entry's hash is the SHA-256 of:

```text
{"digests":{"client":"49c8b3ccbb36a98703c529e7df9798e308bab18db36fa937321cc0e6848b3c64","kind":"024c14ebb4fff81f6bd92f56c98c718419087ef5269aa21fd3c910c2481a3cca","v":"12f9866cff4266bd03e0073ea167aef417436d751a3f6d5db58a5240af243c7e"},"prev":null,"seq":0}
```

which is `5fb98b68ea04683af05f92047e02e8110753fa20aaa257589942b35e803d4652`.

With `client` hidden, the same entry reads as follows, and has the same hash:

```text
{"fields":{"client":{"digest":"49c8b3ccbb36a98703c529e7df9798e308bab18db36fa937321cc0e6848b3c64"},"kind":{"salt":"22222222222222222222222222222222","value":"opened"},"v":{"salt":"33333333333333333333333333333333","value":1}},"hash":"5fb98b68ea04683af05f92047e02e8110753fa20aaa257589942b35e803d4652","prev":null,"seq":0}
```

Malefica's tests read this example from this page and check it, so the page and the code cannot drift apart.
