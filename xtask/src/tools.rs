//! The command-line tools that checks and CI run, pinned in `xtask/tools.toml`.
//!
//! That file is the only place a tool version is written. This module reads it,
//! installs the pinned versions, and reports which version is installed.
//!
//! `[tools]` pins crates, which `cargo install` builds. `[git-tools]` pins Rust programs
//! xtask knows that are not on crates.io yet, each by release and by the commit its
//! release tag names, which `cargo install --git --rev` builds. `[go-tools]` pins the Go
//! programs xtask knows, which `go install` builds with the Go on `PATH`, the one
//! `[toolchains]` pins in CI. `[downloads]` pins release files xtask knows, each by
//! version and SHA-256; xtask fetches them with curl over HTTPS only and keeps them
//! only when the digest matches.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{XtaskError, pattern, read};

/// One tool pinned to an exact version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub version: String,
}

/// A Go program `[go-tools]` may pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoTool {
    /// Its name in `[go-tools]`, and the name of the binary it installs.
    pub name: &'static str,
    /// The module whose versions the Go module proxy publishes.
    pub module: &'static str,
    /// The package `go install` builds.
    pub package: &'static str,
    /// The flag that prints the version.
    pub version_flag: &'static str,
    /// What the first line of that output is, with `{}` where the version goes.
    pub version_line: &'static str,
}

/// The Go programs `[go-tools]` may pin. lefthook runs the hook manager tests
/// (#144).
pub const GO_TOOLS: &[GoTool] = &[
    GoTool {
        name: "actionlint",
        module: "github.com/rhysd/actionlint",
        package: "github.com/rhysd/actionlint/cmd/actionlint",
        version_flag: "-version",
        version_line: "v{}",
    },
    GoTool {
        name: "lefthook",
        module: "github.com/evilmartians/lefthook/v2",
        package: "github.com/evilmartians/lefthook/v2",
        version_flag: "--version",
        version_line: "lefthook version {}",
    },
];

/// The Go program `name` names, if xtask knows it.
pub fn go_tool(name: &str) -> Option<&'static GoTool> {
    GO_TOOLS.iter().find(|tool| tool.name == name)
}

/// Reads the `[go-tools]` pins from `xtask/tools.toml`.
pub fn go_pins(root: &Path) -> Result<Vec<Tool>, XtaskError> {
    let path = pins_path(root);
    parse_go_pins(&read(&path)?, &path)
}

/// Parses the `[go-tools]` table of `tools.toml`, which may be absent. Names must
/// be programs xtask knows, and versions must be exact.
pub fn parse_go_pins(text: &str, path: &Path) -> Result<Vec<Tool>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let Some(value) = table.get("go-tools") else {
        return Ok(Vec::new());
    };
    let tools = value
        .as_table()
        .ok_or_else(|| invalid("[go-tools] is not a table".to_string()))?;
    let release = pattern(r"^\d+\.\d+\.\d+$")?;
    let mut pins = Vec::new();
    for (name, value) in tools {
        if go_tool(name).is_none() {
            let known: Vec<&str> = GO_TOOLS.iter().map(|tool| tool.name).collect();
            return Err(invalid(format!(
                "`{name}` is not a Go program xtask can install; the known ones are {}",
                known.join(", ")
            )));
        }
        let version = value
            .as_str()
            .ok_or_else(|| invalid(format!("the version of `{name}` is not a string")))?;
        if !release.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        pins.push(Tool {
            name: name.clone(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// A Rust program `[git-tools]` may pin, built from its git repository until it is
/// published to crates.io, when its pin moves to `[tools]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GitTool {
    /// Its name in `[git-tools]`, its package, and the name of the binary it installs.
    pub name: &'static str,
    /// The GitHub repository, as `owner/name`, whose release tags are `v<version>`.
    pub repository: &'static str,
}

/// The Rust programs `[git-tools]` may pin. `cargo xtask check` runs hedgewitch's
/// `tend` on the decision records and requirement areas (#182).
pub const GIT_TOOLS: &[GitTool] = &[GitTool {
    name: "hedgewitch",
    repository: "vixygrey/hedgewitch",
}];

/// The Rust program `name` names, if xtask knows it.
pub fn git_tool(name: &str) -> Option<&'static GitTool> {
    GIT_TOOLS.iter().find(|tool| tool.name == name)
}

/// The URL `cargo install --git` clones `tool` from.
pub fn git_url(tool: &GitTool) -> String {
    format!("https://github.com/{}", tool.repository)
}

/// One program pinned to a release and to the commit its release tag names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitPin {
    pub name: String,
    pub version: String,
    /// The full commit ID `v<version>` names, which `cargo install --rev` builds.
    pub rev: String,
}

/// Reads the `[git-tools]` pins from `xtask/tools.toml`.
pub fn git_pins(root: &Path) -> Result<Vec<GitPin>, XtaskError> {
    let path = pins_path(root);
    parse_git_pins(&read(&path)?, &path)
}

/// Parses the `[git-tools]` table of `tools.toml`, which may be absent. Names must be
/// programs xtask knows, versions must be exact, and each `rev` must be a full commit
/// ID, so a branch or a tag that can move is never built.
pub fn parse_git_pins(text: &str, path: &Path) -> Result<Vec<GitPin>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let Some(value) = table.get("git-tools") else {
        return Ok(Vec::new());
    };
    let tools = value
        .as_table()
        .ok_or_else(|| invalid("[git-tools] is not a table".to_string()))?;
    let release = pattern(r"^\d+\.\d+\.\d+$")?;
    let commit = pattern(r"^[0-9a-f]{40}$")?;
    let mut pins = Vec::new();
    for (name, value) in tools {
        if git_tool(name).is_none() {
            let known: Vec<&str> = GIT_TOOLS.iter().map(|tool| tool.name).collect();
            return Err(invalid(format!(
                "`{name}` is not a program xtask can build from git; the known ones are {}",
                known.join(", ")
            )));
        }
        let entry = value
            .as_table()
            .ok_or_else(|| invalid(format!("[git-tools.{name}] is not a table")))?;
        if let Some(key) = entry
            .keys()
            .find(|key| !matches!(key.as_str(), "version" | "rev"))
        {
            return Err(invalid(format!(
                "[git-tools.{name}] has `{key}`, but only `version` and `rev` belong there"
            )));
        }
        let field = |key: &str| {
            entry
                .get(key)
                .and_then(toml::Value::as_str)
                .ok_or_else(|| invalid(format!("[git-tools.{name}] has no `{key}` string")))
        };
        let version = field("version")?;
        if !release.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        let rev = field("rev")?;
        if !commit.is_match(rev) {
            return Err(invalid(format!(
                "the `rev` of `{name}` is not a full commit ID of 40 lowercase hexadecimal characters"
            )));
        }
        pins.push(GitPin {
            name: name.clone(),
            version: version.to_string(),
            rev: rev.to_string(),
        });
    }
    Ok(pins)
}

/// How a release file is kept once its digest matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// An npm package tarball, unpacked into `target/xtask-tools/<name>/`, which then
    /// holds `package/`.
    NpmPackage,
    /// A Python zip application, kept as `target/xtask-tools/<name>.pyz`.
    PythonZipapp,
}

/// Where a release file's versions are published, for `cargo xtask outdated-tools`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Releases {
    /// The npm registry's record of the package.
    Npm { package: &'static str },
    /// A GitHub repository's releases that carry the file, named with `{}` for the
    /// version.
    GitHub {
        repository: &'static str,
        asset: &'static str,
    },
}

/// A release file `[downloads]` may pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Download {
    /// Its name in `[downloads]`.
    pub name: &'static str,
    /// Where the file is, with `{}` for each place the version goes.
    pub url: &'static str,
    /// How it is kept.
    pub kept: Kept,
    /// Where its versions are published.
    pub releases: Releases,
}

/// The release files `[downloads]` may pin, for the hook manager tests (#144). husky
/// has no dependencies, and pre-commit's zip application bundles its own, so each
/// file is the whole tool.
pub const DOWNLOADS: &[Download] = &[
    Download {
        name: "husky",
        url: "https://registry.npmjs.org/husky/-/husky-{}.tgz",
        kept: Kept::NpmPackage,
        releases: Releases::Npm { package: "husky" },
    },
    Download {
        name: "pre-commit",
        url: "https://github.com/pre-commit/pre-commit/releases/download/v{}/pre-commit-{}.pyz",
        kept: Kept::PythonZipapp,
        releases: Releases::GitHub {
            repository: "pre-commit/pre-commit",
            asset: "pre-commit-{}.pyz",
        },
    },
];

/// The release file `name` names, if xtask knows it.
pub fn download(name: &str) -> Option<&'static Download> {
    DOWNLOADS.iter().find(|download| download.name == name)
}

/// One release file pinned to an exact version and the SHA-256 of its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadPin {
    pub name: String,
    pub version: String,
    pub sha256: String,
}

/// Reads the `[downloads]` pins from `xtask/tools.toml`.
pub fn download_pins(root: &Path) -> Result<Vec<DownloadPin>, XtaskError> {
    let path = pins_path(root);
    parse_download_pins(&read(&path)?, &path)
}

/// Parses the `[downloads]` table of `tools.toml`, which may be absent. Names must
/// be files xtask knows, versions must be exact, and digests must be SHA-256.
pub fn parse_download_pins(text: &str, path: &Path) -> Result<Vec<DownloadPin>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let Some(value) = table.get("downloads") else {
        return Ok(Vec::new());
    };
    let downloads = value
        .as_table()
        .ok_or_else(|| invalid("[downloads] is not a table".to_string()))?;
    let release = pattern(r"^\d+\.\d+\.\d+$")?;
    let digest = pattern(r"^[0-9a-f]{64}$")?;
    let mut pins = Vec::new();
    for (name, value) in downloads {
        if download(name).is_none() {
            let known: Vec<&str> = DOWNLOADS.iter().map(|download| download.name).collect();
            return Err(invalid(format!(
                "`{name}` is not a release file xtask can fetch; the known ones are {}",
                known.join(", ")
            )));
        }
        let entry = value
            .as_table()
            .ok_or_else(|| invalid(format!("[downloads.{name}] is not a table")))?;
        if let Some(key) = entry
            .keys()
            .find(|key| !matches!(key.as_str(), "version" | "sha256"))
        {
            return Err(invalid(format!(
                "[downloads.{name}] has `{key}`, but only `version` and `sha256` belong there"
            )));
        }
        let field = |key: &str| {
            entry
                .get(key)
                .and_then(toml::Value::as_str)
                .ok_or_else(|| invalid(format!("[downloads.{name}] has no `{key}` string")))
        };
        let version = field("version")?;
        if !release.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        let sha256 = field("sha256")?;
        if !digest.is_match(sha256) {
            return Err(invalid(format!(
                "the `sha256` of `{name}` is not 64 lowercase hexadecimal characters"
            )));
        }
        pins.push(DownloadPin {
            name: name.clone(),
            version: version.to_string(),
            sha256: sha256.to_string(),
        });
    }
    Ok(pins)
}

/// The URL of `download` at `version`.
pub fn download_url(download: &Download, version: &str) -> String {
    download.url.replace("{}", version)
}

/// Where `install` keeps the release file `download`: the unpacked npm package's
/// directory, or the zip application.
pub fn download_path(root: &Path, download: &Download) -> PathBuf {
    match download.kept {
        Kept::NpmPackage => install_root(root).join(download.name).join("package"),
        Kept::PythonZipapp => install_root(root).join(format!("{}.pyz", download.name)),
    }
}

/// The version of the release file `download` that is installed, or `None` when it
/// is missing or reads as something unexpected: the unpacked package's
/// `package.json`, or what the zip application prints for `--version`.
fn installed_download(root: &Path, download: &Download) -> Option<String> {
    let path = download_path(root, download);
    match download.kept {
        Kept::NpmPackage => {
            let manifest = std::fs::read(path.join("package.json")).ok()?;
            let json: serde_json::Value = serde_json::from_slice(&manifest).ok()?;
            (json.get("name")?.as_str()? == download.name)
                .then(|| json.get("version")?.as_str().map(str::to_string))?
        }
        Kept::PythonZipapp => {
            let output = Command::new("python3")
                .arg(&path)
                .arg("--version")
                .output()
                .ok()?;
            if !output.status.success() {
                return None;
            }
            parse_version_output(download.name, &String::from_utf8_lossy(&output.stdout))
        }
    }
}

/// Fetches the release file `pin` names, checks its SHA-256, and keeps it.
fn install_download(root: &Path, pin: &DownloadPin) -> Result<(), XtaskError> {
    let Some(download) = download(&pin.name) else {
        return Err(XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("`{}` is not a release file xtask can fetch", pin.name),
        });
    };
    let url = download_url(download, &pin.version);
    let install_root = install_root(root);
    let io = |operation: &str, path: &Path| {
        let label = format!("{operation} {}", path.display());
        move |source| XtaskError::Spawn {
            command: label.clone(),
            source,
        }
    };
    std::fs::create_dir_all(&install_root).map_err(io("create", &install_root))?;
    let fetched = install_root.join(format!(".{}.download", pin.name));
    let mut curl = Command::new("curl");
    curl.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--output",
    ])
    .arg(&fetched)
    .args(["--", &url]);
    crate::steps::run(&format!("curl {url}"), &mut curl)?;
    let bytes = std::fs::read(&fetched).map_err(io("read", &fetched))?;
    let found = sha256(&bytes);
    if found != pin.sha256 {
        std::fs::remove_file(&fetched).map_err(io("remove", &fetched))?;
        return Err(XtaskError::DownloadDigest {
            tool: pin.name.clone(),
            url,
            pinned: pin.sha256.clone(),
            found,
        });
    }
    match download.kept {
        Kept::NpmPackage => {
            let dir = install_root.join(download.name);
            if dir.exists() {
                std::fs::remove_dir_all(&dir).map_err(io("remove", &dir))?;
            }
            std::fs::create_dir_all(&dir).map_err(io("create", &dir))?;
            let mut unpack = Command::new("tar");
            unpack.arg("-xzf").arg(&fetched).arg("-C").arg(&dir);
            crate::steps::run(&format!("tar -xzf {}", fetched.display()), &mut unpack)?;
            std::fs::remove_file(&fetched).map_err(io("remove", &fetched))?;
        }
        Kept::PythonZipapp => {
            let path = download_path(root, download);
            std::fs::rename(&fetched, &path).map_err(io("rename", &fetched))?;
        }
    }
    Ok(())
}

/// The SHA-256 of `bytes`, as 64 lowercase hexadecimal characters.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The language toolchains `[toolchains]` may pin.
pub const TOOLCHAINS: &[&str] = &["go", "node", "rust-nightly"];

/// One language toolchain pinned to an exact version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toolchain {
    pub name: String,
    pub version: String,
}

/// Reads the `[toolchains]` pins from `xtask/tools.toml`.
pub fn toolchains(root: &Path) -> Result<Vec<Toolchain>, XtaskError> {
    let path = pins_path(root);
    parse_toolchains(&read(&path)?, &path)
}

/// Parses the `[toolchains]` table of `tools.toml`, which may be absent. Names
/// must be ones Malefica knows how to check, and versions must be exact.
pub fn parse_toolchains(text: &str, path: &Path) -> Result<Vec<Toolchain>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let Some(value) = table.get("toolchains") else {
        return Ok(Vec::new());
    };
    let toolchains = value
        .as_table()
        .ok_or_else(|| invalid("[toolchains] is not a table".to_string()))?;
    let release = pattern(r"^\d+\.\d+\.\d+$")?;
    let date = pattern(r"^\d{4}-\d{2}-\d{2}$")?;
    let mut pins = Vec::new();
    for (name, value) in toolchains {
        if !TOOLCHAINS.contains(&name.as_str()) {
            return Err(invalid(format!(
                "`{name}` is not a toolchain xtask can check; the known ones are {}",
                TOOLCHAINS.join(", ")
            )));
        }
        let version = value
            .as_str()
            .ok_or_else(|| invalid(format!("the version of `{name}` is not a string")))?;
        // A nightly is named by its date; every other toolchain by its release.
        if name == "rust-nightly" {
            if !date.is_match(version) || version.parse::<jiff::civil::Date>().is_err() {
                return Err(invalid(format!(
                    "`{name}` is pinned to `{version}`, which is not a date like 2026-12-08"
                )));
            }
        } else if !release.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        pins.push(Toolchain {
            name: name.clone(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// The pinned version of the toolchain `name`, for CI to install.
pub fn toolchain_version(root: &Path, name: &str) -> Result<String, XtaskError> {
    toolchains(root)?
        .into_iter()
        .find(|toolchain| toolchain.name == name)
        .map(|toolchain| toolchain.version)
        .ok_or_else(|| XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("[toolchains] does not pin `{name}`"),
        })
}

/// Where the pins live, relative to the repository root.
pub fn pins_path(root: &Path) -> PathBuf {
    root.join("xtask").join("tools.toml")
}

/// Reads the pins from `xtask/tools.toml`.
pub fn pins(root: &Path) -> Result<Vec<Tool>, XtaskError> {
    let path = pins_path(root);
    parse_pins(&read(&path)?, &path)
}

/// Parses the text of `tools.toml`. Names must be crate names and versions
/// must be exact, so a pin can never be a range or a flag.
pub fn parse_pins(text: &str, path: &Path) -> Result<Vec<Tool>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let tools = table
        .get("tools")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| invalid("there is no [tools] table".to_string()))?;
    let name_pattern = pattern(r"^[a-z][a-z0-9_-]*$")?;
    let version_pattern = pattern(r"^\d+\.\d+\.\d+$")?;
    let mut pins = Vec::new();
    for (name, value) in tools {
        let version = value
            .as_str()
            .ok_or_else(|| invalid(format!("the version of `{name}` is not a string")))?;
        if !name_pattern.is_match(name) {
            return Err(invalid(format!("`{name}` is not a crate name")));
        }
        if !version_pattern.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        pins.push(Tool {
            name: name.clone(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// Where `install` puts the pinned tools, relative to the repository root.
/// They live under `target/` so they never replace a tool the developer
/// installed globally, and `cargo clean` removes them.
pub fn install_root(root: &Path) -> PathBuf {
    root.join("target").join("xtask-tools")
}

/// The Cargo that is running xtask, so every step uses the pinned toolchain.
pub fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// Where a pinned tool's binary is installed. Every pinned crate installs a
/// binary named after itself.
pub fn binary_path(root: &Path, name: &str) -> PathBuf {
    install_root(root).join("bin").join(name)
}

/// A command that runs the copy of `name` that `install` put under
/// `target/xtask-tools`, never one found on `PATH`.
///
/// Tools named `cargo-<sub>` are Cargo subcommands. They are run by path with
/// `<sub>` as the first argument, which is how Cargo itself calls them, so a
/// global copy in `~/.cargo/bin` cannot be picked instead.
fn command(root: &Path, name: &str) -> Command {
    let mut command = Command::new(binary_path(root, name));
    if let Some(subcommand) = name.strip_prefix("cargo-") {
        command.arg(subcommand);
    }
    command
}

/// The version in the output of `<tool> --version`, which every pinned crate
/// prints as `<name> <version>`.
pub fn parse_version_output(name: &str, output: &str) -> Option<String> {
    let mut words = output.split_whitespace();
    (words.next()? == name).then(|| words.next().map(str::to_string))?
}

/// The version in the output of a Go program's version flag, whose first line is
/// `tool.version_line` with the version in place of `{}`.
pub fn parse_go_version_output(tool: &GoTool, output: &str) -> Option<String> {
    let (before, after) = tool.version_line.split_once("{}")?;
    let version = output
        .lines()
        .next()?
        .trim()
        .strip_prefix(before)?
        .strip_suffix(after)?;
    pattern(r"^\d+\.\d+\.\d+$")
        .ok()?
        .is_match(version)
        .then(|| version.to_string())
}

/// The installed version of `name`, or `None` if it is missing or prints
/// something unexpected.
fn installed_version(root: &Path, name: &str) -> Option<String> {
    let go = go_tool(name);
    let flag = go.map_or("--version", |tool| tool.version_flag);
    let output = command(root, name).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    match go {
        Some(tool) => parse_go_version_output(tool, &text),
        None => parse_version_output(name, &text),
    }
}

/// Every pin, crates first, then programs built from git, then Go programs.
fn all_pins(root: &Path) -> Result<Vec<Tool>, XtaskError> {
    let mut all = pins(root)?;
    all.extend(git_pins(root)?.into_iter().map(|pin| Tool {
        name: pin.name,
        version: pin.version,
    }));
    all.extend(go_pins(root)?);
    Ok(all)
}

/// The pin for `name`, among the crates, the programs built from git, and the Go
/// programs.
fn pin(root: &Path, name: &str) -> Result<Tool, XtaskError> {
    all_pins(root)?
        .into_iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("`{name}` is not pinned"),
        })
}

/// A command for `name`, after checking that the installed copy is the version
/// `tools.toml` pins, so a check never runs with a different tool than CI does.
pub fn require(root: &Path, name: &str) -> Result<Command, XtaskError> {
    let pinned = pin(root, name)?.version;
    match installed_version(root, name) {
        Some(installed) if installed == pinned => Ok(command(root, name)),
        Some(installed) => Err(XtaskError::ToolVersion {
            tool: name.to_string(),
            installed,
            pinned,
        }),
        None => Err(XtaskError::ToolMissing {
            tool: name.to_string(),
            pinned,
        }),
    }
}

/// Installs the pinned tools named in `only`, or every pinned tool when `only`
/// is empty, that are missing or at a different version. They go under
/// `target/xtask-tools`, and `cargo install` or `go install` replaces a copy at
/// another version.
pub fn install(root: &Path, only: &[&str]) -> Result<(), XtaskError> {
    let downloads = download_pins(root)?;
    let wanted = |name: &str| only.is_empty() || only.contains(&name);
    let selected = match only {
        [] => all_pins(root)?,
        names => names
            .iter()
            .filter(|name| !downloads.iter().any(|pin| pin.name == **name))
            .map(|name| pin(root, name))
            .collect::<Result<_, _>>()?,
    };
    for pin in downloads.iter().filter(|pin| wanted(&pin.name)) {
        let Some(download) = download(&pin.name) else {
            continue;
        };
        if installed_download(root, download).as_deref() == Some(pin.version.as_str()) {
            println!("{} {} is already installed", pin.name, pin.version);
            continue;
        }
        println!(
            "installing {} {} into target/xtask-tools; this fetches the release file and checks its SHA-256",
            pin.name, pin.version
        );
        install_download(root, pin)?;
    }
    let install_root = install_root(root);
    let git = git_pins(root)?;
    for tool in selected {
        if installed_version(root, &tool.name).as_deref() == Some(tool.version.as_str()) {
            println!("{} {} is already installed", tool.name, tool.version);
            continue;
        }
        println!(
            "installing {} {} into target/xtask-tools; this builds it from source",
            tool.name, tool.version
        );
        if let Some(go) = go_tool(&tool.name) {
            let target = format!("{}@v{}", go.package, tool.version);
            // GOTOOLCHAIN=local builds with the Go on PATH, the one CI installs from
            // `[toolchains]`, instead of one go.mod could ask Go to download.
            let mut install = Command::new("go");
            install
                .args(["install", &target])
                .env("GOBIN", install_root.join("bin"))
                .env("GOTOOLCHAIN", "local");
            crate::steps::run(
                &format!("GOBIN=target/xtask-tools/bin GOTOOLCHAIN=local go install {target}"),
                &mut install,
            )?;
            continue;
        }
        if let Some(pin) = git.iter().find(|pin| pin.name == tool.name)
            && let Some(source) = git_tool(&pin.name)
        {
            // `--rev` builds the commit the pin names, so the release tag moving later
            // changes nothing; `--locked` builds with the program's own Cargo.lock.
            let url = git_url(source);
            let mut install = cargo();
            install
                .args(["install", "--quiet", "--locked", "--root"])
                .arg(&install_root)
                .args(["--git", &url, "--rev", &pin.rev, &pin.name]);
            crate::steps::run(
                &format!(
                    "cargo install --quiet --locked --root target/xtask-tools --git {url} --rev {} {}",
                    pin.rev, pin.name
                ),
                &mut install,
            )?;
            continue;
        }
        // `--quiet` drops Cargo's advice to add the install root to PATH,
        // which does not apply: xtask runs these copies by path.
        let mut install = cargo();
        install
            .args(["install", "--quiet", "--locked", "--root"])
            .arg(&install_root)
            .args(["--version", &tool.version, &tool.name]);
        crate::steps::run(
            &format!(
                "cargo install --quiet --locked --root target/xtask-tools --version {} {}",
                tool.version, tool.name
            ),
            &mut install,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Vec<Tool>, XtaskError> {
        parse_pins(text, Path::new("tools.toml"))
    }

    #[test]
    fn exact_pins_are_read_in_order() {
        let tools = parse("[tools]\nalpha = \"1.2.3\"\nbeta-tool = \"0.10.0\"\n").unwrap();
        assert_eq!(
            tools,
            [
                Tool {
                    name: "alpha".into(),
                    version: "1.2.3".into()
                },
                Tool {
                    name: "beta-tool".into(),
                    version: "0.10.0".into()
                },
            ]
        );
    }

    #[test]
    fn ranges_and_prereleases_are_rejected() {
        for version in ["^1.2.3", "1.2", "1.2.3-rc.1", "latest", ""] {
            let error = parse(&format!("[tools]\nalpha = \"{version}\"\n")).unwrap_err();
            assert!(matches!(error, XtaskError::ToolPins { .. }), "{version}");
        }
    }

    #[test]
    fn malformed_files_are_rejected() {
        for text in [
            "",
            "[tools]\nalpha = 1\n",
            "[tools]\n\"--git\" = \"1.2.3\"\n",
            "[tools\n",
        ] {
            let error = parse(text).unwrap_err();
            assert!(matches!(error, XtaskError::ToolPins { .. }), "{text:?}");
        }
    }

    #[test]
    fn version_output_names_the_tool_then_the_version() {
        assert_eq!(
            parse_version_output("rumdl", "rumdl 0.3.11\n").as_deref(),
            Some("0.3.11")
        );
        assert_eq!(parse_version_output("rumdl", "other 0.3.11"), None);
        assert_eq!(parse_version_output("rumdl", "rumdl"), None);
        assert_eq!(parse_version_output("rumdl", ""), None);
    }

    #[test]
    fn a_missing_tool_has_no_version() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(installed_version(dir.path(), "rumdl"), None);
    }

    #[test]
    fn a_missing_tool_is_reported_with_its_pin() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("xtask")).unwrap();
        std::fs::write(
            dir.path().join("xtask/tools.toml"),
            "[tools]\nrumdl = \"0.3.11\"\n",
        )
        .unwrap();
        let error = require(dir.path(), "rumdl").unwrap_err();
        assert!(matches!(error, XtaskError::ToolMissing { .. }), "{error}");
        let error = require(dir.path(), "cargo-deny").unwrap_err();
        assert!(matches!(error, XtaskError::ToolPins { .. }), "{error}");
    }

    #[test]
    fn cargo_subcommands_are_run_by_path_with_their_subcommand() {
        let root = Path::new("/repo");
        let deny = command(root, "cargo-deny");
        assert_eq!(
            deny.get_program(),
            Path::new("/repo/target/xtask-tools/bin/cargo-deny")
        );
        assert_eq!(deny.get_args().collect::<Vec<_>>(), ["deny"]);
        let rumdl = command(root, "rumdl");
        assert_eq!(rumdl.get_args().count(), 0);
    }

    #[test]
    fn installing_an_unpinned_tool_is_an_error() {
        let root = &crate::workspace_root().unwrap();
        let error = install(root, &["malefica-no-such-tool"]).unwrap_err();
        assert!(matches!(error, XtaskError::ToolPins { .. }));
    }

    #[test]
    fn the_repository_pins_are_valid() {
        let root = &crate::workspace_root().unwrap();
        let names: Vec<String> = pins(root).unwrap().into_iter().map(|t| t.name).collect();
        assert!(names.contains(&"rumdl".to_string()), "{names:?}");
    }

    #[test]
    fn git_pins_are_read_and_checked() {
        let path = Path::new("tools.toml");
        let rev = "f6351a0302d96efb407145d917e72889d17c8140";
        let pins = parse_git_pins(
            &format!("[git-tools.hedgewitch]\nversion = \"0.3.0\"\nrev = \"{rev}\"\n"),
            path,
        )
        .unwrap();
        assert_eq!(
            pins,
            [GitPin {
                name: "hedgewitch".to_string(),
                version: "0.3.0".to_string(),
                rev: rev.to_string(),
            }]
        );
        assert!(parse_git_pins("[tools]\n", path).unwrap().is_empty());
        for (text, reason) in [
            (
                format!("[git-tools.other]\nversion = \"1.0.0\"\nrev = \"{rev}\"\n"),
                "not a program xtask can build from git",
            ),
            (
                format!("[git-tools.hedgewitch]\nversion = \"0.3\"\nrev = \"{rev}\"\n"),
                "not an exact version",
            ),
            (
                "[git-tools.hedgewitch]\nversion = \"0.3.0\"\nrev = \"v0.3.0\"\n".to_string(),
                "not a full commit ID",
            ),
            (
                "[git-tools.hedgewitch]\nversion = \"0.3.0\"\nrev = \"F6351A0302D96EFB407145D917E72889D17C8140\"\n".to_string(),
                "not a full commit ID",
            ),
            (
                "[git-tools.hedgewitch]\nversion = \"0.3.0\"\n".to_string(),
                "has no `rev` string",
            ),
            (
                format!("[git-tools.hedgewitch]\nversion = \"0.3.0\"\nrev = \"{rev}\"\nbranch = \"main\"\n"),
                "only `version` and `rev` belong there",
            ),
            ("[git-tools]\nhedgewitch = \"0.3.0\"\n".to_string(), "is not a table"),
            ("git-tools = 1\n".to_string(), "is not a table"),
        ] {
            let error = parse_git_pins(&text, path).unwrap_err().to_string();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn the_repository_pins_hedgewitch_as_a_tool_xtask_requires() {
        let root = &crate::workspace_root().unwrap();
        let pins = git_pins(root).unwrap();
        assert_eq!(pins.len(), 1);
        assert_eq!(pin(root, "hedgewitch").unwrap().version, pins[0].version);
    }

    #[test]
    fn toolchain_pins_are_read_and_checked() {
        let path = Path::new("tools.toml");
        let pins = parse_toolchains("[tools]\n[toolchains]\ngo = \"1.27.5\"\n", path).unwrap();
        assert_eq!(
            pins,
            [Toolchain {
                name: "go".to_string(),
                version: "1.27.5".to_string()
            }]
        );
        assert!(parse_toolchains("[tools]\n", path).unwrap().is_empty());
        for (text, reason) in [
            (
                "[toolchains]\nzig = \"0.15.0\"\n",
                "not a toolchain xtask can check",
            ),
            ("[toolchains]\ngo = \"1.27\"\n", "not an exact version"),
            ("[toolchains]\ngo = 1\n", "is not a string"),
            ("[toolchains]\nrust-nightly = \"1.102.0\"\n", "not a date"),
            (
                "[toolchains]\nrust-nightly = \"2026-02-30\"\n",
                "not a date",
            ),
            ("toolchains = 1\n", "is not a table"),
            ("[toolchains\n", "invalid tool pins"),
        ] {
            let error = parse_toolchains(text, path).unwrap_err().to_string();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn the_repository_pins_go_node_and_a_nightly() {
        let root = &crate::workspace_root().unwrap();
        for name in ["go", "node"] {
            let version = toolchain_version(root, name).unwrap();
            assert!(
                pattern(r"^\d+\.\d+\.\d+$").unwrap().is_match(&version),
                "{name}"
            );
        }
        assert!(toolchain_version(root, "zig").is_err());
        let nightly = toolchain_version(root, "rust-nightly").unwrap();
        assert!(nightly.parse::<jiff::civil::Date>().is_ok(), "{nightly}");
    }

    #[test]
    fn go_tool_pins_are_read_and_checked() {
        let path = Path::new("tools.toml");
        let pins = parse_go_pins("[tools]\n[go-tools]\nactionlint = \"1.7.12\"\n", path).unwrap();
        assert_eq!(
            pins,
            [Tool {
                name: "actionlint".to_string(),
                version: "1.7.12".to_string()
            }]
        );
        assert!(parse_go_pins("[tools]\n", path).unwrap().is_empty());
        for (text, reason) in [
            (
                "[go-tools]\nshellcheck = \"0.10.0\"\n",
                "not a Go program xtask can install",
            ),
            (
                "[go-tools]\nactionlint = \"v1.7.12\"\n",
                "not an exact version",
            ),
            ("[go-tools]\nactionlint = 1\n", "is not a string"),
            ("go-tools = 1\n", "is not a table"),
            ("[go-tools\n", "invalid tool pins"),
        ] {
            let error = parse_go_pins(text, path).unwrap_err().to_string();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn go_version_output_matches_each_programs_line() {
        let actionlint = go_tool("actionlint").unwrap();
        assert_eq!(
            parse_go_version_output(actionlint, "v1.7.12\ninstalled by building from source\n")
                .as_deref(),
            Some("1.7.12")
        );
        for output in ["1.7.12\n", "v1.7\n", "(devel)\n", "", "vx.y.z"] {
            assert_eq!(
                parse_go_version_output(actionlint, output),
                None,
                "{output:?}"
            );
        }
        let lefthook = go_tool("lefthook").unwrap();
        assert_eq!(
            parse_go_version_output(lefthook, "lefthook version 2.3.2 \n").as_deref(),
            Some("2.3.2")
        );
        assert_eq!(parse_go_version_output(lefthook, "v2.3.2\n"), None);
    }

    #[test]
    fn the_repository_pins_its_go_tools() {
        let root = &crate::workspace_root().unwrap();
        let go = go_pins(root).unwrap();
        assert_eq!(
            go.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            ["actionlint", "lefthook"]
        );
        assert!(pin(root, "actionlint").is_ok());
        for tool in GO_TOOLS {
            assert!(tool.package.starts_with(tool.module), "{}", tool.name);
            assert!(tool.version_line.contains("{}"), "{}", tool.name);
        }
    }

    #[test]
    fn download_pins_are_read_and_checked() {
        let path = Path::new("tools.toml");
        let digest = "a".repeat(64);
        let pins = parse_download_pins(
            &format!("[downloads.husky]\nversion = \"9.1.7\"\nsha256 = \"{digest}\"\n"),
            path,
        )
        .unwrap();
        assert_eq!(
            pins,
            [DownloadPin {
                name: "husky".to_string(),
                version: "9.1.7".to_string(),
                sha256: digest.clone(),
            }]
        );
        assert!(parse_download_pins("[tools]\n", path).unwrap().is_empty());
        for (text, reason) in [
            (
                format!("[downloads.npm]\nversion = \"1.0.0\"\nsha256 = \"{digest}\"\n"),
                "not a release file xtask can fetch",
            ),
            (
                format!("[downloads.husky]\nversion = \"9.1\"\nsha256 = \"{digest}\"\n"),
                "not an exact version",
            ),
            (
                "[downloads.husky]\nversion = \"9.1.7\"\nsha256 = \"ABC\"\n".to_string(),
                "not 64 lowercase hexadecimal characters",
            ),
            (
                "[downloads.husky]\nversion = \"9.1.7\"\n".to_string(),
                "has no `sha256` string",
            ),
            (
                format!(
                    "[downloads.husky]\nversion = \"9.1.7\"\nsha256 = \"{digest}\"\nurl = \"x\"\n"
                ),
                "only `version` and `sha256` belong there",
            ),
            (
                "[downloads]\nhusky = \"9.1.7\"\n".to_string(),
                "is not a table",
            ),
            ("downloads = 1\n".to_string(), "is not a table"),
            ("[downloads\n".to_string(), "invalid tool pins"),
        ] {
            let error = parse_download_pins(&text, path).unwrap_err().to_string();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn downloads_are_fetched_over_https_and_kept_by_kind() {
        for download in DOWNLOADS {
            let url = download_url(download, "1.2.3");
            assert!(
                url.starts_with("https://") && url.contains("1.2.3"),
                "{url}"
            );
            assert!(!url.contains("{}"), "{url}");
        }
        let root = Path::new("/r");
        assert_eq!(
            download_path(root, download("husky").unwrap()),
            Path::new("/r/target/xtask-tools/husky/package")
        );
        assert_eq!(
            download_path(root, download("pre-commit").unwrap()),
            Path::new("/r/target/xtask-tools/pre-commit.pyz")
        );
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn a_missing_download_has_no_version() {
        let dir = tempfile::tempdir().unwrap();
        for download in DOWNLOADS {
            assert_eq!(installed_download(dir.path(), download), None);
        }
        let package = dir.path().join("target/xtask-tools/husky/package");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(
            package.join("package.json"),
            r#"{"name": "other", "version": "1.0.0"}"#,
        )
        .unwrap();
        assert_eq!(
            installed_download(dir.path(), download("husky").unwrap()),
            None
        );
        std::fs::write(
            package.join("package.json"),
            r#"{"name": "husky", "version": "9.1.7"}"#,
        )
        .unwrap();
        assert_eq!(
            installed_download(dir.path(), download("husky").unwrap()).as_deref(),
            Some("9.1.7")
        );
    }

    #[test]
    fn the_repository_pins_its_release_files() {
        let root = &crate::workspace_root().unwrap();
        let names: Vec<String> = download_pins(root)
            .unwrap()
            .into_iter()
            .map(|pin| pin.name)
            .collect();
        assert_eq!(names, ["husky", "pre-commit"]);
    }

    #[test]
    fn a_tool_runs_from_the_install_root() {
        assert!(binary_path(Path::new("/r"), "rumdl").ends_with("target/xtask-tools/bin/rumdl"));
    }
}
