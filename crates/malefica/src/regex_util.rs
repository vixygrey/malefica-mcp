//! Regular expressions built from fixed patterns.
//!
//! Several modules build regular expressions from string literals fixed at build
//! time. Such a pattern cannot fail to compile at run time, so its failure branch
//! is unreachable. This module keeps the one unavoidable panic behind a single
//! documented function, so no other module needs a panic path for a fixed pattern.

use regex::Regex;

/// Compiles a regular expression from a pattern fixed at build time.
///
/// # Panics
///
/// Panics when `pattern` is not a valid regular expression. This is a documented
/// invariant, which `AGENTS.md` allows in place of `expect`: the pattern is a
/// `&'static str` literal, so an invalid one is a programming error that the first
/// test run catches, never a run-time input.
pub fn compile_static(pattern: &'static str) -> Regex {
    Regex::new(pattern)
        .unwrap_or_else(|error| panic!("invalid build-constant regex `{pattern}`: {error}"))
}

#[cfg(test)]
mod tests {
    use super::compile_static;

    #[test]
    fn compiles_a_valid_pattern() {
        let re = compile_static(r"^e[0-9]+$");
        assert!(re.is_match("e12"));
        assert!(!re.is_match("x12"));
    }

    #[test]
    #[should_panic(expected = "invalid build-constant regex")]
    fn panics_on_an_invalid_pattern() {
        // An unbalanced group is a programming error, so a panic is correct.
        compile_static(r"(unbalanced");
    }
}
