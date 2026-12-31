//! Tests on a real Pendant whether it can send its stored pages over Bluetooth while it
//! records, without losing its microphone.

mod bluetooth;
mod command;
#[path = "../../src/error.rs"]
#[allow(dead_code)]
mod error;
mod framing;
mod log;
mod message;
#[path = "../../src/page.rs"]
#[allow(dead_code)]
mod page;
mod pages;
#[path = "../../src/position.rs"]
#[allow(dead_code)]
mod position;
#[path = "../../src/store.rs"]
#[allow(dead_code)]
mod store;
mod transfer;
mod verdict;

use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
    process::ExitCode,
    thread,
    time::Duration,
};

use btleplug::api::Peripheral as _;
use tokio::{
    signal::unix::{SignalKind, signal},
    sync::mpsc::{UnboundedSender, unbounded_channel},
};
use usage_rs::{Args, Cli, Subcommands, help::Style};

use bluetooth::Connection;
use error::{Error, Result};
use transfer::{Client, Event, Plan, Report, Stop};

/// Test whether a Pendant can send stored pages over Bluetooth while it records
///
/// Sends only the commands for device information, device status, and starting and stopping the
/// transfer of stored pages. It never deletes, unpairs, sets the clock, or stops recording.
#[derive(Cli)]
#[usage(bin = "bluetooth_transfer", unknown_flags = "error")]
struct BluetoothTransfer {
    #[usage(subcommand)]
    command: Command,
}

#[derive(Subcommands)]
enum Command {
    Pair(Pair),
    Run(Run),
}

/// Connect, let macOS pair, and show what the Pendant holds, without starting a transfer
#[derive(Args)]
struct Pair {}

/// Transfer pages again and again while you make the Pendant record
#[derive(Args)]
struct Run {
    /// Where to save the received pages; use a directory of its own
    #[usage(long, value_hint = usage_rs::ValueHint::DirPath)]
    data_dir: PathBuf,
    /// Recordings that must start while pages arrive
    #[usage(long, default = "20")]
    recordings: usize,
    /// Minutes to wait for them
    #[usage(long, default = "15")]
    minutes: u32,
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    if argv.is_empty() {
        argv.push("--help".into());
    }
    let argv: Vec<&OsStr> = argv.iter().map(OsString::as_os_str).collect();
    let cli = match BluetoothTransfer::parse_from(&argv) {
        Ok(cli) => cli,
        Err(usage_rs::Error::Help { cmd, long }) => {
            let help = BluetoothTransfer::render_help_styled(cmd, long, Style::PLAIN)
                .expect("the parser returned one of its own commands");
            println!("{}", help.trim_end());
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            let report = usage_rs::diagnostic::report(BluetoothTransfer::spec(), &argv, &error);
            eprintln!("{}", report.rendered.trim_end());
            return ExitCode::from(2);
        }
    };
    let result = match cli.command {
        Command::Pair(_) => pair().await,
        Command::Run(run) => run.run().await,
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("error: {}", error.message);
            ExitCode::FAILURE
        }
    }
}

async fn pair() -> Result<bool> {
    let (sender, events) = unbounded_channel();
    forward_signals(sender.clone())?;
    let connection = Connection::open(sender).await?;
    let peripheral = connection.peripheral();
    let held = Client::new(connection, events).held().await;
    let _ = peripheral.disconnect().await;
    let held = held?;
    println!(
        "paired; firmware {}, pages {} to {}",
        held.firmware.split(' ').next().unwrap_or_default(),
        held.state.oldest,
        held.state.newest
    );
    Ok(true)
}

impl Run {
    async fn run(self) -> Result<bool> {
        let (sender, events) = unbounded_channel();
        forward_signals(sender.clone())?;
        let port = log::open()?;
        let log = sender.clone();
        thread::spawn(move || log::watch(port, &log));
        let connection = Connection::open(sender).await?;
        let peripheral = connection.peripheral();
        let plan = Plan {
            recordings: self.recordings,
            limit: Duration::from_secs(60) * self.minutes,
        };
        let report = Client::new(connection, events)
            .run(&plan, &self.data_dir, |message| println!("{message}"))
            .await;
        let _ = peripheral.disconnect().await;
        Ok(print(&report?))
    }
}

/// Every signal only asks to finish, so that the transfer is stopped first.
fn forward_signals(events: UnboundedSender<Event>) -> Result<()> {
    for kind in [SignalKind::interrupt(), SignalKind::terminate()] {
        let mut signals =
            signal(kind).map_err(|cause| Error::unexpected("cannot handle signals", cause))?;
        let events = events.clone();
        tokio::spawn(async move {
            while signals.recv().await.is_some() {
                let _ = events.send(Event::Interrupted);
            }
        });
    }
    Ok(())
}

fn print(report: &Report) -> bool {
    let Report {
        evidence, pages, ..
    } = report;
    println!(
        "recordings: {} started, {} of them while pages arrived; shortest audio {:.1} s",
        evidence.starts.len(),
        evidence.overlapping(),
        evidence.shortest_audio().unwrap_or_default().as_secs_f64()
    );
    println!(
        "microphone errors: {} in the USB log, {} in the pages",
        evidence.microphone_errors, evidence.errors_in_pages
    );
    println!(
        "pages: {} saved, {} missing ({} of the test), {} unreadable, {} received again, {} with \
         other contents",
        pages.saved(),
        report.missing,
        report.missing_in_test,
        pages.unreadable(),
        pages.duplicates,
        pages.conflicts.len()
    );
    println!(
        "transfer: {} pages in {:.0} s, {:.1} pages/s, {} passes, {} messages lost",
        pages.transfers,
        report.duration.as_secs_f64(),
        pages.transfers as f64 / report.duration.as_secs_f64(),
        report.passes,
        report.lost_messages
    );
    match &report.stop {
        Stop::Answered => println!("stop: the Pendant confirmed it"),
        Stop::Silent => println!("stop: no answer, but no more pages arrived"),
        Stop::Failed(cause) => eprintln!(
            "warning: could not stop the transfer: {cause}. The Pendant should stop by itself \
             once disconnected; if pages keep its battery busy, restart it"
        ),
    }
    let failures = report.failures();
    for failure in &failures {
        println!("- {failure}");
    }
    let passed = failures.is_empty();
    println!("result: {}", if passed { "PASS" } else { "FAIL" });
    passed
}
