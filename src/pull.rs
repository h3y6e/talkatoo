use std::{path::Path, time::Duration};

use serde::Serialize;
use usage_rs::Args;

use crate::{
    args::{Common, PageRange},
    device::{Device, Port, QUIET},
    error::{Code, Error, Result},
    output::Output,
    store::Store,
};

/// Copy raw flash pages from the Pendant to this computer
///
/// Reading takes about 1.6 seconds per page of about 1.4 seconds of audio. Pages that were
/// already copied are kept, so an interrupted pull continues where it stopped.
///
/// Reading while the Pendant records makes it reboot, lose audio, and set its clock back, and it
/// records speech even while connected over USB. Pages are therefore read only after 60 seconds
/// without a new recording or page. The pull fails when that takes more than about 5 minutes,
/// and stops when a recording begins. This check cannot catch a recording that begins while a
/// page is being read, one that has paused for longer than 60 seconds, or one on a full Pendant.
#[derive(Args)]
#[usage(
    effect = "write",
    example("talkatoo pull 1200-1231", header = "Copy 32 pages"),
    example(
        "talkatoo pull 1200-1231 --dry-run",
        header = "Show which pages are missing"
    )
)]
pub struct Pull {
    /// Page number, or an inclusive range such as 1200-1231
    #[usage(arg)]
    pub pages: PageRange,
    /// Show what would be copied without reading or writing pages
    #[usage(long, env = "TALKATOO_DRY_RUN")]
    pub dry_run: bool,
    #[usage(flatten)]
    pub common: Common,
}

#[derive(Serialize)]
struct PageRecord {
    r#type: &'static str,
    page: u32,
    status: PageStatus,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum PageStatus {
    Saved,
    Kept,
    Planned,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct Summary {
    storage: String,
    saved: u32,
    kept: u32,
    planned: u32,
}

impl Pull {
    pub fn run(self, output: &Output) -> Result<()> {
        let data_dir = self.common.data_dir()?;
        let summary = pull(
            &mut Device::connect()?,
            &data_dir,
            self.pages,
            self.dry_run,
            output,
        )
        .map_err(|error| match error.code {
            Code::PageGarbled => {
                let command = self.common.command_line("pull", self.pages);
                error.fix(format!("{command} --debug"))
            }
            Code::DeviceNotQuiet => {
                let command = self.common.command_line("pull", self.pages);
                error.fix(format!(
                    "{command}\n\
                     It keeps the pages already copied, and reads the others once the Pendant has \
                     recorded nothing for {0} seconds, because reading while it records makes it \
                     reboot and lose audio. The check cannot catch a recording that begins during \
                     a page read, one that pauses for more than {0} seconds, or one on a full \
                     Pendant.",
                    QUIET.as_secs()
                ))
            }
            _ => error,
        })?;
        output.success(&summary)?;
        if output.json {
            return Ok(());
        }
        output.line(&if self.dry_run {
            format!(
                "would copy {} pages, {} already here",
                summary.planned, summary.kept
            )
        } else {
            format!(
                "copied {} pages, {} already here",
                summary.saved, summary.kept
            )
        })
    }
}

fn pull<P: Port>(
    device: &mut Device<P>,
    data_dir: &Path,
    pages: PageRange,
    dry_run: bool,
    output: &Output,
) -> Result<Summary> {
    let status = device.status()?;
    let held = status.pages();
    if !held
        .as_ref()
        .is_some_and(|held| held.contains(&pages.first) && held.contains(&pages.last))
    {
        let held = held.map_or("none".to_owned(), |held| {
            format!("{}-{}", held.start(), held.end())
        });
        return Err(Error::new(
            Code::PageOutOfRange,
            format!("pages {pages} are not all on the Pendant, which holds {held}"),
        ));
    }
    let store = Store::new(data_dir, &status.storage);
    let mut summary = Summary {
        storage: store.storage.clone(),
        ..Summary::default()
    };
    let waiting = |quiet: Duration| {
        output.progress(&if quiet < QUIET {
            format!(
                "waiting for a quiet Pendant: {} of {} seconds",
                quiet.as_secs(),
                QUIET.as_secs()
            )
        } else {
            "the Pendant is quiet, reading".to_owned()
        });
    };
    let mut quiet = None;
    for page in pages.iter() {
        let page_status = if store.has_page(page) {
            summary.kept += 1;
            PageStatus::Kept
        } else if dry_run {
            summary.planned += 1;
            PageStatus::Planned
        } else {
            let quiet = match &mut quiet {
                Some(quiet) => quiet,
                None => {
                    output.announce(&format!(
                        "waiting until the Pendant has been quiet for {} seconds",
                        QUIET.as_secs()
                    ));
                    quiet.insert(device.wait_until_quiet(status.clone(), &waiting)?)
                }
            };
            output.progress(&format!("reading page {page} of {pages}"));
            store.save_page(page, &device.read_page(quiet, page)?)?;
            summary.saved += 1;
            PageStatus::Saved
        };
        if output.json {
            output.entry(
                &PageRecord {
                    r#type: "page",
                    page,
                    status: page_status,
                },
                "",
            )?;
        }
    }
    output.end_progress();
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device::fake::{self, FakePort, status_in_session, status_reply},
        page::{FlashPage, fixture},
    };

    const STATUS: &str = "storage status";

    fn dump(page: u32) -> String {
        fixture::dump(&fixture::sector(page, &FlashPage::default()))
    }

    fn run(device: &mut Device<FakePort>, dir: &Path, pages: &str) -> Result<Summary> {
        let output = Output { json: false };
        pull(device, dir, pages.parse().unwrap(), false, &output)
    }

    #[test]
    fn when_some_pages_were_copied_before_pulling_a_range_reads_only_the_others() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let sectors = [10, 11].map(|n| fixture::sector(n, &FlashPage::default()));
        let store = Store::new(dir.path(), "42");
        store.save_page(10, &sectors[0]).unwrap();
        let mut device = fake::device([status_reply(10, 20)], [fake::read(dump(11))]);

        // Act
        let summary = run(&mut device, dir.path(), "10-11").unwrap();

        // Assert
        assert_eq!((summary.saved, summary.kept), (1, 1));
        assert_eq!(store.load_page(11).unwrap().as_ref(), Some(&sectors[1]));
        assert_eq!(device.commands(), [STATUS, "ftl read_sector 779"]);
    }

    #[test]
    fn when_the_range_exceeds_what_the_device_holds_pulling_it_reads_no_page() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut device = fake::device([status_reply(10, 20)], []);

        // Act
        let error = run(&mut device, dir.path(), "20-21").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::PageOutOfRange);
        assert_eq!(device.commands(), [STATUS]);
    }

    #[test]
    fn when_every_page_was_copied_pulling_the_range_again_neither_waits_nor_reads() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        Store::new(dir.path(), "42").save_page(10, b"page").unwrap();
        let mut device = fake::device([status_reply(10, 20)], []);

        // Act
        let summary = run(&mut device, dir.path(), "10").unwrap();

        // Assert
        assert_eq!((summary.saved, summary.kept), (0, 1));
        assert_eq!(device.commands(), [STATUS]);
        assert_eq!(device.waited(), Duration::ZERO);
    }

    #[test]
    fn when_the_storage_changes_while_waiting_pulling_starts_the_60_seconds_again() {
        for changed in [
            status_reply(10, 21),
            status_in_session(10, 20, 8, 3),
            status_in_session(10, 20, 7, 4),
        ] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            let mut statuses = vec![status_reply(10, 20); 60];
            statuses.push(changed);
            let mut device = fake::device(statuses, [fake::read(dump(10))]);

            // Act
            let summary = run(&mut device, dir.path(), "10").unwrap();

            // Assert
            assert_eq!(summary.saved, 1);
            assert_eq!(device.waited(), Duration::from_secs(120));
        }
    }

    #[test]
    fn when_the_storage_is_cleared_while_waiting_pulling_reads_no_page() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let cleared = status_reply(10, 20).replace("INSTANCE 42", "INSTANCE 43");
        let mut device = fake::device([status_reply(10, 20), cleared], []);

        // Act
        let error = run(&mut device, dir.path(), "10").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::DeviceNotQuiet);
        assert_eq!(device.commands(), [STATUS]);
    }

    #[test]
    fn when_the_pendant_never_becomes_quiet_pulling_gives_up_without_reading_a_page() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let recording = (20..400).map(|newest| status_reply(10, newest));
        let mut device = fake::device(recording, []);

        // Act
        let error = run(&mut device, dir.path(), "10").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::DeviceNotQuiet);
        assert_eq!(device.commands(), [STATUS]);
        assert_eq!(device.waited(), Duration::from_secs(300));
    }

    #[test]
    fn when_a_recording_begins_or_the_pendant_restarts_between_pages_the_pull_stops_and_resumes() {
        for changed in [
            status_in_session(10, 20, 8, 3),
            status_in_session(10, 20, 7, 4),
        ] {
            // Arrange
            let dir = tempfile::tempdir().unwrap();
            let interrupted = fake::read(dump(10)).then([changed.clone()]);
            let mut device = fake::device([status_reply(10, 20)], [interrupted]);
            let mut later = fake::device([changed], [fake::read(dump(11))]);

            // Act
            let error = run(&mut device, dir.path(), "10-11").unwrap_err();
            let resumed = run(&mut later, dir.path(), "10-11").unwrap();

            // Assert
            assert_eq!(error.code, Code::DeviceNotQuiet);
            assert_eq!(device.commands(), [STATUS, "ftl read_sector 778", STATUS]);
            assert_eq!(device.waited(), Duration::from_secs(60));
            assert_eq!((resumed.saved, resumed.kept), (1, 1));
        }
    }

    #[test]
    fn when_only_the_newest_page_changes_between_pages_pulling_waits_60_seconds_again() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let reads = [
            fake::read(dump(10)).then([status_reply(10, 21)]),
            fake::read(dump(11)),
        ];
        let mut device = fake::device([status_reply(10, 20)], reads);

        // Act
        let summary = run(&mut device, dir.path(), "10-11").unwrap();

        // Assert
        assert_eq!(summary.saved, 2);
        assert_eq!(device.waited(), Duration::from_secs(120));
    }

    #[test]
    fn when_a_recording_begins_while_waiting_again_the_pull_stops_at_once() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let recording = [status_reply(10, 21), status_in_session(10, 21, 8, 3)];
        let reads = [fake::read(dump(10)).then(recording)];
        let mut device = fake::device([status_reply(10, 20)], reads);

        // Act
        let error = run(&mut device, dir.path(), "10-11").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::DeviceNotQuiet);
        assert_eq!(device.commands(), [STATUS, "ftl read_sector 778", STATUS]);
        assert_eq!(device.waited(), Duration::from_secs(61));
    }

    #[test]
    fn when_the_pendant_restarts_during_a_page_read_the_page_is_not_read_again() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let cut = dump(10)[..5000].to_owned() + "\r\n*** Booting Zephyr OS ***\r\n";
        let reads = [fake::read(cut).then([status_in_session(10, 20, 7, 4)])];
        let mut device = fake::device([status_reply(10, 20)], reads);

        // Act
        let error = run(&mut device, dir.path(), "10").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::DeviceNotQuiet);
        assert_eq!(device.commands(), [STATUS, "ftl read_sector 778", STATUS]);
    }

    #[test]
    fn when_the_connection_is_lost_during_a_page_read_the_pull_stops_with_the_earlier_pages_kept() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut device = fake::device([status_reply(10, 20)], [fake::read(dump(10))]);

        // Act
        let error = run(&mut device, dir.path(), "10-11").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::DeviceUnavailable);
        assert!(error.fix.unwrap().contains("while it records"));
        assert_eq!(
            device.commands(),
            [STATUS, "ftl read_sector 778", STATUS, "ftl read_sector 779"]
        );
        assert!(Store::new(dir.path(), "42").has_page(10));
    }

    #[test]
    fn when_a_page_never_arrives_intact_the_pull_stops_and_leaves_only_whole_pages() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let garbled = dump(11) + "log\r\n";
        let reads = [dump(10), garbled.clone(), garbled.clone(), garbled];
        let mut device = fake::device([status_reply(10, 20)], reads.map(fake::read));

        // Act
        let error = run(&mut device, dir.path(), "10-12").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::PageGarbled);
        let store = Store::new(dir.path(), "42");
        let pages = store.page_path(10).parent().unwrap().to_owned();
        let files: Vec<_> = std::fs::read_dir(pages)
            .unwrap()
            .map(|file| file.unwrap().file_name())
            .collect();
        assert_eq!(files, ["10.bin"]);
        let whole = fixture::sector(10, &FlashPage::default());
        assert_eq!(store.load_page(10).unwrap(), Some(whole));
    }
}
