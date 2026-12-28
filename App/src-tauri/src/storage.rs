use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

pub fn modified_us(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_micros() as u64)
}

pub struct PendingFile {
    path: PathBuf,
    file: Option<File>,
}

impl PendingFile {
    pub fn new(dir: &Path) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let id = getrandom::u64().map_err(|_| io::Error::other("random id"))?;
        let path = dir.join(format!("{id:016x}.part"));
        let file = Some(File::create_new(&path)?);
        Ok(Self { path, file })
    }

    pub fn writer(&mut self) -> &mut File {
        self.file.as_mut().unwrap()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn commit(mut self, target: &Path) -> io::Result<()> {
        self.file.take().unwrap().sync_all()?;
        fs::rename(&self.path, target)
    }
}

impl Drop for PendingFile {
    fn drop(&mut self) {
        self.file.take();
        let _ = fs::remove_file(&self.path);
    }
}

pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = PendingFile::new(path.parent().unwrap())?;
    file.writer().write_all(bytes)?;
    file.commit(path)
}

pub fn forget(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}
