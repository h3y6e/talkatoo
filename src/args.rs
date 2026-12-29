use std::path::PathBuf;

use usage_rs::Args;

use crate::{dirs, error::Result};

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
            None => dirs::data(),
        }
    }
}
