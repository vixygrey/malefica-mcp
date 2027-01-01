//! The evidence record's entry kinds and the fields every entry carries.
//!
//! The evidence-record decision lists the kinds in phase 1, the project-trust decision
//! adds `trusted` and `detected`, and the settings-from-the-base decision adds `base`.
//! Each entry is turned into named fields for [`crate::record_hash`]: every entry has
//! the shared fields below, and each kind adds its own. A list becomes one field per
//! item, named by position (`files.0`, `files.1`), so a slice can hide one item without
//! hiding the rest (the evidence-slices decision). `docs/formats/record-v1.md` lists every
//! field.
//!
//! Reading an entry back is strict: a field must be disclosed, a list's positions must
//! run from 0 without gaps, and a field Malefica does not write is refused, so each
//! entry has one meaning.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::committed_config::{CommittedConfig, is_full_object_id};
use crate::digest::{hex, sha256};
use crate::gate_runner::{Exit, Observation};
use crate::record_hash::{Entry, Field, RandomError, Sha256Digest, fill_random};
use crate::refusal_code::RefusalCode;
use crate::tdd::TddStep;
use crate::test_integrity::TestFileEvidence;

/// The schema version every entry is written with.
pub const SCHEMA_VERSION: u64 = 1;

/// The number of random bytes in a chain ID.
const CHAIN_ID_BYTES: usize = 16;

/// The names of the fields every entry has, besides `v` and `kind`.
const SHARED_FIELDS: [&str; 7] = [
    "date", "time", "config", "commands", "base", "session", "client",
];

/// An entry whose fields do not form one of Malefica's entry kinds.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EntryError {
    /// A field the local record must disclose is hidden.
    #[error(
        "entry {seq} hides field `{name}`, but the local record discloses every field; the record was edited outside Malefica, so keep it for review"
    )]
    Hidden { seq: u64, name: String },
    /// A version this runtime does not read.
    #[error(
        "entry {seq} has schema version {found}, but this Malefica reads version {SCHEMA_VERSION}; use the Malefica release that wrote the record"
    )]
    Version { seq: u64, found: String },
    /// A list whose positions do not run from 0 without gaps, or a list written as one
    /// field.
    #[error(
        "entry {seq} has a broken list `{name}`; the record was edited outside Malefica, so keep it for review"
    )]
    List { seq: u64, name: String },
    /// An entry that cannot be encoded.
    #[error("cannot encode an entry: {detail}; report this as a Malefica bug")]
    Encode { detail: String },
    /// Fields that do not form an entry kind.
    #[error(
        "entry {seq} is not a valid entry ({detail}); the record was edited outside Malefica, so keep it for review"
    )]
    Shape { seq: u64, detail: String },
}

impl EntryError {
    /// The code a reader refuses the entry with, or `None` when an entry could not be
    /// encoded, which is a bug and not a refusal.
    pub const fn refusal_code(&self) -> Option<RefusalCode> {
        match self {
            Self::Hidden { .. } => Some(RefusalCode::FieldHidden),
            Self::Version { .. } => Some(RefusalCode::EntryVersion),
            Self::List { .. } => Some(RefusalCode::ListBroken),
            Self::Shape { .. } => Some(RefusalCode::EntryShape),
            Self::Encode { .. } => None,
        }
    }
}

/// A full git object ID: a commit or a blob, in SHA-1 or SHA-256 form.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ObjectId(String);

impl ObjectId {
    /// Checks and wraps a full object ID.
    pub fn parse(text: &str) -> Option<Self> {
        is_full_object_id(text).then(|| Self(text.to_string()))
    }

    /// The ID as git prints it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A random 128-bit ID that names one record's chain, as 32 lowercase hexadecimal
/// characters.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChainId(String);

impl ChainId {
    /// A fresh chain ID from the operating system's random source.
    ///
    /// # Errors
    ///
    /// Returns [`RandomError`] when the random source fails.
    pub fn random() -> Result<Self, RandomError> {
        let mut bytes = [0; CHAIN_ID_BYTES];
        fill_random(&mut bytes)?;
        Ok(Self(hex(&bytes)))
    }

    /// Checks and wraps a chain ID.
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == CHAIN_ID_BYTES * 2
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        .then(|| Self(text.to_string()))
    }

    /// The ID as 32 lowercase hexadecimal characters.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ChainId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Implements string serialization with a checking parser for an ID type.
macro_rules! string_id {
    ($type:ty, $what:literal) => {
        impl Serialize for $type {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                Self::parse(&text)
                    .ok_or_else(|| serde::de::Error::custom(format!("`{text}` is not {}", $what)))
            }
        }
    };
}

string_id!(ObjectId, "a full git object ID");
string_id!(ChainId, "a chain ID");

/// What every entry records about the rules and the writer it ran under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
    /// The digest of `.malefica/config/` at the base commit, or at `HEAD` when no base
    /// was chosen, from [`config_digest`]; `None` when that commit has no settings.
    pub config: Option<Sha256Digest>,
    /// The digest of the trusted command set in force (the project-trust decision), or
    /// `None` when no command set is in force.
    pub commands: Option<Sha256Digest>,
    /// The base commit the settings came from, or `None` when no base was chosen
    /// (the settings-from-the-base decision).
    pub base: Option<ObjectId>,
    /// The writing server's random session ID, or a hook's host session ID
    /// (the many-agents decision), when there is one.
    pub session: Option<String>,
    /// The client name the host reports, when there is one.
    pub client: Option<String>,
}

/// When an entry was appended, in UTC, as two fields so a slice can show one without
/// the other. It is for reading, not ordering: order is `seq`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// `HH:MM:SSZ`.
    pub time: String,
}

impl Stamp {
    /// The current UTC date and time, to the second.
    pub fn now() -> Self {
        Self::at(jiff::Timestamp::now())
    }

    /// The UTC date and time of `instant`, to the second.
    pub fn at(instant: jiff::Timestamp) -> Self {
        Self {
            date: instant.strftime("%Y-%m-%d").to_string(),
            time: instant.strftime("%H:%M:%SZ").to_string(),
        }
    }
}

/// How a gate command's run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateStatus {
    /// The command exited as the gate required.
    Pass,
    /// The command exited otherwise.
    Failure,
    /// The command outlived its timeout and was killed.
    Timeout,
}

/// The exit a gate requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateExpectation {
    /// Exit code 0, as for green, refactor, and verify.
    Zero,
    /// A nonzero exit code, as for red.
    Nonzero,
}

/// What Malefica observed about one gate command's run. The command itself is never
/// recorded, only its digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateReceipt {
    /// The command's name in `gates.toml`.
    pub name: String,
    /// How the run ended.
    pub status: GateStatus,
    /// The exit the gate required.
    pub expectation: GateExpectation,
    /// The exit code, or `None` when the command was killed.
    pub exit_code: Option<i32>,
    /// How long the command ran.
    pub duration_ms: u64,
    /// How long the run waited for the gate queue before it started (the many-agents
    /// decision).
    pub waited_ms: u64,
    /// The SHA-256 of the exact command that ran.
    pub command: Sha256Digest,
}

impl GateReceipt {
    /// The receipt for a run the gate runner observed.
    ///
    /// The run passes only on an exit code the gate requires: 0 for `zero`, and any
    /// other code but 126 and 127, which the shell gives a command that could not run,
    /// for `nonzero`. A command a signal ended passes neither, so red needs
    /// a test that ran and failed, not one that crashed or was killed. A timeout is its
    /// own status whatever the gate required. `command` is the exact command that ran;
    /// only its SHA-256 is kept.
    pub fn observed(
        name: &str,
        expectation: GateExpectation,
        command: &str,
        observation: &Observation,
        waited_ms: u64,
    ) -> Self {
        let (status, exit_code) = match observation.exit {
            Exit::TimedOut => (GateStatus::Timeout, None),
            Exit::Signal(_) => (GateStatus::Failure, None),
            Exit::Code(code) => {
                let passed = match expectation {
                    GateExpectation::Zero => code == 0,
                    // The shell exits 126 and 127 when the command could not run at
                    // all, so no test was seen failing.
                    GateExpectation::Nonzero => !matches!(code, 0 | 126 | 127),
                };
                let status = if passed {
                    GateStatus::Pass
                } else {
                    GateStatus::Failure
                };
                (status, Some(code))
            }
        };
        Self {
            name: name.to_string(),
            status,
            expectation,
            exit_code,
            duration_ms: observation.duration_ms,
            waited_ms,
            command: Sha256Digest::of(command.as_bytes()),
        }
    }
}

/// The test a red step selected (the red-records decision). The name is kept only as a
/// digest, so the record holds nothing the agent wrote but paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedSelector {
    /// The test file, relative to the repository root.
    pub file: String,
    /// The SHA-256 of the test name in UTF-8, or `None` when red was given no name.
    pub name: Option<Sha256Digest>,
    /// The test file's blob ID when red ran.
    pub blob: ObjectId,
    /// The test file's size in bytes when red ran.
    pub bytes: u64,
}

impl RedSelector {
    /// The selector red records for `file` and `name`, whose content had `blob` and
    /// `bytes`.
    pub fn of(file: &str, name: Option<&str>, blob: ObjectId, bytes: u64) -> Self {
        Self {
            file: file.to_string(),
            name: name.map(|name| Sha256Digest::of(name.as_bytes())),
            blob,
            bytes,
        }
    }

    /// Whether `file` and `name` are the test red selected.
    pub fn matches(&self, file: &str, name: Option<&str>) -> bool {
        self.file == file && self.name == name.map(|name| Sha256Digest::of(name.as_bytes()))
    }
}

/// How many skip markers a file held when red scanned it (the red-records decision).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarkerCount {
    pub path: String,
    pub count: u64,
}

/// One file that differed from `HEAD` when a command started or ended.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestedFile {
    /// The path, relative to the repository root.
    pub path: String,
    /// The git blob ID `git hash-object --path` gives for its content, or `None` when
    /// the file was deleted.
    pub blob: Option<ObjectId>,
}

/// Which check refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// The edit check.
    Edit,
    /// The commit check.
    Commit,
    /// A tamper check on a test file.
    Tamper,
    /// The trust check, for commands no one trusted (the project-trust decision).
    Trust,
}

/// How a person granted trust (the project-trust decision).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustSource {
    /// `malefica init`.
    Init,
    /// `malefica trust`.
    Trust,
}

/// One verify command `malefica init` detected (the project-trust decision). The
/// command itself is never recorded, only its digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DetectedCommand {
    /// The name `init` gave it in `gates.toml`.
    pub name: String,
    /// The SHA-256 of the command.
    pub command: Sha256Digest,
}

/// What an entry records, by kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Body {
    /// The record was created. Always entry 0.
    Opened {
        /// The record's chain ID.
        chain: ChainId,
        /// The version of Malefica that created the record.
        runtime: String,
        /// The repository's root commit, from [`root_commit`], or `None` when the
        /// repository has no commits yet.
        root: Option<ObjectId>,
    },
    /// A TDD red, green, or refactor step finished, pass or fail.
    TddStep {
        step: TddStep,
        /// The cycle's grouping key.
        key: String,
        /// The files the cycle covers.
        #[serde(default)]
        files: Vec<String>,
        receipt: GateReceipt,
        /// What the tamper check observed about red's test file. Boxed, like
        /// `selector`, because only green and refactor carry it.
        test_file: Option<Box<TestFileEvidence>>,
        /// On red, the test it selected; `None` on green and refactor (the red-records
        /// decision). Boxed, with `test_file`, so this kind stays close in size to the
        /// others.
        selector: Option<Box<RedSelector>>,
        /// On red, the skip-marker count of each file it scanned, sorted by path;
        /// empty on green and refactor (the red-records decision).
        #[serde(default)]
        markers: Vec<MarkerCount>,
        /// `HEAD` when the step ran, or `None` before the first commit.
        head: Option<ObjectId>,
        /// The tested content when the command started.
        #[serde(default)]
        tested_start: Vec<TestedFile>,
        /// The tested content when the command ended.
        #[serde(default)]
        tested_end: Vec<TestedFile>,
        /// The paths whose content changed while the command ran (the many-agents
        /// decision).
        #[serde(default)]
        changed: Vec<String>,
    },
    /// A verify gate run finished, pass, failure, or timeout.
    VerifyGate {
        /// One receipt for each named verify command (the gates-configuration
        /// decision).
        #[serde(default)]
        receipts: Vec<GateReceipt>,
        head: Option<ObjectId>,
        #[serde(default)]
        tested_start: Vec<TestedFile>,
        #[serde(default)]
        tested_end: Vec<TestedFile>,
        #[serde(default)]
        changed: Vec<String>,
    },
    /// The edit check, the commit check, a tamper check, or the trust check refused.
    Refused {
        check: Check,
        /// The paths involved.
        #[serde(default)]
        paths: Vec<String>,
        /// The reason code.
        reason: String,
    },
    /// A task was recorded.
    Task {
        name: String,
        /// The task's grouping key.
        key: String,
        /// The tracker reference, such as an issue number.
        tracker: Option<String>,
        /// The requirement IDs the task traces to (the
        /// verification-and-provenance-layer decision).
        #[serde(default)]
        requirements: Vec<String>,
    },
    /// A bug was recorded.
    Bug {
        /// The bug's ID.
        bug: String,
        /// The tracker link.
        link: Option<String>,
        /// The `seq` of the regression test's red step.
        red: u64,
    },
    /// A person trusted a set of gate commands (the project-trust decision).
    Trusted {
        /// The SHA-256 of the trusted set.
        granted: Sha256Digest,
        /// How trust was given.
        source: TrustSource,
    },
    /// `malefica init` detected the project's commands (the project-trust decision).
    Detected {
        /// Each verify command it detected, in the order it wrote them.
        #[serde(default)]
        verify: Vec<DetectedCommand>,
        /// The SHA-256 of the test template it detected, or `None` when it detected
        /// nothing.
        test: Option<Sha256Digest>,
    },
}

impl Body {
    /// The kind's name, as the `kind` field writes it.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Opened { .. } => "opened",
            Self::TddStep { .. } => "tdd_step",
            Self::VerifyGate { .. } => "verify_gate",
            Self::Refused { .. } => "refused",
            Self::Task { .. } => "task",
            Self::Bug { .. } => "bug",
            Self::Trusted { .. } => "trusted",
            Self::Detected { .. } => "detected",
        }
    }
}

/// An entry read back from the record, with its fields in typed form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordEntry {
    pub seq: u64,
    pub hash: Sha256Digest,
    pub stamp: Stamp,
    pub context: Context,
    pub body: Body,
}

/// The named fields of an entry: the shared fields, `kind`, and the kind's own fields,
/// with each list item as its own field.
///
/// # Errors
///
/// Returns [`EntryError::Encode`] when the entry cannot be written as JSON.
pub fn to_fields(
    stamp: &Stamp,
    context: &Context,
    body: &Body,
) -> Result<BTreeMap<String, Value>, EntryError> {
    let shape = |error: serde_json::Error| EntryError::Encode {
        detail: error.to_string(),
    };
    let mut fields = BTreeMap::new();
    fields.insert("v".to_string(), Value::from(SCHEMA_VERSION));
    for part in [
        serde_json::to_value(stamp).map_err(shape)?,
        serde_json::to_value(context).map_err(shape)?,
        serde_json::to_value(body).map_err(shape)?,
    ] {
        let Value::Object(members) = part else {
            return Err(EntryError::Encode {
                detail: "an entry part is not an object".to_string(),
            });
        };
        for (name, value) in members {
            match value {
                Value::Array(items) => {
                    for (position, item) in items.into_iter().enumerate() {
                        fields.insert(format!("{name}.{position}"), item);
                    }
                }
                value => {
                    fields.insert(name, value);
                }
            }
        }
    }
    Ok(fields)
}

/// Reads an entry's fields back into typed form.
///
/// # Errors
///
/// Returns [`EntryError`] when a field is hidden, the version is not
/// [`SCHEMA_VERSION`], a list is broken, or the fields do not form an entry kind.
pub fn from_fields(entry: &Entry) -> Result<RecordEntry, EntryError> {
    let seq = entry.seq();
    let shape = |detail: String| EntryError::Shape { seq, detail };
    let mut plain = Map::new();
    let mut lists: BTreeMap<String, BTreeMap<usize, Value>> = BTreeMap::new();
    for (name, field) in entry.fields() {
        let Field::Disclosed { value, .. } = field else {
            return Err(EntryError::Hidden {
                seq,
                name: name.clone(),
            });
        };
        match name.split_once('.') {
            Some((base, position)) => {
                let position = position.parse().map_err(|_| EntryError::List {
                    seq,
                    name: base.to_string(),
                })?;
                lists
                    .entry(base.to_string())
                    .or_default()
                    .insert(position, value.clone());
            }
            None if value.is_array() => {
                return Err(EntryError::List {
                    seq,
                    name: name.clone(),
                });
            }
            None => {
                plain.insert(name.clone(), value.clone());
            }
        }
    }
    for (name, items) in lists {
        let contiguous = items.keys().copied().eq(0..items.len());
        if !contiguous || plain.contains_key(&name) {
            return Err(EntryError::List { seq, name });
        }
        plain.insert(name, Value::Array(items.into_values().collect()));
    }
    match plain.remove("v") {
        Some(Value::Number(number)) if number.as_u64() == Some(SCHEMA_VERSION) => {}
        found => {
            return Err(EntryError::Version {
                seq,
                found: found.map_or_else(|| "none".to_string(), |value| value.to_string()),
            });
        }
    }
    let mut shared = Map::new();
    for name in SHARED_FIELDS {
        let value = plain
            .remove(name)
            .ok_or_else(|| shape(format!("the shared field `{name}` is missing")))?;
        shared.insert(name.to_string(), value);
    }
    let stamp = Stamp {
        date: take_string(&mut shared, "date").map_err(shape)?,
        time: take_string(&mut shared, "time").map_err(shape)?,
    };
    let context: Context =
        serde_json::from_value(Value::Object(shared)).map_err(|error| shape(error.to_string()))?;
    let body: Body =
        serde_json::from_value(Value::Object(plain)).map_err(|error| shape(error.to_string()))?;
    Ok(RecordEntry {
        seq,
        hash: entry.hash().clone(),
        stamp,
        context,
        body,
    })
}

fn take_string(members: &mut Map<String, Value>, name: &str) -> Result<String, String> {
    match members.remove(name) {
        Some(Value::String(text)) => Ok(text),
        _ => Err(format!("the shared field `{name}` is not a string")),
    }
}

/// The `config` digest of a commit's settings: the SHA-256 of the canonical JSON of
/// an object from each file's path below `.malefica/config/` to the SHA-256 of its
/// bytes, or `None` when the commit has no settings.
///
/// # Errors
///
/// Returns [`EntryError::Encode`] when the canonical encoder fails.
pub fn config_digest(
    settings: Option<&CommittedConfig>,
) -> Result<Option<Sha256Digest>, EntryError> {
    let Some(settings) = settings else {
        return Ok(None);
    };
    let files: BTreeMap<&str, String> = settings
        .files
        .iter()
        .map(|(path, bytes)| (path.as_str(), sha256(bytes)))
        .collect();
    let encode = |detail: String| EntryError::Encode { detail };
    let encoded =
        serde_json_canonicalizer::to_string(&files).map_err(|error| encode(error.to_string()))?;
    Sha256Digest::parse(&sha256(encoded.as_bytes()))
        .map(Some)
        .map_err(|error| encode(error.to_string()))
}

/// A failure to find the repository's root commit.
#[derive(Debug, Error)]
pub enum RootCommitError {
    /// git could not be run.
    #[error(
        "cannot run git in {}: {source}; Malefica needs git, so check that it is installed and on PATH",
        dir.display()
    )]
    Spawn {
        dir: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// git failed or printed something other than one commit ID.
    #[error(
        "cannot find the repository's root commit in {}: {detail}; check that the repository is not damaged with `git fsck`",
        dir.display()
    )]
    Git {
        dir: std::path::PathBuf,
        detail: String,
    },
}

/// The repository's root commit: the one reached by following first parents from
/// `HEAD`, or `None` when the repository has no commits yet.
///
/// A repository can have several roots when other histories were merged in. Following
/// first parents picks the root of the main line, which stays the same as long as the
/// main line does.
///
/// # Errors
///
/// Returns [`RootCommitError`] when git cannot be run or fails.
pub fn root_commit(
    repo_root: &Path,
    git: impl Fn() -> Command,
) -> Result<Option<ObjectId>, RootCommitError> {
    let run = |args: &[&str]| {
        git()
            .args(args)
            .current_dir(repo_root)
            .output()
            .map_err(|source| RootCommitError::Spawn {
                dir: repo_root.to_path_buf(),
                source,
            })
    };
    let git_error = |detail: String| RootCommitError::Git {
        dir: repo_root.to_path_buf(),
        detail,
    };
    let head = run(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
    if !head.status.success() {
        // `--quiet` makes a missing HEAD exit 1 with no output. Anything else is an error.
        return if head.status.code() == Some(1) && head.stderr.is_empty() {
            Ok(None)
        } else {
            Err(git_error(
                String::from_utf8_lossy(&head.stderr).trim().to_string(),
            ))
        };
    }
    let roots = run(&["rev-list", "--first-parent", "--max-parents=0", "HEAD"])?;
    if !roots.status.success() {
        return Err(git_error(
            String::from_utf8_lossy(&roots.stderr).trim().to_string(),
        ));
    }
    let text = String::from_utf8_lossy(&roots.stdout);
    let mut lines = text.lines();
    match (lines.next().and_then(ObjectId::parse), lines.next()) {
        (Some(root), None) => Ok(Some(root)),
        _ => Err(git_error(format!(
            "`git rev-list --first-parent --max-parents=0 HEAD` printed {:?}",
            text.trim()
        ))),
    }
}

#[cfg(test)]
#[path = "record_entry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "record_entry_prop_tests.rs"]
mod prop_tests;
