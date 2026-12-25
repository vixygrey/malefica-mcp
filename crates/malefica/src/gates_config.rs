//! Reads `gates.toml`, version 1 (the gates-configuration decision), into checked
//! settings.
//!
//! The file is walked by hand rather than through serde, so every problem names its
//! exact key, every problem in the file is reported at once, and the settings are
//! either all valid or not used at all. `docs/formats/gates.md` specifies the format,
//! and `docs/gates.schema.json` publishes it for editors and CI.
//!
//! The text comes only from a commit's tree, which [`crate::base_config`] chooses;
//! nothing here reads the working tree or the environment (the evidence-slices
//! decision, the settings-from-the-base decision).

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use thiserror::Error;
use toml::{Table, Value};

use crate::file_class::{ClassesError, FileClasses};
use crate::gate_environment::GateEnvironment;

/// The file's name inside `.malefica/config/`.
pub const GATES_FILE: &str = "gates.toml";

/// The schema version this Malefica reads.
pub const VERSION: i64 = 1;

/// The most verify commands.
pub const MAX_VERIFY_COMMANDS: usize = 20;

/// The longest command or template, in bytes.
pub const MAX_COMMAND_BYTES: usize = 4096;

/// The longest command name, in characters.
pub const MAX_NAME_CHARS: usize = 32;

/// The longest timeout or wait.
pub const MAX_DURATION: Duration = Duration::from_secs(24 * 60 * 60);

/// `verify.timeout` when the file leaves it out.
pub const DEFAULT_VERIFY_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// `test.timeout` when the file leaves it out.
pub const DEFAULT_TEST_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// `queue.max_wait` when the file leaves it out.
pub const DEFAULT_MAX_WAIT: Duration = Duration::from_secs(15 * 60);

/// One named verify command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyCommand {
    name: String,
    run: String,
    timeout: Duration,
}

impl VerifyCommand {
    /// The command's name, which receipts record.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The exact command, run through `/bin/sh -c`.
    pub fn run(&self) -> &str {
        &self.run
    }

    /// Its own timeout, or `verify.timeout`.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// The command a TDD step runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestGate {
    template: String,
    timeout: Duration,
}

impl TestGate {
    /// The template, with `{file}` or `{name}` where the selector goes.
    pub fn template(&self) -> &str {
        &self.template
    }

    /// How long a TDD step may run.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// Checked `gates.toml` settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatesConfig {
    verify: Vec<VerifyCommand>,
    test: TestGate,
    files: FileClasses,
    environment: GateEnvironment,
    max_wait: Duration,
}

impl GatesConfig {
    /// The verify commands, in the order the verify gate runs them.
    pub fn verify(&self) -> &[VerifyCommand] {
        &self.verify
    }

    /// The TDD test command.
    pub fn test(&self) -> &TestGate {
        &self.test
    }

    /// The file classes.
    pub fn files(&self) -> &FileClasses {
        &self.files
    }

    /// The environment gates inherit.
    pub fn environment(&self) -> &GateEnvironment {
        &self.environment
    }

    /// How long a run waits for the gate queue before giving up (the many-agents
    /// decision).
    pub fn max_wait(&self) -> Duration {
        self.max_wait
    }
}

/// One problem in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The setting, as a dotted TOML key without entry numbers, such as
    /// `verify.command.run`.
    pub key: String,
    /// The entry of an array the problem is in, counting from 1.
    pub entry: Option<usize>,
    /// What is wrong and what to write instead, starting with where.
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// A `gates.toml` Malefica will not use.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GatesError {
    #[error("gates.toml is not UTF-8 text; save it as UTF-8")]
    NotUtf8,
    #[error(
        "gates.toml is not valid TOML at line {line}, column {column}: {message}; fix the syntax"
    )]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("gates.toml has {} problem(s), so Malefica applies none of it: {}", problems.len(), list(problems))]
    Invalid { problems: Vec<Problem> },
}

fn list(problems: &[Problem]) -> String {
    problems
        .iter()
        .map(|problem| problem.message.as_str())
        .collect::<Vec<_>>()
        .join(" | ")
}

/// Reads `gates.toml` from its bytes.
///
/// # Errors
///
/// Returns [`GatesError`] when the bytes are not UTF-8, not TOML, or not valid
/// version 1 settings. Every problem is listed, and none of the settings is used.
pub fn parse(bytes: &[u8]) -> Result<GatesConfig, GatesError> {
    let text = std::str::from_utf8(bytes).map_err(|_| GatesError::NotUtf8)?;
    let table: Table = text.parse().map_err(|error: toml::de::Error| {
        let (line, column) = error
            .span()
            .map_or((1, 1), |span| line_and_column(text, span.start));
        GatesError::Syntax {
            line,
            column,
            message: error.message().trim_end_matches('\n').to_string(),
        }
    })?;
    let mut walk = Walk::default();
    let config = walk.root(&table);
    match config {
        Some(config) if walk.problems.is_empty() => Ok(config),
        _ => Err(GatesError::Invalid {
            problems: walk.problems,
        }),
    }
}

/// The 1-based line and column of byte `offset` in `text`.
pub(crate) fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

#[derive(Default)]
struct Walk {
    problems: Vec<Problem>,
}

/// Each key of `table` not in `known`, by its full name under `prefix`, with the
/// reason to report: `rules.toml` uses it too, so both files word it the same way.
pub(crate) fn unknown_keys(table: &Table, prefix: &str, known: &[&str]) -> Vec<(String, String)> {
    let expected = known
        .iter()
        .map(|k| format!("`{k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    table
        .keys()
        .filter(|key| !known.contains(&key.as_str()))
        .map(|key| {
            let (full, scope) = if prefix.is_empty() {
                (key.clone(), "at the top level".to_string())
            } else {
                (format!("{prefix}.{key}"), format!("in `{prefix}`"))
            };
            let reason = format!(
                "is not a version 1 setting; remove it, or check its spelling (the settings {scope} are {expected})"
            );
            (full, reason)
        })
        .collect()
}

impl Walk {
    fn problem(&mut self, key: &str, entry: Option<usize>, reason: impl fmt::Display) {
        let place = match (entry, key.strip_prefix("verify.command.")) {
            (Some(entry), Some(field)) => format!("`{field}` in `verify.command` entry {entry}"),
            (Some(entry), None) => format!("`{key}` entry {entry}"),
            (None, _) => format!("`{key}`"),
        };
        self.problems.push(Problem {
            key: key.to_string(),
            entry,
            message: format!("{place} {reason}"),
        });
    }

    /// Reports every key of `table` not in `known`.
    fn known_keys(&mut self, table: &Table, prefix: &str, entry: Option<usize>, known: &[&str]) {
        for (key, reason) in unknown_keys(table, prefix, known) {
            self.problem(&key, entry, reason);
        }
    }

    fn table<'a>(&mut self, parent: &'a Table, key: &str, required: bool) -> Option<&'a Table> {
        match parent.get(key) {
            None if required => {
                self.problem(key, None, format!("is missing; add a `[{key}]` table"));
                None
            }
            None => None,
            Some(Value::Table(table)) => Some(table),
            Some(_) => {
                self.problem(key, None, format!("must be a table; write it as `[{key}]`"));
                None
            }
        }
    }

    fn root(&mut self, root: &Table) -> Option<GatesConfig> {
        // An unknown version means the rest may follow other rules, so stop there.
        match root.get("version") {
            None => {
                self.problem(
                    "version",
                    None,
                    format!("is missing; add `version = {VERSION}` at the top"),
                );
                return None;
            }
            Some(Value::Integer(VERSION)) => {}
            Some(Value::Integer(other)) => {
                self.problem(
                    "version",
                    None,
                    format!(
                        "is {other}, but this Malefica reads only version {VERSION}; upgrade Malefica, or write `version = {VERSION}`"
                    ),
                );
                return None;
            }
            Some(_) => {
                self.problem(
                    "version",
                    None,
                    format!("must be the integer {VERSION}; write `version = {VERSION}`"),
                );
                return None;
            }
        }
        self.known_keys(
            root,
            "",
            None,
            &["version", "verify", "test", "files", "environment", "queue"],
        );
        let verify = self.verify(root);
        let test = self.test(root);
        let files = self.files(root);
        let environment = self.environment(root);
        let max_wait = self.queue(root);
        Some(GatesConfig {
            verify: verify?,
            test: test?,
            files: files?,
            environment: environment?,
            max_wait: max_wait?,
        })
    }

    fn verify(&mut self, root: &Table) -> Option<Vec<VerifyCommand>> {
        let verify = self.table(root, "verify", true)?;
        self.known_keys(verify, "verify", None, &["timeout", "command"]);
        let timeout = self.duration(verify, "verify", "timeout", None, DEFAULT_VERIFY_TIMEOUT);
        let entries = match verify.get("command") {
            None => {
                self.problem(
                    "verify.command",
                    None,
                    "is missing; add at least one `[[verify.command]]` with a `name` and a `run`",
                );
                return None;
            }
            Some(Value::Array(entries)) => entries,
            Some(_) => {
                self.problem(
                    "verify.command",
                    None,
                    "must be an array of tables; write each command as `[[verify.command]]`",
                );
                return None;
            }
        };
        if entries.is_empty() || entries.len() > MAX_VERIFY_COMMANDS {
            self.problem(
                "verify.command",
                None,
                format!(
                    "lists {} commands; list 1 to {MAX_VERIFY_COMMANDS}",
                    entries.len()
                ),
            );
            return None;
        }
        let mut names = BTreeSet::new();
        let mut commands = Vec::new();
        let mut complete = true;
        for (index, entry) in entries.iter().enumerate() {
            let number = Some(index + 1);
            let Value::Table(entry) = entry else {
                self.problem(
                    "verify.command",
                    number,
                    "must be a table with a `name` and a `run`; write it as `[[verify.command]]`",
                );
                complete = false;
                continue;
            };
            self.known_keys(entry, "verify.command", number, &["name", "run", "timeout"]);
            let name = self
                .string(entry, "verify.command", "name", number)
                .and_then(|name| {
                    let reason = name_problem(name, &names);
                    match reason {
                        Some(reason) => {
                            self.problem("verify.command.name", number, reason);
                            None
                        }
                        None => Some(name.to_string()),
                    }
                });
            if let Some(name) = &name {
                names.insert(name.clone());
            }
            let run = self.command(entry, "verify.command", "run", number);
            let own_timeout = self.duration(
                entry,
                "verify.command",
                "timeout",
                number,
                timeout.unwrap_or(DEFAULT_VERIFY_TIMEOUT),
            );
            match (name, run, own_timeout) {
                (Some(name), Some(run), Some(timeout)) => {
                    commands.push(VerifyCommand { name, run, timeout })
                }
                _ => complete = false,
            }
        }
        (complete && timeout.is_some()).then_some(commands)
    }

    fn test(&mut self, root: &Table) -> Option<TestGate> {
        let test = self.table(root, "test", true)?;
        self.known_keys(test, "test", None, &["template", "timeout"]);
        let template = self
            .command(test, "test", "template", None)
            .and_then(|template| match template_problem(&template) {
                Some(reason) => {
                    self.problem("test.template", None, reason);
                    None
                }
                None => Some(template),
            });
        let timeout = self.duration(test, "test", "timeout", None, DEFAULT_TEST_TIMEOUT);
        Some(TestGate {
            template: template?,
            timeout: timeout?,
        })
    }

    fn files(&mut self, root: &Table) -> Option<FileClasses> {
        let Some(files) = self.table(root, "files", false) else {
            return root.get("files").is_none().then(FileClasses::defaults);
        };
        self.known_keys(files, "files", None, &["test", "build", "other"]);
        let test = self.strings(files, "files", "test");
        let build = self.strings(files, "files", "build");
        let other = self.strings(files, "files", "other");
        let (Some(test), Some(build), Some(other)) = (test, build, other) else {
            return None;
        };
        match FileClasses::new(test.as_deref(), build.as_deref(), other.as_deref()) {
            Ok(classes) => Some(classes),
            Err(error) => {
                let (key, entry) = match &error {
                    ClassesError::TooMany { key, .. } => (*key, None),
                    ClassesError::Pattern { key, index, .. } => (*key, Some(index + 1)),
                };
                self.problems.push(Problem {
                    key: key.key().to_string(),
                    entry,
                    message: error.to_string(),
                });
                None
            }
        }
    }

    fn environment(&mut self, root: &Table) -> Option<GateEnvironment> {
        let Some(environment) = self.table(root, "environment", false) else {
            return root
                .get("environment")
                .is_none()
                .then(GateEnvironment::defaults);
        };
        self.known_keys(environment, "environment", None, &["allow"]);
        let allow = self.strings(environment, "environment", "allow")?;
        match GateEnvironment::new(allow.as_deref().unwrap_or(&[])) {
            Ok(environment) => Some(environment),
            Err(error) => {
                self.problems.push(Problem {
                    key: "environment.allow".to_string(),
                    entry: None,
                    message: error.to_string(),
                });
                None
            }
        }
    }

    fn queue(&mut self, root: &Table) -> Option<Duration> {
        let Some(queue) = self.table(root, "queue", false) else {
            return root.get("queue").is_none().then_some(DEFAULT_MAX_WAIT);
        };
        self.known_keys(queue, "queue", None, &["max_wait"]);
        self.duration(queue, "queue", "max_wait", None, DEFAULT_MAX_WAIT)
    }

    /// A required string.
    fn string<'a>(
        &mut self,
        table: &'a Table,
        prefix: &str,
        key: &str,
        entry: Option<usize>,
    ) -> Option<&'a str> {
        let full = format!("{prefix}.{key}");
        match table.get(key) {
            Some(Value::String(text)) => Some(text),
            None => {
                self.problem(&full, entry, "is missing; add it as a string");
                None
            }
            Some(_) => {
                self.problem(
                    &full,
                    entry,
                    "must be a string; put the value in double quotes",
                );
                None
            }
        }
    }

    /// A required command line.
    fn command(
        &mut self,
        table: &Table,
        prefix: &str,
        key: &str,
        entry: Option<usize>,
    ) -> Option<String> {
        let command = self.string(table, prefix, key, entry)?;
        match command_problem(command) {
            Some(reason) => {
                self.problem(&format!("{prefix}.{key}"), entry, reason);
                None
            }
            None => Some(command.to_string()),
        }
    }

    /// An optional duration, or `default`.
    fn duration(
        &mut self,
        table: &Table,
        prefix: &str,
        key: &str,
        entry: Option<usize>,
        default: Duration,
    ) -> Option<Duration> {
        let full = format!("{prefix}.{key}");
        match table.get(key) {
            None => Some(default),
            Some(Value::String(text)) => match parse_duration(text) {
                Ok(duration) => Some(duration),
                Err(reason) => {
                    self.problem(&full, entry, reason);
                    None
                }
            },
            Some(_) => {
                self.problem(
                    &full,
                    entry,
                    "must be a duration string such as \"90s\", \"10m\", or \"1h\"",
                );
                None
            }
        }
    }

    /// An optional list of strings: `Some(None)` when it is left out.
    fn strings(&mut self, table: &Table, prefix: &str, key: &str) -> Option<Option<Vec<String>>> {
        let full = format!("{prefix}.{key}");
        let Some(value) = table.get(key) else {
            return Some(None);
        };
        let Value::Array(items) = value else {
            self.problem(
                &full,
                None,
                "must be an array of strings, such as `[\"a\", \"b\"]`",
            );
            return None;
        };
        let mut strings = Vec::with_capacity(items.len());
        let mut complete = true;
        for (index, item) in items.iter().enumerate() {
            match item {
                Value::String(text) => strings.push(text.clone()),
                _ => {
                    self.problem(
                        &full,
                        Some(index + 1),
                        "must be a string; put it in double quotes",
                    );
                    complete = false;
                }
            }
        }
        complete.then_some(Some(strings))
    }
}

/// Why `name` is not a usable verify command name, if it is not.
fn name_problem(name: &str, taken: &BTreeSet<String>) -> Option<String> {
    let mut chars = name.chars();
    let well_formed = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        && name.chars().count() <= MAX_NAME_CHARS;
    if !well_formed {
        return Some(format!(
            "is `{}`; write 1 to {MAX_NAME_CHARS} lowercase ASCII letters, digits, `_`, or `-`, starting with a letter, such as `test` or `lint`",
            name.escape_debug()
        ));
    }
    taken.contains(name).then(|| {
        format!(
            "is `{name}`, which another verify command already uses; give each command its own name"
        )
    })
}

/// Why `command` is not a usable command line, if it is not.
fn command_problem(command: &str) -> Option<String> {
    if command.trim().is_empty() {
        return Some("is empty; write the command to run".to_string());
    }
    if command.len() > MAX_COMMAND_BYTES {
        return Some(format!(
            "is longer than {MAX_COMMAND_BYTES} bytes; move the steps into a script in the repository and run that"
        ));
    }
    if command.chars().any(char::is_control) {
        return Some(
            "contains a control character, such as a newline or a tab; write the command on one line as plain text, or move it into a script"
                .to_string(),
        );
    }
    None
}

/// The shell context at a byte of a command, as `/bin/sh` reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Context {
    Plain,
    Single,
    Double,
    Backquote,
    Comment,
}

/// Why `template` would not run only the selected test, or would let the selector
/// reach the shell, if it would.
///
/// The selector's values are single-quoted before they replace a placeholder
/// ([`crate::test_selector`]). Single quotes make a literal word only where the shell
/// reads them as quotes, so each placeholder must stand in plain shell text: not
/// inside quotes or backquotes, not after an unquoted `\` that would escape the
/// opening quote, not after a `$` that would make it ANSI-C quoting in shells that
/// have it, and not in a comment, where the test would not be selected at all.
pub(crate) fn template_problem(template: &str) -> Option<String> {
    const PLACEHOLDERS: [&str; 2] = ["{file}", "{name}"];
    if !PLACEHOLDERS
        .iter()
        .any(|placeholder| template.contains(placeholder))
    {
        return Some(
            "has neither `{file}` nor `{name}`, so it would run every test; add the placeholder where the test file or name goes, as in `cargo test --locked {name}`"
                .to_string(),
        );
    }
    let bytes = template.as_bytes();
    let mut context = Context::Plain;
    let mut escaped = false;
    let mut word_start = true;
    let mut previous = None;
    let mut index = 0;
    while index < bytes.len() {
        let rest = &bytes[index..];
        if let Some(placeholder) = PLACEHOLDERS
            .iter()
            .find(|placeholder| rest.starts_with(placeholder.as_bytes()))
        {
            let reason = match context {
                _ if escaped => Some("right after `\\`"),
                Context::Plain if previous == Some(b'$') => Some("right after `$`"),
                Context::Plain => None,
                Context::Single => Some("inside single quotes"),
                Context::Double => Some("inside double quotes"),
                Context::Backquote => Some("inside backquotes"),
                Context::Comment => Some("inside a comment"),
            };
            if let Some(reason) = reason {
                return Some(placement(placeholder, reason));
            }
            index += placeholder.len();
            word_start = false;
            previous = Some(b'}');
            continue;
        }
        let byte = bytes[index];
        if escaped {
            escaped = false;
        } else {
            context = match (context, byte) {
                (Context::Plain, b'#') if word_start => Context::Comment,
                (Context::Plain | Context::Double | Context::Backquote, b'\\') => {
                    escaped = true;
                    context
                }
                (Context::Plain, b'\'') => Context::Single,
                (Context::Single, b'\'') => Context::Plain,
                (Context::Plain, b'"') => Context::Double,
                (Context::Double, b'"') => Context::Plain,
                (Context::Plain, b'`') => Context::Backquote,
                (Context::Backquote, b'`') => Context::Plain,
                (context, _) => context,
            };
        }
        word_start = context == Context::Plain
            && !escaped
            && matches!(byte, b' ' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>');
        previous = Some(byte);
        index += 1;
    }
    None
}

fn placement(placeholder: &str, reason: &str) -> String {
    format!(
        "puts `{placeholder}` {reason}; write it in plain shell text, unquoted, as in `pytest {{file}}::{{name}}`, because Malefica quotes the value itself"
    )
}

/// Reads a duration: a whole number from 1 followed by `s`, `m`, or `h`.
///
/// # Errors
///
/// Returns the reason, written to follow the key, when `text` is not one, or is longer
/// than [`MAX_DURATION`].
pub(crate) fn parse_duration(text: &str) -> Result<Duration, String> {
    let advice = "write a whole number from 1 followed by `s`, `m`, or `h`, such as \"90s\", \"10m\", or \"1h\"";
    let invalid = || {
        format!(
            "is \"{}\", which is not a duration; {advice}",
            text.escape_debug()
        )
    };
    let (digits, unit) = text.split_at(text.len().saturating_sub(1));
    let seconds_per_unit = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 60 * 60,
        _ => return Err(invalid()),
    };
    if digits.is_empty()
        || digits.starts_with('0')
        || digits.len() > 6
        || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid());
    }
    let count: u64 = digits.parse().map_err(|_| invalid())?;
    let duration = Duration::from_secs(count * seconds_per_unit);
    if duration > MAX_DURATION {
        return Err(format!(
            "is \"{text}\", longer than the 24 hours allowed; {advice}"
        ));
    }
    Ok(duration)
}

#[cfg(test)]
#[path = "gates_config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gates_config_prop_tests.rs"]
mod prop_tests;
