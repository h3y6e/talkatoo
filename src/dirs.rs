use std::{env, path::PathBuf};

use crate::error::{Error, Result};

pub fn data() -> Result<PathBuf> {
    xdg("XDG_DATA_HOME", ".local/share")
}

pub fn state() -> Result<PathBuf> {
    xdg("XDG_STATE_HOME", ".local/state")
}

fn xdg(variable: &str, default: &str) -> Result<PathBuf> {
    let base = match env::var_os(variable).map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir,
        _ => env::home_dir()
            .ok_or_else(|| Error::unexpected("cannot choose a directory", "no home directory"))?
            .join(default),
    };
    Ok(base.join("talkatoo"))
}
