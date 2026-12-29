use std::{
    fmt,
    fs::File,
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use jiff::Timestamp;

use crate::{
    error::{Error, Result},
    store::xdg_dir,
};

const MAX_LINE: usize = 200;

static LOG: OnceLock<Mutex<File>> = OnceLock::new();

pub fn open() -> Result<PathBuf> {
    let dir = xdg_dir("XDG_STATE_HOME", ".local/state")?.join("logs");
    std::fs::create_dir_all(&dir).map_err(|cause| Error::file("create", &dir, cause))?;
    let name = Timestamp::now().strftime("%Y%m%dT%H%M%S%.3fZ.log");
    let path = dir.join(name.to_string());
    let file = File::create_new(&path).map_err(|cause| Error::file("create", &path, cause))?;
    LOG.get_or_init(|| Mutex::new(file));
    Ok(path)
}

pub fn write(message: impl fmt::Display) {
    let Some(log) = LOG.get() else { return };
    let line: String = message.to_string().chars().take(MAX_LINE).collect();
    let mut file = log.lock().expect("the log lock is never poisoned");
    if let Err(cause) = writeln!(file, "{:.3} {line}", Timestamp::now()) {
        eprintln!("warning: cannot write the debug log: {cause}");
    }
}
