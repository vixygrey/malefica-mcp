---
status: partly-built
decisions: [red-records]
specs: []
---

# Red records

<!-- markdownlint-disable MD013 -->

A red TDD step records the test it selected and the skip markers it counted, so green and refactor are checked from the record alone ([red-records](../decisions/red-records.md)).
[formats/record.md](../formats/record.md#fields-and-kinds) specifies `selector` and `markers`.

- `selector.blob` is the test file's blob ID when red ran, as `git hash-object` gives it, and `selector.bytes` is its size.
  They are recorded because the tested content holds blob IDs only, and git never stores an untracked test file, so neither the size nor the skip-marker counts could be derived later.
- `selector.name` is the SHA-256 of the test name in UTF-8, or `null` when red was given no name.
- Green and refactor must be given the same test file as red, and the same test name when red had one.
  The refusal for a mismatch says to pass the name red was given.
- Green and refactor read red's `selector` and `markers` from the latest red entry that opened the grouping key's current cycle.
  The tamper checks compare against them: whether red's test file changed or shrank, and whether a skip marker, such as `#[ignore]` or `.skip`, was added since red.
- Every field's digest is salted, so a slice that hides `selector` or a `markers` item reveals nothing about it.
  The name's digest does not hide a guessable name from someone who holds the local record, which is the developer's own.
