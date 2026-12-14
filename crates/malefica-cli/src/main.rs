//! The `malefica` executable.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use clap::{Parser, Subcommand};
use malefica::config::repo_root;
use malefica::fs_boundary::RepositoryFs;
use malefica::record_store::{Head, RECORD_PATH, Record};
use malefica::record_verify::{anchor, verify};
use malefica::state_dir::StateDir;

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
    /// Read and check the evidence record (the Dossier) of this worktree.
    Record {
        #[command(subcommand)]
        command: RecordCommand,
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

fn run_verify(worktree: &Worktree, heads: &[Head]) -> Result<u8, String> {
    let report = verify(&worktree.root, &worktree.fs, &worktree.state, heads, git)
        .map_err(|error| error.to_string())?;
    print!("{}", report.render());
    Ok(if report.tampered() { TAMPERED } else { 0 })
}
