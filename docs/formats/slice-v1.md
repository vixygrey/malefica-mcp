<!-- markdownlint-disable MD013 -->

# The evidence slice format

This page specifies evidence slices, so a reviewer, CI, or a tool without Malefica can read a slice and verify it exactly as Malefica does.
[evidence-slices](../decisions/evidence-slices.md) decides what slices are for, [slice-disclosure](../decisions/slice-disclosure.md) decides what they disclose, and [git-only](../decisions/git-only.md) adds the evidence commit and rejects paths under `.jj/`.
This page adds the details those decisions leave open, decided on [#106](https://github.com/vixygrey/malefica-mcp/issues/106).
A slice is part of the evidence record, so [the record format](record-v1.md) defines its entries, fields, digests, and hashes.

Slices are self-reported: the contributor's machine wrote them, and nothing signs them yet.
They are tamper-evident, not tamper-proof.

## Files

A slice is the file `.malefica/evidence/<chain>-<from>-<to>.jsonl`, committed with the code it describes.
`<chain>` is the record's chain ID, and `<from>` and `<to>` are the first and last `seq` it holds, in decimal with no leading zeros, `<from>` not after `<to>`.
Names are unique for each chain and range, so slices never conflict in a merge.

A slice holds every entry since the chain's previous slice in the tree it is committed in: `<from>` is one more than the highest `<to>` among that chain's slices there, or 0 when it has none, and `<to>` is the record's last entry.
Slices of one chain on different branches can overlap, which is deliberate: each branch's slices hold every entry since its own last slice ([evidence-slices](../decisions/evidence-slices.md)).
When `evidence.share` is `"none"` in [`rules.toml`](rules.md), no slices are written.

## Lines

Each line is canonical JSON followed by a newline, as in the record, so a slice has exactly one byte form.

The first line is the **header**:

| Key | Value |
| :--- | :--- |
| `chain` | The chain ID, as in the file name. |
| `config` | The settings digest of the base the writer read ([the settings digest](record-v1.md#the-settings-digest)), or `null` when that commit had no settings. |
| `from`, `to` | The range, as in the file name. |
| `root` | The repository's root commit, as the chain's `opened` entry names it, or `null`. |
| `v` | The slice format version, `1`. |

Every later line is one entry, in exactly the record's line format ([Lines](record-v1.md#lines)), one for each `seq` from `<from>` to `<to>` with no gaps.
A field is disclosed, `{"salt", "value"}`, or hidden, `{"digest"}`.
A **stub** is an entry with every field hidden: it keeps the chain unbroken and shows only that an entry was there, and the names of its fields.
The first entry has `prev` `null` only when its `seq` is 0, and the entries form a chain from there ([Chains](record-v1.md#chains)).

## What a slice discloses

A slice's **published paths** are every path in the tree of the commit it is committed in, and every path in the tree of the base commit its settings came from; with no base chosen, the parent commit's tree takes the base's place ([slice-disclosure](../decisions/slice-disclosure.md)).

An entry is disclosed when:

- it is a `tdd_step` or `verify_gate` entry whose tested content, at start or end, includes a published path, or whose `head` is the commit the slice is committed on top of or an ancestor of it, so its view of every unchanged file is published ([slice-disclosure](../decisions/slice-disclosure.md));
- it is a `refused` entry with a published path among its `paths`;
- it is a `task` entry with the key of a disclosed `tdd_step` entry, or a `bug` entry whose `red` is a disclosed `tdd_step` entry;
- it is an `opened`, `trusted`, or `detected` entry, which is always disclosed ([project-trust](../decisions/project-trust.md)).

Every other entry is a stub.

Within a disclosed entry, each value that names a path is disclosed only when that path is a published path, and is otherwise hidden: each tested content item, each item of `changed`, `markers`, and `paths`, `selector`, `test_file`, and each item of `files`, which must be exactly a published path, since a pattern can name a file that was never published.
`date` is hidden when `evidence.time` is `"none"`, and `time` unless it is `"full"`; a refusal's `reason` is hidden when `evidence.refusals` is `"check-only"`.
Every other field is disclosed.

## Limits and strict reading

Slices from a pull request are hostile input, so a reader refuses any slice that breaks one of these rules, and uses none of it:

- The file is at most 32 MiB, holds at most 10,000 entries, and ends with a newline; each line, its newline included, is at most 8 MiB.
  A writer whose range would break a limit splits it into consecutive slices, and refuses an entry longer than a line may be.
- The file name is a slice's name, and the header is canonical, version 1, and names the same chain and range.
- Every entry line is canonical, holds the next `seq`, and the entries form a chain.
- Each entry is a stub, or discloses its `v`, which is `1`, and its `kind`, which is a known kind.
  A disclosed entry has exactly its kind's fields ([Fields and kinds](record-v1.md#fields-and-kinds)), with list items numbered without gaps, and every disclosed value in its shape.
- Every disclosed path is repository-relative and normalized: not empty, not starting with `/`, with no empty, `.`, or `..` segment, no control character, and no segment that is `.git` or `.jj` in any case.
- Nothing in a slice is ever run.

## Refusal codes

A reader refuses a slice that breaks a rule above, and Malefica names the rule with one of these codes; an entry line that breaks the record's line rules gives the record format's code ([Refusal codes](record-v1.md#refusal-codes)).
A listed code never changes.

| Code | The slice is refused because |
| :--- | :--- |
| `NAME` | The file name is not a slice's name ([Files](#files)). |
| `FILE_TOO_LARGE` | The file is over 32 MiB. |
| `NO_NEWLINE` | The file does not end with a newline. |
| `TOO_MANY_ENTRIES` | The file name's range holds more than 10,000 entries. |
| `HEADER_MALFORMED` | The first line is not UTF-8 JSON in a header's shape ([Lines](#lines)). |
| `HEADER_VERSION` | The header's `v` is not `1`. |
| `HEADER_NOT_CANONICAL` | The header is not its canonical JSON. |
| `HEADER_MISMATCH` | The header names another chain or range than the file name. |
| `LINE_TOO_LONG` | A line, with its newline, is over 8 MiB. |
| `ENTRY_COUNT` | The file holds more or fewer entry lines than its range. |
| `LINE_MALFORMED` | An entry line breaks the record's rule for `LINE_MALFORMED`. |
| `NUMBER_UNSAFE` | An entry line breaks the record's rule for `NUMBER_UNSAFE`. |
| `FIELD_NAME` | An entry line breaks the record's rule for `FIELD_NAME`. |
| `SALT` | An entry line breaks the record's rule for `SALT`. |
| `DIGEST` | An entry line breaks the record's rule for `DIGEST`. |
| `LINE_NOT_CANONICAL` | An entry line breaks the record's rule for `LINE_NOT_CANONICAL`. |
| `ENTRY_SEQ` | An entry line holds another `seq` than the one that comes next. |
| `ENTRY_KIND` | An entry that is not a stub hides its `kind` or `v`, or its kind is not a known kind. |
| `ENTRY_VERSION` | A disclosed `v` is not `1`. |
| `ENTRY_FIELDS` | A disclosed entry lacks a field its kind has, or has one its kind does not have. |
| `LIST_BROKEN` | A list's items are numbered with gaps, or a field is written as a list when its kind's is not, or the other way round. |
| `VALUE_SHAPE` | A disclosed value is not in its field's shape. |
| `PATH` | A disclosed path is empty, starts with `/`, or has an empty, `.`, or `..` segment, a control character, or a segment that is `.git` or `.jj` in any case. |
| `CHAIN_PREV` | The first entry's `prev` is `null` when its `seq` is not 0, or the other way round, or a later entry's `prev` is not the hash of the one before ([Chains](record-v1.md#chains)). |
| `CHAIN_HASH` | An entry's `hash` is not the one computed from it. |

## Test vectors

[vectors/slice-v1/manifest.json](vectors/slice-v1/manifest.json) lists slices below it with the result a reader must give each, in the form Hedgewitch's vectors spec sets out.
Each slice is in a directory of its own and read under its file's name, since the name is part of what a slice says.
A `valid` slice reads back to exactly its bytes, and its `hashes` map each entry's `seq`, in decimal, to its `hash`.
A `refused` slice breaks one rule, and its `reason` is that rule's code from [Refusal codes](#refusal-codes); where the change also breaks a rule later in the table, such as a changed `prev`, which no longer matches the entry's `hash` either, the reason is the earlier rule's.
No vector holds a file over 32 MiB or a line over 8 MiB, which are too large to keep in the repository, and `over-10000-entries` shows the entry limit with a slice whose name gives 10,001 entries, which a reader refuses before it reads a line.
Malefica's tests read every vector, and a vector in a tagged release is never edited, renamed, or deleted.

## Merging

Slices of one chain are merged by `seq`:

- Copies of one entry must have the same `seq`, `prev`, `hash`, and field names, and every disclosed value must match the other copy's digest.
- A field that one copy discloses and another hides is disclosed in the merge.
- Gaps are allowed, because entries from other branches need not be present, and every two neighbouring entries must chain.
- Slices of one chain must name the same root commit.

## Example

This slice, named `11111111111111111111111111111111-0-2.jsonl`, holds a record's first three entries: the `opened` entry, a refusal of an edit to `notes/todo.md`, and a verify gate run that saw `notes/todo.md` and `src/lib.rs` change.
Its commit publishes `src/lib.rs` and not `notes/todo.md`, so the refusal is a stub, and the run hides its `notes/todo.md` item, `tested_start.0`, while it discloses `src/lib.rs`, `tested_start.1`.
The settings are the defaults, so every `time` is hidden and every `date` disclosed.
The salts are fixed to keep the example short to check; real salts are random.

```text
{"chain":"11111111111111111111111111111111","config":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc","from":0,"root":"2222222222222222222222222222222222222222","to":2,"v":1}
{"fields":{"base":{"salt":"01010101010101010101010101010101","value":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},"chain":{"salt":"02020202020202020202020202020202","value":"11111111111111111111111111111111"},"client":{"salt":"03030303030303030303030303030303","value":"example-client"},"commands":{"salt":"04040404040404040404040404040404","value":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"},"config":{"salt":"05050505050505050505050505050505","value":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"},"date":{"salt":"06060606060606060606060606060606","value":"2027-01-15"},"kind":{"salt":"07070707070707070707070707070707","value":"opened"},"root":{"salt":"08080808080808080808080808080808","value":"2222222222222222222222222222222222222222"},"runtime":{"salt":"09090909090909090909090909090909","value":"0.1.0"},"session":{"salt":"0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a","value":"55555555555555555555555555555555"},"time":{"digest":"f5a655ef787a51a172015c9fae9dd40ccd625fb10376cce1a85f8dac975a1d52"},"v":{"salt":"0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c","value":1}},"hash":"bdbff952cabc68529e458c337a996796450b82ba17ccfa33b2e0dbc4c7f25aae","prev":null,"seq":0}
{"fields":{"base":{"digest":"aae8fc22736ba063eb5241e31d84ab520c2108d888f6bba054b16e66235acc3d"},"check":{"digest":"a0ede78fadcb434475c4053aff6243819a79dee4dd7a794eaaaeec0d72be29f0"},"client":{"digest":"99b2a080b49361a40c90bf8a07e0b1691f73a01e77d3a73e6646dd090fc9e17f"},"commands":{"digest":"cc636a8b5e67c2f1620e21cba9e6228110191d91ee52d8c361ecf66b95d1dc3a"},"config":{"digest":"78ab5b110536bde6ada3c1e081813afa3c90d350f6389e0e43fe8bf0380b7d7b"},"date":{"digest":"4bf017877ac2c62a4af03aa547ccac828838460b316f6efffa655f16bab2b423"},"kind":{"digest":"46e2140eb10a161a0e5d2b0980c6e66949ceb32f498b56bb5e3f28c57ce17cdc"},"paths.0":{"digest":"efb6e36e5f76c44bb5ceea204423af62409f0bfc187fa202cfbae7a43fcf9a4d"},"reason":{"digest":"585a7495db61e5513c824bcc6808c86881bda8044ab8fffe2cabe7b58b94df0e"},"session":{"digest":"58a8800154bb302cc092f9b9b5a1cddf823579c03d49ab357fc20a4a98b1cac8"},"time":{"digest":"4a6a81952c3a6d9d66fa32b5e90327cd90bf3112599db1151cf0c5068f1eae2d"},"v":{"digest":"bc5d2c327e93da736d8bc67a7a6b88b2cc631f33ac5e9c6e27ebdc22875afa18"}},"hash":"cfe850a1a5ad1cbf922caf397ed74578859599d5d93fca8f1bbd8434e3ed71a3","prev":"bdbff952cabc68529e458c337a996796450b82ba17ccfa33b2e0dbc4c7f25aae","seq":1}
{"fields":{"base":{"salt":"19191919191919191919191919191919","value":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"},"client":{"salt":"1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a","value":"example-client"},"commands":{"salt":"1b1b1b1b1b1b1b1b1b1b1b1b1b1b1b1b","value":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"},"config":{"salt":"1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c","value":"cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"},"date":{"salt":"1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d","value":"2027-01-15"},"head":{"salt":"1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e","value":"3333333333333333333333333333333333333333"},"kind":{"salt":"1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f","value":"verify_gate"},"receipts.0":{"salt":"20202020202020202020202020202020","value":{"command":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee","duration_ms":840,"exit_code":0,"expectation":"zero","name":"test","status":"pass","waited_ms":0}},"session":{"salt":"21212121212121212121212121212121","value":"55555555555555555555555555555555"},"tested_start.0":{"digest":"febe5d970df3fcb617060f74d97e71ef9318ac15f8f9b8b47fe18544a46fadef"},"tested_start.1":{"salt":"23232323232323232323232323232323","value":{"blob":"5555555555555555555555555555555555555555","path":"src/lib.rs"}},"time":{"digest":"633d0331d42141e74f51e7f1d6ebaa5a55e6cac20a2bd820b05308cae1a0beee"},"v":{"salt":"25252525252525252525252525252525","value":1}},"hash":"0834dcc163d164de8c7d1c6165e2ec44d12c302c0e5b9206090601adf77c1878","prev":"cfe850a1a5ad1cbf922caf397ed74578859599d5d93fca8f1bbd8434e3ed71a3","seq":2}
```

Malefica's tests read this example from this page, parse it, and check what it discloses, so the page and the code cannot drift apart.
