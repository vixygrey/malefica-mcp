//! The `malefica` executable.

mod mcp;
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{ArgGroup, Parser, Subcommand};
use malefica::adapters;
use malefica::cancel::Cancel;
use malefica::check_edit::{self, Answer, check_edit};
use malefica::ci_install;
use malefica::ci_verify;
use malefica::commit_hooks;
use malefica::config::repo_root;
use malefica::config_check::check_config;
use malefica::edit_payload::Host;
use malefica::evidence_commit;
use malefica::fs_boundary::RepositoryFs;
use malefica::init;
use malefica::pr_check::{Verdict, check};
use malefica::push_check;
use malefica::record_store::{Head, RECORD_PATH, Record};
use malefica::record_verify::{anchor, verify};
use malefica::repository_state::RepositoryStore;
use malefica::state_dir::StateDir;
use malefica::trust_command::{self, Action, Terminal};

/// The exit code when verification found tampering.
const TAMPERED: u8 = 1;

/// The exit code when a command could not do its job.
const FAILED: u8 = 2;

/// Proof, not testimony. A verification and provenance layer for agent-written code.
#[derive(Debug, Parser)]
#[command(name = "malefica", version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Set Malefica up in this repository: add the ignore rule, detect the test
    /// commands and write the settings when there are none, install the git hooks or
    /// say what to add to the hook manager in use, then, in an interactive terminal,
    /// choose the base and trust the commands. Never overwrites a file it does not
    /// own. Exits 0 when everything is in place, 1 when something is left to do, and 2
    /// when it cannot set up.
    #[command(visible_alias = "convene")]
    Init {
        /// Also install the edit-check adapter for this host: claude-code, codex,
        /// copilot, pi, oh-my-pi, opencode, or antigravity. May be given more than
        /// once.
        #[arg(long = "host", value_name = "HOST", value_parser = parse_host)]
        hosts: Vec<Host>,
    },
    /// The adapters that make an agent host run the edit check before it edits a file.
    Adapters {
        #[command(subcommand)]
        command: AdaptersCommand,
    },
    /// Read and check the evidence record (the Dossier) of this worktree.
    Record {
        #[command(subcommand)]
        command: RecordCommand,
    },
    /// Choose the base branch Malefica reads its settings from, and trust the commands
    /// it may run. Choosing and trusting need an interactive terminal.
    #[command(group(ArgGroup::new("action").args(["list", "revoke", "base"])))]
    Trust {
        /// Show the base and every trusted command set.
        #[arg(long)]
        list: bool,
        /// Stop trusting the base's current commands.
        #[arg(long)]
        revoke: bool,
        /// Choose the base branch again, then trust its commands.
        #[arg(long)]
        base: bool,
    },
    /// Report everything Malefica needs here: the base and when it was last fetched, the
    /// settings and their trust, pending settings, the git hooks, the ignore rule, and the
    /// pull request workflows, each missing piece with what to do. Exits 0 when all are in
    /// place, 1 when one is missing, and 2 when it cannot check.
    #[command(name = "check-config", visible_alias = "examine")]
    CheckConfig,
    /// Judge a pull request's head against the base commit's rules, from its commits
    /// and evidence slices, as the evidence workflow does. Prints a report; exits 0
    /// when it passes, 1 when a required check fails, and 2 when it cannot check.
    #[command(name = "check-pr")]
    CheckPr {
        /// The base commit, whose rules judge the pull request.
        #[arg(long, value_name = "COMMIT")]
        base: String,
        /// The pull request's head commit.
        #[arg(long, value_name = "COMMIT")]
        head: String,
        /// Where to write the unsigned in-toto statement, only when the check passes.
        #[arg(long, value_name = "FILE")]
        result: Option<PathBuf>,
    },
    /// Judge a host's file edit before it happens, from the host's pre-edit hook payload
    /// on standard input. Exits 0 to allow the edit and 2 to block it, with the reason on
    /// standard error; for antigravity it exits 0 either way and prints the decision on
    /// standard output. A host's adapter runs this; run it only from one.
    #[command(name = "check-edit")]
    CheckEdit {
        /// The host whose payload is on standard input: claude-code, codex, copilot, pi,
        /// oh-my-pi, opencode, or antigravity.
        #[arg(long, value_name = "HOST", value_parser = parse_host)]
        host: Host,
    },
    /// The git hooks Malefica runs in. git calls these; run them only from a hook.
    Hook {
        #[command(subcommand)]
        command: HookCommand,
    },
    /// Commit this worktree's evidence: after a rebase, or after committing first and
    /// verifying after.
    Evidence {
        #[command(subcommand)]
        command: EvidenceCommand,
    },
    /// Commands the pull request workflows run in CI.
    Ci {
        #[command(subcommand)]
        command: CiCommand,
    },
    /// Serve Malefica's tools over MCP on standard input and output. An agent host
    /// starts this; it runs until the host closes standard input.
    Mcp,
}

#[derive(Debug, Subcommand)]
enum HookCommand {
    /// Judge the staged commit by the content passing runs observed, then stage its
    /// evidence slice. Exits 0 to let the commit go ahead, 1 when it is refused, and 2
    /// when it cannot judge.
    #[command(name = "pre-commit")]
    PreCommit,
    /// Check the commit message for a required reference, then add the
    /// `Malefica-Record` trailer to it. Exits 0 to accept it, 1 when it is refused, and
    /// 2 when it cannot check.
    #[command(name = "commit-msg")]
    CommitMsg {
        /// The message file git passes to the hook.
        #[arg(value_name = "FILE")]
        file: PathBuf,
    },
    /// Put the commit's evidence slices back into the index where a partial commit
    /// dropped them. git ignores this hook's exit code, so a failure says what to run.
    #[command(name = "post-commit")]
    PostCommit,
    /// Judge the commits being pushed by the pull request check's rules, from the refs
    /// git writes to standard input. Exits 0 to let the push go ahead, 1 when it is
    /// refused, and 2 when it cannot judge.
    #[command(name = "pre-push")]
    PrePush {
        /// The remote's name, which git passes and the check does not need.
        remote: Option<String>,
        /// The remote's URL, which git passes and the check does not need.
        url: Option<String>,
        /// Judge this commit instead of reading standard input, as the pre-commit
        /// framework's `pre-push` stage needs (`$PRE_COMMIT_TO_REF`).
        #[arg(long, value_name = "COMMIT")]
        to: Option<String>,
        /// With `--to`, the commit the remote has (`$PRE_COMMIT_FROM_REF`), for a
        /// repository with no base chosen.
        #[arg(long, value_name = "COMMIT", requires = "to")]
        from: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum AdaptersCommand {
    /// Install the edit-check adapters for these hosts in this repository: all of them,
    /// or, when one target cannot take its adapter, none. Adds Malefica's entry to a
    /// settings file other tools share and changes no other entry; never replaces a
    /// file it does not own. Exits 0 when every adapter is in place, 1 when one could
    /// not be installed, and 2 when it cannot install.
    Install {
        /// The hosts: claude-code, codex, copilot, pi, oh-my-pi, opencode, or
        /// antigravity.
        #[arg(value_name = "HOST", required = true, value_parser = parse_host)]
        hosts: Vec<Host>,
    },
    /// Print one host's adapter on standard output, and where it goes on standard
    /// error, to review it or install it by hand.
    Print {
        /// The host: claude-code, codex, copilot, pi, oh-my-pi, opencode, or
        /// antigravity.
        #[arg(value_name = "HOST", value_parser = parse_host)]
        host: Host,
    },
}

#[derive(Debug, Subcommand)]
enum EvidenceCommand {
    /// Slice every record entry no committed slice holds yet, and commit only
    /// .malefica/evidence/, with the trailer when the base asks for one. Other staged
    /// changes stay staged and out of the commit.
    Commit {
        /// The commit message, instead of "chore: add Malefica evidence slices".
        #[arg(long, short = 'm', value_name = "TEXT")]
        message: Option<String>,
    },
}

#[derive(Debug, Subcommand)]
enum CiCommand {
    /// Write the evidence and test workflows into .github/workflows, pinned to this
    /// release of Malefica by version and SHA-256, then print the branch protection
    /// steps for a person to follow. Never overwrites a file.
    Install {
        /// Also give these owners Malefica's settings and the workflows in CODEOWNERS,
        /// as @name, @org/team, or an email address.
        #[arg(long, num_args = 1.., value_name = "OWNER")]
        codeowners: Option<Vec<String>>,
    },
    /// Run the base commit's verify commands on this checkout, as the test workflow
    /// does, with no trust step and no evidence record. Prints a report; exits 0 when
    /// every command passes, 1 when one fails, and 2 when it cannot check.
    Verify {
        /// The base commit, whose settings name the verify commands.
        #[arg(long, value_name = "COMMIT")]
        base: String,
    },
}

#[derive(Debug, Subcommand)]
enum RecordCommand {
    /// Print the record's current head, `<chain> <seq> <hash>`, to keep anywhere.
    Anchor,
    /// Check the record against every head Malefica can find. Exits 0 when it
    /// verifies, 1 when it was tampered with, and 2 when it cannot be checked.
    Verify {
        /// Also check against a head kept elsewhere, as `record anchor` printed it.
        /// May be given more than once.
        #[arg(long = "head", value_name = "CHAIN SEQ HASH", value_parser = parse_head)]
        heads: Vec<Head>,
    },
}

fn parse_host(text: &str) -> Result<Host, String> {
    Host::parse(text).ok_or_else(|| {
        let names: Vec<&str> = Host::ALL.iter().map(|host| host.name()).collect();
        format!("the host is one of {}", names.join(", "))
    })
}

fn parse_head(text: &str) -> Result<Head, String> {
    Head::from_value(text).ok_or_else(|| {
        "a head is `<chain> <seq> <hash>`, as `malefica record anchor` prints it, in quotes"
            .to_string()
    })
}

/// The worktree a command works on: its root, opened, and the user state directory.
struct Worktree {
    root: PathBuf,
    fs: RepositoryFs,
    state: StateDir,
}

impl Worktree {
    fn find() -> Result<Self, String> {
        let here = std::env::current_dir().map_err(|error| {
            format!("cannot read the current directory: {error}; run Malefica from the project's directory")
        })?;
        let root = repo_root(&here, git).map_err(|error| error.to_string())?;
        let fs = RepositoryFs::open(&root).map_err(|error| error.to_string())?;
        let state = StateDir::locate().map_err(|error| error.to_string())?;
        Ok(Self { root, fs, state })
    }

    fn into_place(self) -> mcp::Place {
        mcp::Place {
            root: self.root,
            fs: self.fs,
            state: self.state,
        }
    }

    fn record(&self) -> Record<'_, fn() -> Command> {
        Record::new(&self.root, &self.fs, &self.state, git)
    }
}

fn git() -> Command {
    Command::new("git")
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Commands::Record { command } => Worktree::find().and_then(|worktree| match command {
            RecordCommand::Anchor => run_anchor(&worktree),
            RecordCommand::Verify { heads } => run_verify(&worktree, &heads),
        }),
        Commands::Trust { list, revoke, base } => {
            let action = if list {
                Action::List
            } else if revoke {
                Action::Revoke
            } else if base {
                Action::ChooseBase
            } else {
                Action::Trust
            };
            Worktree::find().and_then(|worktree| run_trust(&worktree, action))
        }
        Commands::Init { hosts } => {
            Worktree::find().and_then(|worktree| run_init(&worktree, &hosts))
        }
        Commands::Adapters {
            command: AdaptersCommand::Install { hosts },
        } => Worktree::find().and_then(|worktree| run_adapters_install(&worktree, &hosts)),
        Commands::Adapters {
            command: AdaptersCommand::Print { host },
        } => {
            let adapter = adapters::adapter(host);
            eprintln!(
                "malefica: the {} adapter goes in {}",
                host.name(),
                adapter.target
            );
            print!("{}", adapter.contents);
            Ok(0)
        }
        Commands::CheckConfig => Worktree::find().and_then(|worktree| run_check_config(&worktree)),
        Commands::CheckPr { base, head, result } => run_check_pr(&base, &head, result.as_deref()),
        Commands::CheckEdit { host } => return run_check_edit(host),
        Commands::Hook { command } => {
            Worktree::find().and_then(|worktree| run_hook(&worktree, &command))
        }
        Commands::Evidence {
            command: EvidenceCommand::Commit { message },
        } => {
            Worktree::find().and_then(|worktree| run_evidence_commit(&worktree, message.as_deref()))
        }
        Commands::Ci {
            command: CiCommand::Install { codeowners },
        } => run_ci_install(codeowners.as_deref()),
        Commands::Ci {
            command: CiCommand::Verify { base },
        } => run_ci_verify(&base),
        Commands::Mcp => mcp::serve(Worktree::find().map(Worktree::into_place)).map(|()| 0),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(message) => {
            eprintln!("malefica: {message}");
            ExitCode::from(FAILED)
        }
    }
}

fn run_anchor(worktree: &Worktree) -> Result<u8, String> {
    match anchor(&worktree.record()) {
        Ok(Some(head)) => {
            println!("{}", head.to_value());
            Ok(0)
        }
        Ok(None) => {
            eprintln!(
                "malefica: there is no record at {} yet, so there is no head to print; the first gate or TDD step creates it",
                Path::new(RECORD_PATH).display()
            );
            Ok(0)
        }
        Err(error) => Err(format!(
            "{error}\nRun `malefica record verify` to see everything that is wrong with the record."
        )),
    }
}

fn run_trust(worktree: &Worktree, action: Action) -> Result<u8, String> {
    let store = RepositoryStore::open(&worktree.root, &worktree.state, git)
        .map_err(|error| error.to_string())?;
    let record = worktree.record();
    let target = trust_command::Worktree {
        root: &worktree.root,
        store: &store,
        record: &record,
        git,
    };
    trust_command::run(
        action,
        &target,
        &mut StandardTerminal,
        jiff::Timestamp::now(),
    )?;
    Ok(0)
}

/// The process's own terminal: questions and answers on standard output and input.
struct StandardTerminal;

impl Terminal for StandardTerminal {
    fn is_interactive(&self) -> bool {
        io::stdin().is_terminal() && io::stdout().is_terminal()
    }

    fn say(&mut self, text: &str) -> io::Result<()> {
        writeln!(io::stdout(), "{text}")
    }

    fn ask(&mut self, question: &str) -> io::Result<Option<String>> {
        let mut stdout = io::stdout();
        write!(stdout, "{question}")?;
        stdout.flush()?;
        let mut answer = String::new();
        if io::stdin().lock().read_line(&mut answer)? == 0 {
            return Ok(None);
        }
        Ok(Some(answer.trim_end_matches(['\n', '\r']).to_string()))
    }
}

/// The exit code when a required check of the pull request failed.
const CHECK_FAILED: u8 = 1;

fn run_check_pr(base: &str, head: &str, result: Option<&Path>) -> Result<u8, String> {
    let here = std::env::current_dir().map_err(|error| {
        format!("cannot read the current directory: {error}; run Malefica from the repository's directory")
    })?;
    let root = repo_root(&here, git).map_err(|error| error.to_string())?;
    match check(&root, base, head, git).map_err(|error| error.to_string())? {
        Verdict::NotInUse { base, head } => {
            print!("{}", Verdict::not_in_use_report(&base, &head));
            Ok(0)
        }
        Verdict::Adoption(adoption) => {
            let report = adoption
                .report()
                .map_err(|error| format!("cannot write the report: {error}"))?;
            print!("{report}");
            Ok(if adoption.passed() { 0 } else { CHECK_FAILED })
        }
        Verdict::Judged(judgement) => {
            let report = judgement
                .report()
                .map_err(|error| format!("cannot write the report: {error}"))?;
            print!("{report}");
            let Some(statement) = judgement.statement(jiff::Timestamp::now()) else {
                return Ok(CHECK_FAILED);
            };
            if let Some(path) = result {
                let text = serde_json_canonicalizer::to_string(&statement)
                    .map_err(|error| format!("cannot encode the result: {error}"))?;
                std::fs::write(path, text + "\n").map_err(|error| {
                    format!("cannot write the result to {}: {error}; check that the directory exists and is writable", path.display())
                })?;
            }
            Ok(0)
        }
    }
}

/// Answers a host's hook payload on standard input. Every failure blocks the edit, in
/// the host's own terms, so this never returns through `main`'s error path.
fn run_check_edit(host: Host) -> ExitCode {
    let answer = match (std::env::current_dir(), StateDir::locate()) {
        (Err(error), _) => Answer::unchecked(
            host,
            &format!(
                "cannot read the current directory: {error}; start the host in the project's directory"
            ),
        ),
        (_, Err(error)) => Answer::unchecked(host, &error.to_string()),
        (Ok(here), Ok(state)) => check_edit(
            host,
            io::stdin().lock(),
            &check_edit::Place {
                here: &here,
                state: &state,
                git,
            },
        ),
    };
    if let Some(text) = &answer.stdout {
        println!("{text}");
    }
    if let Some(text) = &answer.stderr {
        eprintln!("{text}");
    }
    ExitCode::from(answer.exit)
}

/// The exit code when a hook refuses the commit.
const REFUSED: u8 = 1;

fn run_hook(worktree: &Worktree, command: &HookCommand) -> Result<u8, String> {
    let store = commit_hooks::open_store(&worktree.root, &worktree.state, git)
        .map_err(|error| error.to_string())?;
    let record = worktree.record();
    let repo = commit_hooks::Repository {
        root: &worktree.root,
        fs: &worktree.fs,
        store: store.as_ref(),
        record: &record,
        git,
    };
    match command {
        HookCommand::PreCommit => {
            match commit_hooks::pre_commit(&repo).map_err(|error| error.to_string())? {
                commit_hooks::PreCommit::Allowed { staged } => {
                    for path in staged {
                        eprintln!("malefica: staged the evidence slice {path} into this commit");
                    }
                    Ok(0)
                }
                commit_hooks::PreCommit::Refused { message } => {
                    eprintln!("malefica: {message}");
                    Ok(REFUSED)
                }
            }
        }
        HookCommand::PrePush { to, from, .. } => {
            let pushes = match to {
                Some(to) => vec![push_check::Push {
                    local_ref: "refs/heads/HEAD".to_string(),
                    local: commit_id(&worktree.root, to)?,
                    remote_ref: "the pushed branch".to_string(),
                    remote: match from {
                        Some(from) => commit_id(&worktree.root, from)?,
                        None => "0".repeat(40),
                    },
                }],
                None => {
                    let mut input = String::new();
                    io::stdin().read_to_string(&mut input).map_err(|error| {
                        format!("cannot read the refs git is pushing from standard input: {error}; run the hook only from git")
                    })?;
                    push_check::parse_pushes(&input).map_err(|error| error.to_string())?
                }
            };
            match push_check::check_pushes(&worktree.root, store.as_ref(), &pushes, git)
                .map_err(|error| error.to_string())?
            {
                push_check::PushVerdict::Allowed { notes } => {
                    for note in notes {
                        eprintln!("malefica: {note}");
                    }
                    Ok(0)
                }
                push_check::PushVerdict::Refused { reports } => {
                    for report in reports {
                        eprintln!("{report}");
                    }
                    eprintln!("malefica: {}", push_check::NEXT_STEP);
                    Ok(REFUSED)
                }
            }
        }
        HookCommand::PostCommit => match commit_hooks::post_commit(&repo) {
            Ok(restored) => {
                for path in restored {
                    eprintln!("malefica: kept the evidence slice {path} in the index");
                }
                Ok(0)
            }
            Err(error) => Err(format!(
                "{error}; to keep this commit's evidence slices in the index, run `git reset -q HEAD -- .malefica/evidence/`"
            )),
        },
        HookCommand::CommitMsg { file } => {
            match commit_hooks::commit_msg(&repo, file).map_err(|error| error.to_string())? {
                commit_hooks::CommitMsg::Accepted { .. } => Ok(0),
                commit_hooks::CommitMsg::Refused { message } => {
                    eprintln!("malefica: {message}");
                    Ok(REFUSED)
                }
            }
        }
    }
}

/// The full commit ID `spec` names, for `hook pre-push --to` and `--from`.
fn commit_id(root: &Path, spec: &str) -> Result<String, String> {
    let unknown =
        || format!("`{spec}` is not a commit in this repository; pass the commit being pushed");
    if spec.is_empty() || spec.starts_with('-') {
        return Err(unknown());
    }
    let output = git()
        .args([
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{spec}^{{commit}}"),
        ])
        .current_dir(root)
        .output()
        .map_err(|error| {
            format!("cannot run git: {error}; check that git is installed and on PATH")
        })?;
    if !output.status.success() {
        return Err(unknown());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn run_evidence_commit(worktree: &Worktree, message: Option<&str>) -> Result<u8, String> {
    let store = commit_hooks::open_store(&worktree.root, &worktree.state, git)
        .map_err(|error| error.to_string())?;
    let record = worktree.record();
    let repo = commit_hooks::Repository {
        root: &worktree.root,
        fs: &worktree.fs,
        store: store.as_ref(),
        record: &record,
        git,
    };
    match evidence_commit::evidence_commit(&repo, message).map_err(|error| error.to_string())? {
        evidence_commit::EvidenceCommit::Committed { commit, slices } => {
            for path in slices {
                println!("Sliced {path}.");
            }
            println!("Committed the evidence as {commit}.");
        }
        evidence_commit::EvidenceCommit::Nothing { reason } => {
            println!("Nothing to commit: {reason}.");
        }
    }
    Ok(0)
}

/// The exit code when `init` left something for a person to do.
const INCOMPLETE: u8 = 1;

fn run_adapters_install(worktree: &Worktree, hosts: &[Host]) -> Result<u8, String> {
    let plans = adapters::plan(&worktree.fs, hosts).map_err(|error| error.to_string())?;
    let conflict = adapters::has_conflict(&plans);
    if !conflict {
        adapters::apply(&worktree.fs, &plans).map_err(|error| error.to_string())?;
    }
    for line in adapters::report(&plans) {
        println!("{line}");
    }
    Ok(if conflict { INCOMPLETE } else { 0 })
}

fn run_init(worktree: &Worktree, hosts: &[Host]) -> Result<u8, String> {
    let store = commit_hooks::open_store(&worktree.root, &worktree.state, git)
        .map_err(|error| error.to_string())?;
    let record = worktree.record();
    let setup = init::Setup {
        root: &worktree.root,
        fs: &worktree.fs,
        store: store.as_ref(),
        record: &record,
        git,
        hosts,
    };
    let complete = init::run(&setup, &mut StandardTerminal, jiff::Timestamp::now())?;
    Ok(if complete { 0 } else { INCOMPLETE })
}

fn run_check_config(worktree: &Worktree) -> Result<u8, String> {
    let store = RepositoryStore::open(&worktree.root, &worktree.state, git)
        .map_err(|error| error.to_string())?;
    let report = check_config(
        &worktree.root,
        &worktree.fs,
        &store,
        &worktree.record(),
        git,
    )
    .map_err(|error| error.to_string())?;
    print!("{}", report.render());
    Ok(if report.passed() { 0 } else { CHECK_FAILED })
}

fn run_ci_install(codeowners: Option<&[String]>) -> Result<u8, String> {
    // Owners are checked first, so a typo writes nothing.
    let owners = codeowners
        .map(ci_install::Owners::parse)
        .transpose()
        .map_err(|error| error.to_string())?;
    let here = std::env::current_dir().map_err(|error| {
        format!("cannot read the current directory: {error}; run Malefica from the repository's directory")
    })?;
    let root = repo_root(&here, git).map_err(|error| error.to_string())?;
    let pin =
        ci_install::pin(env!("CARGO_PKG_VERSION"), download).map_err(|error| error.to_string())?;
    let installed = ci_install::install(&root, &pin).map_err(|error| error.to_string())?;
    let mut lines = installed.report();
    if let Some(owners) = &owners {
        let added = ci_install::add_codeowners(&root, owners).map_err(|error| error.to_string())?;
        lines.extend(added.report());
    }
    lines.push(String::new());
    lines.extend(ci_install::setup_steps());
    for line in lines {
        println!("{line}");
    }
    Ok(0)
}

/// The largest file `download` accepts: a release's `SHA256SUMS` is a few lines.
const MAX_DOWNLOAD_BYTES: &str = "1048576";

/// Downloads `url` with curl, over HTTPS only, redirects included.
fn download(url: &str) -> Result<String, String> {
    let output = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--max-filesize",
            MAX_DOWNLOAD_BYTES,
            "--",
            url,
        ])
        .output()
        .map_err(|error| format!("cannot run curl: {error}; install curl"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    String::from_utf8(output.stdout).map_err(|_| "the file is not UTF-8 text".to_string())
}

fn run_ci_verify(base: &str) -> Result<u8, String> {
    let here = std::env::current_dir().map_err(|error| {
        format!("cannot read the current directory: {error}; run Malefica from the repository's directory")
    })?;
    let root = repo_root(&here, git).map_err(|error| error.to_string())?;
    let verdict = ci_verify::verify(
        &root,
        base,
        git,
        |name| std::env::var_os(name),
        &Cancel::new(),
    )
    .map_err(|error| error.to_string())?;
    let report = verdict
        .report()
        .map_err(|error| format!("cannot write the report: {error}"))?;
    print!("{report}");
    Ok(if verdict.passed() { 0 } else { CHECK_FAILED })
}

fn run_verify(worktree: &Worktree, heads: &[Head]) -> Result<u8, String> {
    let report = verify(&worktree.root, &worktree.fs, &worktree.state, heads, git)
        .map_err(|error| error.to_string())?;
    print!("{}", report.render());
    Ok(if report.tampered() { TAMPERED } else { 0 })
}
