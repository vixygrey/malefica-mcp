//! Detects tests deleted, skipped, or changed between TDD steps.
//!
//! Between red and green, an agent could make the selected test pass without fixing
//! anything: delete it, skip it, or weaken it. Red records the test file's digest, its
//! size, and the skip-marker count of every file it can see change. Green and refactor
//! then:
//!
//! - fail when the recorded test file no longer exists;
//! - fail when a file now has more skip markers than red saw, or than `HEAD` has for a
//!   file red did not record;
//! - report in the receipt whether the test file changed or shrank. Shrinking a test can
//!   be legitimate, so it is flagged for a reviewer, not blocked.
//!
//! Every failure to run git or to read a file is an error, never an empty answer. A
//! tamper check that quietly checks less when something breaks is a way past it.
//!
//! Detecting weakened assertions in general is out of scope.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::regex_util::compile_static;

/// A failure that stops the tamper check from seeing every file it must check.
#[derive(Debug, Error)]
pub enum IntegrityError {
    /// Git could not be started.
    #[error(
        "cannot run `git {args}` in {}: {source}; the tamper check needs git, so check that it is installed and on PATH, then run the step again",
        root.display()
    )]
    GitSpawn {
        args: String,
        root: PathBuf,
        #[source]
        source: io::Error,
    },
    /// Git ran and failed.
    #[error(
        "`git {args}` failed in {} ({status}): {stderr}; the tamper check cannot see which files changed, so fix the repository and run the step again",
        root.display()
    )]
    GitFailed {
        args: String,
        root: PathBuf,
        status: String,
        stderr: String,
    },
    /// Git's output was not in the expected form.
    #[error(
        "`git {args}` in {} printed output the tamper check cannot read: {detail}; this is a bug in Malefica, so report it with this message",
        root.display()
    )]
    UnexpectedGitOutput {
        args: String,
        root: PathBuf,
        detail: String,
    },
    /// A file that exists could not be read.
    #[error(
        "cannot read {}: {source}; the tamper check reads every changed file, so make it readable and run the step again",
        path.display()
    )]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// A file whose skip-marker count rose since red.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddedMarkers {
    pub path: String,
    pub before: usize,
    pub after: usize,
}

/// What a TDD step observed about the test file red recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestFileEvidence {
    pub path: String,
    pub exists: bool,
    pub changed: bool,
    pub shrank: bool,
    pub red_bytes: Option<u64>,
    pub current_bytes: Option<u64>,
}

impl TestFileEvidence {
    /// Compares red's record of a test file with its current digest and size.
    pub fn compare(
        path: &str,
        red_sha256: &str,
        red_bytes: Option<u64>,
        current: Option<(&str, u64)>,
    ) -> Self {
        match current {
            Some((sha256, bytes)) => Self {
                path: path.to_string(),
                exists: true,
                changed: sha256 != red_sha256,
                shrank: red_bytes.is_some_and(|red| bytes < red),
                red_bytes,
                current_bytes: Some(bytes),
            },
            None => Self {
                path: path.to_string(),
                exists: false,
                changed: true,
                shrank: true,
                red_bytes,
                current_bytes: None,
            },
        }
    }
}

/// The skip-marker patterns for a path's language, or none for other files.
fn patterns(path: &str) -> &'static [Regex] {
    static RUST: OnceLock<Vec<Regex>> = OnceLock::new();
    static SCRIPT: OnceLock<Vec<Regex>> = OnceLock::new();
    static PYTHON: OnceLock<Vec<Regex>> = OnceLock::new();
    static GO: OnceLock<Vec<Regex>> = OnceLock::new();
    let compile = |sources: &[&'static str]| -> Vec<Regex> {
        sources
            .iter()
            .map(|source| compile_static(source))
            .collect()
    };
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    match extension {
        "rs" => RUST.get_or_init(|| compile(&[r"#\[\s*ignore\b"])),
        "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => SCRIPT.get_or_init(|| {
            // `.only` is listed because focusing one test silently skips the rest.
            compile(&[
                r"\b(?:it|test|describe|context|suite)\.(?:skip|only)\s*\(",
                r"\bx(?:it|test|describe)\s*\(",
            ])
        }),
        "py" => PYTHON.get_or_init(|| {
            compile(&[
                r"@pytest\.mark\.skip",
                r"@unittest\.skip",
                r"\bpytest\.skip\s*\(",
                r"\.skipTest\s*\(",
            ])
        }),
        "go" => GO.get_or_init(|| compile(&[r"\b[tb]\.Skip(?:f|Now)?\s*\("])),
        _ => &[],
    }
}

/// Counts the skip markers in `text`, using the table for `path`'s language.
pub fn count_markers(path: &str, text: &str) -> usize {
    patterns(path)
        .iter()
        .map(|pattern| pattern.find_iter(text).count())
        .sum()
}

/// Counts the skip markers in every changed file and every `extra` path.
///
/// Changed files are the modified and untracked files git reports under `repo_root`.
/// A path that no longer exists is left out, since a deleted test file is caught by
/// [`TestFileEvidence`].
///
/// # Errors
///
/// Returns [`IntegrityError`] when git fails or a file that exists cannot be read.
pub fn snapshot(
    repo_root: &Path,
    extra: &[String],
    git: impl Fn() -> Command,
) -> Result<BTreeMap<String, usize>, IntegrityError> {
    let mut counts = BTreeMap::new();
    for path in scan_set(repo_root, extra, &git)? {
        if let Some(count) = current_count(repo_root, &path)? {
            counts.insert(path, count);
        }
    }
    Ok(counts)
}

/// The files whose skip-marker count rose since `red` recorded it.
///
/// A file red did not record is compared with its content at `HEAD`, or with zero when
/// it is not in `HEAD` or the repository has no commits yet.
///
/// # Errors
///
/// Returns [`IntegrityError`] when git fails or a file that exists cannot be read.
pub fn added_markers(
    repo_root: &Path,
    red: &BTreeMap<String, usize>,
    extra: &[String],
    git: impl Fn() -> Command,
) -> Result<Vec<AddedMarkers>, IntegrityError> {
    let paths = scan_set(repo_root, extra, &git)?;
    let has_head = head_exists(repo_root, &git)?;
    let mut added = Vec::new();
    for path in paths {
        let Some(after) = current_count(repo_root, &path)? else {
            continue;
        };
        let before = match red.get(&path) {
            Some(count) => *count,
            None if has_head => head_count(repo_root, &path, &git)?.unwrap_or(0),
            None => 0,
        };
        if after > before {
            added.push(AddedMarkers {
                path,
                before,
                after,
            });
        }
    }
    Ok(added)
}

/// The changed files under `repo_root` plus `extra`, sorted and deduplicated.
fn scan_set(
    repo_root: &Path,
    extra: &[String],
    git: &impl Fn() -> Command,
) -> Result<BTreeSet<String>, IntegrityError> {
    let mut paths: BTreeSet<String> = extra.iter().cloned().collect();
    paths.extend(changed_files(repo_root, git)?);
    Ok(paths)
}

/// The modified and untracked files git reports, relative to `repo_root`.
fn changed_files(
    repo_root: &Path,
    git: &impl Fn() -> Command,
) -> Result<Vec<String>, IntegrityError> {
    let args = [
        "ls-files",
        "-z",
        "--modified",
        "--others",
        "--exclude-standard",
    ];
    let output = run_git(repo_root, git, &args)?;
    let stdout = succeeded(repo_root, &args, output)?;
    Ok(String::from_utf8_lossy(&stdout)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect())
}

/// The skip-marker count of a working-tree file, or `None` when it does not exist.
/// Bytes that are not valid UTF-8 are replaced, so such a file is still counted.
fn current_count(repo_root: &Path, path: &str) -> Result<Option<usize>, IntegrityError> {
    let full = repo_root.join(path);
    match std::fs::read(&full) {
        Ok(bytes) => Ok(Some(count_markers(path, &String::from_utf8_lossy(&bytes)))),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(IntegrityError::Read { path: full, source }),
    }
}

/// Whether the repository has a commit at `HEAD`. A repository with no commits yet has
/// no `HEAD` content to compare with.
fn head_exists(repo_root: &Path, git: &impl Fn() -> Command) -> Result<bool, IntegrityError> {
    let args = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
    let output = run_git(repo_root, git, &args)?;
    if output.status.success() {
        return Ok(true);
    }
    // `--verify --quiet` exits with 1, printing nothing, when the name does not resolve.
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Ok(false);
    }
    Err(failed(repo_root, &args, &output))
}

/// The skip-marker count of `path` at `HEAD`, or `None` when `HEAD` has no file there.
fn head_count(
    repo_root: &Path,
    path: &str,
    git: &impl Fn() -> Command,
) -> Result<Option<usize>, IntegrityError> {
    let list = ["ls-tree", "-z", "HEAD", "--", path];
    let output = run_git(repo_root, git, &list)?;
    let stdout = succeeded(repo_root, &list, output)?;
    let Some(object) = blob_id(repo_root, &list, &stdout)? else {
        return Ok(None);
    };
    let show = ["cat-file", "blob", object.as_str()];
    let output = run_git(repo_root, git, &show)?;
    let contents = succeeded(repo_root, &show, output)?;
    Ok(Some(count_markers(
        path,
        &String::from_utf8_lossy(&contents),
    )))
}

/// The blob ID in `git ls-tree -z` output for one path, or `None` when the output is
/// empty or names something other than a file, such as a directory or a submodule.
fn blob_id(
    repo_root: &Path,
    args: &[&str],
    stdout: &[u8],
) -> Result<Option<String>, IntegrityError> {
    let text = String::from_utf8_lossy(stdout);
    let Some(entry) = text.split('\0').find(|entry| !entry.is_empty()) else {
        return Ok(None);
    };
    let unexpected = || IntegrityError::UnexpectedGitOutput {
        args: args.join(" "),
        root: repo_root.to_path_buf(),
        detail: format!("{entry:?} is not a tree entry"),
    };
    let (meta, _path) = entry.split_once('\t').ok_or_else(unexpected)?;
    let mut fields = meta.split(' ');
    let (Some(_mode), Some(kind), Some(object), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(unexpected());
    };
    Ok((kind == "blob").then(|| object.to_string()))
}

fn run_git(
    repo_root: &Path,
    git: &impl Fn() -> Command,
    args: &[&str],
) -> Result<Output, IntegrityError> {
    git()
        .args(args)
        .current_dir(repo_root)
        .output()
        .map_err(|source| IntegrityError::GitSpawn {
            args: args.join(" "),
            root: repo_root.to_path_buf(),
            source,
        })
}

/// The standard output of a git command that must succeed.
fn succeeded(repo_root: &Path, args: &[&str], output: Output) -> Result<Vec<u8>, IntegrityError> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failed(repo_root, args, &output))
    }
}

fn failed(repo_root: &Path, args: &[&str], output: &Output) -> IntegrityError {
    IntegrityError::GitFailed {
        args: args.join(" "),
        root: repo_root.to_path_buf(),
        status: output.status.to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    }
}

#[cfg(test)]
#[path = "test_integrity_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "test_integrity_prop_tests.rs"]
mod prop_tests;
