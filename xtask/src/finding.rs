//! A problem a check found in the repository.

use std::fmt;

/// Which check produced a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Coverage,
    Fuzz,
    Hedgewitch,
    Ignored,
    Links,
    Markdown,
    Toolchain,
    Tools,
    Workflows,
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Check::Coverage => "coverage",
            Check::Fuzz => "fuzz",
            Check::Hedgewitch => "hedgewitch",
            Check::Ignored => "ignored",
            Check::Links => "links",
            Check::Markdown => "markdown",
            Check::Toolchain => "toolchain",
            Check::Tools => "tools",
            Check::Workflows => "workflows",
        })
    }
}

/// One problem: where it is, what is wrong, and how to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub check: Check,
    pub location: String,
    pub problem: String,
    pub fix: String,
}

impl Finding {
    pub fn new(
        check: Check,
        location: impl Into<String>,
        problem: impl Into<String>,
        fix: impl Into<String>,
    ) -> Self {
        Self {
            check,
            location: location.into(),
            problem: problem.into(),
            fix: fix.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[{}] {}: {}\n  next: {}",
            self.check, self.location, self.problem, self.fix
        )
    }
}
