//! Git fixtures for tests: real `git`, with global and system configuration disabled
//! so a developer's settings cannot change a test's outcome.

use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// A `git` command that ignores global and system configuration.
pub fn hermetic_git() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

/// Runs `git` in `root` with a fixed identity, and fails the test when it fails.
pub fn git(root: &Path, args: &[&str]) {
    let ok = hermetic_git()
        .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
        .args(args)
        .current_dir(root)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

/// Runs `git` in `root` and returns its trimmed standard output.
pub fn git_output(root: &Path, args: &[&str]) -> String {
    let output = hermetic_git()
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// Writes `body` to `relative` under `root`, creating parent directories.
pub fn write(root: &Path, relative: &str, body: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A new repository whose single commit holds `files`.
pub fn committed_repo(files: &[(&str, &str)]) -> TempDir {
    let repo = TempDir::new().unwrap();
    for (path, body) in files {
        write(repo.path(), path, body);
    }
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "chore: fixture"]);
    repo
}

/// A `git` that is the shell script at `script`, run as `/bin/sh <script> <args>`.
///
/// The script is only read, never executed itself: on Linux, executing a file fails
/// with "Text file busy" while any process holds it open for writing, which a test
/// thread forking at the moment the script is written can (#115).
pub fn script_git(script: &Path) -> impl Fn() -> Command + Copy + '_ {
    move || {
        let mut command = Command::new("/bin/sh");
        command.arg(script);
        command
    }
}

/// A `git` that answers each call starting with `prefix` with `answer`, and runs the
/// real git for the rest, so each way git can fail a caller is reached through the
/// caller itself. Run it with [`script_git`].
pub fn faulty_git(dir: &Path, name: &str, prefix: &str, answer: &str) -> std::path::PathBuf {
    let script = dir.join(name);
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nexport GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1\ncase \"$*\" in\n  \"{prefix}\"*) {answer} ;;\n  *) exec git \"$@\" ;;\nesac\n"
        ),
    )
    .unwrap();
    script
}
