---
status: accepted
date: 2026-12-15
area: evidence
scope: repo
---

# Red records

A red TDD step records the test it selected, with the test name as a digest, and the skip-marker count of each file it scanned, over keeping them in a cache file.
Green and refactor are checked against red from the record alone.
The cost is that the agent repeats the test name at green and refactor.

## Decision

- On red, `selector` is `file`, the test file path; `name`, the SHA-256 of the test name, or `null`; `blob`, the test file's blob ID; and `bytes`, its size.
- On red, `markers` lists `{"path", "count"}` for each file scanned for skip markers, sorted by path, each item its own field ([formats/record.md](../formats/record.md#fields-and-kinds)).
- On green and refactor, `selector` is `null` and `markers` is empty.
- Green and refactor read both from the red entry that opened the key's current cycle, and refuse a test file or name digest that differs from red's.

## Options considered

- **A digest in the record (chosen):** the record holds nothing the agent wrote except paths.
- **The test name itself:** the record would hold text from the agent's tool call ([evidence-record](evidence-record.md)).
- **A cache file under `.malefica/runtime/`:** it could not be rebuilt from the record, and an agent could edit it to forget a skipped test.

## Consequences

- A test name is short and often guessable, so its digest does not hide it from someone holding the local record.
- Red entries grow by one field per scanned file.

## History

- 2026-12-15: decided as ADR-0016; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0016-red-records-selector-and-markers.md).
- 2026-12-19: moved from ADR-0016 to this topic file (#152).
