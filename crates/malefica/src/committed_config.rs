//! Reads Malefica's settings, `.malefica/config/`, as committed at one commit.
//!
//! Settings come only from a commit, never from the working tree (the evidence-slices
//! decision), and the commit is the base the developer chose (the
//! settings-from-the-base decision). Choosing the base is not this module's job:
//! callers pass the commit, and this module reads exactly that commit's tree through
//! git, so git's view of the content is the one Malefica judges by.
//!
//! The settings directory is input an agent can write, so it is read strictly: only
//! regular files, a bounded number of them, each of bounded size.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use thiserror::Error;

use crate::file_class::{FileClass, FileClasses};
use crate::gates_config::{self, GATES_FILE, GatesConfig};
use crate::rules_config::{self, RULES_FILE, RulesConfig};

/// The settings directory, relative to the repository root.
pub const CONFIG_DIR: &str = ".malefica/config";

/// The most files the settings directory may hold.
pub const MAX_CONFIG_FILES: usize = 64;

/// The largest settings file, in bytes.
pub const MAX_CONFIG_FILE_BYTES: u64 = 256 * 1024;

/// The settings directory as committed at one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedConfig {
    /// The full ID of the commit the settings were read from.
    pub commit: String,
    /// The git tree ID of `.malefica/config/` at that commit. The pull-request-check
    /// decision's results and the evidence-record decision's `config` digest describe
    /// the settings through it.
    pub tree: String,
    /// Each file's path below `.malefica/config/`, with its bytes.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl CommittedConfig {
    /// The gates and rules these settings hold, or why they cannot be used.
    ///
    /// # Errors
    ///
    /// Returns every problem in plain words when `gates.toml` is missing, or when
    /// `gates.toml` or `rules.toml` does not parse.
    pub fn settings(&self) -> Result<(GatesConfig, RulesConfig), String> {
        let Some(bytes) = self.files.get(GATES_FILE) else {
            return Err(format!(
                "{CONFIG_DIR}/ at commit {} has no {GATES_FILE}",
                self.commit
            ));
        };
        let gates = gates_config::parse(bytes).map_err(|error| format!("{CONFIG_DIR}/{error}"))?;
        let rules = match self.files.get(RULES_FILE) {
            None => RulesConfig::default(),
            Some(bytes) => rules_config::parse(bytes, |path| self.files.contains_key(path))
                .map_err(|error| format!("{CONFIG_DIR}/{error}"))?,
        };
        Ok((gates, rules))
    }

    /// The paths among `paths` that `classes`, the base's file classes, judge as
    /// implementation and these settings' classes do not: what these settings would
    /// move out of the edit and commit checks once merged (the gates-configuration
    /// decision).
    ///
    /// # Errors
    ///
    /// Returns why, in plain words, when these settings cannot be read.
    pub fn moved_out_of_implementation<'a>(
        &self,
        classes: &FileClasses,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<Vec<String>, String> {
        let (gates, _) = self.settings()?;
        let theirs = gates.files();
        Ok(paths
            .into_iter()
            .filter(|path| {
                matches!(classes.classify(path), Ok(FileClass::Implementation))
                    && !matches!(theirs.classify(path), Ok(FileClass::Implementation))
            })
            .map(str::to_string)
            .collect())
    }
}

/// A failure to read the committed settings.
#[derive(Debug, Error)]
pub enum ConfigReadError {
    /// The commit was not given as a full object ID.
    #[error(
        "`{given}` is not a full commit ID; Malefica reads settings only from a resolved commit, so pass the commit's 40- or 64-character ID"
    )]
    NotACommitId { given: String },
    /// The repository has no such commit.
    #[error(
        "commit {commit} is not in this repository; fetch it, or choose another base with `malefica trust --base`"
    )]
    UnknownCommit { commit: String },
    /// Git could not be started.
    #[error(
        "cannot run `git {args}` in {}: {source}; Malefica needs git, so check that it is installed and on PATH",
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
        "`git {args}` failed in {} ({status}): {stderr}; fix the repository and try again",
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
        "`git {args}` printed output Malefica cannot read: {detail}; this is a bug in Malefica, so report it with this message"
    )]
    UnexpectedGitOutput { args: String, detail: String },
    /// The settings directory holds something other than a regular file.
    #[error(
        "{CONFIG_DIR}/{path} at commit {commit} is a {kind}, not a regular file; settings must be plain files, so replace it with one"
    )]
    NotARegularFile {
        commit: String,
        path: String,
        kind: String,
    },
    /// `.malefica/config` is a file or a link, not a directory.
    #[error(
        "{CONFIG_DIR} at commit {commit} is a {kind}, not a directory; settings live in files under {CONFIG_DIR}/, so replace it with a directory"
    )]
    NotADirectory { commit: String, kind: String },
    /// The settings directory holds too many files.
    #[error(
        "{CONFIG_DIR} at commit {commit} holds {count} files, more than the {MAX_CONFIG_FILES} allowed; remove the files Malefica does not use"
    )]
    TooManyFiles { commit: String, count: usize },
    /// A settings file is too large.
    #[error(
        "{CONFIG_DIR}/{path} at commit {commit} is {bytes} bytes, more than the {MAX_CONFIG_FILE_BYTES} allowed; settings files are small, so shorten it"
    )]
    FileTooLarge {
        commit: String,
        path: String,
        bytes: u64,
    },
}

/// One entry of `git ls-tree -r -l -z` output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TreeEntry {
    pub mode: String,
    pub kind: String,
    pub object: String,
    pub size: Option<u64>,
    pub path: String,
}

/// Reads `.malefica/config/` as committed at `commit`, or `None` when that commit has
/// no settings directory, which means Malefica is not configured there (the
/// settings-from-the-base decision).
///
/// # Errors
///
/// Returns [`ConfigReadError`] when `commit` is not a full ID in this repository, when
/// git fails, or when the settings directory holds anything but a bounded number of
/// regular files of bounded size.
pub fn read_at(
    repo_root: &Path,
    commit: &str,
    git: impl Fn() -> Command,
) -> Result<Option<CommittedConfig>, ConfigReadError> {
    if !is_full_object_id(commit) {
        return Err(ConfigReadError::NotACommitId {
            given: commit.to_string(),
        });
    }
    let commit = resolve_commit(repo_root, commit, &git)?;
    let list_args = [
        "ls-tree",
        "-r",
        "-l",
        "-z",
        "--full-tree",
        commit.as_str(),
        "--",
        CONFIG_DIR,
    ];
    let listing = succeeded(repo_root, &list_args, run(repo_root, &git, &list_args)?)?;
    let entries = parse_ls_tree(&list_args, &listing)?;
    if entries.is_empty() {
        return Ok(None);
    }
    if entries.len() > MAX_CONFIG_FILES {
        return Err(ConfigReadError::TooManyFiles {
            commit,
            count: entries.len(),
        });
    }
    let prefix = format!("{CONFIG_DIR}/");
    let mut files = BTreeMap::new();
    for entry in entries {
        if entry.path == CONFIG_DIR {
            return Err(ConfigReadError::NotADirectory {
                commit,
                kind: describe(&entry),
            });
        }
        let Some(path) = entry.path.strip_prefix(&prefix).map(str::to_string) else {
            return Err(ConfigReadError::UnexpectedGitOutput {
                args: list_args.join(" "),
                detail: format!("{:?} is outside {CONFIG_DIR}", entry.path),
            });
        };
        if !(entry.kind == "blob" && (entry.mode == "100644" || entry.mode == "100755")) {
            return Err(ConfigReadError::NotARegularFile {
                commit,
                path,
                kind: describe(&entry),
            });
        }
        let bytes = entry
            .size
            .ok_or_else(|| ConfigReadError::UnexpectedGitOutput {
                args: list_args.join(" "),
                detail: format!("{CONFIG_DIR}/{path} has no size"),
            })?;
        if bytes > MAX_CONFIG_FILE_BYTES {
            return Err(ConfigReadError::FileTooLarge {
                commit,
                path,
                bytes,
            });
        }
        let blob_args = ["cat-file", "blob", entry.object.as_str()];
        let contents = succeeded(repo_root, &blob_args, run(repo_root, &git, &blob_args)?)?;
        files.insert(path, contents);
    }
    let tree_spec = format!("{commit}:{CONFIG_DIR}");
    let tree_args = ["rev-parse", "--verify", tree_spec.as_str()];
    let tree_output = succeeded(repo_root, &tree_args, run(repo_root, &git, &tree_args)?)?;
    let tree = String::from_utf8_lossy(&tree_output).trim().to_string();
    if !is_full_object_id(&tree) {
        return Err(ConfigReadError::UnexpectedGitOutput {
            args: tree_args.join(" "),
            detail: format!("{tree:?} is not a tree ID"),
        });
    }
    Ok(Some(CommittedConfig {
        commit,
        tree,
        files,
    }))
}

/// The full ID of the commit `HEAD` names, or `None` when the repository has no
/// commits yet.
///
/// # Errors
///
/// Returns [`ConfigReadError`] when git cannot run or fails, or prints something that
/// is not a commit ID.
pub fn head_commit(
    repo_root: &Path,
    git: impl Fn() -> Command,
) -> Result<Option<String>, ConfigReadError> {
    let args = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
    let output = run(repo_root, &git, &args)?;
    // `--quiet` makes a missing HEAD exit 1 with no output. Anything else is an error.
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Ok(None);
    }
    let stdout = succeeded(repo_root, &args, output)?;
    let head = String::from_utf8_lossy(&stdout).trim().to_string();
    if is_full_object_id(&head) {
        Ok(Some(head))
    } else {
        Err(ConfigReadError::UnexpectedGitOutput {
            args: args.join(" "),
            detail: format!("{head:?} is not a commit ID"),
        })
    }
}

/// Whether `text` is a full SHA-1 or SHA-256 object ID in lowercase hexadecimal.
/// Requiring one keeps a reference name, or anything git could read as an option, out
/// of every git command this module runs.
pub fn is_full_object_id(text: &str) -> bool {
    (text.len() == 40 || text.len() == 64)
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The full ID of `commit` as git resolves it, or [`ConfigReadError::UnknownCommit`].
fn resolve_commit(
    repo_root: &Path,
    commit: &str,
    git: &impl Fn() -> Command,
) -> Result<String, ConfigReadError> {
    let spec = format!("{commit}^{{commit}}");
    let args = ["rev-parse", "--verify", "--quiet", spec.as_str()];
    let output = run(repo_root, git, &args)?;
    if output.status.code() == Some(1) && output.stderr.is_empty() {
        return Err(ConfigReadError::UnknownCommit {
            commit: commit.to_string(),
        });
    }
    let stdout = succeeded(repo_root, &args, output)?;
    let resolved = String::from_utf8_lossy(&stdout).trim().to_string();
    if is_full_object_id(&resolved) {
        Ok(resolved)
    } else {
        Err(ConfigReadError::UnexpectedGitOutput {
            args: args.join(" "),
            detail: format!("{resolved:?} is not a commit ID"),
        })
    }
}

/// Parses `git ls-tree -r -l -z` output: `<mode> SP <type> SP <object> SP+ <size> TAB
/// <path> NUL`, where the size is `-` for anything that is not a blob.
pub(crate) fn parse_ls_tree(
    args: &[&str],
    output: &[u8],
) -> Result<Vec<TreeEntry>, ConfigReadError> {
    let unexpected = |detail: String| ConfigReadError::UnexpectedGitOutput {
        args: args.join(" "),
        detail,
    };
    let mut entries = Vec::new();
    for record in output
        .split(|byte| *byte == 0)
        .filter(|record| !record.is_empty())
    {
        let text = std::str::from_utf8(record)
            .map_err(|_| unexpected("a tree entry is not UTF-8".to_string()))?;
        let (meta, path) = text
            .split_once('\t')
            .ok_or_else(|| unexpected(format!("{text:?} has no tab")))?;
        let mut fields = meta.split_whitespace();
        let (Some(mode), Some(kind), Some(object), Some(size), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err(unexpected(format!(
                "{meta:?} is not `mode type object size`"
            )));
        };
        let size = match size {
            "-" => None,
            digits => Some(
                digits
                    .parse::<u64>()
                    .map_err(|_| unexpected(format!("{digits:?} is not a size")))?,
            ),
        };
        if path.is_empty() {
            return Err(unexpected(format!("{text:?} has no path")));
        }
        entries.push(TreeEntry {
            mode: mode.to_string(),
            kind: kind.to_string(),
            object: object.to_string(),
            size,
            path: path.to_string(),
        });
    }
    Ok(entries)
}

/// A plain description of a tree entry that is not a regular file.
fn describe(entry: &TreeEntry) -> String {
    match (entry.mode.as_str(), entry.kind.as_str()) {
        ("120000", _) => "symbolic link".to_string(),
        ("160000", _) | (_, "commit") => "submodule".to_string(),
        (_, "blob") => "file".to_string(),
        (mode, kind) => format!("{kind} with mode {mode}"),
    }
}

fn run(
    repo_root: &Path,
    git: &impl Fn() -> Command,
    args: &[&str],
) -> Result<Output, ConfigReadError> {
    git()
        .args(args)
        .current_dir(repo_root)
        .output()
        .map_err(|source| ConfigReadError::GitSpawn {
            args: args.join(" "),
            root: repo_root.to_path_buf(),
            source,
        })
}

fn succeeded(repo_root: &Path, args: &[&str], output: Output) -> Result<Vec<u8>, ConfigReadError> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(ConfigReadError::GitFailed {
            args: args.join(" "),
            root: repo_root.to_path_buf(),
            status: output.status.to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        })
    }
}

#[cfg(test)]
#[path = "committed_config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "committed_config_prop_tests.rs"]
mod prop_tests;
