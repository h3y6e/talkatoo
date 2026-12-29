use std::path::PathBuf;

use serde::Serialize;
use usage_rs::Args;

use crate::{
    args::{Common, PageRange},
    error::{Code, Error, Result},
    output::Output,
    page,
    recording::Recordings,
    signal,
    store::{Store, write_whole},
};

/// Convert copied pages to .ogg files, one per recording
///
/// Works without the Pendant and can be repeated. The Opus audio is stored as it was
/// recorded, not encoded again. A pause of more than 5 seconds starts a new recording.
#[derive(Args)]
#[usage(
    effect = "write",
    example("talkatoo export 1200-1231", header = "Convert 32 pages"),
    example(
        "talkatoo export 1200-1231 --dry-run --json",
        header = "List the recordings in them"
    )
)]
pub struct Export {
    /// Page number, or an inclusive range such as 1200-1231
    #[usage(arg)]
    pub pages: PageRange,
    /// Storage the pages came from, needed only after pulling from several
    #[usage(long, env = "TALKATOO_STORAGE")]
    pub storage: Option<String>,
    /// List the recordings without writing files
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
struct Summary {
    storage: String,
    recordings: usize,
    dry_run: bool,
}

impl Export {
    fn store(&self) -> Result<Store> {
        let data_dir = self.common.data_dir()?;
        let mut stores = Store::all(&data_dir)?;
        let names: Vec<_> = stores.iter().map(|store| store.storage.clone()).collect();
        if let Some(wanted) = &self.storage {
            stores.retain(|store| store.storage == *wanted);
        }
        let mut command = self.common.command_line("export", self.pages);
        if self.dry_run {
            command.push_str(" --dry-run");
        }
        match stores.len() {
            0 if !names.is_empty() => Err(Error::new(
                Code::StorageNotFound,
                format!(
                    "no such storage; pages were pulled from: {}",
                    names.join(", ")
                ),
            )
            .fix(format!("{command} --storage {}", names[0]))),
            0 => Err(Error::new(
                Code::StorageNotFound,
                format!("no pulled pages in {}", data_dir.display()),
            )
            .fix(self.common.command_line("pull", self.pages))),
            1 => Ok(stores.remove(0)),
            _ => Err(Error::new(
                Code::MultipleStorages,
                format!(
                    "pages were pulled from several storages: {}",
                    names.join(", ")
                ),
            )
            .fix(format!("{command} --storage {}", names[0]))),
        }
    }

    pub fn run(self, output: &Output) -> Result<()> {
        let store = self.store()?;
        let mut recordings = Recordings::default();
        for number in self.pages.iter() {
            signal::check()?;
            let sector = store.load_page(number)?.ok_or_else(|| {
                Error::new(
                    Code::PageMissing,
                    format!("page {number} has not been pulled"),
                )
                .fix(self.common.command_line("pull", self.pages))
            })?;
            let page = page::decode(&sector, number).map_err(|invalid| {
                let path = store.page_path(number);
                Error::new(Code::InvalidPage, format!("{}: {invalid}", path.display()))
                    .fix("delete the file, then pull the page again")
            })?;
            recordings.add(number, page)?;
        }
        let recordings = recordings.finish();
        for recording in &recordings {
            signal::check()?;
            let started_at = recording.started_at()?;
            let name = format!(
                "{}-{}-{}",
                recording.first_page,
                recording.last_page,
                started_at.strftime("%Y%m%dT%H%M%SZ")
            );
            let path = store.audio_path(&name);
            if !self.dry_run {
                write_whole(&path, &recording.to_ogg()?)?;
            }
            let duration_ms = recording.duration_ms();
            let line = format!(
                "{}  {:>8.2}s  {}",
                started_at.strftime("%Y-%m-%dT%H:%M:%SZ"),
                duration_ms as f64 / 1000.0,
                path.display()
            );
            let record = RecordingRecord {
                r#type: "recording",
                path,
                started_at: format!("{started_at:.3}"),
                duration_ms,
                first_page: recording.first_page,
                last_page: recording.last_page,
            };
            output.entry(&record, &line)?;
        }
        if recordings.is_empty() {
            eprintln!("no audio in pages {}", self.pages);
        }
        output.success(&Summary {
            storage: store.storage,
            recordings: recordings.len(),
            dry_run: self.dry_run,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::page::{FlashPage, fixture};

    fn export(data_dir: &std::path::Path, pages: &str) -> Result<()> {
        Export {
            pages: pages.parse().unwrap(),
            storage: None,
            dry_run: false,
            common: Common {
                data_dir: Some(data_dir.to_owned()),
                json: false,
                debug: false,
            },
        }
        .run(&Output { json: false })
    }

    #[test]
    fn when_pages_were_copied_exporting_them_twice_writes_the_same_files() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path(), "42");
        for (number, time_ms) in [(10, 1_700_000_000_000), (11, 1_700_000_020_000)] {
            let page = FlashPage {
                time_ms,
                chunks: fixture::audio(0, 50),
            };
            store
                .save_page(number, &fixture::sector(number, &page))
                .unwrap();
        }
        let paths =
            ["10-10-20231114T221320Z", "11-11-20231114T221340Z"].map(|name| store.audio_path(name));

        // Act
        export(dir.path(), "10-11").unwrap();
        let first = paths.each_ref().map(|path| fs::read(path).unwrap());
        export(dir.path(), "10-11").unwrap();

        // Assert
        assert_eq!(paths.each_ref().map(|path| fs::read(path).unwrap()), first);
    }

    #[test]
    fn when_a_page_in_the_range_was_not_copied_exporting_it_fails() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let sector = fixture::sector(10, &FlashPage::default());
        Store::new(dir.path(), "42").save_page(10, &sector).unwrap();

        // Act
        let error = export(dir.path(), "10-11").unwrap_err();

        // Assert
        assert_eq!(error.code, Code::PageMissing);
    }
}
