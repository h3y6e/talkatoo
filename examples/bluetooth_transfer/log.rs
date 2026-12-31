//! The log that the Pendant writes to its USB serial port. Nothing here can write to the port.

use std::{
    io::{self, Read},
    time::{Duration, Instant},
};

use serialport::SerialPortType;
use tokio::sync::mpsc::UnboundedSender;

use crate::{
    error::{Code, Error, Result},
    transfer::Event,
};

const VENDOR_ID: u16 = 0x2fe3;
const PRODUCT_ID: u16 = 0x0110;
const BAUD_RATE: u32 = 115_200;
const POLL: Duration = Duration::from_millis(50);
const SETTLED: Duration = Duration::from_millis(300);
const SETTLE_LIMIT: Duration = Duration::from_secs(10);
const MICROPHONE_ERRORS: [&str; 3] = ["<err> omni_mic: ", "<err> pdm_mic: ", "<err> audio: "];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogEvent {
    RecordingStarted { session: u32 },
    RecordingEnded,
    MicrophoneError,
    Restarted,
}

#[derive(Default)]
pub struct LogParser {
    line: Vec<u8>,
    session: Option<u32>,
}

impl LogParser {
    pub fn push(&mut self, received: &[u8]) -> Vec<LogEvent> {
        let mut events = Vec::new();
        for &byte in received {
            if byte == b'\n' {
                let line = std::mem::take(&mut self.line);
                events.extend(self.read_line(&String::from_utf8_lossy(&line)));
            } else {
                self.line.push(byte);
            }
        }
        events
    }

    /// The Pendant logs the number of a session just before it logs what the session is for.
    fn read_line(&mut self, line: &str) -> Option<LogEvent> {
        if MICROPHONE_ERRORS.iter().any(|error| line.contains(error)) {
            return Some(LogEvent::MicrophoneError);
        }
        let (_, entry) = line.split_once("<inf> ")?;
        if let Some(rest) = entry.strip_prefix("storage: Session num:") {
            self.session = rest.split(' ').next()?.parse().ok();
            return None;
        }
        if entry.starts_with("scheduler_ble: Recording state set to RECORDING") {
            let session = self.session?;
            return Some(LogEvent::RecordingStarted { session });
        }
        if entry.starts_with("scheduler_ble: Recording state set to NOT_RECORDING") {
            return Some(LogEvent::RecordingEnded);
        }
        entry
            .starts_with("main: Initialization successful")
            .then_some(LogEvent::Restarted)
    }
}

/// Counts the microphone errors in the log text that a page holds.
pub fn microphone_errors_in(payload: &[u8]) -> usize {
    MICROPHONE_ERRORS
        .iter()
        .map(|error| {
            payload
                .windows(error.len())
                .filter(|window| *window == error.as_bytes())
                .count()
        })
        .sum()
}

/// Opens the log for reading only and discards what the Pendant had buffered.
pub fn open() -> Result<Box<dyn Read + Send>> {
    let ports = serialport::available_ports()
        .map_err(|cause| Error::unexpected("cannot list serial ports", cause))?;
    let mut paths = ports
        .into_iter()
        .filter(|port| {
            matches!(&port.port_type, SerialPortType::UsbPort(usb)
                if (usb.vid, usb.pid) == (VENDOR_ID, PRODUCT_ID))
        })
        .map(|port| port.port_name)
        .filter(|path| !path.starts_with("/dev/tty."));
    let (Some(path), None) = (paths.next(), paths.next()) else {
        return Err(Error::new(
            Code::DeviceNotFound,
            "the log needs exactly one Pendant connected over USB",
        ));
    };
    let mut port = serialport::new(&path, BAUD_RATE)
        .timeout(POLL)
        .open()
        .map_err(|cause| {
            Error::new(
                Code::DeviceUnavailable,
                format!("cannot open the USB port of the Pendant: {cause}"),
            )
        })?;
    settle(&mut port)?;
    Ok(Box::new(port))
}

fn settle(port: &mut impl Read) -> Result<()> {
    let started = Instant::now();
    let mut last = Instant::now();
    let mut buffer = [0; 4096];
    while last.elapsed() < SETTLED && started.elapsed() < SETTLE_LIMIT {
        match port.read(&mut buffer) {
            Ok(count) if count > 0 => last = Instant::now(),
            Ok(_) => {}
            Err(cause) if is_quiet(&cause) => {}
            Err(cause) => return Err(Error::unexpected("cannot read the USB log", cause)),
        }
    }
    Ok(())
}

/// Reports events until the port fails or nobody listens any more.
pub fn watch(mut port: impl Read, events: &UnboundedSender<Event>) {
    let mut parser = LogParser::default();
    let mut buffer = [0; 4096];
    while !events.is_closed() {
        match port.read(&mut buffer) {
            Ok(0) => {
                let _ = events.send(Event::LogLost);
                return;
            }
            Ok(count) => {
                for event in parser.push(&buffer[..count]) {
                    let _ = events.send(Event::Log(event));
                }
            }
            Err(cause) if is_quiet(&cause) => {}
            Err(_) => {
                let _ = events.send(Event::LogLost);
                return;
            }
        }
    }
}

fn is_quiet(cause: &io::Error) -> bool {
    matches!(
        cause.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "\x1b[0m[00:19:18.545,745] \x1b[0m<inf> storage: Session num:12 started \
         with err:0\x1b[0m\r\n[00:19:18.546,752] \x1b[0m<inf> scheduler_ble: Recording state set \
         to RECORDING\x1b[0m\r\n";
    const END: &str = "[00:19:23.971,000] \x1b[0m<inf> storage: Session num:13 started with \
         err:0\x1b[0m\r\n[00:19:23.971,100] \x1b[0m<inf> scheduler_ble: Recording state set to \
         NOT_RECORDING\x1b[0m\r\n";

    #[test]
    fn when_a_recording_is_logged_in_small_pieces_parsing_it_reports_its_session_and_its_end() {
        // Arrange
        let text = format!("{START}{END}");
        let mut parser = LogParser::default();

        // Act
        let events: Vec<_> = text
            .as_bytes()
            .chunks(7)
            .flat_map(|piece| parser.push(piece))
            .collect();

        // Assert
        assert_eq!(
            events,
            [
                LogEvent::RecordingStarted { session: 12 },
                LogEvent::RecordingEnded
            ]
        );
    }

    #[test]
    fn when_the_microphone_audio_or_a_restart_is_logged_parsing_it_reports_each_line() {
        // Arrange
        let text = "[1] \x1b[1;31m<err> omni_mic: Omni mic frame alloc failed: -12\x1b[0m\r\n\
             [2] \x1b[1;31m<err> pdm_mic: Failed to allocate buffer: -12\x1b[0m\r\n\
             [3] \x1b[1;31m<err> audio: PDM mic read failed: -61\x1b[0m\r\n\
             [4] <inf> audio: Beamformer initialized.\r\n\
             [5] <err> storage: another error\r\n\
             [6] <inf> main: Initialization successful\r\n";

        // Act
        let events = LogParser::default().push(text.as_bytes());

        // Assert
        assert_eq!(
            events,
            [
                LogEvent::MicrophoneError,
                LogEvent::MicrophoneError,
                LogEvent::MicrophoneError,
                LogEvent::Restarted
            ]
        );
    }
}
