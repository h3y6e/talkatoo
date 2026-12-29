use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

use crate::error::{Error, Result};

/// Version of the directory layout, independent of the CLI version.
const LAYOUT: &str = "v1";

/// Raw pages and audio of one flash storage, which numbers its pages on its own.
pub struct Store {
    pub storage: String,
    dir: PathBuf,
}

impl Store {
    pub fn new(data_dir: &Path, storage: &str) -> Self {
        Self {
            storage: storage.to_owned(),
            dir: data_dir.join(LAYOUT).join(storage),
        }
    }

    pub fn all(data_dir: &Path) -> Result<Vec<Self>> {
        let names = Self::names(&data_dir.join(LAYOUT))?;
        Ok(names.iter().map(|name| Self::new(data_dir, name)).collect())
    }

    fn names(dir: &Path) -> Result<Vec<String>> {
        let entries = match fs::read_dir(dir) {
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.map_err(|cause| Error::file("list", dir, cause))?,
        };
        let mut names = entries
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<Vec<_>>>()
            .map_err(|cause| Error::file("list", dir, cause))?;
        names.retain(|name| name.bytes().all(|b| b.is_ascii_digit()));
        names.sort();
        Ok(names)
    }

    pub fn has_page(&self, page: u32) -> bool {
        self.page_path(page).exists()
    }

    pub fn save_page(&self, page: u32, sector: &[u8]) -> Result<()> {
        write_whole(&self.page_path(page), sector)
    }

    pub fn load_page(&self, page: u32) -> Result<Option<Vec<u8>>> {
        let path = self.page_path(page);
        match fs::read(&path) {
            Ok(sector) => Ok(Some(sector)),
            Err(cause) if cause.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(cause) => Err(Error::file("read", &path, cause)),
        }
    }

    pub fn page_path(&self, page: u32) -> PathBuf {
        self.dir.join("pages").join(format!("{page}.bin"))
    }

    pub fn audio_path(&self, name: &str) -> PathBuf {
        self.dir.join("audio").join(format!("{name}.ogg"))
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
        let store = Store::new(dir.path(), "42");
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
