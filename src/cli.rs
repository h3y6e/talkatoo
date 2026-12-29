use usage_rs::{Cli, Subcommands};

use crate::{args::Common, export::Export, pull::Pull};

/// Import recordings from a Limitless Pendant over USB
#[derive(Cli)]
#[usage(bin = "talkatoo", version, unknown_flags = "error")]
pub struct Talkatoo {
    /// Print version
    #[usage(short = 'v', long = "version", action = usage_rs::ArgAction::Version)]
    pub version: bool,
    #[usage(subcommand)]
    pub command: Command,
}

#[derive(Subcommands)]
pub enum Command {
    Pull(Pull),
    Export(Export),
}

impl Command {
    pub fn common(&self) -> &Common {
        match self {
            Self::Pull(pull) => &pull.common,
            Self::Export(export) => &export.common,
        }
    }
}
