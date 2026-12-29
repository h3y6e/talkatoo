mod args;
mod cli;
mod debug_log;
mod device;
mod dirs;
mod error;
mod output;
mod page;
mod position;
mod recording;
mod signal;
mod status;
mod store;
mod sync;

use std::{
    ffi::{OsStr, OsString},
    process::ExitCode,
};

use cli::{Command, Talkatoo};
use error::{Error, Result};
use output::Output;
use usage_rs::help::Style;

const USAGE_ERROR: u8 = 2;

fn main() -> ExitCode {
    let mut argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if argv.is_empty() {
        argv.push("--help".into());
    }
    let argv: Vec<&OsStr> = argv.iter().map(OsString::as_os_str).collect();
    let (output, result) = if let Some(spec) = Talkatoo::spec_request(&argv) {
        let output = Output { json: false };
        let result = output.line(spec.trim_end());
        (output, result)
    } else {
        match Talkatoo::parse_from(&argv) {
            Ok(cli) => {
                let output = Output {
                    json: cli.command.common().json,
                };
                let result = run(cli.command, &output);
                (output, result)
            }
            Err(usage_rs::Error::Help { cmd, long }) => {
                let help = Talkatoo::render_help_styled(cmd, long, Style::PLAIN)
                    .expect("the parser returned one of its own commands");
                let output = Output { json: false };
                let result = output.line(help.trim_end());
                (output, result)
            }
            Err(usage_rs::Error::Version { .. }) => {
                let output = Output { json: false };
                let result = output.line(concat!("talkatoo ", env!("CARGO_PKG_VERSION")));
                (output, result)
            }
            Err(error) => {
                let report = usage_rs::diagnostic::report(Talkatoo::spec(), &argv, &error);
                eprintln!("{}", report.rendered.trim_end());
                return ExitCode::from(USAGE_ERROR);
            }
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error, &output),
    }
}

fn run(command: Command, output: &Output) -> Result<()> {
    signal::listen()?;
    if command.common().debug {
        error::capture_backtraces();
        eprintln!("debug log: {}", debug_log::open()?.display());
    }
    match command {
        Command::Sync(sync) => sync.run(output),
        Command::Status(status) => status.run(output),
    }
}

fn fail(error: &Error, output: &Output) -> ExitCode {
    debug_log::write(format_args!("failed: {}", error.message));
    if error.code != error::Code::OutputClosed {
        output.end_progress();
        eprintln!("error: {}", error.message);
        if let Some(fix) = &error.fix {
            eprintln!("fix: {fix}");
        }
        match &error.backtrace {
            Some(backtrace) => eprintln!("{backtrace}"),
            None if error.code == error::Code::Unexpected => {
                eprintln!("add --debug for a backtrace and a debug log");
            }
            None => {}
        }
        let _ = output.failure(error);
    }
    if let Some(signal) = error.signal {
        signal::reraise(signal);
    }
    ExitCode::FAILURE
}
