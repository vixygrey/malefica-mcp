<!-- markdownlint-disable MD013 -->

# MCP 2026-07-28 schema

`schema.json` is the official JSON Schema of the Model Context Protocol, revision 2026-07-28, unchanged.
`tests/mcp_conformance.rs` checks every message `malefica mcp` sends against it, as the official conformance suite's `wire-schema-valid` check does (decided on #13).

- Source: [`schema/2026-07-28/schema.json`](https://github.com/modelcontextprotocol/modelcontextprotocol/blob/2bbace557bbf2cb5d03d6f9b48905415cd7607b0/schema/2026-07-28/schema.json) in `modelcontextprotocol/modelcontextprotocol`.
- Commit: `2bbace557bbf2cb5d03d6f9b48905415cd7607b0`, the last change to the file as of 2026-12-16.
- SHA-256: `2e3a8972df2154523045cd33e388f8856b3505cbcd7d38d048f3cd3cf6c5d937`, which the tests check.
- License: Apache-2.0 or MIT, as `LICENSE`, copied from the same commit, explains.

The schema is used only by the tests and is not part of the `malefica` executable.
A dated revision still receives corrections, so to take one, replace `schema.json` with the file at a newer commit, and update the commit here and the SHA-256 here and in the tests.
