//! `.malefica/config/rules.toml`: what evidence slices disclose, whether commits carry
//! the record's head, who may sign settings commits, and the opt-in issue reference
//! check (the evidence-slices decision, decided on #105).
//!
//! Like `gates.toml`, the file is read only from the base's committed tree (the
//! settings-from-the-base decision), every problem is reported at once, and none of a
//! file with problems is applied. `docs/formats/rules.md` specifies it, and
//! `docs/rules.schema.json` publishes it for editors and CI.
//!
//! A missing `rules.toml` means every default, which the evidence-slices decision chose
//! as the most private settings that still answer a reviewer's question.

use std::fmt;

use regex::{Regex, RegexBuilder};
use thiserror::Error;
use toml::{Table, Value};

use crate::committed_config::CONFIG_DIR;
use crate::gates_config::{GATES_FILE, Problem, line_and_column};
use crate::regex_util::compile_static;

/// The file's name in `.malefica/config/`.
pub const RULES_FILE: &str = "rules.toml";

/// The only version of the file this Malefica reads.
const VERSION: i64 = 1;

/// The longest `commits.reference_pattern`, in characters.
pub const MAX_PATTERN_CHARS: usize = 256;

/// The most memory a compiled `commits.reference_pattern` may use, in bytes.
const PATTERN_SIZE_LIMIT: usize = 1 << 20;

/// `commits.reference_pattern` when the file leaves it out: a GitHub issue such as
/// `#12`, or a ticket such as `PROJ-12` (the evidence-slices decision).
pub const DEFAULT_REFERENCE_PATTERN: &str = "#[0-9]+|[A-Z][A-Z0-9]+-[0-9]+";

/// Whether commits carry slices of the record (`evidence.share`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    /// Each commit carries a slice.
    Commit,
    /// No slices: the trailer and the CI result only.
    None,
}

/// How much of each disclosed entry's time a slice shows (`evidence.time`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Time {
    /// The date only.
    Date,
    /// The date and the time of day.
    Full,
    /// Neither.
    None,
}

/// What a slice shows of a refusal (`evidence.refusals`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusals {
    /// The check and the reason code.
    Reasons,
    /// The check only.
    CheckOnly,
}

/// The `[evidence]` settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Evidence {
    pub share: Share,
    pub time: Time,
    pub refusals: Refusals,
    /// Whether the `commit-msg` hook adds a `Malefica-Record` trailer, and the pull
    /// request check asks for trailers (the evidence-record decision, the git-only
    /// decision).
    pub commit_trailer: bool,
}

impl Default for Evidence {
    fn default() -> Self {
        Self {
            share: Share::Commit,
            time: Time::Date,
            refusals: Refusals::Reasons,
            commit_trailer: true,
        }
    }
}

/// The `[commits]` settings: the opt-in issue reference check, which #12 applies.
#[derive(Debug, Clone)]
pub struct Commits {
    require_reference: bool,
    reference_pattern: Regex,
}

impl Commits {
    /// Whether every commit message must name an issue or ticket.
    pub fn require_reference(&self) -> bool {
        self.require_reference
    }

    /// What a reference looks like. It never matches the empty string.
    pub fn reference_pattern(&self) -> &Regex {
        &self.reference_pattern
    }
}

impl Default for Commits {
    fn default() -> Self {
        Self {
            require_reference: false,
            reference_pattern: compile_static(DEFAULT_REFERENCE_PATTERN),
        }
    }
}

impl PartialEq for Commits {
    fn eq(&self, other: &Self) -> bool {
        self.require_reference == other.require_reference
            && self.reference_pattern.as_str() == other.reference_pattern.as_str()
    }
}

impl Eq for Commits {}

/// A checked `rules.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RulesConfig {
    evidence: Evidence,
    signed_by: Option<String>,
    commits: Commits,
}

impl RulesConfig {
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// The repository-relative path of the allowed-signers file every settings commit
    /// must be signed against, or `None` when settings commits need no signature (the
    /// settings-from-the-base decision). It is always under `.malefica/config/`, and
    /// the file was present at the commit the settings came from.
    pub fn signed_by(&self) -> Option<&str> {
        self.signed_by.as_deref()
    }

    pub fn commits(&self) -> &Commits {
        &self.commits
    }
}

/// A `rules.toml` Malefica will not use.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RulesError {
    #[error("rules.toml is not UTF-8 text; save it as UTF-8")]
    NotUtf8,
    #[error(
        "rules.toml is not valid TOML at line {line}, column {column}: {message}; fix the syntax"
    )]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("rules.toml has {} problem(s), so Malefica applies none of it: {}", problems.len(), list(problems))]
    Invalid { problems: Vec<Problem> },
}

fn list(problems: &[Problem]) -> String {
    problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Reads `rules.toml` from its bytes. `is_config_file` says whether a path below
/// `.malefica/config/`, such as `keys/allowed_signers`, is a file at the same commit.
///
/// # Errors
///
/// Returns [`RulesError`] when the bytes are not UTF-8, not TOML, or not valid
/// version 1 settings. Every problem is listed, and none of the settings is used.
pub fn parse(
    bytes: &[u8],
    is_config_file: impl Fn(&str) -> bool,
) -> Result<RulesConfig, RulesError> {
    let text = std::str::from_utf8(bytes).map_err(|_| RulesError::NotUtf8)?;
    let table: Table = text.parse().map_err(|error: toml::de::Error| {
        let (line, column) = error
            .span()
            .map_or((1, 1), |span| line_and_column(text, span.start));
        RulesError::Syntax {
            line,
            column,
            message: error.message().trim_end_matches('\n').to_string(),
        }
    })?;
    let mut walk = Walk {
        problems: Vec::new(),
        is_config_file: &is_config_file,
    };
    let config = walk.root(&table);
    match config {
        Some(config) if walk.problems.is_empty() => Ok(config),
        _ => Err(RulesError::Invalid {
            problems: walk.problems,
        }),
    }
}

struct Walk<'a> {
    problems: Vec<Problem>,
    is_config_file: &'a dyn Fn(&str) -> bool,
}

impl Walk<'_> {
    fn problem(&mut self, key: &str, reason: impl fmt::Display) {
        self.problems.push(Problem {
            key: key.to_string(),
            entry: None,
            message: format!("`{key}` {reason}"),
        });
    }

    /// Reports every key of `table` not in `known`.
    fn known_keys(&mut self, table: &Table, prefix: &str, known: &[&str]) {
        for key in table.keys() {
            if known.contains(&key.as_str()) {
                continue;
            }
            let (full, scope) = if prefix.is_empty() {
                (key.clone(), "at the top level".to_string())
            } else {
                (format!("{prefix}.{key}"), format!("in `{prefix}`"))
            };
            let expected = known
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ");
            self.problem(
                &full,
                format!(
                    "is not a version 1 setting; remove it, or check its spelling (the settings {scope} are {expected})"
                ),
            );
        }
    }

    /// An optional table: `Some(None)` when it is left out.
    fn table<'t>(&mut self, root: &'t Table, key: &str) -> Option<Option<&'t Table>> {
        match root.get(key) {
            None => Some(None),
            Some(Value::Table(table)) => Some(Some(table)),
            Some(_) => {
                self.problem(key, format!("must be a table; write it as `[{key}]`"));
                None
            }
        }
    }

    fn root(&mut self, root: &Table) -> Option<RulesConfig> {
        // An unknown version means the rest may follow other rules, so stop there.
        match root.get("version") {
            None => {
                self.problem(
                    "version",
                    format!("is missing; add `version = {VERSION}` at the top"),
                );
                return None;
            }
            Some(Value::Integer(VERSION)) => {}
            Some(Value::Integer(other)) => {
                self.problem(
                    "version",
                    format!(
                        "is {other}, but this Malefica reads only version {VERSION}; upgrade Malefica, or write `version = {VERSION}`"
                    ),
                );
                return None;
            }
            Some(_) => {
                self.problem(
                    "version",
                    format!("must be the integer {VERSION}; write `version = {VERSION}`"),
                );
                return None;
            }
        }
        self.known_keys(root, "", &["version", "evidence", "settings", "commits"]);
        let evidence = self.evidence(root);
        let signed_by = self.settings(root);
        let commits = self.commits(root);
        Some(RulesConfig {
            evidence: evidence?,
            signed_by: signed_by?,
            commits: commits?,
        })
    }

    fn evidence(&mut self, root: &Table) -> Option<Evidence> {
        let defaults = Evidence::default();
        let Some(table) = self.table(root, "evidence")? else {
            return Some(defaults);
        };
        self.known_keys(
            table,
            "evidence",
            &["share", "time", "refusals", "commit_trailer"],
        );
        let share = self.choice(
            table,
            "evidence.share",
            &[("commit", Share::Commit), ("none", Share::None)],
            defaults.share,
        );
        let time = self.choice(
            table,
            "evidence.time",
            &[
                ("date", Time::Date),
                ("full", Time::Full),
                ("none", Time::None),
            ],
            defaults.time,
        );
        let refusals = self.choice(
            table,
            "evidence.refusals",
            &[
                ("reasons", Refusals::Reasons),
                ("check-only", Refusals::CheckOnly),
            ],
            defaults.refusals,
        );
        let commit_trailer =
            self.boolean(table, "evidence.commit_trailer", defaults.commit_trailer);
        Some(Evidence {
            share: share?,
            time: time?,
            refusals: refusals?,
            commit_trailer: commit_trailer?,
        })
    }

    fn settings(&mut self, root: &Table) -> Option<Option<String>> {
        let Some(table) = self.table(root, "settings")? else {
            return Some(None);
        };
        self.known_keys(table, "settings", &["signed_by"]);
        let key = "settings.signed_by";
        match table.get("signed_by") {
            None => Some(None),
            Some(Value::String(path)) => match self.signers_problem(path) {
                Some(reason) => {
                    self.problem(key, reason);
                    None
                }
                None => Some(Some(path.clone())),
            },
            Some(_) => {
                self.problem(
                    key,
                    format!(
                        "must be a string naming the allowed-signers file, such as \"{CONFIG_DIR}/keys/allowed_signers\""
                    ),
                );
                None
            }
        }
    }

    /// Why `path` cannot name the allowed-signers file, if it cannot.
    fn signers_problem(&self, path: &str) -> Option<String> {
        let example = format!("such as \"{CONFIG_DIR}/keys/allowed_signers\"");
        if path.is_empty() {
            return Some(format!(
                "is empty; name the allowed-signers file, {example}, or remove the key so settings commits need no signature"
            ));
        }
        if path.chars().any(char::is_control) || path.contains('\\') {
            return Some(format!(
                "holds a control character or a backslash; write the path with `/`, {example}"
            ));
        }
        let prefix = format!("{CONFIG_DIR}/");
        let Some(below) = path.strip_prefix(&prefix) else {
            return Some(format!(
                "is `{}`, which is not under {prefix}; the allowed-signers file is a setting, so keep it there, {example}",
                path.escape_debug()
            ));
        };
        if below
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
        {
            return Some(format!(
                "is `{}`, which has an empty, `.`, or `..` segment; write the plain path, {example}",
                path.escape_debug()
            ));
        }
        if below == GATES_FILE || below == RULES_FILE {
            return Some(format!(
                "names {path}, which is a settings file, not an allowed-signers file; name the allowed-signers file, {example}"
            ));
        }
        if !(self.is_config_file)(below) {
            return Some(format!(
                "names {path}, which is not a file at the same commit; commit the allowed-signers file there, or fix the path"
            ));
        }
        None
    }

    fn commits(&mut self, root: &Table) -> Option<Commits> {
        let defaults = Commits::default();
        let Some(table) = self.table(root, "commits")? else {
            return Some(defaults);
        };
        self.known_keys(
            table,
            "commits",
            &["require_reference", "reference_pattern"],
        );
        let require_reference = self.boolean(
            table,
            "commits.require_reference",
            defaults.require_reference,
        );
        let key = "commits.reference_pattern";
        let reference_pattern = match table.get("reference_pattern") {
            None => Some(defaults.reference_pattern),
            Some(Value::String(pattern)) => match compile_pattern(pattern) {
                Ok(regex) => Some(regex),
                Err(reason) => {
                    self.problem(key, reason);
                    None
                }
            },
            Some(_) => {
                self.problem(
                    key,
                    format!(
                        "must be a string holding a regular expression, such as \"{DEFAULT_REFERENCE_PATTERN}\""
                    ),
                );
                None
            }
        };
        Some(Commits {
            require_reference: require_reference?,
            reference_pattern: reference_pattern?,
        })
    }

    /// An optional string from `choices`, or `default`.
    fn choice<T: Copy>(
        &mut self,
        table: &Table,
        key: &str,
        choices: &[(&str, T)],
        default: T,
    ) -> Option<T> {
        let name = key.rsplit('.').next().unwrap_or(key);
        let allowed = choices
            .iter()
            .map(|(text, _)| format!("\"{text}\""))
            .collect::<Vec<_>>()
            .join(", ");
        match table.get(name) {
            None => Some(default),
            Some(Value::String(text)) => {
                let found = choices
                    .iter()
                    .find(|(choice, _)| choice == text)
                    .map(|(_, value)| *value);
                if found.is_none() {
                    self.problem(
                        key,
                        format!("is \"{}\"; write one of {allowed}", text.escape_debug()),
                    );
                }
                found
            }
            Some(_) => {
                self.problem(key, format!("must be a string; write one of {allowed}"));
                None
            }
        }
    }

    /// An optional boolean, or `default`.
    fn boolean(&mut self, table: &Table, key: &str, default: bool) -> Option<bool> {
        let name = key.rsplit('.').next().unwrap_or(key);
        match table.get(name) {
            None => Some(default),
            Some(Value::Boolean(value)) => Some(*value),
            Some(_) => {
                self.problem(key, "must be `true` or `false`, without quotes");
                None
            }
        }
    }
}

/// Compiles a `commits.reference_pattern`, or says why it cannot be used.
fn compile_pattern(pattern: &str) -> Result<Regex, String> {
    let length = pattern.chars().count();
    if length == 0 || length > MAX_PATTERN_CHARS {
        return Err(format!(
            "must be 1 to {MAX_PATTERN_CHARS} characters; shorten it, or leave it out for the default \"{DEFAULT_REFERENCE_PATTERN}\""
        ));
    }
    if pattern.chars().any(char::is_control) {
        return Err(
            "holds a control character; write the pattern on one line, using escapes such as `\\t` where needed"
                .to_string(),
        );
    }
    let regex = RegexBuilder::new(pattern)
        .size_limit(PATTERN_SIZE_LIMIT)
        .build()
        .map_err(|error| match error {
            regex::Error::CompiledTooBig(_) => {
                "is too complex to compile within Malefica's limit; simplify it".to_string()
            }
            other => format!(
                "is not a valid regular expression ({}); fix it, or leave it out for the default",
                one_line(&other.to_string())
            ),
        })?;
    // The regex compiled, so the same syntax parses here. A match of no characters
    // fits every message, so such a pattern would make a reference required in name
    // only; one that can never match would refuse every commit.
    let shortest = regex_syntax::Parser::new()
        .parse(pattern)
        .map_err(|error| {
            format!(
                "is not a valid regular expression ({}); fix it, or leave it out for the default",
                one_line(&error.to_string())
            )
        })?
        .properties()
        .minimum_len();
    match shortest {
        Some(0) => Err(
            "can match zero characters, so it fits every message and requiring a reference would require nothing; make the reference part required, such as \"#[0-9]+\" instead of \"(#[0-9]+)?\" or \"\\b\""
                .to_string(),
        ),
        None => Err("can never match anything, so every commit would be refused; fix it".to_string()),
        Some(_) => Ok(regex),
    }
}

/// `text` with its lines joined by single spaces.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
#[path = "rules_config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "rules_config_prop_tests.rs"]
mod prop_tests;
