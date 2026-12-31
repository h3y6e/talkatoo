use std::io::{self, IsTerminal, Write, stderr, stdout};

use serde::Serialize;

use crate::{
    error::{Code, Error, Result},
    signal,
};

/// Version of the `--json` records, independent of the CLI version.
const FORMAT_VERSION: u32 = 1;

#[derive(Serialize)]
struct ResultRecord<'a, T> {
    r#type: &'static str,
    version: u32,
    ok: bool,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    summary: Option<&'a T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<&'a Error>,
}

pub struct Output {
    pub json: bool,
}

impl Output {
    pub fn entry(&self, record: &impl Serialize, line: &str) -> Result<()> {
        if self.json {
            self.json_line(record)
        } else {
            self.line(line)
        }
    }

    pub fn success(&self, summary: &impl Serialize) -> Result<()> {
        self.result(Some(summary), None)
    }

    pub fn failure(&self, error: &Error) -> Result<()> {
        self.result(None::<&()>, Some(error))
    }

    fn shows_progress(&self) -> bool {
        !self.json && stderr().is_terminal()
    }

    /// Announces a long wait where no progress is shown.
    pub fn announce(&self, message: &str) {
        if !self.shows_progress() {
            eprintln!("{message}");
        }
    }

    pub fn progress(&self, message: &str) {
        if self.shows_progress() {
            eprint!("\r{message:<60}");
        }
    }

    pub fn end_progress(&self) {
        self.progress("");
        if self.shows_progress() {
            eprint!("\r");
        }
    }

    fn result<T: Serialize>(&self, summary: Option<&T>, error: Option<&Error>) -> Result<()> {
        if !self.json {
            return Ok(());
        }
        self.json_line(&ResultRecord {
            r#type: "result",
            version: FORMAT_VERSION,
            ok: error.is_none(),
            summary,
            error,
        })
    }

    fn json_line(&self, record: &impl Serialize) -> Result<()> {
        let line = serde_json::to_string(record)
            .map_err(|cause| Error::unexpected("cannot encode a record", cause))?;
        self.line(&line)
    }

    pub fn line(&self, line: &str) -> Result<()> {
        writeln!(stdout().lock(), "{line}").map_err(unwritable)
    }
}

pub fn counted(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

fn unwritable(cause: io::Error) -> Error {
    if cause.kind() == io::ErrorKind::BrokenPipe {
        let mut error = Error::new(Code::OutputClosed, "stdout was closed");
        error.signal = Some(signal::SIGPIPE);
        return error;
    }
    Error::unexpected("cannot write to stdout", cause)
}
