//! `malefica ci install`: writes the pull request workflows from templates in the
//! binary (ADR-0001, ADR-0003, #109).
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

use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use thiserror::Error;

/// Where releases are published, one directory per tag.
pub const RELEASES: &str = "https://github.com/vixygrey/malefica-mcp/releases/download";

/// The target the workflows run: GitHub's x64 Linux runners (ADR-0021).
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

#[cfg(test)]
#[path = "ci_install_tests.rs"]
mod tests;
