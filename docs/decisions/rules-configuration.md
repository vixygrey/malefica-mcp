---
status: accepted
area: configuration
scope: repo
long: it decides how the file is read and what each of its three tables does
---

# Rules configuration

Malefica reads `.malefica/config/rules.toml` whole, refusing a file with any problem over applying the parts that read, and gives each setting left out the most private default that still answers a reviewer.
A half-read file could share more, or check less, than its author meant.
The cost is that one bad value stops every gate until a fixed file merges.

## Decision

- The file holds `version` and three tables: `evidence`, what slices disclose and the commit trailer; `settings`, whose `signed_by` is [settings-signing](settings-signing.md)'s; and `commits`, the issue reference check.
  [formats/rules.md](../formats/rules.md) gives every value and default.
- It is read from the base, like `gates.toml` ([settings-from-the-base](settings-from-the-base.md)); with no file, or only `version = 1`, every setting takes its default.
- A missing or other `version` is reported alone, so an empty file is refused; otherwise every problem is reported at once, with its key and what to write instead, and none of the file applies.
- While the file can't be used, no gate runs and nothing is judged, as with `gates.toml` ([gates-configuration](gates-configuration.md)).
- `evidence.share = "none"` writes no slices, and commits keep the trailer unless `evidence.commit_trailer` is `false`.
- `evidence.time` shows each disclosed entry's date, the default, its date and time of day, or neither; `evidence.refusals = "check-only"` hides a refusal's reason.
- `commits.require_reference`, off by default, makes the `commit-msg` hook refuse a message with no match for `commits.reference_pattern` after `git stripspace --strip-comments`, except in a commit that changes only `.malefica/evidence/`.
- The pattern uses Rust's `regex` syntax, which runs in time linear in the message, and one that can match zero characters, or nothing at all, is refused.

## Options considered

- **Whole-file reading with private defaults (chosen):** what applies is exactly what a reviewer read.
- **Applying the parts that read:** a misspelt key silently falls back to a default that may share more.

## Consequences

- What the pull request check reports when nothing is shared is open (#161).
- A team whose change control ties commits to tickets turns the reference check on, while provenance still rests on the record ([verification-and-provenance-layer](verification-and-provenance-layer.md)).

## History

- 2027-01-02: first recorded (#270).
