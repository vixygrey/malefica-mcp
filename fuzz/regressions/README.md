<!-- markdownlint-disable MD013 -->

# Fuzz regressions

Each directory here holds the inputs that once made a fuzz target fail, one file each, named after what they broke.
When `cargo xtask fuzz` finds a failure, it says where libFuzzer saved the input: copy that file here under the target's name, fix the code, and commit both.
`crates/malefica/tests/fuzz_inputs.rs` replays every file here, and every seed in `fuzz/seeds/`, with the stable compiler on every `cargo test`, so a fixed failure stays fixed.
