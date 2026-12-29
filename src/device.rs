use std::{
    fmt,
    io::{self, Read, Write},
    ops::RangeInclusive,
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use serialport::{SerialPort, SerialPortType};

use crate::{
    debug_log,
    error::{Code, Error, Result},
    output::counted,
    page::{self, Invalid},
    signal,
};

const VENDOR_ID: u16 = 0x2fe3;
const PRODUCT_ID: u16 = 0x0110;
const BAUD_RATE: u32 = 115_200;
const POLL: Duration = Duration::from_millis(50);
const SILENCE: Duration = Duration::from_secs(3);
const OUTPUT_LIMIT: Duration = Duration::from_secs(10);
const SETTLED: Duration = Duration::from_millis(300);
const FULL_URL: &str = "https://h3y6e.github.io/talkatoo/formats/flash-storage.html";
const PROMPT: &str = "\x1b[1;32muart:~$ ";
const FIRST_SECTOR: u32 = 768;
const ATTEMPTS: usize = 3;
const STATUS_INTERVAL: Duration = Duration::from_secs(1);
/// Pauses between recordings of one measured conversation lasted up to 38 seconds.
pub const QUIET: Duration = Duration::from_secs(60);
/// The device stores a page every 1 to 2 seconds while it records, and at most about one a
/// minute while it does not.
const IDLE_PAGE_CHECK: Duration = Duration::from_secs(10);
/// A read takes 1.64 seconds; the checks after idle pages add the rest.
const SECONDS_PER_READ: f64 = 1.94;
/// Pages also hold idle time and short recordings, so estimates vary from 1.3 to 1.55.
const SECONDS_RECORDED_PER_PAGE: f64 = 1.4;

/// Every command this program can send. Neither changes stored data, but reading a sector
/// while the device records makes it reboot, so only `read_page` does that.
#[derive(Clone, Copy)]
// @ael-label device-commands
enum Command {
    StorageStatus,
    ReadSector(u32),
}

// @ael-label device-commands
impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StorageStatus => write!(f, "storage status"),
            Self::ReadSector(sector) => write!(f, "ftl read_sector {sector}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub storage: String,
    oldest: u32,
    newest: u32,
    free_pages: u32,
    total_pages: u32,
    /// Counts up whenever a recording starts or ends.
    session: u64,
    /// Counts up whenever the device starts.
    pub run: u64,
}

impl Status {
    fn change_since(&self, earlier: &Self) -> Change {
        let sessions = |status: &Self| (status.session, status.run);
        if self.storage != earlier.storage || sessions(self) != sessions(earlier) {
            Change::Recording
        } else if self.newest == earlier.newest {
            Change::None
        } else if self.newest == earlier.newest.wrapping_add(1) {
            Change::OnePage
        } else {
            Change::Recording
        }
    }

    pub fn room(&self) -> Room {
        Room {
            free_pages: self.free_pages,
            total_pages: self.total_pages,
            nearly_full: self.free_pages < self.total_pages / 10,
        }
    }

    /// The device reports the page before the next one as the newest, which wraps around
    /// when nothing was ever stored.
    pub fn pages(&self) -> Option<RangeInclusive<u32>> {
        let next = self.newest.wrapping_add(1);
        (self.oldest < next).then_some(self.oldest..=self.newest)
    }

    pub fn sector(&self, page: u32) -> u32 {
        FIRST_SECTOR + page % self.total_pages
    }

    fn parse(reply: &str) -> Option<Self> {
        let body = reply.split_once("@START\r\n")?.1.split_once("@END\r\n")?.0;
        let fields = body
            .split_terminator("\r\n")
            .map(|line| line.strip_prefix('@')?.split_once(' '))
            .collect::<Option<Vec<_>>>()?;
        let field = |name| {
            fields
                .iter()
                .find_map(|&(key, value)| (key == name).then_some(value))
        };
        Some(Self {
            storage: field("STORAGE_INSTANCE")
                .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))?
                .to_owned(),
            oldest: field("OLDEST")?.parse().ok()?,
            newest: field("NEWEST")?.parse().ok()?,
            free_pages: field("FREE_PAGES")?.parse().ok()?,
            total_pages: field("TOTAL_PAGES")?.parse().ok().filter(|&n| n > 0)?,
            session: field("STORAGE_SESSION")?.parse().ok()?,
            run: field("STORAGE_RUN")?.parse().ok()?,
        })
    }
}

#[derive(PartialEq, Eq)]
enum Change {
    None,
    /// An idle page or the first sign of a recording: only the next seconds tell.
    OnePage,
    /// A recording began, ended, or goes on, or the device restarted.
    Recording,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Room {
    pub free_pages: u32,
    pub total_pages: u32,
    pub nearly_full: bool,
}

impl fmt::Display for Room {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hours = f64::from(self.free_pages) * SECONDS_RECORDED_PER_PAGE / 3600.0;
        write!(
            f,
            "free on the Pendant: {} of {} pages, room for about {hours:.0} hours",
            self.free_pages, self.total_pages
        )?;
        if self.nearly_full {
            write!(
                f,
                "\nwarning: the Pendant is nearly full and stops recording once it is; talkatoo \
                 never deletes from it, see {FULL_URL}"
            )?;
        }
        Ok(())
    }
}

pub fn pages_to_read(pages: usize, is_exact: bool) -> String {
    let minutes = (pages as f64 * SECONDS_PER_READ / 60.0).ceil();
    let time = match (pages, minutes) {
        (0, _) => String::new(),
        (_, ..=1.0) => ", about 1 minute to read".to_owned(),
        (_, ..120.0) => format!(", about {minutes:.0} minutes to read"),
        _ => format!(", about {:.0} hours to read", minutes / 60.0),
    };
    let more = if is_exact {
        ""
    } else {
        "; may be more, because the Pendant restarted since the last sync"
    };
    format!("{}{time}{more}", counted(pages, "page"))
}

/// Proof that the device was found quiet, without which no page can be read: reading while
/// it records makes it reboot, lose audio, and set its clock back.
pub struct Quiet {
    status: Status,
}

impl Quiet {
    pub fn status(&self) -> &Status {
        &self.status
    }
}

#[derive(Debug)]
pub enum PageRead {
    Intact(Vec<u8>),
    Damaged(Error),
    NotQuiet,
}

pub trait Port: Read + Write {
    fn pause(&mut self, duration: Duration) {
        thread::sleep(duration);
    }
}

impl Port for Box<dyn SerialPort> {}

pub struct Device<P> {
    port: P,
    silence: Duration,
    output_limit: Duration,
    settled: Duration,
}

impl Device<Box<dyn SerialPort>> {
    pub fn connect() -> Result<Self> {
        let path = find_port()?;
        let port = serialport::new(&path, BAUD_RATE)
            .timeout(POLL)
            .open()
            .map_err(|cause| {
                Error::new(
                    Code::DeviceUnavailable,
                    format!("cannot open {path}: {cause}"),
                )
                .fix("close other programs using the Pendant, then run the command again")
            })?;
        debug_log::write(format_args!("opened {path}"));
        let mut device = Self {
            port,
            silence: SILENCE,
            output_limit: OUTPUT_LIMIT,
            settled: SETTLED,
        };
        device.settle()?;
        Ok(device)
    }
}

fn find_port() -> Result<String> {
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
    match (paths.next(), paths.next()) {
        (Some(path), None) => Ok(path),
        (None, _) => Err(Error::new(
            Code::DeviceNotFound,
            format!("no Pendant (USB ID {VENDOR_ID:04x}:{PRODUCT_ID:04x}) is connected"),
        )
        .fix("connect the Pendant over USB, then run the command again")),
        (Some(_), Some(_)) => Err(Error::new(
            Code::MultipleDevices,
            "more than one Pendant is connected",
        )
        .fix("leave one Pendant connected, then run the command again")),
    }
}

impl<P: Port> Device<P> {
    pub fn status(&mut self) -> Result<Status> {
        let mut replied = false;
        for _ in 0..ATTEMPTS {
            let reply = self.run(Command::StorageStatus)?;
            if let Some(status) = reply.as_deref().and_then(Status::parse) {
                return Ok(status);
            }
            replied |= reply.is_some();
            self.settle()?;
        }
        if !replied {
            return Err(silent());
        }
        Err(Error::new(
            Code::UnexpectedReply,
            "the Pendant did not report its storage status",
        )
        .fix("reconnect the Pendant, then run the command again"))
    }

    /// Waits until the device has shown no sign of recording for `QUIET`, however long that
    /// takes, reporting for how long it has been quiet so far.
    pub fn wait_until_quiet(&mut self, report: &dyn Fn(Duration)) -> Result<Quiet> {
        let mut status = self.status()?;
        let mut quiet = Duration::ZERO;
        let mut unconfirmed = Duration::ZERO;
        while quiet < QUIET || !unconfirmed.is_zero() {
            report(quiet.min(QUIET));
            self.port.pause(STATUS_INTERVAL);
            let next = self.status()?;
            quiet += STATUS_INTERVAL;
            let change = next.change_since(&status);
            if change == Change::None {
                unconfirmed = unconfirmed.saturating_sub(STATUS_INTERVAL);
            } else {
                if change == Change::Recording || !unconfirmed.is_zero() {
                    quiet = Duration::ZERO;
                }
                unconfirmed = IDLE_PAGE_CHECK;
            }
            status = next;
        }
        Ok(Quiet { status })
    }

    fn is_still_quiet(&mut self, quiet: &mut Quiet) -> Result<bool> {
        let status = self.status()?;
        match status.change_since(&quiet.status) {
            Change::None => return Ok(true),
            Change::Recording => return Ok(false),
            Change::OnePage => quiet.status = status,
        }
        let mut watched = Duration::ZERO;
        while watched < IDLE_PAGE_CHECK {
            self.port.pause(STATUS_INTERVAL);
            watched += STATUS_INTERVAL;
            if self.status()?.change_since(&quiet.status) != Change::None {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Reads a page, checking before every attempt that the device is still quiet. A read
    /// that never ends is not repeated, because the device may be restarting.
    pub fn read_page(&mut self, quiet: &mut Quiet, page: u32) -> Result<PageRead> {
        let command = Command::ReadSector(quiet.status.sector(page));
        let mut attempt = 1;
        let invalid = loop {
            if !self.is_still_quiet(quiet)? {
                return Ok(PageRead::NotQuiet);
            }
            let dump = self
                .run(command)
                .and_then(|reply| reply.ok_or_else(silent))
                .map_err(unfinished_read)?;
            let checked = page::parse_dump(&dump)
                .and_then(|sector| page::decode(&sector, page).map(|_| sector));
            let invalid = match checked {
                Ok(sector) => return Ok(PageRead::Intact(sector)),
                Err(invalid) => invalid,
            };
            debug_log::write(format_args!("page {page} rejected: {invalid}"));
            if invalid == Invalid::Erased || attempt == ATTEMPTS {
                break invalid;
            }
            attempt += 1;
            self.settle()?;
        };
        Ok(PageRead::Damaged(match invalid {
            Invalid::Erased => Error::new(
                Code::PageErased,
                format!("page {page} is erased on the Pendant"),
            ),
            Invalid::PageNumber { found, .. } => Error::new(
                Code::PageReplaced,
                format!("page {page} is not on the Pendant: page {found} is in its place"),
            ),
            invalid => Error::new(
                Code::PageGarbled,
                format!("page {page} did not arrive intact in {ATTEMPTS} reads: {invalid}"),
            ),
        }))
    }

    fn run(&mut self, command: Command) -> Result<Option<String>> {
        self.port
            .write_all(format!("{command}\r").as_bytes())
            .map_err(disconnected)?;
        let echo = format!("{command}\r\n");
        let started = Instant::now();
        let mut received = Vec::new();
        loop {
            if started.elapsed() >= self.output_limit
                || !self.receive(&mut received, self.silence)?
            {
                log_reply(&String::from_utf8_lossy(&received));
                debug_log::write(format_args!("no end of reply to `{command}`"));
                return Ok(None);
            }
            let text = String::from_utf8_lossy(&received);
            if let Some((_, body)) = text.split_once(&echo)
                && let Some((reply, _)) = body.split_once(PROMPT)
            {
                log_reply(&text);
                return Ok(Some(reply.to_owned()));
            }
        }
    }

    /// Discards pending output, such as the log lines buffered while nothing was connected.
    fn settle(&mut self) -> Result<()> {
        let started = Instant::now();
        let mut discarded = Vec::new();
        while started.elapsed() < self.output_limit && self.receive(&mut discarded, self.settled)? {
        }
        log_reply(&String::from_utf8_lossy(&discarded));
        Ok(())
    }

    fn receive(&mut self, received: &mut Vec<u8>, patience: Duration) -> Result<bool> {
        let started = Instant::now();
        let mut buffer = [0; 4096];
        loop {
            signal::check()?;
            match self.port.read(&mut buffer) {
                Ok(count) if count > 0 => {
                    received.extend(&buffer[..count]);
                    return Ok(true);
                }
                Ok(_) => {}
                Err(cause)
                    if matches!(
                        cause.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(cause) => return Err(disconnected(cause)),
            }
            if started.elapsed() >= patience {
                return Ok(false);
            }
        }
    }
}

fn unfinished_read(error: Error) -> Error {
    match error.code {
        Code::DeviceSilent | Code::DeviceUnavailable => error.fix(
            "reconnect the Pendant, then run the command again. It may have rebooted because a \
             recording began: reading while it records does that",
        ),
        _ => error,
    }
}

fn silent() -> Error {
    Error::new(Code::DeviceSilent, "the Pendant did not finish a reply")
        .fix("reconnect the Pendant, then run the command again")
}

fn disconnected(cause: io::Error) -> Error {
    Error::new(
        Code::DeviceUnavailable,
        format!("lost the connection to the Pendant: {cause}"),
    )
    .fix("reconnect the Pendant, then run the command again")
}

/// Device output can hold audio and identifiers, so only its shape is logged.
fn log_reply(reply: &str) {
    debug_log::write(describe(reply));
}

fn describe(reply: &str) -> String {
    let sources: Vec<_> = reply.lines().filter_map(log_source).collect();
    format!(
        "received {} lines, {} of them logs: {}",
        reply.lines().count(),
        sources.len(),
        sources.join(" ")
    )
}

/// Pages hold log text too, which a dump shows in its last column, between two `|`.
fn log_source(line: &str) -> Option<&str> {
    let line = match line.strip_suffix('|') {
        Some(dumped) => dumped.split_once('|')?.0,
        None => line,
    };
    let (_, entry) = ["<err> ", "<wrn> ", "<inf> ", "<dbg> "]
        .iter()
        .find_map(|level| line.split_once(level))?;
    let (source, _) = entry.split_once(": ")?;
    source
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        .then_some(source)
}

#[cfg(test)]
pub mod fake {
    use std::collections::VecDeque;

    use super::*;

    /// Answers `storage status` with each of `statuses` in turn, then keeps repeating the
    /// last one. The connection is lost when more pages are read than there are `reads`.
    #[derive(Default)]
    pub struct FakePort {
        pub statuses: VecDeque<String>,
        pub reads: VecDeque<Reply>,
        pub waited: Duration,
        commands: Vec<String>,
        typed: String,
        pending: VecDeque<u8>,
        lost: bool,
    }

    /// The reply to a page read, and the statuses that follow it if they change.
    pub struct Reply {
        reply: String,
        then: Vec<String>,
    }

    pub fn read(reply: impl Into<String>) -> Reply {
        Reply {
            reply: reply.into(),
            then: Vec::new(),
        }
    }

    impl Reply {
        pub fn then(mut self, statuses: impl IntoIterator<Item = String>) -> Self {
            self.then = statuses.into_iter().collect();
            self
        }
    }

    pub fn device(
        statuses: impl IntoIterator<Item = String>,
        reads: impl IntoIterator<Item = Reply>,
    ) -> Device<FakePort> {
        Device {
            port: FakePort {
                statuses: statuses.into_iter().collect(),
                reads: reads.into_iter().collect(),
                ..FakePort::default()
            },
            silence: Duration::ZERO,
            output_limit: Duration::from_millis(20),
            settled: Duration::ZERO,
        }
    }

    impl Device<FakePort> {
        /// Every command sent, with repeated status checks given once.
        pub fn commands(&self) -> Vec<String> {
            let mut commands = self.port.commands.clone();
            commands.dedup_by(|next, last| next == last && next == "storage status");
            commands
        }

        pub fn waited(&self) -> Duration {
            self.port.waited
        }
    }

    impl FakePort {
        fn reply(&mut self, command: &str) -> Option<String> {
            if command == "storage status" {
                return match self.statuses.len() {
                    1 => self.statuses.front().cloned(),
                    _ => self.statuses.pop_front(),
                };
            }
            let read = self.reads.pop_front()?;
            if !read.then.is_empty() {
                self.statuses = read.then.into();
            }
            Some(read.reply)
        }
    }

    impl Port for FakePort {
        fn pause(&mut self, duration: Duration) {
            self.waited += duration;
        }
    }

    impl Read for FakePort {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.lost {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            if self.pending.is_empty() {
                return Err(io::ErrorKind::TimedOut.into());
            }
            self.pending.read(buffer)
        }
    }

    impl Write for FakePort {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.typed.push_str(str::from_utf8(bytes).unwrap());
            while let Some((command, rest)) = self.typed.split_once('\r') {
                let (command, rest) = (command.to_owned(), rest.to_owned());
                match self.reply(&command) {
                    Some(reply) if reply.ends_with(UNFINISHED) => {
                        self.pending.extend(format!("{command}\r\n{reply}").bytes());
                    }
                    Some(reply) => self
                        .pending
                        .extend(format!("{command}\r\n{reply}{PROMPT}").bytes()),
                    None => self.lost = true,
                }
                self.commands.push(command);
                self.typed = rest;
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A reply ending in this gets no prompt after it.
    pub const UNFINISHED: &str = "<unfinished>";

    pub fn status_reply(oldest: u32, newest: u32) -> String {
        status_in_session(oldest, newest, 7, 3)
    }

    pub fn status_in_session(oldest: u32, newest: u32, session: u64, run: u64) -> String {
        format!(
            "@START\r\n@STORAGE_INSTANCE 42\r\n@STORAGE_RUN {run}\r\n\
             @STORAGE_SESSION {session}\r\n@OLDEST {oldest}\r\n@NEWEST {newest}\r\n\
             @FREE_PAGES 1\r\n@TOTAL_PAGES 95232\r\n@END\r\n"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{fake::*, *};
    use crate::page::{FlashPage, fixture};

    const NEWEST: u32 = 95_240;

    fn quiet() -> Quiet {
        let status = Status::parse(&status_reply(95_230, NEWEST)).unwrap();
        Quiet { status }
    }

    #[test]
    fn when_the_first_copy_of_a_page_is_garbled_reading_it_returns_the_intact_second_copy() {
        // Arrange
        let sector = fixture::sector(95_233, &FlashPage::default());
        let clean = fixture::dump(&sector);
        let garbled = clean.replacen("\r\n", "\r\n[00:00:01.000,000] <inf> x: y\r\n", 1);
        let mut device = device([status_reply(95_230, NEWEST)], [read(garbled), read(clean)]);

        // Act
        let read = device.read_page(&mut quiet(), 95_233).unwrap();

        // Assert
        assert!(matches!(read, PageRead::Intact(read) if read == sector));
        assert_eq!(
            device.commands(),
            ["storage status", "ftl read_sector 769"].repeat(2)
        );
    }

    #[test]
    fn when_every_copy_of_a_page_is_garbled_reading_it_returns_no_page() {
        // Arrange
        let garbled = fixture::dump(&fixture::sector(95_233, &FlashPage::default())) + "log\r\n";
        let mut device = device(
            [status_reply(95_230, NEWEST)],
            [(); ATTEMPTS].map(|_| read(garbled.clone())),
        );

        // Act
        let read = device.read_page(&mut quiet(), 95_233).unwrap();

        // Assert
        assert!(matches!(read, PageRead::Damaged(error) if error.code == Code::PageGarbled));
    }

    #[test]
    fn when_the_device_keeps_logging_without_a_reply_running_a_command_gives_up() {
        // Arrange
        struct Chatter;
        impl Read for Chatter {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                (&b"[00:00:01.000,000] <inf> x: y\r\n"[..]).read(buffer)
            }
        }
        impl Write for Chatter {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl Port for Chatter {}
        let mut device = Device {
            port: Chatter,
            silence: SILENCE,
            output_limit: Duration::from_millis(5),
            settled: SETTLED,
        };

        // Act
        let reply = device.run(Command::ReadSector(768)).unwrap();

        // Assert
        assert_eq!(reply, None);
    }

    #[test]
    fn when_a_page_read_never_ends_reading_the_page_fails_without_a_second_read() {
        // Arrange
        let mut device = device([status_reply(95_230, NEWEST)], [read(UNFINISHED)]);

        // Act
        let error = device.read_page(&mut quiet(), 95_233).unwrap_err();

        // Assert
        assert_eq!(error.code, Code::DeviceSilent);
        assert_eq!(device.commands(), ["storage status", "ftl read_sector 769"]);
    }

    #[test]
    fn when_output_holds_audio_and_identifiers_describing_it_names_only_log_sources() {
        // Arrange
        let output = "9a bc de |....|\r\n\x1b[0m<inf> bt_id: Identity: AA:BB:CC:DD:EE:FF\x1b[0m\r\n\
                      @DEVICE_ID 123\r\n";

        // Act
        let description = describe(output);

        // Assert
        assert_eq!(description, "received 3 lines, 1 of them logs: bt_id");
    }

    #[test]
    fn when_a_page_holds_log_text_describing_its_dump_counts_only_lines_the_device_logged() {
        // Arrange
        let mut sector = fixture::sector(10, &FlashPage::default());
        sector[256..264].copy_from_slice(b"<inf> x:");
        let output = fixture::dump(&sector).replacen(
            ". ........|\r\n",
            ".[00:00:01.000,000] <inf> live: x\r\n ........|\r\n",
            1,
        );

        // Act
        let description = describe(&output);

        // Assert
        assert_eq!(description, "received 257 lines, 1 of them logs: live");
    }

    #[test]
    fn when_the_first_status_is_garbled_reading_it_yields_the_page_range_of_the_second() {
        // Arrange
        let mut device = device(
            [
                status_reply(10, 20).replace("42\r\n", "4\r\n<inf> x: y\r\n2\r\n"),
                status_reply(10, 20),
            ],
            [],
        );

        // Act
        let status = device.status().unwrap();

        // Assert
        assert_eq!(status.storage, "42");
        assert_eq!(status.pages(), Some(10..=20));
    }

    #[test]
    fn when_less_than_a_tenth_of_the_pages_is_free_the_room_left_warns_that_the_pendant_is_nearly_full()
     {
        for (free, nearly_full) in [(9_522, true), (9_523, false)] {
            // Arrange
            let reply = status_reply(10, 20).replace("FREE_PAGES 1", &format!("FREE_PAGES {free}"));
            let mut device = device([reply], []);

            // Act
            let room = device.status().unwrap().room();

            // Assert
            assert_eq!(room.nearly_full, nearly_full);
            assert_eq!(room.to_string().contains("warning"), nearly_full);
        }
    }

    #[test]
    fn when_the_device_never_stored_a_page_or_all_were_deleted_its_status_lists_no_pages() {
        for (oldest, newest) in [(0, u32::MAX), (21, 20)] {
            // Arrange
            let mut device = device([status_reply(oldest, newest)], []);

            // Act
            let status = device.status().unwrap();

            // Assert
            assert_eq!(status.pages(), None);
        }
    }
}
