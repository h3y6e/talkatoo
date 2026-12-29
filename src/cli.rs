use std::{fmt, path::PathBuf, str::FromStr};

use usage_rs::{Args, Cli, Subcommands};

use crate::{error::Result, export::Export, pull::Pull, store};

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

#[derive(Args)]
pub struct Common {
    /// Where pages and audio are kept [default: $XDG_DATA_HOME/talkatoo or ~/.local/share/talkatoo]
    #[usage(long, env = "TALKATOO_DATA_DIR", value_hint = usage_rs::ValueHint::DirPath)]
    pub data_dir: Option<PathBuf>,
    /// Print JSON lines, ending in a result record
    #[usage(long, env = "TALKATOO_JSON")]
    pub json: bool,
    /// Write a debug log and print a backtrace for unexpected errors
    #[usage(long, env = "TALKATOO_DEBUG")]
    pub debug: bool,
}

impl Common {
    pub fn data_dir(&self) -> Result<PathBuf> {
        match &self.data_dir {
            Some(dir) => Ok(dir.clone()),
            None => store::default_data_dir(),
        }
    }

    pub fn command_line(&self, command: &str, pages: PageRange) -> String {
        let data_dir = self.data_dir.as_ref().map_or(String::new(), |dir| {
            let quoted = dir.display().to_string().replace('\'', r"'\''");
            format!(" --data-dir '{quoted}'")
        });
        format!("talkatoo {command} {pages}{data_dir}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    pub first: u32,
    pub last: u32,
}

impl PageRange {
    pub fn iter(self) -> impl Iterator<Item = u32> {
        self.first..=self.last
    }
}

impl fmt::Display for PageRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.first == self.last {
            write!(f, "{}", self.first)
        } else {
            write!(f, "{}-{}", self.first, self.last)
        }
    }
}

impl FromStr for PageRange {
    type Err = &'static str;

    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        let (first, last) = text.split_once('-').unwrap_or((text, text));
        match (first.parse(), last.parse()) {
            (Ok(first), Ok(last)) if first <= last => Ok(Self { first, last }),
            _ => Err("expected a page number or a range such as 1200-1231"),
        }
    }
}
