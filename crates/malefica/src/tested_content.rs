//! The tested content: every file that differs from `HEAD`, with its git blob ID.
//!
//! The evidence-record decision binds evidence to content. Together, `HEAD` and the
//! tested content say exactly what a command ran against: every file that differs from
//! `HEAD` (modified, added, deleted, or untracked and not ignored), each with the ID
//! git would give it. Files under `.malefica/` are left out, so the record and its
//! slices never appear in their own tested content. A run records it when its command
//! starts and again when it ends, and one whose content changed in between never counts
//! as passing (the many-agents decision).
//!
//! Git decides every ID, so Malefica agrees with the user's git:
//!
//! - a regular file's ID comes from `git hash-object`, which applies the project's
//!   filters (line endings, LFS) as `git add` would;
//! - a symbolic link's ID is the ID of its target text, which is what git commits,
//!   because `git hash-object` would read the file the link points to;
//! - a submodule's ID is its checked-out commit, which is what git records for it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use thiserror::Error;

use crate::record_entry::{ObjectId, TestedFile};

/// The directory whose files are never tested content.
const WORKSPACE_PREFIX: &str = ".malefica/";

/// A failure to find the tested content.
#[derive(Debug, Error)]
pub enum ContentError {
    /// git could not be run.
    #[error(
        "cannot run git in {}: {source}; Malefica needs git, so check that it is installed and on PATH",
        dir.display()
    )]
    Spawn {
        dir: PathBuf,
        #[source]
        source: io::Error,
    },
    /// git failed or printed something Malefica cannot read.
    #[error(
        "`git {command}` failed in {}: {detail}; check that the repository is not damaged with `git fsck`",
        dir.display()
    )]
    Git {
        command: String,
        dir: PathBuf,
        detail: String,
    },
    /// A path that is not UTF-8, which the record cannot hold.
    #[error(
        "the path {path:?} is not UTF-8, and the evidence record holds only UTF-8 paths; rename the file"
    )]
    NonUtf8Path { path: String },
    /// A file that could not be inspected.
    #[error("cannot inspect `{}`: {source}; check its permissions", path.display())]
    Inspect {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// The tested content of the worktree at `repo_root`, sorted by path.
///
/// # Errors
///
/// Returns [`ContentError`] when git cannot be run or fails, a changed path is not
/// UTF-8, or a changed file cannot be inspected.
pub fn tested_content(
    repo_root: &Path,
    git: impl Fn() -> Command,
) -> Result<Vec<TestedFile>, ContentError> {
    let runner = Runner {
        root: repo_root,
        git: &git,
    };
    let base = match runner.head()? {
        Some(head) => head,
        None => runner.empty_tree()?,
    };
    let mut paths = BTreeSet::new();
    let tracked = runner.run(
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--ignore-submodules=dirty",
            base.as_str(),
            "--",
        ],
        None,
    )?;
    let untracked = runner.run(
        &["ls-files", "--others", "--exclude-standard", "-z", "--"],
        None,
    )?;
    for raw in tracked
        .split(|byte| *byte == 0)
        .chain(untracked.split(|byte| *byte == 0))
    {
        if raw.is_empty() {
            continue;
        }
        let path = std::str::from_utf8(raw).map_err(|_| ContentError::NonUtf8Path {
            path: String::from_utf8_lossy(raw).into_owned(),
        })?;
        // `ls-files` names a nested repository with a trailing slash.
        let path = path.strip_suffix('/').unwrap_or(path);
        if !path.starts_with(WORKSPACE_PREFIX) {
            paths.insert(path.to_string());
        }
    }
    runner.identify(paths)
}

/// The ID git would commit for each of `paths` in the worktree at `repo_root`, or
/// `None` for a path that does not exist, sorted by path. IDs come from git, as for the
/// tested content.
///
/// # Errors
///
/// Returns [`ContentError`] when git cannot be run or fails, or a file cannot be
/// inspected.
pub fn identify(
    repo_root: &Path,
    paths: &[String],
    git: impl Fn() -> Command,
) -> Result<Vec<TestedFile>, ContentError> {
    let runner = Runner {
        root: repo_root,
        git: &git,
    };
    runner.identify(paths.iter().cloned().collect())
}

/// The paths whose ID differs between two tested contents, including paths in only
/// one of them, sorted.
pub fn changed_paths(start: &[TestedFile], end: &[TestedFile]) -> Vec<String> {
    let index = |files: &[TestedFile]| -> BTreeMap<String, Option<ObjectId>> {
        files
            .iter()
            .map(|file| (file.path.clone(), file.blob.clone()))
            .collect()
    };
    let (start, end) = (index(start), index(end));
    let paths: BTreeSet<&String> = start.keys().chain(end.keys()).collect();
    paths
        .into_iter()
        .filter(|path| start.get(*path) != end.get(*path))
        .cloned()
        .collect()
}

struct Runner<'a, G> {
    root: &'a Path,
    git: &'a G,
}

impl<G: Fn() -> Command> Runner<'_, G> {
    /// Runs git in the repository root, feeding `input` to its standard input, and
    /// returns its standard output.
    fn run(&self, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, ContentError> {
        let output = self.output(self.root, args, input)?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(self.failed(args, &output))
        }
    }

    fn output(
        &self,
        dir: &Path,
        args: &[&str],
        input: Option<&[u8]>,
    ) -> Result<Output, ContentError> {
        let spawn_error = |source| ContentError::Spawn {
            dir: dir.to_path_buf(),
            source,
        };
        let mut child = (self.git)()
            .args(args)
            .current_dir(dir)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(spawn_error)?;
        if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
            // Write on another thread, so a child that writes a lot before reading
            // everything cannot deadlock against a full pipe.
            let input = input.to_vec();
            let writer = std::thread::spawn(move || stdin.write_all(&input));
            let output = child.wait_with_output().map_err(spawn_error)?;
            let written = writer
                .join()
                .map_err(|_| spawn_error(io::Error::other("the stdin writer panicked")))?;
            match written {
                Ok(()) => {}
                // git closed its input before reading all of it, as a git that fails
                // early does. Its exit status and output say what happened, and every
                // caller judges both, so the closed pipe is not an error of its own
                // (#155).
                Err(error) if error.kind() == io::ErrorKind::BrokenPipe => {}
                Err(error) => return Err(spawn_error(error)),
            }
            return Ok(output);
        }
        child.wait_with_output().map_err(spawn_error)
    }

    fn failed(&self, args: &[&str], output: &Output) -> ContentError {
        ContentError::Git {
            command: args.join(" "),
            dir: self.root.to_path_buf(),
            detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        }
    }

    /// `HEAD`, or `None` when the repository has no commits yet.
    fn head(&self) -> Result<Option<ObjectId>, ContentError> {
        let args = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
        let output = self.output(self.root, &args, None)?;
        if output.status.success() {
            return self.object_id(&args, &output.stdout).map(Some);
        }
        // `--quiet` makes a missing HEAD exit 1 with no output. Anything else is an error.
        if output.status.code() == Some(1) && output.stderr.is_empty() {
            Ok(None)
        } else {
            Err(self.failed(&args, &output))
        }
    }

    /// The ID of the empty tree in this repository's object format.
    fn empty_tree(&self) -> Result<ObjectId, ContentError> {
        let args = ["hash-object", "-t", "tree", "--stdin"];
        let stdout = self.run(&args, Some(b""))?;
        self.object_id(&args, &stdout)
    }

    fn object_id(&self, args: &[&str], stdout: &[u8]) -> Result<ObjectId, ContentError> {
        let text = String::from_utf8_lossy(stdout);
        ObjectId::parse(text.trim()).ok_or_else(|| ContentError::Git {
            command: args.join(" "),
            dir: self.root.to_path_buf(),
            detail: format!("printed {:?}, not an object ID", text.trim()),
        })
    }

    /// The ID git would commit for each path, or `None` for a path that is gone.
    fn identify(&self, paths: BTreeSet<String>) -> Result<Vec<TestedFile>, ContentError> {
        let mut ids: BTreeMap<String, Option<ObjectId>> = BTreeMap::new();
        let mut regular = Vec::new();
        for path in paths {
            let full = self.root.join(&path);
            let inspect = |source| ContentError::Inspect {
                path: full.clone(),
                source,
            };
            let metadata = match fs::symlink_metadata(&full) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    ids.insert(path, None);
                    continue;
                }
                Err(source) => return Err(inspect(source)),
            };
            if metadata.file_type().is_symlink() {
                let target = fs::read_link(&full).map_err(inspect)?;
                let id = self.hash_bytes(target.as_os_str().as_bytes())?;
                ids.insert(path, Some(id));
            } else if metadata.is_dir() {
                // A directory where git expects a file or a commit: a submodule or a
                // nested repository when it has its own `.git`, which git records as
                // its checked-out commit, and otherwise a removed file whose new
                // contents git lists on their own.
                if fs::symlink_metadata(full.join(".git")).is_ok() {
                    if let Some(commit) = self.submodule_commit(&full)? {
                        ids.insert(path, Some(commit));
                    }
                } else {
                    ids.insert(path, None);
                }
            } else {
                regular.push(path);
            }
        }
        for (path, id) in self.hash_files(regular)? {
            ids.insert(path, Some(id));
        }
        Ok(ids
            .into_iter()
            .map(|(path, blob)| TestedFile { path, blob })
            .collect())
    }

    /// The blob IDs of regular files, through git's filters.
    fn hash_files(&self, paths: Vec<String>) -> Result<Vec<(String, ObjectId)>, ContentError> {
        // `--stdin-paths` reads one path per line, so a path with a newline is hashed
        // on its own.
        let (batched, single): (Vec<String>, Vec<String>) =
            paths.into_iter().partition(|path| !path.contains('\n'));
        let mut ids = Vec::new();
        if !batched.is_empty() {
            let input: Vec<u8> = batched
                .iter()
                .flat_map(|path| path.bytes().chain(std::iter::once(b'\n')))
                .collect();
            let args = ["hash-object", "--stdin-paths"];
            let stdout = self.run(&args, Some(&input))?;
            let printed: Vec<ObjectId> = String::from_utf8_lossy(&stdout)
                .lines()
                .map(|line| self.object_id(&args, line.as_bytes()))
                .collect::<Result<_, _>>()?;
            if printed.len() != batched.len() {
                return Err(ContentError::Git {
                    command: args.join(" "),
                    dir: self.root.to_path_buf(),
                    detail: format!("printed {} IDs for {} paths", printed.len(), batched.len()),
                });
            }
            ids.extend(batched.into_iter().zip(printed));
        }
        for path in single {
            let path_arg = format!("--path={path}");
            let args = ["hash-object", path_arg.as_str(), "--", path.as_str()];
            let stdout = self.run(&args, None)?;
            let id = self.object_id(&args, &stdout)?;
            ids.push((path, id));
        }
        Ok(ids)
    }

    /// The blob ID of `bytes`, with no filters, as git stores a link's target.
    fn hash_bytes(&self, bytes: &[u8]) -> Result<ObjectId, ContentError> {
        let args = ["hash-object", "--stdin"];
        let stdout = self.run(&args, Some(bytes))?;
        self.object_id(&args, &stdout)
    }

    /// The commit a submodule or nested repository has checked out, or `None` when it
    /// has none, because git cannot commit it then.
    fn submodule_commit(&self, dir: &Path) -> Result<Option<ObjectId>, ContentError> {
        let args = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
        let output = self.output(dir, &args, None)?;
        if output.status.success() {
            self.object_id(&args, &output.stdout).map(Some)
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
#[path = "tested_content_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tested_content_prop_tests.rs"]
mod prop_tests;
