---
status: accepted
area: evidence
scope: repo
---

# Red records

A red TDD step records the test it selected, with the test name as a digest, and the skip-marker count of each file it scanned, over keeping them in a cache file.
Green and refactor are checked against red from the record alone.
The cost is that the agent repeats the test name at green and refactor.

## Decision

- Red records the test it selected and each scanned file's skip-marker count; green and refactor record neither ([record-entries](../specs/record-entries.md)).
- Green and refactor read red's selector and markers from its latest entry for the cycle's grouping key, and refuse a test file path or name digest that differs from red's.
- At green and refactor, tamper checks compare the test file with red's `blob` and `bytes`, and markers with red's counts.

## Options considered

- **A digest in the record (chosen):** the record holds nothing the agent wrote except paths.
- **The test name itself:** the record would hold text from the agent's tool call ([evidence-record](evidence-record.md)).
- **A cache file under `.malefica/runtime/`:** it could not be rebuilt from the record, and an agent could edit it to forget a skipped test.

## Consequences

- Red takes the blob ID and size since nothing gives them later: the tested content ([formats/record-v1.md](../formats/record-v1.md#fields-and-kinds)) holds blob IDs only, and git never stores an untracked test file.
- A guessable test name's digest doesn't hide it from the developer's own local record; a slice hiding the field reveals nothing, since a hidden field's digest is salted.
- Red entries grow by a field per scanned file.

## History

- 2026-12-15: first recorded, from [ADR-0016](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0016-red-records-selector-and-markers.md) (#10).
- 2026-12-19: moved from ADR-0016 to this topic file (#152).
- 2026-12-26: the field layout moves to [record-entries](../specs/record-entries.md), and the design's reasons join this record, because the design file is folded in (#220); [the old text](https://github.com/vixygrey/malefica-mcp/blob/0642a7ae4a88b0dca4217856ede2bb3f84fc9205/docs/decisions/red-records.md).
