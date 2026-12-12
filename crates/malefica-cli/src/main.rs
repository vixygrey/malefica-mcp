//! The `malefica` executable.

use clap::Parser;

/// Proof, not testimony. A verification and provenance layer for agent-written code.
#[derive(Debug, Parser)]
#[command(name = "malefica", version)]
struct Cli {}

fn main() {
    Cli::parse();
}
