---
status: accepted
area: configuration
scope: repo
---

# Settings schemas

Malefica publishes a JSON Schema for `gates.toml` and for `rules.toml` that accepts every file Malefica accepts, and its own reader checks what a schema can't express, over validating settings with the schema.
Editors and CI can check a file without Malefica, and no schema refuses settings Malefica takes.
The cost is two descriptions of each file to keep in step.

## Decision

- `docs/gates.schema.json` and `docs/rules.schema.json` publish each file's shape.
- A schema never rejects a file Malefica accepts.
- A schema rejects the structural mistakes it can express: an unknown table or key, a value of the wrong type or outside its set, and a missing or other `version`.
- Malefica reads each file with its own reader, never the schema, and checks every rule a schema can't express, such as `version = 1.0`, which JSON can't tell from `1`; the format pages name each ([formats/gates.md](../formats/gates.md), [formats/rules.md](../formats/rules.md)).
- Property tests compare each schema with Malefica's reader.

## Options considered

- **Schemas no stricter than Malefica (chosen):** an editor never flags settings Malefica takes.
- **Validating with the schema in Malefica:** JSON Schema can't express every rule, so Malefica needs its own reader anyway.
- **No published schema:** nothing checks a file before Malefica reads it.

## Consequences

- A change to either file's format changes its schema in the same pull request, or the property tests fail.

## History

- 2027-01-02: first recorded (#270).
