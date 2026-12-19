//! `malefica ci install`: writes the pull request workflows from templates in the
//! binary (the verification-and-provenance-layer decision, the evidence-slices
//! decision, #109).
//!
//! - **The evidence workflow**, `.github/workflows/malefica-evidence.yml`, runs
//!   `check-pr` from the base branch's copy (`pull_request_target`), reading the pull
//!   request only as git objects, with no token, and running only the pinned release.
//!   Every project's copy is the same apart from the release.
//! - **The test workflow**, `.github/workflows/malefica-test.yml`, runs `ci verify` on
//!   the pull request's head (`pull_request`). It is the project's to edit.
//!
//! Both pin one release by version and by the SHA-256 of its Linux x64 archive, read
//! from the release's `SHA256SUMS` (#109, decisions 1 and 4). A development build pins
//! nothing, so it is refused. An existing file is never overwritten.
//!
//! With `--codeowners`, it also gives the settings and the workflows code owners, in
//! the one file it edits rather than creates (#109, decision 8). It changes no
//! repository setting, so it prints the branch protection steps for a person to follow
//! (the evidence-slices decision, the branch-protection decision, #109 decision 9).

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::adoption::CODEOWNERS_PATHS;

/// Where releases are published, one directory per tag.
pub const RELEASES: &str = "https://github.com/vixygrey/malefica-mcp/releases/download";

/// The target the workflows run: GitHub's x64 Linux runners (the supported-platforms
/// decision).
pub const RUNNER_TARGET: &str = "x86_64-unknown-linux-musl";

/// The version a build from source that is not a release carries.
pub const DEVELOPMENT_VERSION: &str = "0.0.0";

/// The evidence workflow's path in a repository.
pub const EVIDENCE_WORKFLOW: &str = ".github/workflows/malefica-evidence.yml";

/// The test workflow's path in a repository.
pub const TEST_WORKFLOW: &str = ".github/workflows/malefica-test.yml";

const EVIDENCE_TEMPLATE: &str = include_str!("../templates/malefica-evidence.yml");
const TEST_TEMPLATE: &str = include_str!("../templates/malefica-test.yml");

/// The placeholders the templates hold, replaced when they are written.
const VERSION_PLACEHOLDER: &str = "@MALEFICA_VERSION@";
const SHA256_PLACEHOLDER: &str = "@MALEFICA_SHA256@";

/// The release the workflows run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The release's version, without the tag's leading `v`.
    pub version: String,
    /// The SHA-256 of its [`RUNNER_TARGET`] archive, in lowercase hexadecimal.
    pub sha256: String,
}

/// The archive a release publishes for `target`.
pub fn archive_name(version: &str, target: &str) -> String {
    format!("malefica-{version}-{target}.tar.gz")
}

/// Where a release's `SHA256SUMS` is published.
pub fn checksums_url(version: &str) -> String {
    format!("{RELEASES}/v{version}/SHA256SUMS")
}

/// Why the workflows cannot be written.
#[derive(Debug, Error)]
pub enum InstallError {
    #[error(
        "this is a development build of Malefica (version {version}), and the workflows must pin a release; install a released Malefica, then run its `malefica ci install`"
    )]
    DevelopmentBuild { version: String },
    #[error(
        "`{version}` is not a release version Malefica can pin; install a released Malefica, then run its `malefica ci install`"
    )]
    UnusableVersion { version: String },
    #[error(
        "cannot read the checksums of Malefica {version} from {url}: {reason}; check the network, and that release v{version} has been published, then run `malefica ci install` again"
    )]
    Checksums {
        version: String,
        url: String,
        reason: String,
    },
    #[error(
        "the checksums of Malefica {version} hold no single SHA-256 for {archive}, so the workflows cannot pin it; report this as a bug in the release"
    )]
    NoChecksum { version: String, archive: String },
    #[error(
        "{} is a symbolic link or not a directory, so Malefica will not write through it; replace it with a directory, then run `malefica ci install` again",
        path.display()
    )]
    NotADirectory { path: PathBuf },
    #[error(
        "{} is a symbolic link or not a regular file, so Malefica will not write to it; replace it with a regular file, then run `malefica ci install` again",
        path.display()
    )]
    NotAFile { path: PathBuf },
    #[error(
        "`{owner}` is not a CODEOWNERS owner; name a user as @name, a team as @org/team, or an email address"
    )]
    UnusableOwner { owner: String },
    #[error("--codeowners names no owner; name at least one, such as @name or @org/team")]
    NoOwners,
    #[error(
        "cannot write {}: {source}; check that the repository is writable, then run `malefica ci install` again",
        path.display()
    )]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

/// The release this build of Malefica is, pinned by the SHA-256 that `fetch` reads
/// from its `SHA256SUMS`. `fetch` gets the URL and returns the file's text; outside
/// tests it downloads it over HTTPS.
///
/// # Errors
///
/// Returns [`InstallError`] for a development build or a version that cannot be
/// pinned, when the checksums cannot be read, or when they hold no single SHA-256 for
/// the archive the workflows run.
pub fn pin(
    version: &str,
    fetch: impl Fn(&str) -> Result<String, String>,
) -> Result<Pin, InstallError> {
    if version == DEVELOPMENT_VERSION {
        return Err(InstallError::DevelopmentBuild {
            version: version.to_string(),
        });
    }
    if !is_release_version(version) {
        return Err(InstallError::UnusableVersion {
            version: version.to_string(),
        });
    }
    let url = checksums_url(version);
    let sums = fetch(&url).map_err(|reason| InstallError::Checksums {
        version: version.to_string(),
        url: url.clone(),
        reason,
    })?;
    let archive = archive_name(version, RUNNER_TARGET);
    let mut found = sums.lines().filter_map(|line| checksum_for(line, &archive));
    match (found.next(), found.next()) {
        (Some(sha256), None) => Ok(Pin {
            version: version.to_string(),
            sha256: sha256.to_string(),
        }),
        _ => Err(InstallError::NoChecksum {
            version: version.to_string(),
            archive,
        }),
    }
}

/// Whether `version` is `x.y.z`, with an optional pre-release of ASCII letters,
/// digits, dots, and hyphens, so it is safe in a URL, a file name, and a workflow.
fn is_release_version(version: &str) -> bool {
    let (release, pre) = match version.split_once('-') {
        Some((release, pre)) => (release, Some(pre)),
        None => (version, None),
    };
    let parts: Vec<&str> = release.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
        && pre.is_none_or(|pre| {
            !pre.is_empty()
                && pre
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
        })
}

/// The SHA-256 a `SHA256SUMS` line gives `archive`, as `sha256sum` writes it: 64
/// lowercase hexadecimal characters, a space, a space or `*`, and the file name.
fn checksum_for<'a>(line: &'a str, archive: &str) -> Option<&'a str> {
    let (sha256, rest) = line.split_once(' ')?;
    let name = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('*'))?;
    let is_hex = sha256.len() == 64
        && sha256
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    (is_hex && name.trim_end_matches('\r') == archive).then_some(sha256)
}

/// One workflow, as `ci install` writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workflow {
    /// Its path in the repository.
    pub path: &'static str,
    /// Its contents, with the release filled in.
    pub contents: String,
}

/// Both workflows, pinned to `pin`.
pub fn workflows(pin: &Pin) -> [Workflow; 2] {
    let fill = |template: &str| {
        template
            .replace(VERSION_PLACEHOLDER, &pin.version)
            .replace(SHA256_PLACEHOLDER, &pin.sha256)
    };
    [
        Workflow {
            path: EVIDENCE_WORKFLOW,
            contents: fill(EVIDENCE_TEMPLATE),
        },
        Workflow {
            path: TEST_WORKFLOW,
            contents: fill(TEST_TEMPLATE),
        },
    ]
}

/// What `install` did with each workflow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The release the written workflows pin.
    pub version: String,
    /// The workflows it wrote.
    pub written: Vec<&'static str>,
    /// The workflows that already existed, left as they were.
    pub kept: Vec<&'static str>,
}

impl Installed {
    /// What happened, in plain lines, with what to do next.
    pub fn report(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for path in &self.written {
            lines.push(format!(
                "Wrote {path}, pinned to Malefica {}.",
                self.version
            ));
        }
        for path in &self.kept {
            lines.push(format!(
                "Left {path} as it is: it already exists, and `malefica ci install` never overwrites a file. To replace it, delete it, then run `malefica ci install` again."
            ));
        }
        if self.written.contains(&TEST_WORKFLOW) {
            lines.push(format!(
                "{TEST_WORKFLOW} is yours to edit: add the steps your verify commands need, such as installing a toolchain, where its comment says."
            ));
        }
        if !self.written.is_empty() {
            lines.push(
                "Commit the workflows and merge them into the base branch: GitHub runs the base branch's copy of the evidence workflow, so it judges pull requests only once it is merged."
                    .to_string(),
            );
        }
        lines
    }
}

/// Writes both workflows, pinned to `pin`, into the repository at `root`, leaving any
/// that already exist as they are.
///
/// # Errors
///
/// Returns [`InstallError`] when `.github` or `.github/workflows` is a symbolic link
/// or not a directory, or when a file cannot be written.
pub fn install(root: &Path, pin: &Pin) -> Result<Installed, InstallError> {
    let mut installed = Installed {
        version: pin.version.clone(),
        written: Vec::new(),
        kept: Vec::new(),
    };
    for workflow in workflows(pin) {
        let path = root.join(workflow.path);
        if let Some(parent) = Path::new(workflow.path).parent() {
            real_directories(root, parent)?;
        }
        // `create_new` refuses an existing path, a symbolic link included, so nothing
        // is overwritten or written through a link.
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                file.write_all(workflow.contents.as_bytes())
                    .map_err(|source| InstallError::Write {
                        path: path.clone(),
                        source,
                    })?;
                installed.written.push(workflow.path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                installed.kept.push(workflow.path);
            }
            Err(source) => return Err(InstallError::Write { path, source }),
        }
    }
    Ok(installed)
}

/// Creates each directory of `relative` below `root` that does not exist, and refuses
/// one that is a symbolic link or not a directory.
fn real_directories(root: &Path, relative: &Path) -> Result<(), InstallError> {
    let mut path = root.to_path_buf();
    for part in relative.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(InstallError::NotADirectory { path }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(&path).map_err(|source| InstallError::Write {
                    path: path.clone(),
                    source,
                })?;
            }
            Err(source) => return Err(InstallError::Write { path, source }),
        }
    }
    Ok(())
}

/// The paths `--codeowners` gives owners: Malefica's settings, and the workflows that
/// judge pull requests (`docs/pull-request-workflows.md`).
pub const OWNED_PATHS: [&str; 2] = ["/.malefica/config/", "/.github/workflows/"];

/// Where `--codeowners` creates a CODEOWNERS file when the repository has none.
pub const NEW_CODEOWNERS: &str = CODEOWNERS_PATHS[0];

/// The comment `--codeowners` writes above the entries it adds.
const CODEOWNERS_COMMENT: &str = "# Malefica's settings and pull request workflows, added by `malefica ci install --codeowners`.";

/// The owners `--codeowners` names, checked so no entry it writes can be malformed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owners(Vec<String>);

impl Owners {
    /// Checks each owner: a user as `@name`, a team as `@org/team`, or an email
    /// address, with nothing that could break a CODEOWNERS line.
    ///
    /// # Errors
    ///
    /// Returns [`InstallError::NoOwners`] for an empty list, and
    /// [`InstallError::UnusableOwner`] for an owner of none of those forms.
    pub fn parse(owners: &[String]) -> Result<Self, InstallError> {
        if owners.is_empty() {
            return Err(InstallError::NoOwners);
        }
        for owner in owners {
            if !is_owner(owner) {
                return Err(InstallError::UnusableOwner {
                    owner: owner.clone(),
                });
            }
        }
        Ok(Self(owners.to_vec()))
    }
}

/// Whether `owner` is `@name`, `@org/team`, or an email address.
fn is_owner(owner: &str) -> bool {
    let name = |text: &str| {
        !text.is_empty()
            && !text.starts_with('-')
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    };
    let team = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    };
    if let Some(handle) = owner.strip_prefix('@') {
        return match handle.split_once('/') {
            Some((org, slug)) => name(org) && team(slug),
            None => name(handle),
        };
    }
    let email_part = |text: &str| {
        !text.is_empty()
            && text.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+')
            })
    };
    match owner.split_once('@') {
        Some((local, domain)) => {
            email_part(local)
                && email_part(domain)
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        }
        None => false,
    }
}

/// What `--codeowners` did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeOwners {
    /// The CODEOWNERS file it read or created.
    pub file: &'static str,
    /// Whether it created the file.
    pub created: bool,
    /// The entries it added.
    pub added: Vec<String>,
    /// The paths that already had an entry, left as they were.
    pub present: Vec<&'static str>,
}

impl CodeOwners {
    /// What happened, in plain lines, with what to do next.
    pub fn report(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.created {
            lines.push(format!("Created {}.", self.file));
        }
        for entry in &self.added {
            lines.push(format!("Added `{entry}` to {}.", self.file));
        }
        for path in &self.present {
            lines.push(format!(
                "Left the entry for `{path}` in {} as it is: the file already has one, and `malefica ci install` changes no line it did not add.",
                self.file
            ));
        }
        if !self.added.is_empty() {
            lines.push(format!(
                "GitHub reads CODEOWNERS from the base branch, so the owners take effect once {} is merged, and only count when the base branch's rules require a code owner's review.",
                self.file
            ));
        }
        lines
    }
}

/// Gives `owners` the [`OWNED_PATHS`] in the CODEOWNERS file GitHub reads first, or in
/// a new [`NEW_CODEOWNERS`] when there is none. A path that already has an entry keeps
/// it, and no line `--codeowners` did not add is changed: new entries are appended,
/// after the file's own, so they apply to those paths.
///
/// # Errors
///
/// Returns [`InstallError`] when the file is a symbolic link or not a regular file, a
/// directory on the way to it is one, or the file cannot be read or written.
pub fn add_codeowners(root: &Path, owners: &Owners) -> Result<CodeOwners, InstallError> {
    let existing = CODEOWNERS_PATHS
        .into_iter()
        .find(|path| fs::symlink_metadata(root.join(path)).is_ok());
    let file = existing.unwrap_or(NEW_CODEOWNERS);
    let path = root.join(file);
    if let Some(parent) = Path::new(file).parent() {
        real_directories(root, parent)?;
    }
    let text = match existing {
        None => String::new(),
        Some(_) => {
            let metadata = fs::symlink_metadata(&path).map_err(|source| InstallError::Write {
                path: path.clone(),
                source,
            })?;
            if !metadata.is_file() {
                return Err(InstallError::NotAFile { path });
            }
            fs::read_to_string(&path).map_err(|source| InstallError::Write {
                path: path.clone(),
                source,
            })?
        }
    };
    let patterns: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    let mut result = CodeOwners {
        file,
        created: existing.is_none(),
        added: Vec::new(),
        present: Vec::new(),
    };
    for owned in OWNED_PATHS {
        if patterns.contains(&owned) {
            result.present.push(owned);
        } else {
            result.added.push(format!("{owned} {}", owners.0.join(" ")));
        }
    }
    if result.added.is_empty() {
        return Ok(result);
    }
    let mut addition = String::new();
    if !text.is_empty() {
        if !text.ends_with('\n') {
            addition.push('\n');
        }
        addition.push('\n');
    }
    addition.push_str(CODEOWNERS_COMMENT);
    addition.push('\n');
    for entry in &result.added {
        addition.push_str(entry);
        addition.push('\n');
    }
    // Appending leaves every existing byte as it was. A new file is created with
    // `create_new`, which refuses a path that appeared since it was looked for.
    let mut options = OpenOptions::new();
    if existing.is_some() {
        options.append(true);
    } else {
        options.write(true).create_new(true);
    }
    let mut handle = options.open(&path).map_err(|source| InstallError::Write {
        path: path.clone(),
        source,
    })?;
    handle
        .write_all(addition.as_bytes())
        .map_err(|source| InstallError::Write { path, source })?;
    Ok(result)
}

/// The repository settings a person makes after `ci install`, because Malefica changes
/// none itself (the evidence-slices decision), with the branch-protection decision's
/// advice on agents' credentials.
pub fn setup_steps() -> Vec<String> {
    vec![
        "Then, in the repository's settings on GitHub, protect the base branch with a branch ruleset:".to_string(),
        "  1. Require the `malefica evidence` status check to pass before merging.".to_string(),
        "  2. Require a pull request before merging.".to_string(),
        "  3. Block force pushes, and block deletion.".to_string(),
        "Malefica changes no repository setting itself, so a person makes these.".to_string(),
        "Recommended for agents: give each agent a fine-grained token or a GitHub App installation with no Administration and no Actions write permission. Agents usually need Contents, Pull requests, and Issues. Keep administrator tokens out of their environment, and make sure no account an agent acts as, through a token or an SSH key, can bypass the base branch's rules (the branch-protection decision, proposed).".to_string(),
    ]
}

#[cfg(test)]
#[path = "ci_install_tests.rs"]
mod tests;
