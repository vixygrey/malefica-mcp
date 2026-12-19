//! Whether Malefica's git hooks run in a repository (the evidence-slices decision rule 4, the evidence-slices decision; #12
//! decisions 1 and 13).
//!
//! `malefica init` installs its hook scripts in `<git common dir>/malefica/hooks/` and
//! points `core.hooksPath` there, so every worktree shares them. A project with its own
//! hook manager calls `malefica hook <name>` from it instead. For each hook this reports
//! one of:
//!
//! - **active**: the hook git runs, from the directory `git rev-parse --git-path hooks`
//!   names, is executable and calls `malefica hook <name>` itself;
//! - **through a manager**: git's hook is executable, and a husky, lefthook, or
//!   pre-commit configuration calls `malefica hook <name>`;
//! - **inactive**: the hook is installed or configured, but git does not run it, with
//!   why;
//! - **missing**: nothing calls it.
//!
//! The checks read files for the text `malefica hook <name>`, so they can be wrong: a
//! manager's configuration that names the command in a disabled entry counts. They
//! never run a hook.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

/// Malefica's hooks, in the order git runs them for a commit and a push.
pub const HOOKS: [&str; 4] = ["pre-commit", "commit-msg", "post-commit", "pre-push"];

/// The hook managers whose configuration can call Malefica's hooks, each with the
/// files it reads, relative to the worktree root. husky's file is per hook.
const MANAGERS: &[(&str, &[&str])] = &[
    ("husky", &[".husky/{hook}"]),
    (
        "lefthook",
        &[
            "lefthook.yml",
            ".lefthook.yml",
            "lefthook.yaml",
            ".lefthook.yaml",
        ],
    ),
    ("pre-commit", &[".pre-commit-config.yaml"]),
];

/// How one hook stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookState {
    /// git's hook calls `malefica hook <name>` itself.
    Active,
    /// git's hook runs a manager whose configuration calls it.
    ThroughManager { manager: &'static str },
    /// It is installed or configured, but git does not run it, and why.
    Inactive { reason: String },
    /// Nothing calls it.
    Missing,
}

/// One hook and how it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookStatus {
    pub name: &'static str,
    pub state: HookState,
}

impl HookStatus {
    /// Whether git runs Malefica's hook, directly or through a manager.
    pub fn runs(&self) -> bool {
        matches!(
            self.state,
            HookState::Active | HookState::ThroughManager { .. }
        )
    }

    /// What is lost while the hook does not run, and what to do, or `None` when it runs.
    pub fn warning(&self) -> Option<String> {
        let lost = match self.name {
            "pre-commit" => "commits are not checked and carry no evidence slice",
            "commit-msg" => "commits get no `Malefica-Record` trailer",
            "post-commit" => "a partial commit's evidence slice drops out of the index",
            _ => "pushes are not checked before they leave the machine",
        };
        let why = match &self.state {
            HookState::Active | HookState::ThroughManager { .. } => return None,
            HookState::Inactive { reason } => format!(" ({reason})"),
            HookState::Missing => String::new(),
        };
        Some(format!(
            "Malefica's {name} hook does not run here{why}, so {lost}; run `malefica init`, which installs it or says what to add to your hook manager",
            name = self.name
        ))
    }
}

/// A hook state Malefica could not read.
#[derive(Debug, Error)]
pub enum HookStatusError {
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository",
        root.display()
    )]
    Git {
        args: String,
        root: PathBuf,
        detail: String,
    },
}

/// Where `malefica init` installs the hook scripts: `<git common dir>/malefica/hooks`.
///
/// # Errors
///
/// Returns [`HookStatusError`] when git cannot name the common directory.
pub fn hooks_dir(root: &Path, git: impl Fn() -> Command) -> Result<PathBuf, HookStatusError> {
    let common = git_path(
        root,
        &git,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Ok(common.join("malefica").join("hooks"))
}

/// How each of [`HOOKS`] stands in the repository at `root`.
///
/// # Errors
///
/// Returns [`HookStatusError`] when git cannot name the hook directories.
pub fn hook_status(
    root: &Path,
    git: impl Fn() -> Command,
) -> Result<Vec<HookStatus>, HookStatusError> {
    let active_dir = git_path(
        root,
        &git,
        &["rev-parse", "--path-format=absolute", "--git-path", "hooks"],
    )?;
    let installed_dir = hooks_dir(root, &git)?;
    Ok(HOOKS
        .iter()
        .map(|&name| HookStatus {
            name,
            state: state(root, &active_dir, &installed_dir, name),
        })
        .collect())
}

fn state(root: &Path, active_dir: &Path, installed_dir: &Path, name: &str) -> HookState {
    let call = format!("malefica hook {name}");
    let active = active_dir.join(name);
    let runs = is_executable(&active);
    if runs && mentions(&active, &call) {
        return HookState::Active;
    }
    for (manager, files) in MANAGERS {
        let configured = files
            .iter()
            .map(|file| root.join(file.replace("{hook}", name)))
            .any(|file| mentions(&file, &call));
        if configured {
            return if runs {
                HookState::ThroughManager { manager }
            } else {
                HookState::Inactive {
                    reason: format!(
                        "the {manager} configuration calls it, but git has no {name} hook to run {manager}"
                    ),
                }
            };
        }
    }
    let installed = installed_dir.join(name);
    if mentions(&installed, &call) {
        return HookState::Inactive {
            reason: format!(
                "it is installed in {}, but git runs hooks from {}",
                installed_dir.display(),
                active_dir.display()
            ),
        };
    }
    if active.exists() && mentions(&active, &call) {
        return HookState::Inactive {
            reason: format!("{} calls it, but is not executable", active.display()),
        };
    }
    HookState::Missing
}

/// Whether the file at `path` holds `text`. A file that cannot be read holds nothing.
fn mentions(path: &Path, text: &str) -> bool {
    fs::read(path).is_ok_and(|bytes| {
        bytes
            .windows(text.len())
            .any(|window| window == text.as_bytes())
    })
}

/// Whether `path` is a regular file, or a link to one, that someone may execute.
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// The path a `git rev-parse` call prints.
fn git_path(
    root: &Path,
    git: &impl Fn() -> Command,
    args: &[&str],
) -> Result<PathBuf, HookStatusError> {
    let failed = |detail: String| HookStatusError::Git {
        args: args.join(" "),
        root: root.to_path_buf(),
        detail,
    };
    let output = git()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    let text = String::from_utf8(output.stdout)
        .map_err(|_| failed("it printed a path that is not UTF-8".to_string()))?;
    Ok(PathBuf::from(text.trim_end_matches(['\n', '\r'])))
}

#[cfg(test)]
#[path = "hook_status_tests.rs"]
mod tests;
