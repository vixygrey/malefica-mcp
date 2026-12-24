//! The pull request check [the Hearing]: judges a pull request's head against the base
//! commit's rules, from its commits and evidence slices, read only through git (the
//! evidence-slices decision, the pull-request-check decision, the file-classes
//! decision, the git-only decision, the slice-disclosure decision, decided on #107).
//!
//! It never runs anything from the pull request. Its verdict and the properties it
//! lists depend only on the head commit, the base commit, the rules there, and
//! [`VERIFIER_ID`]. Evidence from slices is self-reported until chain heads are
//! signed, and every word it writes says so.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::adoption::{self, Adoption, AdoptionSlices, CODEOWNERS_PATHS, Detection, added_rules};
use crate::command_set::CommandSet;
use crate::committed_config::{CONFIG_DIR, CommittedConfig, ConfigReadError, read_at};
use crate::file_class::FileClasses;
use crate::final_code::{Evidence, HeadTrees, disclosed, is_judged, items, judged_paths};
use crate::record_entry::{ChainId, ObjectId};
use crate::record_hash::{Entry, Sha256Digest};
use crate::record_trailer::{TRAILER_KEY, trailers_in};
use crate::rules_config::Share;
use crate::settings_signature::{self, Signature};
use crate::slice::{self, EVIDENCE_DIR, MergedChain, Slice, parse_file_name};

/// The verifier's identity, which changes whenever its logic changes materially
/// (the pull-request-check decision).
pub const VERIFIER_ID: &str = "https://malefica-mcp.dev/verifier/check-pr/v1";

/// The most slice files one pull request may bring to be read, base slices included.
pub const MAX_SLICES: usize = 1_000;

/// The most slice bytes one pull request may bring to be read, base slices included.
pub const MAX_SLICE_BYTES: u64 = 256 << 20;

/// The most items the report lists under one heading.
const MAX_LISTED: usize = 20;

/// A claim the check makes, by its the pull-request-check decision property name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Property {
    SettingsIsolated,
    SettingsSigned,
    SlicesConsistent,
    TrailersAnchored,
    FinalCodeSelfReported,
}

impl Property {
    /// The property's name, an identifier that never changes meaning.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SettingsIsolated => "MALEFICA_SETTINGS_ISOLATED",
            Self::SettingsSigned => "MALEFICA_SETTINGS_SIGNED",
            Self::SlicesConsistent => "MALEFICA_SLICES_CONSISTENT",
            Self::TrailersAnchored => "MALEFICA_TRAILERS_ANCHORED",
            Self::FinalCodeSelfReported => "MALEFICA_FINAL_CODE_SELF_REPORTED",
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::SettingsIsolated => "Settings changes stand alone",
            Self::SettingsSigned => "Settings changes are signed",
            Self::SlicesConsistent => "Evidence slices are well formed and agree",
            Self::TrailersAnchored => "Commit trailers name evidence the pull request holds",
            Self::FinalCodeSelfReported => {
                "The final code was observed passing (self-reported evidence)"
            }
        }
    }
}

/// One check: whether the base's rules require it, and what failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    pub property: Property,
    pub required: bool,
    pub problems: Vec<String>,
}

impl Outcome {
    pub fn holds(&self) -> bool {
        self.problems.is_empty()
    }
}

/// A file the check judged, and the entry that observed its content at the head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgedFile {
    pub path: String,
    /// Its blob at the head, or `None` when the pull request deletes it.
    pub blob: Option<ObjectId>,
    /// The chain and `seq` of the newest disclosed passing run that observed it.
    pub observed_by: Option<(ChainId, u64)>,
}

/// One commit of the pull request, for the informational per-commit report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitReport {
    pub commit: ObjectId,
    /// Judged files the commit changes whose content there no run observed.
    pub unobserved: Vec<String>,
    /// How many judged files it changes.
    pub judged: usize,
}

/// The judgement of a pull request whose base has settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    pub base: ObjectId,
    pub head: ObjectId,
    pub head_tree: ObjectId,
    pub config_tree: String,
    pub commands: Sha256Digest,
    pub outcomes: Vec<Outcome>,
    pub files: Vec<JudgedFile>,
    /// Paths a settings change in the pull request moves out of the implementation
    /// class, or why the pull request's settings cannot be read.
    pub moved_out: Result<Vec<String>, String>,
    pub commits: Vec<CommitReport>,
}

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Neither the base nor the head has `.malefica/config/`: Malefica is not in use.
    NotInUse {
        base: ObjectId,
        head: ObjectId,
    },
    /// The base has no `.malefica/config/` and the head does, so the pull request
    /// adopts Malefica and nothing is judged (the evidence-slices decision, the
    /// pull-request-check decision).
    Adoption(Box<Adoption>),
    Judged(Box<Judgement>),
}

impl Judgement {
    /// Whether every check the base's rules require holds.
    pub fn passed(&self) -> bool {
        self.outcomes
            .iter()
            .all(|outcome| !outcome.required || outcome.holds())
    }

    /// The properties that hold and the rules require, in the pull-request-check
    /// decision's order.
    pub fn properties(&self) -> Vec<&'static str> {
        self.outcomes
            .iter()
            .filter(|outcome| outcome.required && outcome.holds())
            .map(|outcome| outcome.property.name())
            .collect()
    }

    /// The plain report, in Markdown.
    ///
    /// # Errors
    ///
    /// Returns [`std::fmt::Error`] only if formatting fails, which writing to a
    /// `String` never does.
    pub fn report(&self) -> Result<String, std::fmt::Error> {
        let mut out = String::new();
        let verdict = if self.passed() { "passed" } else { "failed" };
        writeln!(
            out,
            "# Malefica pull request check {verdict}\n\nHead {} judged under the rules at base {}.\nEvidence from slices is self-reported: the contributor's machine wrote it, and nothing signs it yet.\n",
            self.head, self.base
        )?;
        for outcome in &self.outcomes {
            let state = match (outcome.required, outcome.holds()) {
                (false, _) => "not required by the base's rules",
                (true, true) => "holds",
                (true, false) => "fails",
            };
            writeln!(out, "- **{}**: {state}", outcome.property.title())?;
            if outcome.required {
                list(&mut out, &outcome.problems, "  ")?;
            }
        }
        if !self.files.is_empty() {
            writeln!(out, "\n## Judged files\n")?;
            let lines: Vec<String> = self
                .files
                .iter()
                .map(|file| match &file.observed_by {
                    Some((chain, seq)) => {
                        format!("`{}`: observed by entry {seq} of chain {chain}", file.path)
                    }
                    None => format!("`{}`: not observed", file.path),
                })
                .collect();
            list(&mut out, &lines, "")?;
        }
        match &self.moved_out {
            Ok(paths) if paths.is_empty() => {}
            Ok(paths) => {
                writeln!(
                    out,
                    "\n## Paths the pull request's settings move out of implementation\n\nThe base's rules still apply to this pull request. After it merges, the edit check no longer judges these:\n"
                )?;
                let lines: Vec<String> = paths.iter().map(|path| format!("`{path}`")).collect();
                list(&mut out, &lines, "")?;
            }
            Err(reason) => {
                writeln!(
                    out,
                    "\n## The pull request's settings\n\nThey cannot be read, so the paths they would move out of implementation are unknown: {reason}"
                )?;
            }
        }
        if !self.commits.is_empty() {
            writeln!(
                out,
                "\n## Each commit (for information only)\n\nA rebased or merged commit can show code no run observed while the pull request passes, because the check judges the final code.\n"
            )?;
            let lines: Vec<String> = self
                .commits
                .iter()
                .map(|commit| {
                    let short = &commit.commit.as_str()[..12];
                    if commit.judged == 0 {
                        format!("{short}: changes no judged file")
                    } else if commit.unobserved.is_empty() {
                        format!("{short}: its content was observed")
                    } else {
                        format!(
                            "{short}: not observed: {}",
                            commit
                                .unobserved
                                .iter()
                                .map(|p| format!("`{p}`"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    }
                })
                .collect();
            list(&mut out, &lines, "")?;
        }
        Ok(out)
    }
}

impl Verdict {
    /// The one-line report when Malefica is not in use.
    pub fn not_in_use_report(base: &ObjectId, head: &ObjectId) -> String {
        format!(
            "# Malefica pull request check: not in use\n\nNeither the base commit {base} nor the head {head} has `{CONFIG_DIR}/`, so Malefica is not in use here and there is nothing to judge.\n"
        )
    }
}

fn list(out: &mut String, lines: &[String], indent: &str) -> std::fmt::Result {
    for line in lines.iter().take(MAX_LISTED) {
        writeln!(out, "{indent}- {line}")?;
    }
    if lines.len() > MAX_LISTED {
        writeln!(out, "{indent}- and {} more", lines.len() - MAX_LISTED)?;
    }
    Ok(())
}

/// A pull request the check could not judge, so it neither passes nor fails.
#[derive(Debug, Error)]
pub enum CheckError {
    #[error(
        "`{spec}` is not a commit in this repository; fetch the pull request's head and its base, then pass their commit IDs"
    )]
    UnknownCommit { spec: String },
    #[error(
        "the base's settings cannot be used: {reason}; the base branch must hold valid settings, so fix them there"
    )]
    BaseSettings { reason: String },
    #[error("{0}")]
    Config(#[from] ConfigReadError),
    #[error("a path at {commit} is not UTF-8, so its file class cannot be decided; rename it")]
    NotUtf8 { commit: String },
    #[error("`git {args}` failed: {detail}; check that the clone holds both commits and git works")]
    Git { args: String, detail: String },
}

/// One entry of a tree listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TreeEntry {
    pub(crate) kind: String,
    pub(crate) id: ObjectId,
    pub(crate) size: Option<u64>,
}

pub(crate) type Tree = BTreeMap<String, TreeEntry>;

/// What the check reads git through.
pub(crate) struct Git<'a, G: Fn() -> Command> {
    pub(crate) root: &'a Path,
    pub(crate) git: &'a G,
}

impl<G: Fn() -> Command> Git<'_, G> {
    fn run(&self, args: &[&str]) -> Result<Vec<u8>, CheckError> {
        let failed = |detail: String| CheckError::Git {
            args: args.join(" "),
            detail,
        };
        let output = (self.git)()
            .args(args)
            .current_dir(self.root)
            .output()
            .map_err(|error| failed(error.to_string()))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(failed(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ))
        }
    }

    /// Whether the command succeeds, for questions git answers with its status.
    pub(crate) fn succeeds(&self, args: &[&str]) -> Result<bool, CheckError> {
        (self.git)()
            .args(args)
            .current_dir(self.root)
            .output()
            .map(|output| output.status.success())
            .map_err(|error| CheckError::Git {
                args: args.join(" "),
                detail: error.to_string(),
            })
    }

    fn resolve(&self, spec: &str) -> Result<ObjectId, CheckError> {
        let unknown = || CheckError::UnknownCommit {
            spec: spec.to_string(),
        };
        if spec.is_empty() || spec.starts_with('-') {
            return Err(unknown());
        }
        let peeled = format!("{spec}^{{commit}}");
        let output = (self.git)()
            .args(["rev-parse", "--verify", "--quiet", &peeled])
            .current_dir(self.root)
            .output()
            .map_err(|error| CheckError::Git {
                args: format!("rev-parse --verify {peeled}"),
                detail: error.to_string(),
            })?;
        if !output.status.success() {
            return Err(unknown());
        }
        ObjectId::parse(String::from_utf8_lossy(&output.stdout).trim()).ok_or_else(unknown)
    }

    fn tree_id(&self, commit: &ObjectId) -> Result<ObjectId, CheckError> {
        let spec = format!("{commit}^{{tree}}");
        let output = self.run(&["rev-parse", &spec])?;
        ObjectId::parse(String::from_utf8_lossy(&output).trim()).ok_or_else(|| CheckError::Git {
            args: format!("rev-parse {spec}"),
            detail: "it printed no tree ID".to_string(),
        })
    }

    fn merge_base(&self, base: &ObjectId, head: &ObjectId) -> Result<Option<ObjectId>, CheckError> {
        let output = (self.git)()
            .args(["merge-base", base.as_str(), head.as_str()])
            .current_dir(self.root)
            .output()
            .map_err(|error| CheckError::Git {
                args: "merge-base".to_string(),
                detail: error.to_string(),
            })?;
        // Exit 1 with no output means the commits share no history.
        match output.status.code() {
            Some(0) => Ok(ObjectId::parse(
                String::from_utf8_lossy(&output.stdout).trim(),
            )),
            Some(1) if output.stdout.is_empty() => Ok(None),
            _ => Err(CheckError::Git {
                args: "merge-base".to_string(),
                detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            }),
        }
    }

    pub(crate) fn tree(&self, commit: &ObjectId) -> Result<Tree, CheckError> {
        let output = self.run(&["ls-tree", "-r", "-z", "-l", "--full-tree", commit.as_str()])?;
        let malformed = || CheckError::Git {
            args: format!("ls-tree {commit}"),
            detail: "it printed something that is not a tree entry".to_string(),
        };
        let mut tree = Tree::new();
        for record in output.split(|byte| *byte == 0).filter(|r| !r.is_empty()) {
            let tab = record
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or_else(malformed)?;
            let path =
                std::str::from_utf8(&record[tab + 1..]).map_err(|_| CheckError::NotUtf8 {
                    commit: commit.to_string(),
                })?;
            let meta = std::str::from_utf8(&record[..tab]).map_err(|_| malformed())?;
            let mut fields = meta.split_whitespace();
            let (Some(_mode), Some(kind), Some(id), Some(size)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(malformed());
            };
            tree.insert(
                path.to_string(),
                TreeEntry {
                    kind: kind.to_string(),
                    id: ObjectId::parse(id).ok_or_else(malformed)?,
                    size: size.parse().ok(),
                },
            );
        }
        Ok(tree)
    }

    fn blob(&self, id: &ObjectId) -> Result<Vec<u8>, CheckError> {
        self.run(&["cat-file", "blob", id.as_str()])
    }

    /// Each commit `base..head` brings, oldest first, with its parents.
    fn commits(
        &self,
        base: &ObjectId,
        head: &ObjectId,
    ) -> Result<Vec<(ObjectId, Vec<ObjectId>)>, CheckError> {
        let range = format!("{base}..{head}");
        let output = self.run(&["rev-list", "--reverse", "--topo-order", "--parents", &range])?;
        let text = String::from_utf8_lossy(&output);
        let malformed = || CheckError::Git {
            args: format!("rev-list {range}"),
            detail: "it printed something that is not a commit ID".to_string(),
        };
        text.lines()
            .map(|line| {
                let mut ids = line
                    .split(' ')
                    .map(|id| ObjectId::parse(id).ok_or_else(malformed));
                let commit = ids.next().ok_or_else(malformed)??;
                Ok((commit, ids.collect::<Result<Vec<_>, _>>()?))
            })
            .collect()
    }

    /// The paths a commit changes, with their content there (`None` when deleted): for
    /// a merge, only paths whose content differs from every parent (decision 4).
    fn changes(
        &self,
        commit: &ObjectId,
        parents: usize,
    ) -> Result<BTreeMap<String, Option<ObjectId>>, CheckError> {
        let mut args = vec![
            "diff-tree",
            "-r",
            "-z",
            "--no-commit-id",
            "--raw",
            "--no-abbrev",
            "--no-renames",
        ];
        match parents {
            0 => args.push("--root"),
            1 => {}
            _ => args.push("-c"),
        }
        args.push(commit.as_str());
        let output = self.run(&args)?;
        let malformed = || CheckError::Git {
            args: format!("diff-tree {commit}"),
            detail: "it printed something that is not a raw diff".to_string(),
        };
        let mut changes = BTreeMap::new();
        let mut fields = output.split(|byte| *byte == 0);
        while let Some(meta) = fields.next() {
            if meta.is_empty() {
                continue;
            }
            let path = fields.next().ok_or_else(malformed)?;
            let path = std::str::from_utf8(path).map_err(|_| CheckError::NotUtf8 {
                commit: commit.to_string(),
            })?;
            let meta = std::str::from_utf8(meta).map_err(|_| malformed())?;
            let colons = meta.chars().take_while(|c| *c == ':').count();
            let tokens: Vec<&str> = meta[colons..].split_whitespace().collect();
            // `colons` parents: modes for each and the result, then IDs likewise.
            let result = tokens.get(2 * colons + 1).ok_or_else(malformed)?;
            let id = ObjectId::parse(result).ok_or_else(malformed)?;
            let deleted = id.as_str().bytes().all(|byte| byte == b'0');
            changes.insert(path.to_string(), (!deleted).then_some(id));
        }
        Ok(changes)
    }
}

/// Judges the pull request from `base` to `head`, both given as commits.
///
/// # Errors
///
/// Returns [`CheckError`] when a commit is unknown, git fails, or the base's own
/// settings cannot be read, so the pull request can be neither passed nor failed.
pub fn check<G: Fn() -> Command>(
    root: &Path,
    base: &str,
    head: &str,
    git: G,
) -> Result<Verdict, CheckError> {
    let reader = Git { root, git: &git };
    let base = reader.resolve(base)?;
    let head = reader.resolve(head)?;
    let Some(config) = read_at(root, base.as_str(), &git)? else {
        return adoption(&reader, root, base, head, &git);
    };
    let (gates, rules) = config
        .settings()
        .map_err(|reason| CheckError::BaseSettings { reason })?;
    let commands = CommandSet::of(&gates)
        .digest()
        .map_err(|error| CheckError::BaseSettings {
            reason: error.to_string(),
        })?;
    let merge_base = reader.merge_base(&base, &head)?;
    let base_tree = reader.tree(&base)?;
    let head_tree = reader.tree(&head)?;
    let merge_tree = match &merge_base {
        Some(commit) => Some(reader.tree(commit)?),
        None => None,
    };
    let classes = gates.files();
    let judged = judged_paths(&base_tree, &head_tree, merge_tree.as_ref(), classes);

    let (slice_problems, merged) =
        read_slices(&reader, &base_tree, &head_tree, merge_tree.as_ref())?;
    let evidence = merged
        .as_ref()
        .map(|chains| Evidence::of(chains, &commands));

    let mut final_problems = Vec::new();
    let mut files = Vec::new();
    let mut heads = HeadTrees::default();
    for (path, blob) in &judged {
        let observed_by = match &evidence {
            Some(evidence) => evidence.observer(path, blob.as_ref(), &reader, &mut heads)?,
            None => None,
        };
        if observed_by.is_none() {
            final_problems.push(format!(
                "`{path}` at the head was not observed by a disclosed, passing run under the base's commands; rerun the verify gate on this content, then commit, or run `malefica evidence commit`"
            ));
        }
        files.push(JudgedFile {
            path: path.clone(),
            blob: blob.clone(),
            observed_by,
        });
    }
    if merged.is_none() && !judged.is_empty() {
        final_problems.insert(0, "the slices could not be merged, so no evidence could be read from them; fix the slice problems first".to_string());
    }

    let commits = reader.commits(&base, &head)?;
    let mut isolation = Vec::new();
    let mut settings_commits = Vec::new();
    let mut reports = Vec::new();
    for (commit, parents) in &commits {
        let changes = reader.changes(commit, parents.len())?;
        let config_prefix = format!("{CONFIG_DIR}/");
        let evidence_prefix = format!("{EVIDENCE_DIR}/");
        let touches_config = changes.keys().any(|path| path.starts_with(&config_prefix));
        if touches_config {
            settings_commits.push(commit.clone());
            let others: Vec<&String> = changes
                .keys()
                .filter(|path| {
                    !path.starts_with(&config_prefix) && !path.starts_with(&evidence_prefix)
                })
                .collect();
            if !others.is_empty() {
                isolation.push(format!(
                    "commit {commit} changes {CONFIG_DIR}/ and also {}; split it so the settings change is a commit of its own",
                    others.iter().take(5).map(|p| format!("`{p}`")).collect::<Vec<_>>().join(", ")
                ));
            }
        }
        let mut unobserved = Vec::new();
        let mut judged_here = 0;
        for (path, blob) in &changes {
            if !is_judged(classes, path) {
                continue;
            }
            judged_here += 1;
            let observed = match &evidence {
                Some(evidence) => evidence
                    .observer(path, blob.as_ref(), &reader, &mut heads)?
                    .is_some(),
                None => false,
            };
            if !observed {
                unobserved.push(path.clone());
            }
        }
        reports.push(CommitReport {
            commit: commit.clone(),
            unobserved,
            judged: judged_here,
        });
    }

    let mut signed_problems = Vec::new();
    if let Some(signers_path) = rules.signed_by() {
        let below = signers_path
            .strip_prefix(&format!("{CONFIG_DIR}/"))
            .unwrap_or(signers_path);
        let signers = config.files.get(below).cloned().unwrap_or_default();
        for commit in &settings_commits {
            let verdict =
                settings_signature::verify(root, commit, &signers, &git).map_err(|error| {
                    CheckError::Git {
                        args: format!("verify-commit {commit}"),
                        detail: error.to_string(),
                    }
                })?;
            let problem = match verdict {
                Signature::Verified => continue,
                Signature::Unsigned => "is not signed".to_string(),
                Signature::NotSsh => {
                    "is signed, but not with SSH, so the allowed-signers file cannot decide"
                        .to_string()
                }
                Signature::Rejected { detail } => {
                    format!("has a signature git did not verify against {signers_path} ({detail})")
                }
            };
            signed_problems.push(format!(
                "settings commit {commit} {problem}; sign it with a key {signers_path} lists"
            ));
        }
    }

    let trailer_problems =
        if rules.evidence().commit_trailer && rules.evidence().share == Share::Commit {
            trailer_problems(root, &base, &head, merged.as_ref(), &git)?
        } else {
            Vec::new()
        };

    let moved_out = moved_out(root, &head, &config, classes, &head_tree, &git);
    let sharing = rules.evidence().share == Share::Commit;
    let outcomes = vec![
        Outcome {
            property: Property::SettingsIsolated,
            required: true,
            problems: isolation,
        },
        Outcome {
            property: Property::SettingsSigned,
            required: rules.signed_by().is_some(),
            problems: signed_problems,
        },
        Outcome {
            property: Property::SlicesConsistent,
            required: true,
            problems: slice_problems,
        },
        Outcome {
            property: Property::TrailersAnchored,
            required: rules.evidence().commit_trailer && sharing,
            problems: trailer_problems,
        },
        Outcome {
            property: Property::FinalCodeSelfReported,
            required: sharing,
            problems: final_problems,
        },
    ];
    let head_tree_id = reader.tree_id(&head)?;
    Ok(Verdict::Judged(Box::new(Judgement {
        base,
        head,
        head_tree: head_tree_id,
        config_tree: config.tree.clone(),
        commands,
        outcomes,
        files,
        moved_out,
        commits: reports,
    })))
}

/// The adoption report for `head`, whose base has no settings (decided on #108).
fn adoption<G: Fn() -> Command>(
    reader: &Git<'_, G>,
    root: &Path,
    base: ObjectId,
    head: ObjectId,
    git: &G,
) -> Result<Verdict, CheckError> {
    let config = match read_at(root, head.as_str(), git) {
        Ok(None) => return Ok(Verdict::NotInUse { base, head }),
        Ok(Some(config)) => Ok(config),
        Err(
            error @ (ConfigReadError::NotARegularFile { .. }
            | ConfigReadError::NotADirectory { .. }
            | ConfigReadError::TooManyFiles { .. }
            | ConfigReadError::FileTooLarge { .. }),
        ) => Err(error.to_string()),
        Err(error) => return Err(error.into()),
    };
    let head_tree = reader.tree(&head)?;
    let decisions = config
        .and_then(|config| config.settings())
        .map(|(gates, rules)| adoption::decisions(&gates, &rules, head_tree.keys()));
    let mut codeowners = None;
    if let Some(path) = CODEOWNERS_PATHS
        .iter()
        .find(|path| head_tree.contains_key(**path))
    {
        let text = |tree: &Tree| -> Result<Option<String>, CheckError> {
            tree.get(*path)
                .map(|entry| {
                    reader
                        .blob(&entry.id)
                        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                })
                .transpose()
        };
        let head_text = text(&head_tree)?.unwrap_or_default();
        let base_text = text(&reader.tree(&base)?)?;
        codeowners = Some((
            (*path).to_string(),
            added_rules(&head_text, base_text.as_deref()),
        ));
    }
    let merge_tree = match reader.merge_base(&base, &head)? {
        Some(commit) => Some(reader.tree(&commit)?),
        None => None,
    };
    let (problems, merged) = read_slices(
        reader,
        &reader.tree(&base)?,
        &head_tree,
        merge_tree.as_ref(),
    )?;
    let slices = AdoptionSlices {
        problems,
        detected: merged.as_ref().map(detections),
    };
    Ok(Verdict::Adoption(Box::new(Adoption {
        base,
        head,
        decisions,
        codeowners,
        slices,
    })))
}

/// Each chain's newest disclosed `detected` entry (the project-trust decision).
fn detections(chains: &BTreeMap<ChainId, MergedChain>) -> Vec<Detection> {
    chains
        .iter()
        .filter_map(|(chain, merged)| {
            merged
                .entries
                .values()
                .rev()
                .find_map(|entry| detection(chain, entry))
        })
        .collect()
}

/// The detection a merged entry gives, when it is a `detected` entry with every field
/// it needs disclosed. A slice Malefica cuts discloses every one (the project-trust
/// decision), so an entry that hides any is not read as a detection.
fn detection(chain: &ChainId, entry: &Entry) -> Option<Detection> {
    if disclosed(entry, "kind")?.as_str()? != "detected" {
        return None;
    }
    let test = serde_json::from_value(disclosed(entry, "test")?.clone()).ok()?;
    let mut verify = Vec::new();
    for name in items(entry.fields(), "verify") {
        let position: usize = name.split_once('.')?.1.parse().ok()?;
        let command = serde_json::from_value(disclosed(entry, name)?.clone()).ok()?;
        verify.push((position, command));
    }
    verify.sort_by_key(|(position, _)| *position);
    Some(Detection {
        chain: chain.clone(),
        seq: entry.seq(),
        verify: verify.into_iter().map(|(_, command)| command).collect(),
        test,
    })
}

/// Reads the pull request's slices and the base slices they overlap (decision 2),
/// returning every problem found and the merged chains, or `None` when they do not
/// merge.
fn read_slices<G: Fn() -> Command>(
    reader: &Git<'_, G>,
    base: &Tree,
    head: &Tree,
    merge: Option<&Tree>,
) -> Result<SliceReading, CheckError> {
    let prefix = format!("{EVIDENCE_DIR}/");
    let in_evidence = |tree: &Tree| -> Vec<(String, TreeEntry)> {
        tree.iter()
            .filter(|(path, _)| path.starts_with(&prefix))
            .map(|(path, entry)| (path.clone(), entry.clone()))
            .collect()
    };
    let mut problems = Vec::new();
    let mut ours = Vec::new();
    for (path, entry) in in_evidence(head) {
        match base.get(&path) {
            Some(theirs) if theirs.id == entry.id => {}
            Some(_) => problems.push(format!(
                "`{path}` differs from the base's copy; slices are never changed once merged, so restore it from the base"
            )),
            None => {
                let name = &path[prefix.len()..];
                if entry.kind != "blob" || name.contains('/') || parse_file_name(name).is_none() {
                    problems.push(format!(
                        "`{path}` is not an evidence slice; only Malefica writes to {EVIDENCE_DIR}/, so remove it"
                    ));
                } else {
                    ours.push((path, entry));
                }
            }
        }
    }
    if let Some(merge) = merge {
        for (path, _) in in_evidence(merge) {
            if base.contains_key(&path) && !head.contains_key(&path) {
                problems.push(format!(
                    "the pull request removes `{path}`; slices are never removed once merged, so restore it from the base"
                ));
            }
        }
    }
    let ranges: Vec<(ChainId, u64, u64)> = ours
        .iter()
        .filter_map(|(path, _)| parse_file_name(&path[prefix.len()..]))
        .collect();
    let overlapping: Vec<(String, TreeEntry)> = in_evidence(base)
        .into_iter()
        .filter(|(path, _)| {
            parse_file_name(&path[prefix.len()..]).is_some_and(|(chain, from, to)| {
                ranges
                    .iter()
                    .any(|(ours, a, b)| *ours == chain && from <= *b && *a <= to)
            })
        })
        .collect();
    let all: Vec<&(String, TreeEntry)> = ours.iter().chain(&overlapping).collect();
    let bytes: u64 = all
        .iter()
        .map(|(_, entry)| entry.size.unwrap_or(u64::MAX))
        .fold(0, u64::saturating_add);
    if all.len() > MAX_SLICES || bytes > MAX_SLICE_BYTES {
        problems.push(format!(
            "the pull request brings {} slice files and {bytes} bytes of evidence to read, more than the {MAX_SLICES} files and {MAX_SLICE_BYTES} bytes allowed; split the pull request",
            all.len()
        ));
        return Ok((problems, None));
    }
    let mut slices: Vec<Slice> = Vec::new();
    for (path, entry) in all {
        let name = &path[prefix.len()..];
        let data = reader.blob(&entry.id)?;
        match slice::parse(name, &data) {
            Ok(slice) => slices.push(slice),
            Err(error) => problems.push(error.to_string()),
        }
    }
    match slice::merge(&slices) {
        Ok(merged) => Ok((problems, Some(merged))),
        Err(error) => {
            problems.push(error.to_string());
            Ok((problems, None))
        }
    }
}

/// The problems found in the slices, and their merged chains when they merge.
type SliceReading = (Vec<String>, Option<BTreeMap<ChainId, MergedChain>>);

/// Problems with the pull request's trailers: one that is not a head, or names a head
/// no slice in the pull request reaches (the git-only decision).
fn trailer_problems<G: Fn() -> Command>(
    root: &Path,
    base: &ObjectId,
    head: &ObjectId,
    merged: Option<&BTreeMap<ChainId, MergedChain>>,
    git: &G,
) -> Result<Vec<String>, CheckError> {
    let range = format!("{base}..{head}");
    let trailers = trailers_in(root, &range, git).map_err(|error| CheckError::Git {
        args: format!("log {range}"),
        detail: error.to_string(),
    })?;
    let mut problems = Vec::new();
    for trailer in trailers {
        match trailer.head {
            Err(text) => problems.push(format!(
                "commit {} has a {TRAILER_KEY} trailer, `{}`, that is not a head; remove it, or write the head `malefica record anchor` prints",
                trailer.commit,
                text.escape_debug()
            )),
            Ok(named) => {
                let reached = merged
                    .and_then(|chains| chains.get(&named.chain))
                    .and_then(|chain| chain.entries.get(&named.seq))
                    .is_some_and(|entry| entry.hash() == &named.hash);
                if !reached {
                    problems.push(format!(
                        "commit {}'s {TRAILER_KEY} trailer names entry {} of chain {}, which no slice in the pull request holds with that hash; commit a slice that reaches it, with `malefica evidence commit`",
                        trailer.commit, named.seq, named.chain
                    ));
                }
            }
        }
    }
    Ok(problems)
}

/// The head-tree paths that the head's settings would move out of implementation, or
/// why those settings cannot be read. Empty when the settings are the base's.
fn moved_out<G: Fn() -> Command>(
    root: &Path,
    head: &ObjectId,
    base: &CommittedConfig,
    classes: &FileClasses,
    head_tree: &Tree,
    git: &G,
) -> Result<Vec<String>, String> {
    let config = match read_at(root, head.as_str(), git) {
        Ok(Some(config)) => config,
        Ok(None) => return Err(format!("the head has no {CONFIG_DIR}/")),
        Err(error) => return Err(error.to_string()),
    };
    if config.tree == base.tree {
        return Ok(Vec::new());
    }
    config.moved_out_of_implementation(classes, head_tree.keys().map(String::as_str))
}

#[cfg(test)]
#[path = "pr_check_tests.rs"]
pub(crate) mod tests;
