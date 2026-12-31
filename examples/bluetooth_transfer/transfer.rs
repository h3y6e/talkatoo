use std::{path::Path, time::Duration};

use prost::Message;
use tokio::{
    sync::mpsc::UnboundedReceiver,
    time::{Instant, timeout, timeout_at},
};

use crate::{
    command::Command,
    error::{Code, Error, Result},
    framing::Reassembler,
    log::LogEvent,
    message::{Reply, StorageState},
    pages::Pages,
    verdict::{Evidence, Start},
};

/// The only version whose transfer was analyzed.
const FIRMWARE: &str = "1.1.20";
const REPLY_LIMIT: Duration = Duration::from_secs(15);
const STALLED: Duration = Duration::from_secs(10);
/// A recording that starts longer than this after the latest page did not meet a transfer.
const OVERLAP: Duration = Duration::from_secs(2);
const STOP_ATTEMPTS: usize = 3;
const STOP_LIMIT: Duration = Duration::from_secs(5);
/// Even at a third of the slowest expected rate, every stored page arrives once more.
const FINAL_BASE: Duration = Duration::from_secs(60);
const FINAL_PER_PAGE: Duration = Duration::from_millis(200);

#[derive(Debug)]
pub enum Event {
    Bluetooth(Vec<u8>),
    Disconnected,
    Log(LogEvent),
    LogLost,
    Interrupted,
}

pub trait Link {
    async fn write(&mut self, value: &[u8]) -> Result<()>;
}

pub struct Plan {
    pub recordings: usize,
    pub limit: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Answered,
    /// The Pendant took the command and sent no more pages, but did not answer.
    Silent,
    Failed(String),
}

pub struct Report {
    pub evidence: Evidence,
    pub pages: Pages,
    pub missing: usize,
    pub missing_in_test: usize,
    pub lost_messages: usize,
    pub passes: usize,
    pub duration: Duration,
    pub stop: Stop,
    /// What ended the test early.
    pub error: Option<Error>,
}

impl Report {
    /// Why the test did not pass; empty when it passed.
    pub fn failures(&self) -> Vec<String> {
        let mut failures = self.evidence.failures();
        if let Some(error) = &self.error {
            failures.push(format!("the test did not finish: {}", error.message));
        }
        if let Stop::Failed(cause) = &self.stop {
            failures.push(format!("the transfer could not be stopped: {cause}"));
        }
        failures
    }
}

pub struct Held {
    pub firmware: String,
    pub storage: String,
    pub state: StorageState,
}

pub struct Client<L> {
    link: L,
    events: UnboundedReceiver<Event>,
    number: u32,
    reassembler: Reassembler,
}

/// How far the transfer is, apart from what it proves.
struct Progress {
    oldest: u32,
    newest: u32,
    newest_before: u32,
    /// The newest page known when the current pass began.
    pass_target: u32,
    /// False from asking for the next pass until page numbers fall back.
    in_pass: bool,
    passes: usize,
    last_number: Option<u32>,
    last_page: Instant,
    asked: Instant,
    ending: Option<Ending>,
}

struct Ending {
    deadline: Instant,
    /// The newest page when the test ended, once the Pendant told.
    target: Option<u32>,
}

impl<L: Link> Client<L> {
    pub fn new(link: L, events: UnboundedReceiver<Event>) -> Self {
        Self {
            link,
            events,
            number: 0,
            reassembler: Reassembler::default(),
        }
    }

    async fn send(&mut self, command: Command) -> Result<u32> {
        self.number += 1;
        self.link.write(&command.encode(self.number)).await?;
        Ok(self.number)
    }

    fn decode(&mut self, notification: &[u8]) -> Option<Reply> {
        let message = self.reassembler.push(notification)?;
        let reply = Reply::decode(message.as_slice());
        if reply.is_err() {
            self.reassembler.lost += 1;
        }
        reply.ok()
    }

    async fn ask<T>(&mut self, command: Command, pick: impl Fn(Reply) -> Option<T>) -> Result<T> {
        self.send(command).await?;
        let deadline = Instant::now() + REPLY_LIMIT;
        loop {
            let event = timeout_at(deadline, self.events.recv())
                .await
                .map_err(|_| {
                    Error::new(
                        Code::DeviceSilent,
                        format!("the Pendant did not answer {command:?}"),
                    )
                })?;
            match event {
                Some(Event::Bluetooth(value)) => {
                    if let Some(answer) = self.decode(&value).and_then(&pick) {
                        return Ok(answer);
                    }
                }
                Some(Event::Interrupted) => return Err(interrupted()),
                Some(Event::Disconnected) | None => return Err(disconnected()),
                Some(Event::LogLost) => return Err(log_lost()),
                Some(Event::Log(_)) => {}
            }
        }
    }

    /// Asks what the Pendant holds. The first write also makes macOS pair with it.
    pub async fn held(&mut self) -> Result<Held> {
        let info = self.ask(Command::DeviceInfo, |reply| reply.info).await?;
        let is_analyzed = info.firmware.split(' ').next() == Some(FIRMWARE);
        if !is_analyzed || info.storage == 0 {
            return Err(Error::new(
                Code::UnexpectedReply,
                format!("the Pendant is not one with firmware {FIRMWARE} and a storage number"),
            ));
        }
        let state = self
            .ask(Command::DeviceStatus, |reply| reply.status?.storage)
            .await?;
        Ok(Held {
            firmware: info.firmware,
            storage: info.storage.to_string(),
            state,
        })
    }

    /// Keeps stored pages coming until enough recordings started, then until every page of the
    /// test arrived. Once the transfer may have started, it is always stopped again.
    pub async fn run(mut self, plan: &Plan, data_dir: &Path, say: fn(&str)) -> Result<Report> {
        let held = self.held().await?;
        let Ok(newest) = u32::try_from(held.state.newest) else {
            return Err(Error::new(
                Code::UnexpectedReply,
                "the Pendant holds no page to transfer",
            ));
        };
        let started = Instant::now();
        let mut pages = Pages::new(data_dir, &held.storage, newest, held.state.session);
        let mut evidence = Evidence {
            required: plan.recordings,
            ..Evidence::default()
        };
        let mut progress = Progress {
            oldest: held.state.oldest,
            newest,
            newest_before: newest,
            pass_target: newest,
            in_pass: true,
            passes: 1,
            last_number: None,
            last_page: started,
            asked: started,
            ending: None,
        };
        let session_before = held.state.session;
        let error = self
            .transfer(
                plan.limit,
                session_before,
                &mut pages,
                &mut evidence,
                &mut progress,
                say,
            )
            .await
            .err();
        let duration = started.elapsed();
        let stop = self.stop().await;
        let last = progress
            .ending
            .and_then(|ending| ending.target)
            .unwrap_or(progress.newest);
        evidence.audio.clone_from(&pages.audio);
        evidence.errors_in_pages = pages.microphone_errors;
        Ok(Report {
            missing: pages.missing(progress.oldest, last),
            missing_in_test: pages.missing(progress.newest_before + 1, last),
            lost_messages: self.reassembler.lost,
            passes: progress.passes,
            evidence,
            pages,
            duration,
            stop,
            error,
        })
    }

    async fn transfer(
        &mut self,
        limit: Duration,
        session_before: u32,
        pages: &mut Pages,
        evidence: &mut Evidence,
        progress: &mut Progress,
        say: fn(&str),
    ) -> Result<()> {
        let end = Instant::now() + limit;
        self.send(Command::StartTransfer).await?;
        say("pages are being sent; speak for 5 seconds");
        loop {
            if evidence.must_stop() {
                return Ok(());
            }
            match &progress.ending {
                None if evidence.has_enough_starts() || Instant::now() >= end => {
                    say("stay quiet: receiving the last pages");
                    let held = progress.newest.saturating_sub(progress.oldest) + 1;
                    progress.ending = Some(Ending {
                        deadline: Instant::now() + FINAL_BASE + FINAL_PER_PAGE * held,
                        target: None,
                    });
                    self.send(Command::DeviceStatus).await?;
                }
                None => {}
                Some(ending) => {
                    let is_complete = ending
                        .target
                        .is_some_and(|last| pages.missing(progress.newest_before + 1, last) == 0);
                    if is_complete || Instant::now() >= ending.deadline {
                        return Ok(());
                    }
                }
            }
            let quiet_since = progress.last_page.max(progress.asked);
            let wake = progress
                .ending
                .as_ref()
                .map_or(end, |ending| ending.deadline)
                .min(quiet_since + STALLED);
            match timeout_at(wake, self.events.recv()).await {
                Err(_) if quiet_since.elapsed() >= STALLED => self.next_pass(progress).await?,
                Err(_) => {}
                Ok(Some(Event::Bluetooth(value))) => {
                    let Some(reply) = self.decode(&value) else {
                        continue;
                    };
                    if let Some(state) = reply.status.and_then(|status| status.storage)
                        && let Ok(newest) = u32::try_from(state.newest)
                    {
                        progress.newest = newest;
                        if let Some(ending) = &mut progress.ending {
                            progress.pass_target = *ending.target.get_or_insert(newest);
                        }
                    }
                    if let Some(page) = reply.page.filter(|page| page.is_stored()) {
                        pages.receive(&page)?;
                        evidence.errors_in_pages = pages.microphone_errors;
                        if progress.arrived(page.number.cast_unsigned()) {
                            self.next_pass(progress).await?;
                        }
                    }
                }
                Ok(Some(Event::Log(event))) => {
                    note(
                        event,
                        session_before,
                        progress.last_page.elapsed() <= OVERLAP
                            && progress.last_number.is_some()
                            && progress.ending.is_none(),
                        evidence,
                        say,
                    );
                }
                Ok(Some(Event::LogLost)) => evidence.log_lost = true,
                Ok(Some(Event::Interrupted)) => return Err(interrupted()),
                Ok(Some(Event::Disconnected) | None) => return Err(disconnected()),
            }
        }
    }

    /// Makes the Pendant begin at the oldest page again, and asks how far it is by now.
    async fn next_pass(&mut self, progress: &mut Progress) -> Result<()> {
        progress.pass_target = progress.newest;
        progress.in_pass = false;
        progress.asked = Instant::now();
        self.send(Command::DeviceStatus).await?;
        self.send(Command::StartTransfer).await?;
        Ok(())
    }

    /// Ignores everything but the answer, also further interrupts, so that nothing keeps the
    /// Pendant sending.
    async fn stop(&mut self) -> Stop {
        let mut problem = String::new();
        for _ in 0..STOP_ATTEMPTS {
            match timeout(STOP_LIMIT, self.send(Command::StopTransfer)).await {
                Err(_) => problem = "the command could not be sent in time".to_owned(),
                Ok(Err(cause)) => problem = cause.message,
                Ok(Ok(number)) => match self.stop_answer(number).await {
                    Ok(stopped) => return stopped,
                    Err(cause) => problem = cause,
                },
            }
        }
        Stop::Failed(problem)
    }

    async fn stop_answer(&mut self, number: u32) -> std::result::Result<Stop, String> {
        let deadline = Instant::now() + STOP_LIMIT;
        let half = Instant::now() + STOP_LIMIT / 2;
        let mut still_sending = false;
        loop {
            match timeout_at(deadline, self.events.recv()).await {
                Err(_) if still_sending => return Err("pages kept arriving".to_owned()),
                Err(_) => return Ok(Stop::Silent),
                Ok(Some(Event::Disconnected) | None) => return Err(disconnected().message),
                Ok(Some(Event::Bluetooth(value))) => {
                    let Some(reply) = self.decode(&value) else {
                        continue;
                    };
                    still_sending |= Instant::now() >= half
                        && reply.page.as_ref().is_some_and(|page| page.is_stored());
                    if let Some(answer) = reply.answer
                        && answer.request == i64::from(number)
                    {
                        return match answer.error {
                            Some(error) if error.category != 0 => {
                                Err("the Pendant refused the command".to_owned())
                            }
                            _ => Ok(Stop::Answered),
                        };
                    }
                }
                Ok(Some(_)) => {}
            }
        }
    }
}

impl Progress {
    /// Notes a page and returns whether it was the last one of the current pass.
    fn arrived(&mut self, number: u32) -> bool {
        self.last_page = Instant::now();
        if !self.in_pass && self.last_number.is_some_and(|last| number < last) {
            self.in_pass = true;
            self.passes += 1;
        }
        self.last_number = Some(number);
        self.in_pass && number >= self.pass_target
    }
}

fn note(
    event: LogEvent,
    session_before: u32,
    overlaps: bool,
    evidence: &mut Evidence,
    say: fn(&str),
) {
    match event {
        LogEvent::RecordingStarted { session } if session > session_before => {
            evidence.is_recording = true;
            if evidence.starts.iter().all(|start| start.session != session) {
                evidence.starts.push(Start { session, overlaps });
            }
            say(&format!(
                "recording {} of {} started; go on for 5 seconds, then stay quiet",
                evidence.overlapping(),
                evidence.required
            ));
        }
        LogEvent::RecordingStarted { .. } => {}
        LogEvent::RecordingEnded => {
            evidence.is_recording = false;
            if evidence.overlapping() < evidence.required {
                say("the recording ended; speak for 5 seconds");
            }
        }
        LogEvent::MicrophoneError => evidence.microphone_errors += 1,
        LogEvent::Restarted => evidence.restarted = true,
    }
}

fn interrupted() -> Error {
    Error::new(Code::Interrupted, "interrupted")
}

fn disconnected() -> Error {
    Error::new(
        Code::DeviceUnavailable,
        "the Bluetooth connection to the Pendant ended",
    )
}

fn log_lost() -> Error {
    Error::new(Code::DeviceUnavailable, "the USB log ended")
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, collections::VecDeque, fs, rc::Rc};

    use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

    use super::*;
    use crate::{
        framing::fixture::split,
        message::{Answer, DeviceInfo, DeviceStatus, StoredPage},
        pages::fixture::stored,
    };

    const OLDEST: u32 = 5;
    const SESSION: u32 = 100;

    /// Something that happens after all pages of a pass were sent.
    #[derive(Clone)]
    enum Happening {
        /// A recording of three pages, together with its log lines.
        Recording,
        Event(fn() -> Event),
    }

    struct FakePendant {
        events: UnboundedSender<Event>,
        commands: Rc<RefCell<Vec<Command>>>,
        firmware: &'static str,
        pages: Vec<StoredPage>,
        session: u32,
        passes: VecDeque<Vec<Happening>>,
        /// A page whose last fragment gets lost once.
        loses: Option<u32>,
        is_connected: bool,
        answers_stop: bool,
    }

    impl FakePendant {
        fn reply(&self, message: u32, reply: &Reply, lose_last: bool) {
            let mut fragments = split(message, &reply.encode_to_vec(), 3);
            fragments.truncate(if lose_last { 2 } else { 3 });
            for fragment in fragments {
                self.events.send(Event::Bluetooth(fragment)).unwrap();
            }
        }

        fn newest(&self) -> u32 {
            OLDEST + self.pages.len() as u32 - 1
        }

        fn send_pages(&mut self) {
            for page in &self.pages {
                let number = page.number.cast_unsigned();
                let reply = Reply {
                    page: Some(page.clone()),
                    ..Reply::default()
                };
                let lose = self.loses.take_if(|lost| *lost == number).is_some();
                self.reply(number % 4, &reply, lose);
            }
            for happening in self.passes.pop_front().unwrap_or_default() {
                match happening {
                    Happening::Event(event) => self.events.send(event()).unwrap(),
                    Happening::Recording => {
                        self.session += 1;
                        let session = self.session;
                        for _ in 0..3 {
                            self.pages.push(stored(self.newest() + 1, session, 70));
                        }
                        self.session += 1;
                        for event in [
                            LogEvent::RecordingStarted { session },
                            LogEvent::RecordingEnded,
                        ] {
                            self.events.send(Event::Log(event)).unwrap();
                        }
                    }
                }
            }
        }
    }

    impl Link for FakePendant {
        async fn write(&mut self, value: &[u8]) -> Result<()> {
            let number = self.commands.borrow().len() as u32 + 1;
            let command = [
                Command::DeviceInfo,
                Command::DeviceStatus,
                Command::StartTransfer,
                Command::StopTransfer,
            ]
            .into_iter()
            .find(|command| command.encode(number) == value)
            .expect("only known commands are sent");
            self.commands.borrow_mut().push(command);
            if !self.is_connected {
                return Err(disconnected());
            }
            match command {
                Command::DeviceInfo => {
                    let info = DeviceInfo {
                        firmware: self.firmware.to_owned(),
                        storage: 42,
                    };
                    let reply = Reply {
                        info: Some(info),
                        ..Reply::default()
                    };
                    self.reply(9, &reply, false);
                }
                Command::DeviceStatus => {
                    let storage = StorageState {
                        oldest: OLDEST,
                        newest: self.newest().cast_signed(),
                        session: self.session,
                    };
                    let reply = Reply {
                        status: Some(DeviceStatus {
                            storage: Some(storage),
                        }),
                        ..Reply::default()
                    };
                    self.reply(9, &reply, false);
                }
                Command::StartTransfer => {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    self.send_pages();
                }
                Command::StopTransfer if self.answers_stop => {
                    let reply = Reply {
                        answer: Some(Answer {
                            request: i64::from(number),
                            error: None,
                        }),
                        ..Reply::default()
                    };
                    self.reply(9, &reply, false);
                }
                Command::StopTransfer => {}
            }
            Ok(())
        }
    }

    struct Test {
        client: Client<FakePendant>,
        commands: Rc<RefCell<Vec<Command>>>,
        dir: tempfile::TempDir,
    }

    fn arrange(passes: Vec<Vec<Happening>>) -> Test {
        let (sender, events) = unbounded_channel();
        let commands = Rc::<RefCell<Vec<Command>>>::default();
        let link = FakePendant {
            events: sender,
            commands: Rc::clone(&commands),
            firmware: "1.1.20 build",
            pages: (OLDEST..OLDEST + 10)
                .map(|n| stored(n, SESSION, 0))
                .collect(),
            session: SESSION,
            passes: passes.into(),
            loses: None,
            is_connected: true,
            answers_stop: true,
        };
        Test {
            client: Client::new(link, events),
            commands,
            dir: tempfile::tempdir().unwrap(),
        }
    }

    impl Test {
        async fn run(self, recordings: usize) -> (Result<Report>, Vec<Command>, tempfile::TempDir) {
            let plan = Plan {
                recordings,
                limit: Duration::from_secs(900),
            };
            let report = self.client.run(&plan, self.dir.path(), |_| {}).await;
            (report, self.commands.take(), self.dir)
        }
    }

    fn stops(commands: &[Command]) -> usize {
        commands
            .iter()
            .filter(|command| **command == Command::StopTransfer)
            .count()
    }

    #[tokio::test(start_paused = true)]
    async fn when_20_recordings_start_during_repeated_transfers_the_test_passes_and_stops_once() {
        // Arrange
        let test = arrange(vec![vec![Happening::Recording]; 20]);

        // Act
        let (report, commands, dir) = test.run(20).await;

        // Assert
        let report = report.unwrap();
        assert_eq!(report.failures(), Vec::<String>::new());
        assert_eq!((report.missing, report.pages.saved()), (0, 70));
        assert!(report.passes >= 20, "{} passes", report.passes);
        assert!(
            report.duration < Duration::from_secs(60),
            "waited between passes"
        );
        assert_eq!(report.stop, Stop::Answered);
        assert_eq!(commands.last(), Some(&Command::StopTransfer));
        assert_eq!(stops(&commands), 1);
        assert_eq!(
            fs::read_dir(dir.path().join("v2/42/1/pages"))
                .unwrap()
                .count(),
            70
        );
    }

    #[tokio::test(start_paused = true)]
    async fn when_a_page_loses_a_fragment_the_next_pass_brings_it() {
        // Arrange
        let mut test = arrange(vec![vec![Happening::Recording]]);
        test.client.link.loses = Some(OLDEST + 10);

        // Act
        let (report, _, _dir) = test.run(1).await;

        // Assert
        let report = report.unwrap();
        assert_eq!(report.failures(), Vec::<String>::new());
        assert_eq!((report.missing, report.lost_messages), (0, 1));
    }

    #[tokio::test(start_paused = true)]
    async fn when_the_last_page_of_a_pass_is_lost_the_next_pass_starts_after_10_seconds() {
        // Arrange
        let mut test = arrange(vec![vec![], vec![Happening::Recording]]);
        test.client.link.loses = Some(OLDEST + 9);

        // Act
        let (report, _, _dir) = test.run(1).await;

        // Assert
        let report = report.unwrap();
        assert_eq!(report.failures(), Vec::<String>::new());
        assert_eq!(report.missing, 0);
        assert!(report.duration >= STALLED);
    }

    #[tokio::test(start_paused = true)]
    async fn when_the_microphone_fails_the_transfer_stops_at_once_and_the_test_fails() {
        // Arrange
        let failure = Happening::Event(|| Event::Log(LogEvent::MicrophoneError));
        let test = arrange(vec![vec![Happening::Recording, failure]]);

        // Act
        let (report, commands, _dir) = test.run(20).await;

        // Assert
        let failures = report.unwrap().failures();
        assert!(failures[0].contains("microphone errors"), "{failures:?}");
        assert_eq!(commands.last(), Some(&Command::StopTransfer));
    }

    #[tokio::test(start_paused = true)]
    async fn when_interrupted_the_transfer_is_stopped_even_if_interrupted_again() {
        // Arrange
        let interrupt = Happening::Event(|| Event::Interrupted);
        let test = arrange(vec![vec![interrupt.clone(), interrupt]]);

        // Act
        let (report, commands, _dir) = test.run(20).await;

        // Assert
        let report = report.unwrap();
        assert_eq!(report.stop, Stop::Answered);
        assert_eq!(report.error.unwrap().code, Code::Interrupted);
        assert_eq!(commands.last(), Some(&Command::StopTransfer));
    }

    #[tokio::test(start_paused = true)]
    async fn when_a_page_cannot_be_saved_the_transfer_is_stopped() {
        // Arrange
        let test = arrange(Vec::new());
        fs::write(test.dir.path().join("v2"), b"not a directory").unwrap();

        // Act
        let (report, commands, _dir) = test.run(20).await;

        // Assert
        let report = report.unwrap();
        assert_eq!(report.error.unwrap().code, Code::Unexpected);
        assert_eq!(report.stop, Stop::Answered);
        assert_eq!(commands.last(), Some(&Command::StopTransfer));
    }

    #[tokio::test(start_paused = true)]
    async fn when_the_stop_is_not_answered_but_nothing_more_arrives_it_counts_as_silent() {
        // Arrange
        let mut test = arrange(vec![vec![Happening::Event(|| Event::Interrupted)]]);
        test.client.link.answers_stop = false;

        // Act
        let (report, _, _dir) = test.run(20).await;

        // Assert
        assert_eq!(report.unwrap().stop, Stop::Silent);
    }

    #[tokio::test(start_paused = true)]
    async fn when_the_connection_is_lost_the_report_says_that_the_transfer_could_not_be_stopped() {
        // Arrange
        let mut test = arrange(Vec::new());
        let events = test.client.link.events.clone();

        // Act
        let held = test.client.held().await.unwrap();
        test.client.link.is_connected = false;
        let stop = test.client.stop().await;
        drop(events);

        // Assert
        assert_eq!(held.state.newest, 14);
        assert!(matches!(stop, Stop::Failed(_)), "{stop:?}");
        assert_eq!(stops(&test.commands.borrow()), STOP_ATTEMPTS);
    }

    #[tokio::test(start_paused = true)]
    async fn when_the_firmware_is_another_version_no_transfer_is_started() {
        // Arrange
        let mut test = arrange(Vec::new());
        test.client.link.firmware = "1.1.11 build";

        // Act
        let (report, commands, _dir) = test.run(20).await;

        // Assert
        assert_eq!(report.err().unwrap().code, Code::UnexpectedReply);
        assert_eq!(commands, [Command::DeviceInfo]);
    }

    #[tokio::test(start_paused = true)]
    async fn when_too_few_recordings_start_the_test_ends_at_its_limit_and_fails() {
        // Arrange
        let test = arrange(vec![vec![Happening::Recording]; 3]);
        let started = Instant::now();

        // Act
        let (report, commands, _dir) = test.run(20).await;

        // Assert
        let failures = report.unwrap().failures();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("only 3 of 20"), "{failures:?}");
        assert!(started.elapsed() < Duration::from_secs(1000));
        assert_eq!(commands.last(), Some(&Command::StopTransfer));
    }

    #[tokio::test(start_paused = true)]
    async fn when_a_recording_starts_while_no_page_arrives_it_does_not_count() {
        // Arrange
        let mut evidence = Evidence {
            required: 1,
            ..Evidence::default()
        };
        let start = |session| LogEvent::RecordingStarted { session };

        // Act
        note(start(SESSION), SESSION, true, &mut evidence, |_| {});
        note(start(SESSION + 1), SESSION, false, &mut evidence, |_| {});

        // Assert
        assert_eq!((evidence.starts.len(), evidence.overlapping()), (1, 0));
    }
}
