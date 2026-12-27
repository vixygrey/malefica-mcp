//! `malefica init` [`convene`]: sets Malefica up in a repository (the evidence-slices
//! decision, the project-trust decision, the settings-from-the-base decision; #12
//! decisions 0 to 3 and 8 to 10, and the decisions on #144).
//!
//! In order, it:
//!
//! 1. adds `.malefica/runtime/` to `.gitignore` when git does not ignore the record;
//! 2. when `.malefica/config/` does not exist, detects the project's commands
//!    ([`crate::detect`]), writes `gates.toml` with them and the default file classes and
//!    `rules.toml` with the defaults, and appends a `detected` entry with their digests;
//! 3. installs the git hooks, or, when a hook manager is in use, says what to add;
//! 4. in an interactive terminal, has the person choose the base and trust the
//!    commands: the base's, or, while the base has no settings, the ones it just wrote;
//! 5. when it wrote the settings, writes the first evidence slice, under the default
//!    rules it wrote, so the adoption pull request carries the `detected` entry.
//!
//! It never overwrites or moves a file it does not own, and has no flag that loosens a
//! default. Without a terminal it chooses no base and grants no trust (the
//! project-trust decision, the settings-from-the-base decision). Everything it says
//! asks a person to act or reports what it did, so it is plain, with no themed words
//! (identity rule 7).

use std::io;
use std::path::Path;
use std::process::Command;

use crate::adapters;
use crate::base_config::{SettingsError, load};
use crate::base_ref::current_base;
use crate::command_set::CommandSet;
use crate::committed_config::{CONFIG_DIR, head_commit, read_at};
use crate::config_check::record_ignored;
use crate::detect::{Detected, detect};
use crate::edit_payload::Host;
use crate::file_class::{ClassKey, DEFAULT_BUILD, DEFAULT_OTHER, DEFAULT_TEST};
use crate::fs_boundary::{FsError, RepositoryFs};
use crate::gates_config::{GATES_FILE, GatesConfig};
use crate::hook_install::{install, manager_lines, managers};
use crate::hook_status::hook_status;
use crate::record_entry::{Body, Context, DetectedCommand, ObjectId, TrustSource, config_digest};
use crate::record_hash::Sha256Digest;
use crate::record_store::Record;
use crate::repository_state::{BaseChoice, RepositoryStore};
use crate::rules_config::{RULES_FILE, RulesConfig};
use crate::slice::{self, Cut, EVIDENCE_DIR};
use crate::task_record::entry_context;
use crate::trust::grant_commands;
use crate::trust_command::{self, Problem, Terminal, choose_base, is_yes, short_id};

/// The rule that keeps the record out of commits (the evidence-record decision).
pub const IGNORE_RULE: &str = ".malefica/runtime/";

/// Where the file formats are described, for the files `init` writes.
const FORMATS: &str = "https://github.com/vixygrey/malefica-mcp/blob/main/docs";

/// The `rules.toml` `init` writes: every default, written out.
pub const RULES_TEMPLATE: &str = "# Written by `malefica init`: Malefica's defaults, the most private choices that\n\
# still answer a reviewer's question. Malefica reads this file only from the base\n\
# branch, so a change takes effect once it is merged.\n\
# The format: https://github.com/vixygrey/malefica-mcp/blob/main/docs/formats/rules.md\n\
version = 1\n\
\n\
[evidence]\n\
share = \"commit\"\n\
time = \"date\"\n\
refusals = \"reasons\"\n\
commit_trailer = true\n\
\n\
[commits]\n\
require_reference = false\n\
reference_pattern = \"#[0-9]+|[A-Z][A-Z0-9]+-[0-9]+\"\n";

/// What `init` works on.
pub struct Setup<'a, G: Fn() -> Command> {
    /// The worktree root.
    pub root: &'a Path,
    /// The worktree, opened.
    pub fs: &'a RepositoryFs,
    /// The repository's trust and base file, or `None` before the first commit, when
    /// there is no root commit to keep them by.
    pub store: Option<&'a RepositoryStore<'a>>,
    /// The worktree's evidence record.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
    /// The hosts whose edit-check adapters to install, from `--host` (the
    /// host-adapters decision).
    pub hosts: &'a [Host],
}

/// Sets Malefica up, talking to `terminal`, and returns whether everything is in
/// place. When it is not, `init` has said what is left for a person to do.
///
/// # Errors
///
/// Returns the message to end with, already saying what to do next, when a file, the
/// record, or git fails.
pub fn run<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
    now: jiff::Timestamp,
) -> Result<bool, String> {
    // The context is read first, so a base that cannot be used stops `init` before it
    // writes anything.
    let context = early_context(setup)?;
    let ignored = ignore_rule(setup, terminal)?;
    let settings = settings(setup, terminal, &context)?;
    let hooks = hooks(setup, terminal)?;
    let adapters = host_adapters(setup, terminal)?;
    let trusted = base_and_trust(setup, terminal, now, settings.written())?;
    if settings.written().is_some() {
        first_slice(setup, terminal)?;
        next_steps(setup, terminal)?;
    }
    Ok(ignored && hooks && adapters && trusted && !matches!(settings, SettingsStep::NoneFound))
}

/// Installs the edit-check adapters for the hosts `--host` named, all of them or none,
/// and returns whether they are in place.
fn host_adapters<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<bool, String> {
    if setup.hosts.is_empty() {
        return Ok(true);
    }
    let plans = adapters::plan(setup.fs, setup.hosts).map_err(|error| error.to_string())?;
    let conflict = adapters::has_conflict(&plans);
    if !conflict {
        adapters::apply(setup.fs, &plans).map_err(|error| error.to_string())?;
    }
    for line in adapters::report(&plans) {
        say(terminal, &line)?;
    }
    Ok(!conflict)
}

/// What the settings step found or did.
enum SettingsStep {
    /// `.malefica/config/` was already there, so nothing was detected or written.
    Existing,
    /// Nothing was detected, so nothing was written.
    NoneFound,
    /// These settings were detected and written.
    Written(GatesConfig),
}

impl SettingsStep {
    fn written(&self) -> Option<&GatesConfig> {
        match self {
            Self::Written(gates) => Some(gates),
            Self::Existing | Self::NoneFound => None,
        }
    }
}

fn say(terminal: &mut impl Terminal, text: &str) -> Result<(), String> {
    terminal.say(text).map_err(|error| {
        format!("cannot write to the terminal: {error}; run `malefica init` again")
    })
}

/// The message for a failure while choosing the base or trusting.
fn problem(problem: Problem) -> String {
    match problem {
        Problem::Io(error) => format!(
            "cannot use the terminal: {error}; run `malefica trust` in a terminal to choose the base and trust the commands"
        ),
        Problem::Message(message) => message,
    }
}

/// The context `init`'s `detected` entry records: as a task's, when a base is chosen,
/// and otherwise the settings at `HEAD` with no base (the settings-from-the-base
/// decision).
fn early_context<G: Fn() -> Command + Copy>(setup: &Setup<'_, G>) -> Result<Context, String> {
    let none = Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: None,
    };
    let Some(store) = setup.store else {
        return Ok(none);
    };
    if store
        .read()
        .map_err(|error| error.to_string())?
        .base
        .is_some()
    {
        return entry_context(setup.root, store, setup.git, None, None)
            .map_err(|error| error.to_string());
    }
    let Some(head) = head_commit(setup.root, setup.git).map_err(|error| error.to_string())? else {
        return Ok(none);
    };
    let settings = read_at(setup.root, &head, setup.git).map_err(|error| error.to_string())?;
    Ok(Context {
        config: config_digest(settings.as_ref()).map_err(|error| error.to_string())?,
        ..none
    })
}

/// Adds the ignore rule when git does not ignore the record, and returns whether git
/// ignores it afterwards.
fn ignore_rule<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<bool, String> {
    let ignored = || record_ignored(setup.root, setup.git).map_err(|error| error.to_string());
    if ignored()? {
        say(
            terminal,
            "Ignore rule: git already ignores `.malefica/runtime/`.",
        )?;
        return Ok(true);
    }
    let created = setup.fs.append_root_ignore(IGNORE_RULE).map_err(|error| {
        format!(
            "{error}; add `{IGNORE_RULE}` to `.gitignore` yourself, then run `malefica init` again"
        )
    })?;
    if !ignored()? {
        say(
            terminal,
            "Ignore rule: added `.malefica/runtime/` to `.gitignore`, but git still does not ignore it, because a later rule un-ignores it; find that rule with `git check-ignore -v --no-index .malefica/runtime/evidence.jsonl` and remove it.",
        )?;
        return Ok(false);
    }
    say(
        terminal,
        if created {
            "Ignore rule: created `.gitignore` with `.malefica/runtime/`, so the evidence record is never committed."
        } else {
            "Ignore rule: added `.malefica/runtime/` to `.gitignore`, so the evidence record is never committed."
        },
    )?;
    Ok(true)
}

/// Detects the commands and writes the settings when `.malefica/config/` does not
/// exist, and appends the `detected` entry.
fn settings<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
    context: &Context,
) -> Result<SettingsStep, String> {
    match std::fs::symlink_metadata(setup.root.join(CONFIG_DIR)) {
        Ok(_) => {
            say(
                terminal,
                "Settings: `.malefica/config/` already exists, so `malefica init` leaves it as it is.",
            )?;
            return Ok(SettingsStep::Existing);
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!(
                "cannot inspect `{CONFIG_DIR}/`: {error}; check its permissions, then run `malefica init` again"
            ));
        }
    }
    let detected = detect(setup.fs);
    for note in &detected.notes {
        say(terminal, &format!("Note: {note}."))?;
    }
    let written = match detected.template() {
        None => {
            say(
                terminal,
                &format!(
                    "Settings: no `Cargo.toml`, `go.mod`, pytest configuration, or `package.json` test script was found, so no settings were written. Write `{CONFIG_DIR}/{GATES_FILE}` yourself, as {FORMATS}/formats/gates.md describes."
                ),
            )?;
            SettingsStep::NoneFound
        }
        Some(_) => SettingsStep::Written(write_settings(setup, terminal, &detected)?),
    };
    let body = Body::Detected {
        verify: detected
            .verify()
            .into_iter()
            .map(|(name, run)| DetectedCommand {
                name: name.to_string(),
                command: Sha256Digest::of(run.as_bytes()),
            })
            .collect(),
        test: detected
            .template()
            .map(|template| Sha256Digest::of(template.as_bytes())),
    };
    setup.record.append(context, &body).map_err(|error| {
        format!("{error}; the settings were written, but the `detected` entry that lets the adoption pull request compare them was not")
    })?;
    Ok(written)
}

/// Shows the commands `detected` found and writes `gates.toml` and `rules.toml`.
fn write_settings<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
    detected: &Detected,
) -> Result<GatesConfig, String> {
    let text = gates_text(detected);
    // Malefica checks the `gates.toml` it builds, so it never leaves settings it cannot
    // read. `rules.toml` is a constant, which a test reads back.
    let gates = crate::gates_config::parse(text.as_bytes()).map_err(|error| {
        format!("the gates.toml Malefica would write is not valid ({error}); report this as a Malefica bug")
    })?;
    let found: Vec<String> = detected
        .found
        .iter()
        .map(|found| format!("{} (`{}`)", found.language.title(), found.file))
        .collect();
    say(
        terminal,
        &format!(
            "Detected {}. Malefica runs these commands only after a person trusts them:",
            found.join(", ")
        ),
    )?;
    for (name, run) in detected.verify() {
        say(terminal, &format!("  verify {name}: {run}"))?;
    }
    say(
        terminal,
        &format!("  test template: {}", gates.test().template()),
    )?;
    for (name, bytes) in [
        (GATES_FILE, text.as_bytes()),
        (RULES_FILE, RULES_TEMPLATE.as_bytes()),
    ] {
        setup
            .fs
            .write_new_setting(name, bytes)
            .map_err(|error| write_error(&error))?;
    }
    say(
        terminal,
        &format!(
            "Settings: wrote `{CONFIG_DIR}/{GATES_FILE}` and `{CONFIG_DIR}/{RULES_FILE}`, with Malefica's default file classes and rules."
        ),
    )?;
    Ok(gates)
}

fn write_error(error: &FsError) -> String {
    format!(
        "{error}; Malefica never replaces a settings file, so remove `{CONFIG_DIR}/` if you want it written again, then run `malefica init` again"
    )
}

/// The `gates.toml` for `detected`, which found at least one language.
pub fn gates_text(detected: &Detected) -> String {
    let quoted = |text: &str| toml::Value::String(text.to_string()).to_string();
    let mut out = format!(
        "# Written by `malefica init` from the project's files. Malefica runs these\n\
         # commands only after a person trusts them, and reads this file only from the\n\
         # base branch, so a change takes effect once it is merged.\n\
         # The format: {FORMATS}/formats/gates.md\n\
         version = 1\n"
    );
    for (name, run) in detected.verify() {
        out.push_str(&format!(
            "\n[[verify.command]]\nname = {}\nrun = {}\n",
            quoted(name),
            quoted(run)
        ));
    }
    if let Some(template) = detected.template() {
        out.push_str(&format!("\n[test]\ntemplate = {}\n", quoted(template)));
    }
    out.push_str(
        "\n# Malefica's default file classes. A path no list matches is implementation, and\n\
         # every class but other is judged by the commit and pull request checks.\n\
         [files]\n",
    );
    for (key, patterns) in [
        (ClassKey::Test, DEFAULT_TEST),
        (ClassKey::Build, DEFAULT_BUILD),
        (ClassKey::Other, DEFAULT_OTHER),
    ] {
        out.push_str(&format!("{} = [\n", key.key().trim_start_matches("files.")));
        for pattern in patterns {
            out.push_str(&format!("    {},\n", quoted(pattern)));
        }
        out.push_str("]\n");
    }
    out
}

/// Installs the hooks, or says what to add to the hook manager in use, and returns
/// whether every hook runs.
fn hooks<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<bool, String> {
    let found = managers(setup.root, setup.git).map_err(|error| error.to_string())?;
    if found.is_empty() {
        let installed = install(setup.root, setup.git).map_err(|error| error.to_string())?;
        say(
            terminal,
            &if installed.written.is_empty() && !installed.pointed {
                format!(
                    "Hooks: the pre-commit, commit-msg, post-commit, and pre-push hooks are already installed in {}.",
                    installed.dir.display()
                )
            } else {
                format!(
                    "Hooks: installed the pre-commit, commit-msg, post-commit, and pre-push hooks in {}, and pointed `core.hooksPath` there.",
                    installed.dir.display()
                )
            },
        )?;
        return Ok(true);
    }
    let missing: Vec<&str> = hook_status(setup.root, setup.git)
        .map_err(|error| error.to_string())?
        .iter()
        .filter(|status| !status.runs())
        .map(|status| status.name)
        .collect();
    let names: Vec<String> = found.iter().map(|manager| manager.describe()).collect();
    if missing.is_empty() {
        say(
            terminal,
            &format!(
                "Hooks: all four of Malefica's hooks run through {}.",
                names.join(" and ")
            ),
        )?;
        return Ok(true);
    }
    say(
        terminal,
        &format!(
            "Hooks: this repository runs its hooks through {}, so `malefica init` changes nothing there. Add these lines so Malefica's {} hooks run.",
            names.join(" and "),
            missing.join(", ")
        ),
    )?;
    for manager in &found {
        let added = manager_lines(manager, &missing);
        let place = if found.len() > 1 {
            format!("For {}, {}:", manager.describe(), added.place)
        } else {
            format!("{}:", capitalized(&added.place))
        };
        say(terminal, &place)?;
        for line in &added.lines {
            say(terminal, &format!("    {line}"))?;
        }
        for note in &added.notes {
            say(terminal, note)?;
        }
    }
    Ok(false)
}

/// `text` with its first letter in capitals.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Has the person choose the base and trust the commands, and returns whether both
/// are done.
fn base_and_trust<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
    now: jiff::Timestamp,
    written: Option<&GatesConfig>,
) -> Result<bool, String> {
    let Some(store) = setup.store else {
        say(
            terminal,
            "Base and trust: the repository has no commits yet, and Malefica keeps the base and trust by its first commit, so make the first commit, then run `malefica trust` in a terminal.",
        )?;
        return Ok(false);
    };
    if !terminal.is_interactive() {
        say(
            terminal,
            "Base and trust: only a person at an interactive terminal may choose the base and trust the commands, so nothing was chosen or trusted; run `malefica trust` in a terminal.",
        )?;
        return Ok(false);
    }
    let worktree = trust_command::Worktree {
        root: setup.root,
        store,
        record: setup.record,
        git: setup.git,
    };
    let chosen = store.read().map_err(|error| error.to_string())?.base;
    if chosen.is_none()
        && let Err(failure) = choose_base(&worktree, terminal)
    {
        say(terminal, &problem(failure))?;
        return Ok(false);
    }
    let resolved = match current_base(setup.root, store, setup.git) {
        Ok(resolved) => resolved,
        Err(error) => {
            say(terminal, &error.to_string())?;
            return Ok(false);
        }
    };
    match load(setup.root, resolved.as_base(), setup.git) {
        Ok(_) => {
            match trust_command::trust_base_commands(&worktree, terminal, now, TrustSource::Init) {
                Ok(()) => Ok(true),
                Err(failure) => {
                    say(terminal, &problem(failure))?;
                    Ok(false)
                }
            }
        }
        Err(
            SettingsError::NotConfigured { .. }
            | SettingsError::NoGatesFile { .. }
            | SettingsError::NoCommits,
        ) => match written {
            Some(gates) => trust_written(setup, store, terminal, now, gates),
            None => {
                say(
                    terminal,
                    "Trust: the base has no settings yet, so there is nothing to trust; once they are merged and fetched, run `malefica trust`.",
                )?;
                Ok(true)
            }
        },
        Err(error) => {
            say(terminal, &error.to_string())?;
            Ok(false)
        }
    }
}

/// Asks the person to trust the commands `init` just wrote, while the base has no
/// settings yet, so they run once the adoption merges unchanged (decided on #144).
fn trust_written<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    store: &RepositoryStore<'_>,
    terminal: &mut impl Terminal,
    now: jiff::Timestamp,
    gates: &GatesConfig,
) -> Result<bool, String> {
    let commands = CommandSet::of(gates);
    let digest = commands.digest().map_err(|error| error.to_string())?;
    if store
        .read()
        .map_err(|error| error.to_string())?
        .trust_for(&digest)
        .is_some()
    {
        say(terminal, "Trust: these commands are already trusted.")?;
        return Ok(true);
    }
    say(
        terminal,
        "The base has no settings yet. Once the ones above are merged unchanged and fetched, Malefica will run these commands, in this worktree and every other worktree of this repository, when your agent asks:",
    )?;
    for line in commands.describe() {
        say(terminal, &line)?;
    }
    let answer = match terminal.ask("Trust them? [y/N] ") {
        Ok(answer) => answer,
        Err(error) => {
            say(terminal, &problem(Problem::Io(error)))?;
            return Ok(false);
        }
    };
    if !is_yes(answer.as_deref()) {
        say(
            terminal,
            "Not trusted, so nothing changed. Once the settings are merged and fetched, run `malefica trust`.",
        )?;
        return Ok(true);
    }
    let context = entry_context(setup.root, store, setup.git, None, None)
        .map_err(|error| error.to_string())?;
    let granted = grant_commands(
        store,
        setup.record,
        commands,
        &context,
        TrustSource::Init,
        now,
    )
    .map_err(|error| error.to_string())?;
    say(
        terminal,
        &format!(
            "Trusted. A `trusted` entry for {} is in the evidence record.",
            short_id(digest.as_str())
        ),
    )?;
    if let Some(line) = trust_command::dropped_line(&granted) {
        say(terminal, &line)?;
    }
    Ok(true)
}

/// Writes the first evidence slice, of every entry no slice holds yet, under the
/// default rules `init` wrote, so the adoption pull request carries the `detected`
/// entry (the project-trust decision).
fn first_slice<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| {
        format!(
            "cannot write the first evidence slice: {error}; run `malefica evidence commit` once the settings are merged"
        )
    };
    let entries = setup
        .record
        .read_entries()
        .map_err(|error| failed(&error))?;
    let Some(chain) = entries.iter().find_map(|(_, entry)| match &entry.body {
        Body::Opened { chain, .. } => Some(chain.clone()),
        _ => None,
    }) else {
        return Ok(());
    };
    let dir = Path::new(EVIDENCE_DIR);
    let mut names = match setup.fs.read_dir_names(dir) {
        Ok(names) => names
            .into_iter()
            .map(|name| name.to_string_lossy().into_owned())
            .collect(),
        Err(FsError::NotFound { .. }) => Vec::new(),
        Err(error) => return Err(failed(&error)),
    };
    names.extend(committed_slice_names(setup).map_err(|error| failed(&error))?);
    let from = slice::next_from(&chain, names.iter().map(String::as_str));
    if entries.last().is_none_or(|(entry, _)| entry.seq() < from) {
        return Ok(());
    }
    let head = head_commit(setup.root, setup.git).map_err(|error| failed(&error))?;
    let base = match setup.store {
        Some(store) => match store.read().map_err(|error| failed(&error))?.base {
            Some(BaseChoice::Ref { accepted, .. }) => Some(accepted.as_str().to_string()),
            _ => None,
        },
        None => None,
    };
    let trees: Vec<&str> = head.iter().chain(base.iter()).map(String::as_str).collect();
    let published =
        slice::published_paths(setup.root, &trees, setup.git).map_err(|error| failed(&error))?;
    let tip = head.as_deref().and_then(ObjectId::parse);
    let history = slice::history_heads(setup.root, tip.as_ref(), &entries, setup.git)
        .map_err(|error| failed(&error))?;
    let rules = RulesConfig::default();
    let slices = slice::cut(
        &entries,
        &Cut {
            from,
            config: None,
            published: &published,
            history: &history,
            evidence: rules.evidence(),
        },
    )
    .map_err(|error| failed(&error))?;
    for cut in slices {
        let path = dir.join(cut.file_name());
        let bytes = cut.to_bytes().map_err(|error| failed(&error))?;
        setup
            .fs
            .create_dir_all(dir)
            .and_then(|()| setup.fs.write_new(&path, &bytes))
            .map_err(|error| failed(&error))?;
        say(
            terminal,
            &format!(
                "Evidence: wrote `{}`, which shows a reviewer what `malefica init` detected.",
                path.display()
            ),
        )?;
    }
    Ok(())
}

/// The names of the slices git tracks in `.malefica/evidence/`.
fn committed_slice_names<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
) -> Result<Vec<String>, String> {
    let output = (setup.git)()
        .args(["ls-files", "-z", "--", EVIDENCE_DIR])
        .current_dir(setup.root)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "`git ls-files` failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let prefix = format!("{EVIDENCE_DIR}/");
    Ok(String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .filter_map(|path| path.strip_prefix(&prefix))
        .map(str::to_string)
        .collect())
}

/// Says what to commit and merge for the settings to take effect.
fn next_steps<G: Fn() -> Command + Copy>(
    setup: &Setup<'_, G>,
    terminal: &mut impl Terminal,
) -> Result<(), String> {
    let base = match setup.store {
        Some(store) => store.read().map_err(|error| error.to_string())?.base,
        None => None,
    };
    if base.is_none() {
        say(
            terminal,
            "Before you commit, run `malefica trust` in a terminal to choose the base: Malefica's hooks refuse every commit until a base is chosen.",
        )?;
    }
    let no_base = matches!(base, Some(BaseChoice::NoBase));
    say(
        terminal,
        "Next: commit any change to `.gitignore` on its own, then commit `.malefica/config/` and `.malefica/evidence/` together, with nothing else, because a settings commit stands alone.",
    )?;
    say(
        terminal,
        if no_base {
            "With no base branch, Malefica reads its settings from HEAD, so its gates run as soon as that commit is made."
        } else {
            "Malefica reads its settings only from the base branch, so its gates run once that commit is merged there and fetched."
        },
    )
}

#[cfg(test)]
#[path = "init_tests.rs"]
mod tests;
