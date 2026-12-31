use std::{collections::BTreeSet, path::PathBuf, time::Duration};

use serde::Serialize;
use usage_rs::Args;

use crate::{
    args::Common,
    device::{self, Device, PageRead, Port, QUIET, Quiet, Room, pages_to_read},
    dirs,
    error::{Code, Error, Result},
    output::{Output, counted},
    page,
    position::{Pending, Position, pending},
    recording::{Recording, Recordings},
    signal,
    store::{Series, Store, write_whole},
};

/// Import new recordings from the Pendant as .ogg files
///
/// The first sync imports everything the Pendant holds, and later ones only what is new. An
/// interrupted sync continues where it stopped. Reading takes longer than the recordings
/// themselves. Nothing is deleted from the Pendant.
///
/// Reading while the Pendant records makes it reboot and lose audio, and it records speech even
/// while connected over USB. Sync therefore reads only after 60 seconds without a sign of
/// recording. When a recording begins, it waits and then continues on its own. A single new page
/// can also come from an idle Pendant, so sync pauses for 10 seconds to tell. This check cannot
/// catch a recording that begins while a page is being read, one that has paused for longer than
/// 60 seconds, or one on a full Pendant.
///
/// The audio is stored as it was recorded, not encoded again. A pause of more than 5 seconds
/// starts a new file.
#[derive(Args)]
#[usage(
    effect = "write",
    example("talkatoo sync", header = "Import new recordings"),
    example("talkatoo sync --dry-run", header = "Show how much would be imported")
)]
pub struct Sync {
    /// Show how much would be imported without reading or writing it
    #[usage(long, env = "TALKATOO_DRY_RUN")]
    pub dry_run: bool,
    #[usage(flatten)]
    pub common: Common,
}

#[derive(Serialize)]
struct RecordingRecord {
    r#type: &'static str,
    path: PathBuf,
    started_at: String,
    duration_ms: u64,
    first_page: u32,
    last_page: u32,
}

#[derive(Serialize)]
struct SkippedRecord<'a> {
    r#type: &'static str,
    page: u32,
    code: Code,
    message: &'a str,
}

#[derive(Serialize)]
struct RenumberedRecord {
    r#type: &'static str,
    first_page: u32,
}

#[derive(Debug, Serialize)]
struct Summary {
    dry_run: bool,
    #[serde(flatten)]
    pending: Pending,
    copied_pages: usize,
    skipped_pages: usize,
    recordings: usize,
    #[serde(flatten)]
    room: Room,
}

struct Dirs {
    data: PathBuf,
    state: PathBuf,
}

impl Sync {
    pub fn run(self, output: &Output) -> Result<()> {
        let dirs = Dirs {
            data: self.common.data_dir()?,
            state: dirs::state()?,
        };
        let mut device = Device::connect()?;
        let summary = if self.dry_run {
            plan(&device.status()?, &dirs)?
        } else {
            sync(&mut device, &dirs, output)?
        };
        output.success(&summary)?;
        if output.json {
            return Ok(());
        }
        output.line(&if self.dry_run {
            format!(
                "would copy {}",
                pages_to_read(
                    summary.pending.pending_pages,
                    summary.pending.pending_pages_exact
                )
            )
        } else {
            format!(
                "copied {}, wrote {}, skipped {}",
                counted(summary.copied_pages, "page"),
                counted(summary.recordings, "recording"),
                counted(summary.skipped_pages, "page")
            )
        })?;
        output.line(&summary.room.to_string())
    }
}

fn plan(status: &device::Status, dirs: &Dirs) -> Result<Summary> {
    let store = Store::new(&dirs.data, &dirs.state, &status.storage);
    let position = store.load_position()?;
    Ok(Summary {
        dry_run: true,
        pending: Pending::count(position.as_ref(), status.run, status.pages()),
        copied_pages: 0,
        skipped_pages: 0,
        recordings: 0,
        room: status.room(),
    })
}

fn sync<P: Port>(device: &mut Device<P>, dirs: &Dirs, output: &Output) -> Result<Summary> {
    let mut report = Report::new(output);
    let mut status = device.status()?;
    let mut check = TailCheck::default();
    for store in Store::all(&dirs.data, &dirs.state)? {
        if let Some(position) = store.load_position()? {
            Import::new(store, position).convert(&mut report)?;
        }
    }
    loop {
        if !Import::open(dirs, &status)?.is_behind(&status) {
            break;
        }
        output.announce(&format!(
            "waiting until the Pendant has not recorded for {} seconds",
            QUIET.as_secs()
        ));
        let mut quiet = device.wait_until_quiet(&|quiet| report.waiting(quiet))?;
        let mut import = Import::open(dirs, quiet.status())?;
        let copied = import.copy(device, &mut quiet, &mut check, &mut report);
        let converted = import.convert(&mut report);
        status = quiet.status().clone();
        if copied? == Copied::Everything {
            converted?;
            break;
        }
        converted?;
    }
    output.end_progress();
    Ok(Summary {
        dry_run: false,
        pending: Pending {
            pending_pages: 0,
            pending_pages_exact: true,
        },
        copied_pages: report.copied,
        skipped_pages: report.skipped.len(),
        recordings: report.recordings.len(),
        room: status.room(),
    })
}

struct Report<'a> {
    output: &'a Output,
    copied: usize,
    skipped: BTreeSet<u32>,
    recordings: BTreeSet<PathBuf>,
}

impl<'a> Report<'a> {
    fn new(output: &'a Output) -> Self {
        Self {
            output,
            copied: 0,
            skipped: BTreeSet::new(),
            recordings: BTreeSet::new(),
        }
    }

    fn waiting(&self, quiet: Duration) {
        self.output.progress(&format!(
            "waiting for a quiet Pendant: {} of {} seconds",
            quiet.as_secs(),
            QUIET.as_secs()
        ));
    }

    fn reading(&self, left: usize) {
        self.output
            .progress(&format!("left: {}", pages_to_read(left, true)));
    }

    fn skipped(&mut self, page: u32, error: &Error) -> Result<()> {
        self.output.end_progress();
        self.skipped.insert(page);
        let record = SkippedRecord {
            r#type: "skipped_page",
            page,
            code: error.code,
            message: &error.message,
        };
        self.output
            .entry(&record, &format!("skipped: {}", error.message))
    }

    fn renumbered(&self, first_page: u32) -> Result<()> {
        self.output.end_progress();
        let record = RenumberedRecord {
            r#type: "renumbered",
            first_page,
        };
        let line = format!(
            "the Pendant used page numbers from {first_page} again; earlier recordings are kept"
        );
        self.output.entry(&record, &line)
    }

    fn recording(&mut self, recording: &Recording, path: PathBuf) -> Result<()> {
        self.output.end_progress();
        let started_at = recording.started_at()?;
        let duration_ms = recording.duration_ms();
        let line = format!(
            "{}  {:>8.2}s  {}",
            started_at.strftime("%Y-%m-%dT%H:%M:%SZ"),
            duration_ms as f64 / 1000.0,
            path.display()
        );
        self.recordings.insert(path.clone());
        let record = RecordingRecord {
            r#type: "recording",
            path,
            started_at: format!("{started_at:.3}"),
            duration_ms,
            first_page: recording.first_page,
            last_page: recording.last_page,
        };
        self.output.entry(&record, &line)
    }
}

/// How far back the imported pages were compared with the device in one of its runs, kept while
/// waiting because a comparison can take longer than the device stays quiet.
#[derive(Default)]
struct TailCheck {
    run: u64,
    before: Option<u32>,
    is_replaced: bool,
    is_unread: bool,
}

#[derive(PartialEq, Eq)]
enum Copied {
    Everything,
    Part,
}

enum Tail {
    Unchanged,
    /// The device wrote other pages under the numbers from this one on.
    Replaced(u32),
    NotQuiet,
}

struct Import {
    store: Store,
    series: Series,
    position: Position,
}

impl Import {
    fn open(dirs: &Dirs, status: &device::Status) -> Result<Self> {
        let store = Store::new(&dirs.data, &dirs.state, &status.storage);
        let position = match store.load_position()? {
            Some(position) => position,
            None => {
                let first = status.pages().map_or(0, |held| *held.start());
                Position::new(store.unused_series()?, status.run, first)
            }
        };
        Ok(Self::new(store, position))
    }

    fn new(store: Store, position: Position) -> Self {
        Self {
            series: store.series(position.series),
            store,
            position,
        }
    }

    fn is_behind(&self, status: &device::Status) -> bool {
        let restarted = self.position.run != status.run && status.pages().is_some();
        restarted || !pending(self.position.next, status.pages()).is_empty()
    }

    fn copy<P: Port>(
        &mut self,
        device: &mut Device<P>,
        quiet: &mut Quiet,
        check: &mut TailCheck,
        report: &mut Report,
    ) -> Result<Copied> {
        if self.position.run != quiet.status().run {
            match self.check_tail(device, quiet, check)? {
                Tail::NotQuiet => return Ok(Copied::Part),
                Tail::Unchanged => {
                    self.position.run = quiet.status().run;
                    self.position.reopen_skipped_tail();
                }
                Tail::Replaced(first) => {
                    let series = self.store.unused_series()?;
                    self.position = Position::new(series, quiet.status().run, first);
                    self.series = self.store.series(series);
                    report.renumbered(first)?;
                }
            }
            self.store.save_position(&self.position)?;
        }
        let mut damaged = Vec::new();
        let mut next = self.position.next;
        while let Some(page) = pending(next, quiet.status().pages()).next() {
            report.reading(pending(page, quiet.status().pages()).count());
            next = page + 1;
            match device.read_page(quiet, page)? {
                PageRead::NotQuiet => return Ok(Copied::Part),
                PageRead::Damaged(error) => damaged.push((page, error)),
                PageRead::Intact(sector) => {
                    self.series.save_page(page, &sector)?;
                    self.advance_past(page, &damaged)?;
                    report.copied += 1;
                    for (page, error) in damaged.drain(..) {
                        report.skipped(page, &error)?;
                    }
                }
            }
        }
        if report.copied == 0
            && damaged
                .iter()
                .all(|(_, error)| error.code == Code::PageGarbled)
            && let Some((_, error)) = damaged.pop()
        {
            return Err(error.fix(
                "reconnect the Pendant, then run the command again. No page arrived intact, so \
                 none was passed over",
            ));
        }
        if next > self.position.next {
            self.advance_past(next - 1, &damaged)?;
        }
        for (page, error) in &damaged {
            report.skipped(*page, error)?;
        }
        Ok(Copied::Everything)
    }

    fn advance_past(&mut self, page: u32, damaged: &[(u32, Error)]) -> Result<()> {
        self.position.next = page + 1;
        for (page, _) in damaged {
            self.position.skipped.push(*page);
        }
        self.store.save_position(&self.position)
    }

    /// Compares the newest imported pages with the device, which can fall back to earlier page
    /// numbers when it loses power, going back to the last one that is the same.
    fn check_tail<P: Port>(
        &self,
        device: &mut Device<P>,
        quiet: &mut Quiet,
        check: &mut TailCheck,
    ) -> Result<Tail> {
        let Some(held) = quiet.status().pages() else {
            return Ok(Tail::Unchanged);
        };
        if check.run != quiet.status().run {
            *check = TailCheck {
                run: quiet.status().run,
                ..TailCheck::default()
            };
        }
        let imported = *held.start()..check.before.unwrap_or(self.position.next);
        let mut same = None;
        for page in imported.rev() {
            let Some(copy) = self.store.load_imported(&self.position, page)? else {
                continue;
            };
            if page <= *held.end() {
                match device.read_page(quiet, page)? {
                    PageRead::NotQuiet => return Ok(Tail::NotQuiet),
                    PageRead::Intact(sector) if sector == copy => {
                        same = Some(page);
                        break;
                    }
                    PageRead::Intact(_) => check.is_replaced = true,
                    PageRead::Damaged(_) => check.is_unread = true,
                }
            } else {
                check.is_replaced = true;
            }
            check.before = Some(page);
        }
        Ok(match same {
            Some(page) if check.is_replaced => Tail::Replaced(page + 1),
            None if check.is_replaced || check.is_unread => Tail::Replaced(*held.start()),
            _ => Tail::Unchanged,
        })
    }

    fn convert(&mut self, report: &mut Report) -> Result<()> {
        let converted = self.position.converted;
        if converted == self.position.next {
            return Ok(());
        }
        let is_new = |recording: &Recording| recording.last_page >= converted;
        let mut recordings = Recordings::default();
        for page in self.position.open.unwrap_or(converted)..self.position.next {
            signal::check()?;
            let Some(sector) = self.series.load_page(page)? else {
                continue;
            };
            let added = page::decode(&sector, page)
                .map_err(|invalid| {
                    let path = self.series.page_path(page);
                    Error::new(Code::InvalidPage, format!("{}: {invalid}", path.display()))
                })
                .and_then(|decoded| recordings.add(page, decoded));
            if let Err(error) = added
                && !self.position.unconverted.contains(&page)
            {
                self.position.unconverted.push(page);
                report.skipped(page, &error)?;
            }
            for recording in recordings.take_closed().iter().filter(|r| is_new(r)) {
                self.write(recording, report)?;
            }
        }
        self.position.open = None;
        for recording in recordings.finish() {
            if is_new(&recording) {
                self.write(&recording, report)?;
            }
            self.position.open = Some(recording.first_page);
        }
        self.position.converted = self.position.next;
        self.store.save_position(&self.position)
    }

    fn write(&self, recording: &Recording, report: &mut Report) -> Result<()> {
        let started_at = recording.started_at()?.strftime("%Y%m%dT%H%M%SZ");
        let name = format!("{}-{started_at}", recording.first_page);
        let path = self.series.audio_path(&name);
        write_whole(&path, &recording.to_ogg()?)?;
        report.recording(recording, path)
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, fs, io::Cursor, path::Path};

    use ogg::PacketReader;

    use super::*;
    use crate::{
        device::fake::{self, FakePort, status_in_session, status_reply},
        page::{Audio, Chunk, FlashPage, fixture},
    };

    const STATUS: &str = "storage status";
    const START_MS: i64 = 1_700_000_000_000;

    fn page(start_second: i64) -> FlashPage {
        FlashPage {
            time_ms: START_MS + 1000 * start_second,
            chunks: fixture::audio(0, 50),
        }
    }

    fn sector(number: u32) -> Vec<u8> {
        fixture::sector(number, &page(i64::from(number)))
    }

    fn encrypted_sector(number: u32) -> Vec<u8> {
        let encrypted = Audio {
            opus: Vec::new(),
            encrypted: Some(vec![1]),
        };
        let page = FlashPage {
            time_ms: START_MS,
            chunks: vec![Chunk {
                offset_ms: 0,
                audio: Some(encrypted),
            }],
        };
        fixture::sector(number, &page)
    }

    fn dump(number: u32) -> String {
        fixture::dump(&sector(number))
    }

    fn read_sector(page: u32) -> String {
        format!("ftl read_sector {}", 768 + page)
    }

    fn dirs(dir: &Path) -> Dirs {
        Dirs {
            data: dir.join("data"),
            state: dir.join("state"),
        }
    }

    fn series(dir: &Path, series: u32) -> Series {
        let dirs = dirs(dir);
        Store::new(&dirs.data, &dirs.state, "42").series(series)
    }

    fn position(dir: &Path) -> Position {
        let dirs = dirs(dir);
        let store = Store::new(&dirs.data, &dirs.state, "42");
        store.load_position().unwrap().unwrap()
    }

    fn run(device: &mut Device<FakePort>, dir: &Path) -> Result<Summary> {
        sync(device, &dirs(dir), &Output { json: false })
    }

    /// Syncs a quiet device that holds these pages and answers their reads in this order.
    fn sync_pages(dir: &Path, oldest: u32, newest: u32, sectors: &[Vec<u8>]) -> Summary {
        let reads = sectors
            .iter()
            .map(|sector| fake::read(fixture::dump(sector)));
        let mut device = fake::device([status_reply(oldest, newest)], reads);
        run(&mut device, dir).unwrap()
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut files: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        files
    }

    fn audio_files(dir: &Path, number: u32) -> Vec<String> {
        files(series(dir, number).audio_path("x").parent().unwrap())
    }

    fn page_files(dir: &Path, number: u32) -> Vec<String> {
        files(series(dir, number).page_path(0).parent().unwrap())
    }

    fn packet_count(path: &Path) -> usize {
        let mut reader = PacketReader::new(Cursor::new(fs::read(path).unwrap()));
        let mut count = 0;
        while reader.read_packet().unwrap().is_some() {
            count += 1;
        }
        count - 2
    }

    #[test]
    fn when_nothing_was_imported_syncing_copies_every_held_page_and_writes_one_file_per_recording()
    {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let sectors = [
            fixture::sector(10, &page(0)),
            fixture::sector(11, &page(1)),
            fixture::sector(12, &page(20)),
        ];
        let reads = sectors.each_ref().map(|s| fake::read(fixture::dump(s)));
        let mut device = fake::device([status_reply(10, 12)], reads);

        // Act
        let summary = run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!((summary.copied_pages, summary.recordings), (3, 2));
        assert_eq!(
            device.commands(),
            [
                STATUS,
                &read_sector(10),
                STATUS,
                &read_sector(11),
                STATUS,
                &read_sector(12)
            ]
        );
        for (number, sector) in (10..).zip(sectors) {
            assert_eq!(
                series(dir.path(), 1).load_page(number).unwrap(),
                Some(sector)
            );
        }
        assert_eq!(
            audio_files(dir.path(), 1),
            ["10-20231114T221320Z.ogg", "12-20231114T221340Z.ogg"]
        );
    }

    #[test]
    fn when_some_pages_were_imported_syncing_again_reads_only_the_new_ones() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 11, &[sector(10), sector(11)]);
        let mut device = fake::device([status_reply(10, 12)], [fake::read(dump(12))]);

        // Act
        let summary = run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(summary.copied_pages, 1);
        assert_eq!(device.commands(), [STATUS, &read_sector(12)]);
        assert_eq!(page_files(dir.path(), 1), ["10.bin", "11.bin", "12.bin"]);
    }

    #[test]
    fn when_no_page_is_new_syncing_neither_waits_nor_reads() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);
        let mut device = fake::device([status_reply(10, 10)], []);

        // Act
        let summary = run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!((summary.copied_pages, summary.recordings), (0, 0));
        assert_eq!(device.commands(), [STATUS]);
        assert_eq!(device.waited(), Duration::ZERO);
    }

    #[test]
    fn when_pages_are_pending_planning_a_sync_counts_them_and_writes_nothing() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut device = fake::device([status_reply(10, 12)], []);

        // Act
        let summary = plan(&device.status().unwrap(), &dirs(dir.path())).unwrap();

        // Assert
        assert_eq!(summary.pending.pending_pages, 3);
        assert!(summary.pending.pending_pages_exact);
        assert!(files(dir.path()).is_empty());
    }

    #[test]
    fn when_the_pendant_restarted_since_the_last_sync_planning_one_says_the_count_may_be_low() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 11, &[sector(10), sector(11)]);
        let mut device = fake::device([status_in_session(10, 11, 9, 4)], []);

        // Act
        let summary = plan(&device.status().unwrap(), &dirs(dir.path())).unwrap();

        // Assert
        assert_eq!(summary.pending.pending_pages, 0);
        assert!(!summary.pending.pending_pages_exact);
    }

    #[test]
    fn when_a_session_or_run_changes_while_waiting_syncing_starts_the_60_seconds_again() {
        for changed in [
            status_in_session(10, 10, 8, 3),
            status_in_session(10, 10, 7, 4),
        ] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            let mut statuses = vec![status_reply(10, 10); 61];
            statuses.push(changed);
            let mut device = fake::device(statuses, [fake::read(dump(10))]);

            // Act
            run(&mut device, dir.path()).unwrap();

            // Assert
            assert_eq!(device.commands()[..2], [STATUS, &read_sector(10)]);
            assert_eq!(device.waited(), Duration::from_secs(120));
        }
    }

    #[test]
    fn when_the_storage_is_cleared_while_waiting_syncing_imports_the_new_storage_after_60_seconds()
    {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let cleared = status_reply(0, 0).replace("INSTANCE 42", "INSTANCE 43");
        let statuses = [status_reply(10, 20), status_reply(10, 20), cleared];
        let mut device = fake::device(statuses, [fake::read(dump(0))]);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(device.commands(), [STATUS, &read_sector(0)]);
        assert_eq!(device.waited(), Duration::from_secs(61));
        let dirs = dirs(dir.path());
        let cleared = Store::new(&dirs.data, &dirs.state, "43").series(1);
        assert!(cleared.load_page(0).unwrap().is_some());
        assert!(series(dir.path(), 1).load_page(0).unwrap().is_none());
    }

    #[test]
    fn when_the_pendant_keeps_recording_syncing_reads_nothing_until_it_was_quiet_for_60_seconds() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let recording = (0..2000).map(|session| status_in_session(10, 10, session, 3));
        let mut device = fake::device(recording, [fake::read(dump(10))]);

        // Act
        let summary = run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(summary.copied_pages, 1);
        assert_eq!(device.commands(), [STATUS, &read_sector(10)]);
        assert_eq!(device.waited(), Duration::from_secs(1998 + 60));
    }

    #[test]
    fn when_one_idle_page_is_stored_while_waiting_syncing_reads_once_it_was_checked_for_10_seconds()
    {
        for (stored_after, expected) in [(30, 60), (55, 65), (60, 70)] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            let mut statuses = vec![status_reply(10, 10); 1 + stored_after];
            statuses.push(status_reply(10, 11));
            let reads = [fake::read(dump(10)), fake::read(dump(11))];
            let mut device = fake::device(statuses, reads);

            // Act
            run(&mut device, dir.path()).unwrap();

            // Assert
            assert_eq!(device.waited(), Duration::from_secs(expected));
        }
    }

    #[test]
    fn when_a_recording_goes_on_as_syncing_starts_nothing_is_read_until_60_seconds_after_its_last_page()
     {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let last = 210;
        let recording = (10..=last).flat_map(|newest| vec![status_reply(10, newest); 2]);
        let reads = (10..=last).map(|number| fake::read(dump(number)));
        let mut device = fake::device(recording, reads);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(device.commands()[..2], [STATUS, &read_sector(10)]);
        assert_eq!(device.waited(), Duration::from_secs(399 + 60));
    }

    #[test]
    fn when_something_is_stored_between_pages_syncing_waits_10_seconds_for_one_page_and_60_for_a_recording()
     {
        for (changed, expected) in [
            (status_reply(10, 12), 60 + 10),
            (status_reply(10, 13), 60 + 60),
            (status_in_session(10, 12, 8, 3), 60 + 60),
        ] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            let mut reads = vec![fake::read(dump(10)).then([changed])];
            reads.extend((11..=13).map(|number| fake::read(dump(number))));
            let mut device = fake::device([status_reply(10, 11)], reads);

            // Act
            run(&mut device, dir.path()).unwrap();

            // Assert
            assert_eq!(
                device.commands()[..4],
                [STATUS, &read_sector(10), STATUS, &read_sector(11)]
            );
            assert_eq!(device.waited(), Duration::from_secs(expected));
            assert_eq!(audio_files(dir.path(), 1), ["10-20231114T221330Z.ogg"]);
        }
    }

    #[test]
    fn when_a_recording_begins_right_after_an_idle_page_syncing_waits_60_seconds_before_the_next_page()
     {
        for sign in [
            status_reply(10, 13),
            status_in_session(10, 12, 8, 3),
            status_in_session(10, 12, 7, 4),
        ] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            let is_restart = sign.contains("STORAGE_RUN 4");
            let mut statuses = vec![status_reply(10, 12); 10];
            statuses.push(sign);
            let mut reads = vec![fake::read(dump(10)).then(statuses)];
            reads.extend(is_restart.then(|| fake::read(dump(10))));
            reads.extend((11..=13).map(|number| fake::read(dump(number))));
            let mut device = fake::device([status_reply(10, 11)], reads);

            // Act
            run(&mut device, dir.path()).unwrap();

            // Assert
            assert_eq!(device.commands()[..3], [STATUS, &read_sector(10), STATUS]);
            assert_eq!(device.waited(), Duration::from_secs(60 + 10 + 60));
        }
    }

    #[test]
    fn when_the_pendant_restarts_during_a_page_read_the_page_is_read_again_only_after_60_seconds() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let cut = dump(10)[..5000].to_owned() + "\r\n*** Booting Zephyr OS ***\r\n";
        let reads = [
            fake::read(cut).then([status_in_session(10, 10, 7, 4)]),
            fake::read(dump(10)),
        ];
        let mut device = fake::device([status_reply(10, 10)], reads);

        // Act
        let summary = run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!((summary.copied_pages, summary.skipped_pages), (1, 0));
        assert_eq!(device.waited(), Duration::from_secs(120));
    }

    #[test]
    fn when_the_connection_is_lost_during_a_page_read_the_next_sync_continues_from_that_page() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut unplugged = fake::device([status_reply(10, 12)], [fake::read(dump(10))]);
        let reads = [fake::read(dump(11)), fake::read(dump(12))];
        let mut reconnected = fake::device([status_reply(10, 12)], reads);

        // Act
        let error = run(&mut unplugged, dir.path()).unwrap_err();
        let kept = audio_files(dir.path(), 1);
        run(&mut reconnected, dir.path()).unwrap();

        // Assert
        assert_eq!(error.code, Code::DeviceUnavailable);
        assert!(error.fix.unwrap().contains("while it records"));
        assert_eq!(
            unplugged.commands(),
            [STATUS, &read_sector(10), STATUS, &read_sector(11)]
        );
        assert_eq!(
            reconnected.commands(),
            [STATUS, &read_sector(11), STATUS, &read_sector(12)]
        );
        assert_eq!(kept, ["10-20231114T221330Z.ogg"]);
        assert_eq!(audio_files(dir.path(), 1), kept);
        assert_eq!(page_files(dir.path(), 1), ["10.bin", "11.bin", "12.bin"]);
    }

    #[test]
    fn when_pages_are_erased_or_garbled_syncing_reports_them_and_imports_the_others() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let garbled = dump(12) + "log\r\n";
        let erased = fixture::dump(&vec![0xff; page::SECTOR_SIZE]);
        let reads = [
            dump(10),
            erased,
            garbled.clone(),
            garbled.clone(),
            garbled,
            dump(13),
        ];
        let mut device = fake::device([status_reply(10, 13)], reads.map(fake::read));

        // Act
        let summary = run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!((summary.copied_pages, summary.skipped_pages), (2, 2));
        assert_eq!(page_files(dir.path(), 1), ["10.bin", "13.bin"]);
        assert_eq!(
            series(dir.path(), 1).load_page(13).unwrap(),
            Some(sector(13))
        );
        assert_eq!(position(dir.path()).skipped, [11, 12]);
        assert_eq!(position(dir.path()).next, 14);
    }

    #[test]
    fn when_no_page_arrives_intact_syncing_fails_and_the_next_one_reads_them_again() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);
        let garbled = [(); 3].map(|()| fake::read(dump(11) + "log\r\n"));
        let mut device = fake::device([status_reply(10, 11)], garbled);

        // Act
        let error = run(&mut device, dir.path()).unwrap_err();
        let second = sync_pages(dir.path(), 10, 11, &[sector(11)]);

        // Assert
        assert_eq!(error.code, Code::PageGarbled);
        assert_eq!((second.copied_pages, second.skipped_pages), (1, 0));
    }

    #[test]
    fn when_a_recording_goes_on_after_a_sync_the_next_one_extends_its_file() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut both = page(0);
        both.chunks.extend(fixture::audio(20_000, 50));
        let first = fixture::sector(10, &both);
        let second = fixture::sector(11, &page(21));
        let names = ["10-20231114T221320Z.ogg", "10-20231114T221340Z.ogg"];
        let packets = || {
            names.map(|name| {
                packet_count(&series(dir.path(), 1).audio_path(name.trim_end_matches(".ogg")))
            })
        };

        // Act
        sync_pages(dir.path(), 10, 10, &[first]);
        let before = packets();
        let summary = sync_pages(dir.path(), 10, 11, &[second]);

        // Assert
        assert_eq!(before, [50, 50]);
        assert_eq!(packets(), [50, 100]);
        assert_eq!(audio_files(dir.path(), 1), names);
        assert_eq!(summary.recordings, 1);
    }

    #[test]
    fn when_a_page_holds_encrypted_audio_syncing_reports_it_and_writes_the_other_recordings() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();

        // Act
        let sectors = [encrypted_sector(10), sector(11)];
        let summary = sync_pages(dir.path(), 10, 11, &sectors);

        // Assert
        assert_eq!((summary.copied_pages, summary.skipped_pages), (2, 1));
        assert_eq!(audio_files(dir.path(), 1), ["11-20231114T221331Z.ogg"]);
    }

    #[test]
    fn when_no_imported_page_could_be_converted_syncing_again_reads_none_of_them() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(
            dir.path(),
            10,
            11,
            &[encrypted_sector(10), encrypted_sector(11)],
        );
        let mut device = fake::device([status_reply(10, 11)], []);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(device.commands(), [STATUS]);
        assert_eq!(position(dir.path()).unconverted, [10, 11]);
    }

    #[test]
    fn when_an_interrupted_sync_left_pages_of_another_storage_unconverted_syncing_converts_them() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);
        let audio = audio_files(dir.path(), 1);
        let path = series(dir.path(), 1).audio_path(audio[0].trim_end_matches(".ogg"));
        fs::remove_file(&path).unwrap();
        let copied = Position {
            converted: 10,
            open: None,
            ..position(dir.path())
        };
        let dirs = dirs(dir.path());
        Store::new(&dirs.data, &dirs.state, "42")
            .save_position(&copied)
            .unwrap();
        let other = status_reply(0, 0).replace("INSTANCE 42", "INSTANCE 43");
        let mut device = fake::device([other], [fake::read(dump(0))]);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert!(path.exists());
    }

    #[test]
    fn when_the_pendant_restarted_and_the_last_page_is_the_same_syncing_reads_on_after_it() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 11, &[sector(10), sector(11)]);
        let reads = [fake::read(dump(11)), fake::read(dump(12))];
        let mut device = fake::device([status_in_session(10, 12, 9, 4)], reads);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(
            device.commands(),
            [STATUS, &read_sector(11), STATUS, &read_sector(12)]
        );
        assert_eq!(page_files(dir.path(), 1), ["10.bin", "11.bin", "12.bin"]);
        assert_eq!(position(dir.path()).run, 4);
    }

    #[test]
    fn when_the_pendant_restarted_after_the_last_pages_were_passed_over_syncing_reads_those_again()
    {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let erased = vec![0xff; page::SECTOR_SIZE];
        sync_pages(dir.path(), 10, 12, &[sector(10), erased.clone(), erased]);
        let reads = [10, 11, 12].map(|number| fake::read(dump(number)));
        let mut device = fake::device([status_in_session(10, 12, 9, 4)], reads);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(page_files(dir.path(), 1), ["10.bin", "11.bin", "12.bin"]);
        assert_eq!(audio_files(dir.path(), 1), ["10-20231114T221330Z.ogg"]);
        assert!(position(dir.path()).skipped.is_empty());
        let path = series(dir.path(), 1).audio_path("10-20231114T221330Z");
        assert_eq!(packet_count(&path), 150);
    }

    #[test]
    fn when_the_only_new_page_is_erased_syncing_passes_over_it() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);

        // Act
        let summary = sync_pages(dir.path(), 10, 11, &[vec![0xff; page::SECTOR_SIZE]]);

        // Assert
        assert_eq!((summary.copied_pages, summary.skipped_pages), (0, 1));
        assert_eq!(position(dir.path()).next, 12);
    }

    #[test]
    fn when_the_pendant_used_page_numbers_again_syncing_imports_them_beside_the_earlier_recordings()
    {
        for newest in [11, 13] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            sync_pages(dir.path(), 10, 12, &[sector(10), sector(11), sector(12)]);
            let earlier = audio_files(dir.path(), 1);
            let rewritten = |number: u32| fixture::sector(number, &page(1000 + i64::from(number)));
            let tail = (11..=newest.min(12)).rev().map(rewritten);
            let imported = (11..=newest).map(rewritten);
            let sectors: VecDeque<_> = tail.chain([sector(10)]).chain(imported).collect();
            let reads = sectors.iter().map(|s| fake::read(fixture::dump(s)));
            let mut device = fake::device([status_in_session(10, newest, 9, 4)], reads);

            // Act
            let summary = run(&mut device, dir.path()).unwrap();

            // Assert
            assert_eq!(summary.copied_pages as u32, newest - 10);
            assert_eq!(audio_files(dir.path(), 1), earlier);
            assert_eq!(
                series(dir.path(), 1).load_page(11).unwrap(),
                Some(sector(11))
            );
            assert_eq!(
                series(dir.path(), 2).load_page(11).unwrap(),
                Some(rewritten(11))
            );
            assert_eq!(audio_files(dir.path(), 2), ["11-20231114T223011Z.ogg"]);
        }
    }

    #[test]
    fn when_the_last_page_is_garbled_after_a_restart_but_the_one_before_is_the_same_syncing_reads_on()
     {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 11, &[sector(10), sector(11)]);
        let garbled = dump(11) + "log\r\n";
        let reads = [
            garbled.clone(),
            garbled.clone(),
            garbled,
            dump(10),
            dump(12),
        ];
        let mut device = fake::device([status_in_session(10, 12, 9, 4)], reads.map(fake::read));

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(page_files(dir.path(), 1), ["10.bin", "11.bin", "12.bin"]);
    }

    #[test]
    fn when_waits_interrupt_the_comparison_of_reused_page_numbers_syncing_goes_on_with_it() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let rewritten = |number: u32| fixture::sector(number, &page(1000 + i64::from(number)));
        sync_pages(dir.path(), 10, 12, &[sector(10), sector(11), sector(12)]);
        let read = |sector: Vec<u8>| fake::read(fixture::dump(&sector));
        let mut reads = vec![
            read(rewritten(12)).then([status_in_session(10, 13, 10, 4)]),
            read(rewritten(11)).then([status_in_session(10, 14, 11, 4)]),
            read(sector(10)),
        ];
        reads.extend((11..=14).map(|number| read(rewritten(number))));
        let mut device = fake::device([status_in_session(10, 12, 9, 4)], reads);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(device.waited(), Duration::from_secs(180));
        assert_eq!(
            page_files(dir.path(), 2),
            ["11.bin", "12.bin", "13.bin", "14.bin"]
        );
    }

    #[test]
    fn when_page_numbers_fall_back_twice_syncing_imports_what_was_written_after_the_second_time() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let rewritten = |number: u32| fixture::sector(number, &page(1000 + i64::from(number)));
        sync_pages(dir.path(), 10, 12, &[sector(10), sector(11), sector(12)]);
        let mut first_fall =
            fake::device([status_in_session(10, 11, 9, 4)], [fake::read(dump(11))]);
        run(&mut first_fall, dir.path()).unwrap();
        let reads = [rewritten(11), sector(10), rewritten(11)];
        let mut second_fall = fake::device(
            [status_in_session(10, 11, 9, 5)],
            reads.map(|sector| fake::read(fixture::dump(&sector))),
        );

        // Act
        run(&mut second_fall, dir.path()).unwrap();

        // Assert
        assert_eq!(
            series(dir.path(), 1).load_page(11).unwrap(),
            Some(sector(11))
        );
        assert_eq!(position(dir.path()).next, 12);
        let imported = series(dir.path(), position(dir.path()).series);
        assert_eq!(imported.load_page(11).unwrap(), Some(rewritten(11)));
    }

    #[test]
    fn when_another_data_directory_was_used_in_between_syncing_leaves_no_gap_in_the_first_one() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);
        let other = Dirs {
            data: dir.path().join("other"),
            state: dirs(dir.path()).state,
        };
        let reads = [10, 11].map(|number| fake::read(dump(number)));
        let mut device = fake::device([status_reply(10, 11)], reads);
        sync(&mut device, &other, &Output { json: false }).unwrap();

        // Act
        sync_pages(dir.path(), 10, 11, &[sector(10), sector(11)]);

        // Assert
        assert_eq!(page_files(dir.path(), 2), ["10.bin", "11.bin"]);
    }

    #[test]
    fn when_a_wait_comes_before_an_erased_last_page_syncing_still_passes_over_it() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let erased = fixture::dump(&vec![0xff; page::SECTOR_SIZE]);
        let reads = [
            fake::read(dump(10)).then([status_in_session(10, 11, 8, 3)]),
            fake::read(erased),
        ];
        let mut device = fake::device([status_reply(10, 11)], reads);

        // Act
        run(&mut device, dir.path()).unwrap();

        // Assert
        assert_eq!(position(dir.path()).next, 12);
        assert_eq!(position(dir.path()).skipped, [11]);
    }

    #[test]
    fn when_the_saved_position_is_lost_syncing_imports_everything_without_touching_earlier_files() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);
        fs::remove_dir_all(dirs(dir.path()).state).unwrap();

        // Act
        sync_pages(dir.path(), 10, 10, &[fixture::sector(10, &page(500))]);

        // Assert
        assert_eq!(
            series(dir.path(), 1).load_page(10).unwrap(),
            Some(sector(10))
        );
        assert!(series(dir.path(), 2).load_page(10).unwrap().is_some());
    }

    #[test]
    fn when_the_imported_pages_are_not_in_the_data_directory_syncing_imports_everything_again() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        sync_pages(dir.path(), 10, 10, &[sector(10)]);
        fs::remove_dir_all(dirs(dir.path()).data).unwrap();

        // Act
        let summary = sync_pages(dir.path(), 10, 10, &[sector(10)]);

        // Assert
        assert_eq!(summary.copied_pages, 1);
    }
}
