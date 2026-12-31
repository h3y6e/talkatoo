use usage_rs::{Cli, Subcommands};

use crate::{args::Common, status::Status, sync::Sync};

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
    Sync(Sync),
    Status(Status),
}

impl Command {
    pub fn common(&self) -> &Common {
        match self {
            Self::Sync(sync) => &sync.common,
            Self::Status(status) => &status.common,
        }
    }
}
