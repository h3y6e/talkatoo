use std::{
    backtrace::Backtrace,
    fmt, io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use serde::Serialize;

pub type Result<T> = std::result::Result<T, Error>;

static CAPTURE_BACKTRACE: AtomicBool = AtomicBool::new(false);

pub fn capture_backtraces() {
    CAPTURE_BACKTRACE.store(true, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    DeviceNotFound,
    MultipleDevices,
    DeviceUnavailable,
    DeviceSilent,
    DeviceNotQuiet,
    UnexpectedReply,
    PageOutOfRange,
    PageErased,
    PageGarbled,
    PageMissing,
    EncryptedAudio,
    InvalidPage,
    StorageNotFound,
    MultipleStorages,
    Interrupted,
    OutputClosed,
    Unexpected,
}

#[derive(Debug, Serialize)]
pub struct Error {
    pub code: Code,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    #[serde(skip)]
    pub signal: Option<i32>,
    #[serde(skip)]
    pub backtrace: Option<Box<Backtrace>>,
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            fix: None,
            signal: None,
            backtrace: None,
        }
    }

    pub fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }

    pub fn unexpected(context: impl fmt::Display, cause: impl fmt::Display) -> Self {
        let mut error = Self::new(Code::Unexpected, format!("{context}: {cause}"));
        error.backtrace = CAPTURE_BACKTRACE
            .load(Ordering::Relaxed)
            .then(|| Box::new(Backtrace::force_capture()));
        error
    }

    pub fn file(action: &str, path: &Path, cause: impl fmt::Display) -> Self {
        Self::unexpected(format_args!("cannot {action} {}", path.display()), cause)
    }

    pub fn stdout(cause: io::Error) -> Self {
        if cause.kind() == io::ErrorKind::BrokenPipe {
            let mut error = Self::new(Code::OutputClosed, "stdout was closed");
            error.signal = Some(signal_hook::consts::SIGPIPE);
            return error;
        }
        Self::unexpected("cannot write to stdout", cause)
    }
}
