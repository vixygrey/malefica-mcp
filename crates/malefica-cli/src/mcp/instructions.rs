//! The server instructions a host may show the agent, as decided on #13. They are
//! plain, like everything a model reads (the identity decision), and every refusal
//! repeats what to do next, because a host may never show them (the
//! verification-and-provenance-layer decision).

/// The server instructions.
pub const INSTRUCTIONS: &str = "\
Malefica records what the project's tests did when Malefica ran them itself. A result you report is not evidence; a run Malefica observed is. Implement every change through TDD cycles, whatever planning or story workflow you follow:
1. Optionally record the task with `malefica_record_task`. Use its key for the cycles you open for it.
2. Write a failing test, then call `malefica_tdd_cycle` with step `red`, a key, the implementation files the cycle is for, and the test file, plus the test name if the project's test command uses one. Red passes only when the test runs and fails.
3. Change only the files the cycle names. Where your host runs Malefica's edit check, edits to other implementation files are refused.
4. When the test passes, call `malefica_tdd_cycle` with step `green` and the same test, then `refactor` after cleaning up.
5. Before committing, call `malefica_verify_gate`. A commit is refused unless a passing run observed exactly the content being committed. If files change while a run is in progress, run it again.

Malefica runs only commands a person has trusted with `malefica trust` in a terminal; no tool call can trust them. Settings come from the base branch, so a settings change applies only after it is merged and fetched. `malefica_status` shows trust, open cycles, the gate queue, and whether Malefica's git hooks run, and `malefica_read_record` shows recorded entries. Every refusal says what to do next.";
