//! The settings that apply locally: `gates.toml` from the base commit, and whether
//! `HEAD` holds settings that are pending (the settings-from-the-base decision).
//!
//! Local checks read `.malefica/config/` from the base, a remote-tracking ref the
//! developer chose, so a commit that loosens settings changes nothing until a person
//! merges it. Choosing and storing the base is trust's job (the settings-from-the-base
//! decision); this module is given the choice and reads exactly that commit. When the
//! developer chose no base, as a repository with no remote may, settings come from
//! `HEAD` instead (section 3), and nothing is ever pending.
//!
//! Settings at `HEAD` that differ from the base are pending: they are reported, never
//! applied (section 4). No flag or environment variable applies them early.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::committed_config::{CONFIG_DIR, CommittedConfig, ConfigReadError, head_commit, read_at};
use crate::gates_config::{GATES_FILE, GatesConfig, GatesError, parse};
use crate::record_entry::ObjectId;
use crate::rules_config::{RULES_FILE, RulesConfig, RulesError, parse as parse_rules};

/// Where the settings come from, as the developer chose (the settings-from-the-base
/// decision).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base<'a> {
    /// A remote-tracking ref, such as `origin/main`, at the commit it was last fetched
    /// at.
    Ref {
        /// The ref's short name, for messages.
        name: &'a str,
        /// The full ID of the commit it points to.
        commit: &'a str,
    },
    /// No base: settings come from `HEAD`, and take effect on commit.
    NoBase,
}

/// Whether `HEAD` holds settings the base does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    /// `HEAD`'s settings are the base's, or there is no base.
    None,
    /// `.malefica/config/` at `HEAD` differs from the base, so its changes wait for a
    /// merge.
    Differs,
    /// `.malefica/config/` at `HEAD` cannot be read as settings, so it differs from
    /// the base in a way that would also be refused after a merge.
    Unreadable {
        /// Why, with what to do next.
        reason: String,
    },
}

/// The settings that apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The base commit, or `None` when the developer chose no base. The record's
    /// `base` field holds it (the settings-from-the-base decision).
    pub base: Option<ObjectId>,
    /// `.malefica/config/` at the commit the settings came from, for the record's
    /// `config` digest.
    pub config: CommittedConfig,
    /// The checked `gates.toml`.
    pub gates: GatesConfig,
    /// The checked `rules.toml`, or every default when the commit has none.
    pub rules: RulesConfig,
    /// Whether `HEAD` holds settings that are not applied.
    pub pending: Pending,
}

/// Settings Malefica cannot use, so nothing may be run or judged (the
/// settings-from-the-base decision: with no settings, the checks fail closed).
#[derive(Debug, Error)]
pub enum SettingsError {
    #[error(
        "the repository has no commits, and with no base branch Malefica reads its settings from HEAD; commit {CONFIG_DIR}/{GATES_FILE}, then try again"
    )]
    NoCommits,
    #[error(
        "Malefica is not configured on `{base}` (commit {commit}): {CONFIG_DIR}/ does not exist there; {}",
        merge_advice(*no_base)
    )]
    NotConfigured {
        base: String,
        commit: String,
        no_base: bool,
    },
    #[error(
        "{CONFIG_DIR}/ on `{base}` (commit {commit}) has no {GATES_FILE}; {}",
        merge_advice(*no_base)
    )]
    NoGatesFile {
        base: String,
        commit: String,
        no_base: bool,
    },
    #[error(
        "{CONFIG_DIR}/{source}. It was read from `{base}` (commit {commit}); {}",
        fix_advice(*no_base)
    )]
    Invalid {
        base: String,
        commit: String,
        no_base: bool,
        #[source]
        source: GatesError,
    },
    #[error(
        "{CONFIG_DIR}/{source}. It was read from `{base}` (commit {commit}); {}",
        fix_advice(*no_base)
    )]
    InvalidRules {
        base: String,
        commit: String,
        no_base: bool,
        #[source]
        source: RulesError,
    },
    #[error("{0}")]
    Read(#[from] ConfigReadError),
}

fn merge_advice(no_base: bool) -> &'static str {
    if no_base {
        "commit the settings, then try again"
    } else {
        "merge the pull request that adds .malefica/config/, then fetch"
    }
}

fn fix_advice(no_base: bool) -> &'static str {
    if no_base {
        "fix it and commit the fix"
    } else {
        "ask a maintainer to fix it in a pull request to the base branch, then fetch; local changes to it are not applied until they merge"
    }
}

/// Reads the settings that apply under `base`.
///
/// # Errors
///
/// Returns [`SettingsError`] when there is nothing to read, when the base has no
/// settings or no `gates.toml`, when `gates.toml` or `rules.toml` is invalid, or when
/// git fails. In
/// every case nothing may run, because Malefica has no rules to run it by.
pub fn load(
    repo_root: &Path,
    base: Base<'_>,
    git: impl Fn() -> Command,
) -> Result<Settings, SettingsError> {
    let (label, commit, no_base) = match base {
        Base::Ref { name, commit } => (name.to_string(), commit.to_string(), false),
        Base::NoBase => match head_commit(repo_root, &git)? {
            Some(head) => ("HEAD".to_string(), head, true),
            None => return Err(SettingsError::NoCommits),
        },
    };
    let Some(config) = read_at(repo_root, &commit, &git)? else {
        return Err(SettingsError::NotConfigured {
            base: label,
            commit,
            no_base,
        });
    };
    let Some(bytes) = config.files.get(GATES_FILE) else {
        return Err(SettingsError::NoGatesFile {
            base: label,
            commit: config.commit,
            no_base,
        });
    };
    let gates = parse(bytes).map_err(|source| SettingsError::Invalid {
        base: label.clone(),
        commit: config.commit.clone(),
        no_base,
        source,
    })?;
    let rules = match config.files.get(RULES_FILE) {
        None => RulesConfig::default(),
        Some(bytes) => {
            parse_rules(bytes, |path| config.files.contains_key(path)).map_err(|source| {
                SettingsError::InvalidRules {
                    base: label,
                    commit: config.commit.clone(),
                    no_base,
                    source,
                }
            })?
        }
    };
    let pending = if no_base {
        Pending::None
    } else {
        pending(repo_root, &config, &git)?
    };
    let base = if no_base {
        None
    } else {
        Some(ObjectId::parse(&config.commit).ok_or_else(|| {
            ConfigReadError::UnexpectedGitOutput {
                args: "rev-parse".to_string(),
                detail: format!("{:?} is not a commit ID", config.commit),
            }
        })?)
    };
    Ok(Settings {
        base,
        config,
        gates,
        rules,
        pending,
    })
}

/// Whether `.malefica/config/` at `HEAD` differs from `base`.
fn pending(
    repo_root: &Path,
    base: &CommittedConfig,
    git: &impl Fn() -> Command,
) -> Result<Pending, SettingsError> {
    let Some(head) = head_commit(repo_root, git)? else {
        return Ok(Pending::None);
    };
    if head == base.commit {
        return Ok(Pending::None);
    }
    match read_at(repo_root, &head, git) {
        // Equal trees hold equal files, so comparing the IDs compares everything.
        Ok(Some(config)) if config.tree == base.tree => Ok(Pending::None),
        Ok(_) => Ok(Pending::Differs),
        Err(
            error @ (ConfigReadError::NotARegularFile { .. }
            | ConfigReadError::NotADirectory { .. }
            | ConfigReadError::TooManyFiles { .. }
            | ConfigReadError::FileTooLarge { .. }),
        ) => Ok(Pending::Unreadable {
            reason: error.to_string(),
        }),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
#[path = "base_config_tests.rs"]
mod tests;
