<!-- markdownlint-disable MD013 -->

# The `rules.toml` format

This page specifies `.malefica/config/rules.toml`, so editors, CI, and tools without Malefica can check the file and read it exactly as Malefica does.
[rules-configuration](../decisions/rules-configuration.md) decides what the file holds and how it is read, [settings-signing](../decisions/settings-signing.md) decides who may sign settings, and [settings-from-the-base](../decisions/settings-from-the-base.md) decides where it is read from.
This page adds the details those decisions leave open, decided on [#105](https://github.com/vixygrey/malefica-mcp/issues/105), and does not change them.

[rules.schema.json](../rules.schema.json) publishes the file as a JSON Schema, for editors and CI ([settings-schemas](../decisions/settings-schemas.md)).
The schema checks the file's shape; Malefica also checks the rules the schema cannot express, noted below, and property tests check that the schema never rejects a file Malefica accepts.

## Where the file is read from

Malefica reads `rules.toml` from the same commit as `gates.toml`, never from the working tree, and nothing overrides it ([settings-from-the-base](../decisions/settings-from-the-base.md)).
Locally, that commit is the base; a repository whose developer chose no base reads it from `HEAD` ([settings-from-the-base](../decisions/settings-from-the-base.md)).
A change to it on `HEAD` is pending, like any change to `.malefica/config/`, and takes effect only after it is merged and fetched.
The [`gates.toml` format](gates.md#where-the-file-is-read-from) describes pending settings in full.

Without a `rules.toml`, every setting takes its default.
The defaults are the most private choices that still answer a reviewer's question ([rules-configuration](../decisions/rules-configuration.md)).

## The file

```toml
version = 1

[evidence]
share = "commit"
time = "date"
refusals = "reasons"
commit_trailer = true

[settings]
signed_by = ".malefica/config/keys/allowed_signers"

[commits]
require_reference = false
reference_pattern = "#[0-9]+|[A-Z][A-Z0-9]+-[0-9]+"
```

| Key | Required | Value | Default |
| :--- | :--- | :--- | :--- |
| `version` | Yes | The integer `1` | |
| `evidence.share` | No | `"commit"`: each commit carries a slice of the record. `"none"`: no slices, only the trailer and the CI result. | `"commit"` |
| `evidence.time` | No | `"date"`, `"full"` (the date and the time of day), or `"none"`, for each disclosed entry in a slice | `"date"` |
| `evidence.refusals` | No | `"reasons"`: a slice shows a refusal's check and reason code. `"check-only"`: the check only. | `"reasons"` |
| `evidence.commit_trailer` | No | `true` or `false`: whether commits carry a `Malefica-Record` trailer, and the pull request check asks for trailers | `true` |
| `settings.signed_by` | No | The allowed-signers file settings commits must be signed against, as below | None: settings commits need no signature |
| `commits.require_reference` | No | `true` or `false`: whether every commit message must name an issue or ticket | `false` |
| `commits.reference_pattern` | No | A regular expression for an issue or ticket reference, as below | `"#[0-9]+\|[A-Z][A-Z0-9]+-[0-9]+"` |

Every table and every key but `version` may be left out, and each key left out takes its default.
A file holding only `version = 1` is the same as no file.
`version` is the integer `1`, and Malefica refuses the float `1.0`; JSON has one kind of number, so the schema cannot tell them apart.

- **The allowed-signers file** is named by its path from the repository root, and must be under `.malefica/config/`, because every allowed-signers file is a setting read from the base ([settings-from-the-base](../decisions/settings-from-the-base.md)).
  A file anywhere else could change without counting as a settings change.
  The path has no empty, `.`, or `..` segment, no backslash, and no control character, and it is not `gates.toml` or `rules.toml`.
  The file must exist at the same commit as the rest of the settings, as a regular file within the settings limits.
  Malefica does not read the file itself: the check of settings commits ([settings-signing](../decisions/settings-signing.md)) passes it to git as `gpg.ssh.allowedSignersFile`, so git's reading is the only one.
- **Where signatures are checked.** The pull request check judges every settings commit in the pull request against the base's file.
  Locally, whenever the base moves forward, every commit between the last accepted base and the new one that changes `.malefica/config/` is judged against the file its parent's settings name, when they set `signed_by`, so a commit cannot add the key that signs it ([settings-signing](../decisions/settings-signing.md)).
  A merge changes the settings only where it differs from every parent, so merging a signed change needs no signature of its own.
  A base that fails is refused, and nothing runs or is judged until a person confirms it with `malefica trust --base`.
  The schema cannot check the segments or that the file exists.
- **The reference pattern** uses the syntax of Rust's [`regex`](https://docs.rs/regex) crate, which runs in time linear in the message's length.
  It is case-sensitive as written; start it with `(?i)` to ignore case.
  It is 1 to 256 characters with no control character, and must compile within Malefica's size limit.
  A pattern that can match zero characters, such as `.*`, `(#[0-9]+)?`, or `\b`, is refused, because it fits every message and would make a required reference require nothing.
  A pattern that can never match anything is refused too, because it would refuse every commit.
  The default matches a GitHub issue, such as `#12`, or a ticket, such as `PROJ-12`.
  A pattern may be set while `require_reference` is `false`.
  The `commit-msg` hook matches it anywhere in the message as git will keep it, after `git stripspace --strip-comments`, so a reference in a comment line does not count ([#12](https://github.com/vixygrey/malefica-mcp/issues/12)).
  A commit that changes only `.malefica/evidence/`, such as one `malefica evidence commit` makes, needs no reference.
  The schema cannot check that the pattern compiles or what it can match.

## Problems

Malefica reads the whole file before using any of it.
Unknown tables and keys, values of the wrong type, and values that break a rule above are each reported with the key and what to write instead, all at once, and none of the file is applied.
A file whose `version` is not `1`, or that has no `version`, is reported for that alone, because the rest may follow another version's rules.
An empty `rules.toml` is therefore refused, not read as every default.
When `rules.toml` cannot be used, nothing runs and nothing is judged, as when `gates.toml` cannot be used ([settings-from-the-base](../decisions/settings-from-the-base.md)).

The signing settings of [pull-request-check](../decisions/pull-request-check.md), `signing.mode` and `signing.key`, are not part of version 1 yet; [#44](https://github.com/vixygrey/malefica-mcp/issues/44) adds them.
