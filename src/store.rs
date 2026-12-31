use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use crate::{
    error::{Error, Result},
    position::Position,
};

/// Version of the directory layouts, independent of the CLI version.
const DATA_LAYOUT: &str = "v2";
const STATE_LAYOUT: &str = "v1";

/// Everything imported from one flash storage, which numbers its pages on its own.
pub struct Store {
    data: PathBuf,
    position: PathBuf,
}

/// Raw pages and audio of one storage in which no page number is used twice.
pub struct Series {
    dir: PathBuf,
}

impl Store {
    pub fn new(data_dir: &Path, state_dir: &Path, storage: &str) -> Self {
        Self {
            data: data_dir.join(DATA_LAYOUT).join(storage),
            position: state_dir.join(STATE_LAYOUT).join(format!("{storage}.json")),
        }
    }

    /// Every storage with a saved position.
    pub fn all(data_dir: &Path, state_dir: &Path) -> Result<Vec<Self>> {
        let dir = state_dir.join(STATE_LAYOUT);
        let mut stores = Vec::new();
        for name in names(&dir)? {
            if let Some(storage) = name.strip_suffix(".json") {
                stores.push(Self::new(data_dir, state_dir, storage));
            }
        }
        Ok(stores)
    }

    pub fn series(&self, series: u32) -> Series {
        Series {
            dir: self.data.join(series.to_string()),
        }
    }

    pub fn unused_series(&self) -> Result<u32> {
        let stored = names(&self.data)?;
        let last = stored
            .iter()
            .filter_map(|name| name.parse::<u32>().ok())
            .max();
        Ok(last.map_or(1, |last| last + 1))
    }

    /// The saved position, unless the newest page it describes is not in the data directory.
    pub fn load_position(&self) -> Result<Option<Position>> {
        let Some(saved) = read(&self.position)? else {
            return Ok(None);
        };
        let position: Position = serde_json::from_slice(&saved)
            .map_err(|cause| Error::file("read", &self.position, cause))?;
        let newest_copied = (0..position.next)
            .rev()
            .find(|page| !position.skipped.contains(page));
        let is_here = match newest_copied {
            Some(page) => self.load_imported(&position, page)?.is_some(),
            None => false,
        };
        Ok(is_here.then_some(position))
    }

    /// The copy of a page that the Pendant should still hold. Pages before the current series
    /// are in the latest earlier one that has them.
    pub fn load_imported(&self, position: &Position, page: u32) -> Result<Option<Vec<u8>>> {
        if page >= position.first {
            return self.series(position.series).load_page(page);
        }
        for earlier in (1..position.series).rev() {
            if let Some(copy) = self.series(earlier).load_page(page)? {
                return Ok(Some(copy));
            }
        }
        Ok(None)
    }

    pub fn save_position(&self, position: &Position) -> Result<()> {
        let json = serde_json::to_vec(position)
            .map_err(|cause| Error::file("write", &self.position, cause))?;
        write_whole(&self.position, &json)
    }
}

impl Series {
    pub fn save_page(&self, page: u32, sector: &[u8]) -> Result<()> {
        write_whole(&self.page_path(page), sector)
    }

    pub fn load_page(&self, page: u32) -> Result<Option<Vec<u8>>> {
        read(&self.page_path(page))
    }

    pub fn page_path(&self, page: u32) -> PathBuf {
        self.dir.join("pages").join(format!("{page}.bin"))
    }

    pub fn audio_path(&self, name: &str) -> PathBuf {
        self.dir.join("audio").join(format!("{name}.ogg"))
    }
}

fn names(dir: &Path) -> Result<Vec<String>> {
    let failed = |cause| Error::file("list", dir, cause);
    let entries = match fs::read_dir(dir) {
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(failed)?,
    };
    entries
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<io::Result<_>>()
        .map_err(failed)
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(cause) => Err(Error::file("read", path, cause)),
    }
}

pub fn write_whole(path: &Path, contents: &[u8]) -> Result<()> {
    let dir = path.parent().expect("store paths have a parent");
    let write = || -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut file = NamedTempFile::new_in(dir)?;
        file.write_all(contents)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    };
    write().map_err(|cause| Error::file("write", path, cause))
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::*;

    #[test]
    fn when_a_page_is_already_stored_saving_it_again_replaces_the_file_instead_of_rewriting_it() {
        // Arrange
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path(), dir.path(), "42").series(1);
        store.save_page(10, b"old").unwrap();
        let mut old = fs::File::open(store.page_path(10)).unwrap();

        // Act
        store.save_page(10, b"new contents").unwrap();

        // Assert
        let mut seen = String::new();
        old.read_to_string(&mut seen).unwrap();
        assert_eq!(seen, "old");
        assert_eq!(store.load_page(10).unwrap().unwrap(), b"new contents");
    }
}
