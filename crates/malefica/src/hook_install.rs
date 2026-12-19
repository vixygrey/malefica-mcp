//! Installing Malefica's git hooks, or saying how to add them to the hook manager a
//! project already uses (the evidence-slices decision; #12 decisions 1 to 3).
//!
//! With no hook manager in use, `malefica init` writes one small script per hook in
//! `<git common dir>/malefica/hooks/` and points `core.hooksPath` there, in the
//! repository's own configuration. The scripts are never committed, every worktree
//! shares them, and the host's edit tools cannot reach them, because `.git/` is
//! protected. Each script runs `malefica hook <name>`, and refuses when `malefica` is
//! not on `PATH`, so a missing install never skips a check.
//!
//! A hook manager is in use when the root holds `.husky/`, a lefthook configuration,
//! or `.pre-commit-config.yaml`; failing those, when `core.hooksPath` names another
//! directory, or, while it is unset, when git's own hook directory holds a hook that is
//! not one of git's samples. Then `init` changes nothing, and [`manager_lines`] gives
//! the exact lines to add.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::hook_status::{HOOKS, hooks_dir};

/// The lefthook configuration files, as lefthook looks for them.
pub const LEFTHOOK_FILES: [&str; 4] = [
    "lefthook.yml",
    ".lefthook.yml",
    "lefthook.yaml",
    ".lefthook.yaml",
];

/// A hook manager a project already uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Manager {
    /// `core.hooksPath` names a directory that is not Malefica's.
    HooksPath { dir: PathBuf },
    /// husky, from `.husky/`.
    Husky,
    /// lefthook, from its configuration file.
    Lefthook { file: &'static str },
    /// The pre-commit framework, from `.pre-commit-config.yaml`.
    PreCommit,
    /// Hooks in git's own hook directory that are not git's samples.
    GitHooks { dir: PathBuf, hooks: Vec<String> },
}

impl Manager {
    /// The manager's name for people.
    pub fn describe(&self) -> String {
        match self {
            Self::HooksPath { dir } => format!(
                "the hook directory `core.hooksPath` names, {}",
                dir.display()
            ),
            Self::Husky => "husky (`.husky/`)".to_string(),
            Self::Lefthook { file } => format!("lefthook (`{file}`)"),
            Self::PreCommit => "the pre-commit framework (`.pre-commit-config.yaml`)".to_string(),
            Self::GitHooks { dir, hooks } => format!(
                "the hooks already in {} ({})",
                dir.display(),
                hooks.join(", ")
            ),
        }
    }
}

/// A hook setup Malefica could not read or write.
#[derive(Debug, Error)]
pub enum HookInstallError {
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository, then run `malefica init` again",
        root.display()
    )]
    Git {
        args: String,
        root: PathBuf,
        detail: String,
    },
    #[error(
        "cannot {operation} {}: {source}; check the permissions of the repository's git directory, then run `malefica init` again",
        path.display()
    )]
    Io {
        operation: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "{} is a link or not a regular file, so Malefica does not write its hook there; remove it, then run `malefica init` again",
        path.display()
    )]
    NotRegular { path: PathBuf },
}

/// The hook managers in use in the repository at `root`.
///
/// # Errors
///
/// Returns [`HookInstallError`] when git cannot name its directories or settings, or
/// git's hook directory cannot be listed.
pub fn managers(
    root: &Path,
    git: impl Fn() -> Command + Copy,
) -> Result<Vec<Manager>, HookInstallError> {
    let mut named = Vec::new();
    if root.join(".husky").is_dir() {
        named.push(Manager::Husky);
    }
    if let Some(file) = LEFTHOOK_FILES
        .into_iter()
        .find(|file| root.join(file).is_file())
    {
        named.push(Manager::Lefthook { file });
    }
    if root.join(".pre-commit-config.yaml").is_file() {
        named.push(Manager::PreCommit);
    }
    // A named manager owns the hook directory it installs into, so its own lines are
    // the ones to add, not lines for the scripts it generated.
    if !named.is_empty() {
        return Ok(named);
    }
    match hooks_path(root, git)? {
        Some(dir) if same_dir(&dir, &malefica_dir(root, git)?) => Ok(Vec::new()),
        Some(dir) => Ok(vec![Manager::HooksPath { dir }]),
        // git runs hooks from its own directory only while `core.hooksPath` is unset.
        None => {
            let dir = common_dir(root, git)?.join("hooks");
            let hooks = own_hooks(&dir)?;
            Ok(if hooks.is_empty() {
                Vec::new()
            } else {
                vec![Manager::GitHooks { dir, hooks }]
            })
        }
    }
}

/// The names in git's hook directory `dir` that are not git's samples, sorted.
fn own_hooks(dir: &Path) -> Result<Vec<String>, HookInstallError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(HookInstallError::Io {
                operation: "list",
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    let mut hooks = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| HookInstallError::Io {
            operation: "list",
            path: dir.to_path_buf(),
            source,
        })?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".sample") {
            hooks.push(name);
        }
    }
    hooks.sort();
    Ok(hooks)
}

/// The script Malefica installs for the hook `name`.
pub fn script(name: &str) -> String {
    format!(
        "#!/bin/sh\n\
         # Malefica's {name} hook, installed by `malefica init`. It runs the check\n\
         # and never skips it: without Malefica on PATH, git's {name} step fails.\n\
         if ! command -v malefica >/dev/null 2>&1; then\n\
         \x20   echo \"malefica: Malefica is not on PATH, so its {name} hook cannot run; install Malefica or add it to PATH, then try again\" >&2\n\
         \x20   exit 1\n\
         fi\n\
         exec malefica hook {name} \"$@\"\n"
    )
}

/// What [`install`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// Where the scripts are.
    pub dir: PathBuf,
    /// The hooks whose script was written or rewritten, in [`HOOKS`] order.
    pub written: Vec<&'static str>,
    /// Whether `core.hooksPath` was set, rather than already pointing there.
    pub pointed: bool,
}

/// Writes every hook script into Malefica's hook directory and points
/// `core.hooksPath` there. A script that already holds the right text is left alone.
/// The caller has checked that no hook manager is in use.
///
/// # Errors
///
/// Returns [`HookInstallError`] when a script cannot be written, a link or a
/// directory is in the way, or git cannot set `core.hooksPath`.
pub fn install(
    root: &Path,
    git: impl Fn() -> Command + Copy,
) -> Result<Installed, HookInstallError> {
    let dir = malefica_dir(root, git)?;
    fs::create_dir_all(&dir).map_err(|source| HookInstallError::Io {
        operation: "create",
        path: dir.clone(),
        source,
    })?;
    let mut written = Vec::new();
    for name in HOOKS {
        if write_script(&dir, name)? {
            written.push(name);
        }
    }
    let pointed = !hooks_path(root, git)?.is_some_and(|current| same_dir(&current, &dir));
    if pointed {
        let value = dir.to_string_lossy().into_owned();
        run(
            root,
            git,
            &["config", "--local", "core.hooksPath", value.as_str()],
        )?;
    }
    Ok(Installed {
        dir,
        written,
        pointed,
    })
}

/// Writes the script for `name` in `dir` unless it already holds it, returning whether
/// it wrote. The script goes to a temporary file first and is renamed into place, so a
/// link at the hook's path is replaced, never followed.
fn write_script(dir: &Path, name: &str) -> Result<bool, HookInstallError> {
    let path = dir.join(name);
    let text = script(name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.is_file() => {
            let current = fs::read(&path).map_err(|source| HookInstallError::Io {
                operation: "read",
                path: path.clone(),
                source,
            })?;
            if current == text.as_bytes() && metadata.permissions().mode() & 0o111 != 0 {
                return Ok(false);
            }
        }
        Ok(_) => return Err(HookInstallError::NotRegular { path }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(HookInstallError::Io {
                operation: "inspect",
                path,
                source,
            });
        }
    }
    let temporary = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let io = |operation: &'static str, path: &Path| {
        let path = path.to_path_buf();
        move |source| HookInstallError::Io {
            operation,
            path,
            source,
        }
    };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o755)
        .open(&temporary)
        .map_err(io("create", &temporary))?;
    let placed = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755)))
        .and_then(|()| fs::rename(&temporary, &path));
    if let Err(source) = placed {
        // The temporary name is this call's own. The write's failure is the error to
        // report, and a failed removal must not replace it.
        let failure: Result<bool, HookInstallError> = Err(HookInstallError::Io {
            operation: "write",
            path,
            source,
        });
        return failure.and(
            fs::remove_file(&temporary)
                .map(|()| false)
                .map_err(io("remove the temporary file", &temporary)),
        );
    }
    Ok(true)
}

/// What to add to a hook manager so it runs Malefica's hooks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagerLines {
    /// Where the lines go, as `in <file>` with what to add after it.
    pub place: String,
    /// The lines to copy, exactly as they go in.
    pub lines: Vec<String>,
    /// What to do or know once they are in, each a sentence, never copied.
    pub notes: Vec<String>,
}

/// What to add to `manager` so it runs each hook in `missing`, for a person to copy.
pub fn manager_lines(manager: &Manager, missing: &[&str]) -> ManagerLines {
    match manager {
        Manager::Husky => ManagerLines {
            place: "in each file under `.husky/`, add its line".to_string(),
            lines: missing
                .iter()
                .map(|name| format!(".husky/{name}: {}", call(name)))
                .collect(),
            notes: Vec::new(),
        },
        Manager::HooksPath { dir } | Manager::GitHooks { dir, .. } => ManagerLines {
            place: format!("in each hook script in {}, add its line", dir.display()),
            lines: missing
                .iter()
                .map(|name| format!("{name}: {} || exit $?", call(name)))
                .collect(),
            notes: if missing.contains(&"pre-push") {
                vec![
                    "`malefica hook pre-push` reads the refs git is pushing from standard input, so call it before anything else in the pre-push hook reads them.".to_string(),
                ]
            } else {
                Vec::new()
            },
        },
        Manager::Lefthook { file } => {
            let mut lines = Vec::new();
            for name in missing {
                lines.push(format!("{name}:"));
                lines.push("  commands:".to_string());
                lines.push("    malefica:".to_string());
                lines.push(format!(
                    "      run: {}",
                    match *name {
                        "commit-msg" => "malefica hook commit-msg {1}".to_string(),
                        "pre-push" => "malefica hook pre-push {1} {2}".to_string(),
                        other => format!("malefica hook {other}"),
                    }
                ));
                if *name == "pre-push" {
                    lines.push("      use_stdin: true".to_string());
                }
            }
            ManagerLines {
                place: format!("in `{file}`, add"),
                lines,
                notes: vec![
                    "Then run `lefthook install`, so lefthook installs these hooks.".to_string(),
                ],
            }
        }
        Manager::PreCommit => {
            let mut lines = vec!["  - repo: local".to_string(), "    hooks:".to_string()];
            for name in missing {
                lines.push(format!("      - id: malefica-{name}"));
                lines.push(format!("        name: malefica {name}"));
                lines.push(format!(
                    "        entry: {}",
                    if *name == "pre-push" {
                        // A push that brings the root commit gets no refs from the
                        // framework, only the branch, which is then new on the remote.
                        "sh -c 'exec malefica hook pre-push --to \"${PRE_COMMIT_TO_REF:-$PRE_COMMIT_LOCAL_BRANCH}\" ${PRE_COMMIT_FROM_REF:+--from \"$PRE_COMMIT_FROM_REF\"}'"
                            .to_string()
                    } else {
                        format!("malefica hook {name}")
                    }
                ));
                lines.push("        language: system".to_string());
                if *name != "commit-msg" {
                    lines.push("        pass_filenames: false".to_string());
                    lines.push("        always_run: true".to_string());
                }
                lines.push(format!("        stages: [{name}]"));
            }
            let mut notes = vec![format!(
                "Then run `pre-commit install --hook-type {}`, so the framework installs these stages.",
                missing.join(" --hook-type ")
            )];
            if missing.contains(&"pre-push") {
                notes.push(
                    "The pre-commit framework runs its pre-push hook for the first branch a push updates, so push one branch at a time to have each checked.".to_string(),
                );
            }
            ManagerLines {
                place: "in `.pre-commit-config.yaml`, add under `repos:`".to_string(),
                lines,
                notes,
            }
        }
    }
}

/// The shell line that runs Malefica's hook `name` with git's arguments.
fn call(name: &str) -> String {
    match name {
        "commit-msg" => "malefica hook commit-msg \"$1\"".to_string(),
        "pre-push" => "malefica hook pre-push \"$@\"".to_string(),
        other => format!("malefica hook {other}"),
    }
}

/// Malefica's hook directory, from [`hooks_dir`].
fn malefica_dir(root: &Path, git: impl Fn() -> Command) -> Result<PathBuf, HookInstallError> {
    hooks_dir(root, git).map_err(|error| HookInstallError::Git {
        args: "rev-parse --git-common-dir".to_string(),
        root: root.to_path_buf(),
        detail: error.to_string(),
    })
}

/// The repository's shared git directory, as an absolute path.
fn common_dir(root: &Path, git: impl Fn() -> Command) -> Result<PathBuf, HookInstallError> {
    let text = run(
        root,
        git,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )?;
    Ok(PathBuf::from(text.trim_end_matches(['\n', '\r'])))
}

/// The directory `core.hooksPath` names, as git resolves it, or `None` when it is not
/// set. A relative path is relative to the worktree root, where git runs hooks.
fn hooks_path(root: &Path, git: impl Fn() -> Command) -> Result<Option<PathBuf>, HookInstallError> {
    let args = ["config", "--type=path", "--get", "core.hooksPath"];
    let output = git()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| failed(root, &args, error.to_string()))?;
    match output.status.code() {
        Some(0) => {
            let text = String::from_utf8_lossy(&output.stdout);
            let value = text.trim_end_matches(['\n', '\r']);
            Ok(Some(root.join(value)))
        }
        Some(1) if output.stderr.is_empty() => Ok(None),
        _ => Err(failed(
            root,
            &args,
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        )),
    }
}

/// Whether two paths name one directory, comparing resolved paths when both exist.
fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn run(root: &Path, git: impl Fn() -> Command, args: &[&str]) -> Result<String, HookInstallError> {
    let output = git()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| failed(root, args, error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            root,
            args,
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| failed(root, args, "it printed text that is not UTF-8".to_string()))
}

fn failed(root: &Path, args: &[&str], detail: String) -> HookInstallError {
    HookInstallError::Git {
        args: args.join(" "),
        root: root.to_path_buf(),
        detail,
    }
}

#[cfg(test)]
#[path = "hook_install_tests.rs"]
mod tests;
