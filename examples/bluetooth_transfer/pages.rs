use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::Path,
};

use tempfile::NamedTempFile;

use crate::{
    error::{Error, Result},
    log,
    message::StoredPage,
    page::{self, SECTOR_SIZE},
    store::{Series, Store},
};

const PAYLOAD_AT: usize = 0x3C;
const CHECKSUM_AT: usize = SECTOR_SIZE - 4;

/// The pages received so far. Each is saved once as the sector that `ftl read_sector` returns.
pub struct Pages {
    series: Series,
    /// The test covers later pages, of later sessions, than these.
    newest_before: u32,
    session_before: u32,
    received: BTreeMap<u32, u32>,
    unreadable: BTreeSet<u32>,
    /// Audio packets in each session that began during the test.
    pub audio: BTreeMap<u32, usize>,
    /// Microphone errors that the Pendant logged into pages of the test.
    pub microphone_errors: usize,
    pub transfers: usize,
    pub duplicates: usize,
    /// Pages that arrived again with other contents, or differ from the file already there.
    pub conflicts: BTreeSet<u32>,
}

impl Pages {
    pub fn new(data_dir: &Path, storage: &str, newest_before: u32, session_before: u32) -> Self {
        Self {
            series: Store::new(data_dir, data_dir, storage).series(1),
            newest_before,
            session_before,
            received: BTreeMap::new(),
            unreadable: BTreeSet::new(),
            audio: BTreeMap::new(),
            microphone_errors: 0,
            transfers: 0,
            duplicates: 0,
            conflicts: BTreeSet::new(),
        }
    }

    pub fn receive(&mut self, sent: &StoredPage) -> Result<()> {
        self.transfers += 1;
        let number = sent.number.cast_unsigned();
        let decoded = to_sector(sent).and_then(|sector| {
            let page = page::decode(&sector, number).ok()?;
            Some((sector, page))
        });
        let Some((sector, page)) = decoded else {
            if !self.received.contains_key(&number) {
                self.unreadable.insert(number);
            }
            return Ok(());
        };
        let checksum = crc32fast::hash(&sector[..CHECKSUM_AT]);
        if let Some(&earlier) = self.received.get(&number) {
            self.duplicates += 1;
            if earlier != checksum {
                self.conflicts.insert(number);
            }
            return Ok(());
        }
        if !save_new(&self.series.page_path(number), &sector)? {
            self.conflicts.insert(number);
        }
        self.received.insert(number, checksum);
        self.unreadable.remove(&number);
        let session = sent.session.cast_unsigned();
        if number > self.newest_before && session > self.session_before {
            let packets = page
                .chunks
                .iter()
                .filter_map(|chunk| chunk.audio.as_ref())
                .map(|audio| audio.opus.len())
                .sum::<usize>();
            *self.audio.entry(session).or_default() += packets;
            self.microphone_errors += log::microphone_errors_in(&sent.payload);
        }
        Ok(())
    }

    pub fn saved(&self) -> usize {
        self.received.len()
    }

    /// Pages that the Pendant sent without contents, or that did not decode.
    pub fn unreadable(&self) -> usize {
        self.unreadable.len()
    }

    /// Pages from `first` to `last` that never arrived.
    pub fn missing(&self, first: u32, last: u32) -> usize {
        (first..=last)
            .filter(|page| !self.received.contains_key(page) && !self.unreadable.contains(page))
            .count()
    }
}

/// Rebuilds the sector around a payload. Bluetooth leaves out the time of writing at 0x16,
/// which stays 0, and the checksum, which is computed here and so proves nothing about the
/// transfer.
fn to_sector(sent: &StoredPage) -> Option<Vec<u8>> {
    if sent.error != 0 || sent.payload.is_empty() || sent.payload.len() > CHECKSUM_AT - PAYLOAD_AT {
        return None;
    }
    let mut sector = vec![0; SECTOR_SIZE];
    sector[0x00] = 1;
    sector[0x01] = 2;
    sector[0x02..0x06].copy_from_slice(&sent.session.to_le_bytes());
    sector[0x06..0x0A].copy_from_slice(&sent.run.to_le_bytes());
    sector[0x0A..0x12].copy_from_slice(&sent.counter.to_le_bytes());
    sector[0x12..0x16].copy_from_slice(&sent.number.to_le_bytes());
    sector[0x38..0x3C].copy_from_slice(&(sent.payload.len() as u32).to_le_bytes());
    sector[PAYLOAD_AT..][..sent.payload.len()].copy_from_slice(&sent.payload);
    let checksum = crc32fast::hash(&sector[..CHECKSUM_AT]);
    sector[CHECKSUM_AT..].copy_from_slice(&checksum.to_le_bytes());
    Some(sector)
}

/// Returns false, leaving the file as it is, when it holds something else.
fn save_new(path: &Path, contents: &[u8]) -> Result<bool> {
    let dir = path.parent().expect("store paths have a parent");
    let write = || -> io::Result<bool> {
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(contents)?;
        file.as_file().sync_all()?;
        match file.persist_noclobber(path) {
            Ok(_) => Ok(true),
            Err(failed) if failed.error.kind() == io::ErrorKind::AlreadyExists => {
                Ok(fs::read(path)? == contents)
            }
            Err(failed) => Err(failed.error),
        }
    };
    write().map_err(|cause| Error::file("write", path, cause))
}

#[cfg(test)]
pub mod fixture {
    use prost::Message;

    use super::*;
    use crate::page::{FlashPage, fixture::audio};

    pub const TIME_MS: i64 = 1_700_000_000_000;

    pub fn contents(packets: usize) -> FlashPage {
        FlashPage {
            time_ms: TIME_MS,
            chunks: audio(-2, packets),
        }
    }

    pub fn stored(number: u32, session: u32, packets: usize) -> StoredPage {
        StoredPage {
            source: 2,
            session: session.cast_signed(),
            run: 3,
            counter: i64::from(number) + 5,
            number: number.cast_signed(),
            payload: contents(packets).encode_to_vec(),
            error: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{fixture::*, *};

    #[test]
    fn when_a_page_arrives_saving_it_makes_a_file_that_talkatoo_loads_and_decodes() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Pages::new(dir.path(), "42", 4, 0);

        // Act
        pages.receive(&stored(7, 9, 70)).unwrap();

        // Assert
        let store = Store::new(dir.path(), dir.path(), "42");
        let sector = store.series(1).load_page(7).unwrap().unwrap();
        assert_eq!(page::decode(&sector, 7), Ok(contents(70)));
        assert_eq!(sector[0x02..0x0E], [9, 0, 0, 0, 3, 0, 0, 0, 12, 0, 0, 0]);
    }

    #[test]
    fn when_the_transfer_starts_over_receiving_a_page_again_counts_it_once() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Pages::new(dir.path(), "42", 4, 8);

        // Act
        for number in [5, 6, 7, 5, 6, 7, 8] {
            pages.receive(&stored(number, 9, 70)).unwrap();
        }

        // Assert
        assert_eq!((pages.saved(), pages.transfers), (4, 7));
        assert_eq!((pages.duplicates, pages.conflicts.len()), (3, 0));
        assert_eq!(pages.audio, BTreeMap::from([(9, 280)]));
    }

    #[test]
    fn when_a_page_arrives_again_with_other_contents_the_first_file_is_kept_and_it_is_reported() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Pages::new(dir.path(), "42", 4, 0);
        pages.receive(&stored(5, 9, 70)).unwrap();
        let first = fs::read(pages.series.page_path(5)).unwrap();

        // Act
        pages.receive(&stored(5, 9, 71)).unwrap();

        // Assert
        assert_eq!(fs::read(pages.series.page_path(5)).unwrap(), first);
        assert_eq!(pages.conflicts, BTreeSet::from([5]));
    }

    #[test]
    fn when_a_file_with_other_contents_is_already_there_receiving_the_page_leaves_it_alone() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Pages::new(dir.path(), "42", 4, 0);
        let path = pages.series.page_path(5);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"earlier raw data").unwrap();

        // Act
        pages.receive(&stored(5, 9, 70)).unwrap();

        // Assert
        assert_eq!(fs::read(&path).unwrap(), b"earlier raw data");
        assert_eq!(pages.conflicts, BTreeSet::from([5]));
    }

    #[test]
    fn when_pages_are_absent_or_unreadable_counting_them_keeps_the_two_apart() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Pages::new(dir.path(), "42", 4, 0);
        let failed = StoredPage {
            error: 1,
            payload: Vec::new(),
            ..stored(6, 9, 0)
        };
        let oversized = StoredPage {
            payload: vec![0; SECTOR_SIZE],
            ..stored(7, 9, 0)
        };

        // Act
        for sent in [stored(5, 9, 70), failed, oversized, stored(10, 9, 70)] {
            pages.receive(&sent).unwrap();
        }

        // Assert
        assert_eq!(pages.missing(5, 10), 2);
        assert_eq!(pages.unreadable(), 2);
        assert_eq!(pages.saved(), 2);
    }

    #[test]
    fn when_an_earlier_page_or_session_arrives_its_audio_and_errors_are_not_part_of_the_test() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let mut pages = Pages::new(dir.path(), "42", 5, 8);
        let with_error = |number, session| {
            let mut sent = stored(number, session, 5);
            let log = b"<err> omni_mic: Omni mic frame alloc failed: -12";
            sent.payload.extend([0x7a, log.len() as u8]);
            sent.payload.extend(log);
            sent
        };

        // Act
        pages.receive(&with_error(5, 9)).unwrap();
        pages.receive(&with_error(6, 8)).unwrap();
        let before = (pages.audio.clone(), pages.microphone_errors);
        pages.receive(&with_error(7, 10)).unwrap();

        // Assert
        assert_eq!(before, (BTreeMap::new(), 0));
        assert_eq!(pages.audio, BTreeMap::from([(10, 5)]));
        assert_eq!(pages.microphone_errors, 1);
    }
}
