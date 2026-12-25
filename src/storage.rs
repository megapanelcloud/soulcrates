//! The plugin's files: writing the defaults, reading everything and saving in the background
//! without ever leaving a half-written file. The only module that touches the disk.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// The crates a new installation starts with.
pub const CRATES: [(&str, &str); 6] = [
    ("starter", include_str!("../defaults/crates/starter.yml")),
    ("vote", include_str!("../defaults/crates/vote.yml")),
    ("treasure", include_str!("../defaults/crates/treasure.yml")),
    ("ancient", include_str!("../defaults/crates/ancient.yml")),
    ("cosmic", include_str!("../defaults/crates/cosmic.yml")),
    ("quick", include_str!("../defaults/crates/quick.yml")),
];

/// The settings a new installation starts with.
pub const CONFIG: &str = include_str!("../defaults/config.yml");

/// The shipped file of a crate, if the plugin ships one with this id.
#[must_use]
pub fn shipped_crate(id: &str) -> Option<&'static str> {
    CRATES.iter().find(|(shipped, _)| *shipped == id).map(|(_, text)| *text)
}

/// The biggest file that is read.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The files with data the plugin writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataFile {
    /// Where crate blocks stand.
    Locations,
    /// Wins of limited prizes.
    Wins,
    /// Keys waiting for offline players.
    Waiting,
    /// The secret of each crate's key items.
    Seals,
}

impl DataFile {
    fn name(self) -> &'static str {
        match self {
            DataFile::Locations => "locations.txt",
            DataFile::Wins => "wins.txt",
            DataFile::Waiting => "keys-waiting.txt",
            DataFile::Seals => "key-secrets.txt",
        }
    }
}

type Job = (PathBuf, String);

/// The plugin's folder and the thread that saves into it.
pub struct Storage {
    dir: PathBuf,
    writer: Mutex<Option<(Sender<Job>, JoinHandle<()>)>>,
}

fn read(path: &Path) -> Result<Option<String>, String> {
    let size = match fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    if size > MAX_BYTES {
        return Err(format!("{} is too big ({size} bytes)", path.display()));
    }
    fs::read_to_string(path).map(Some).map_err(|e| format!("{}: {e}", path.display()))
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("tmp");
    let mut file = fs::File::create(&temporary)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    fs::rename(&temporary, path)
}

impl Storage {
    /// Storage in `dir`.
    #[must_use]
    pub fn new(dir: PathBuf) -> Storage {
        Storage { dir, writer: Mutex::new(None) }
    }

    /// Writes what a new installation lacks. Example crates are only written when there is no
    /// `crates` folder, so deleted ones do not come back.
    pub fn write_defaults(&self) -> Result<(), String> {
        let mut files: Vec<(PathBuf, &str)> = vec![(self.dir.join("config.yml"), CONFIG)];
        for (language, text) in crate::lang::BUILT_IN {
            files.push((self.dir.join("lang").join(format!("{language}.yml")), text));
        }
        let crates = self.dir.join("crates");
        if !crates.exists() {
            files.extend(CRATES.iter().map(|(id, text)| (crates.join(format!("{id}.yml")), *text)));
        }
        for (path, text) in files {
            if !path.exists() {
                write_atomic(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
        }
        Ok(())
    }

    /// `config.yml`.
    pub fn config(&self) -> Result<String, String> {
        Ok(read(&self.dir.join("config.yml"))?.unwrap_or_default())
    }

    /// The admin's file of a language.
    pub fn language(&self, language: &str) -> Result<Option<String>, String> {
        read(&self.dir.join("lang").join(format!("{language}.yml")))
    }

    /// The languages with a file in `lang/`.
    #[must_use]
    pub fn languages(&self) -> Vec<String> {
        let entries = fs::read_dir(self.dir.join("lang")).into_iter().flatten();
        let paths = entries.filter_map(|e| Some(e.ok()?.path()));
        let mut found: Vec<String> = paths
            .filter(|p| p.extension().is_some_and(|e| e == "yml"))
            .filter_map(|p| Some(p.file_stem()?.to_str()?.to_ascii_lowercase()))
            .collect();
        found.sort();
        found
    }

    /// Every `crates/<id>.yml` as id and content, sorted by id.
    pub fn crates(&self, problems: &mut Vec<String>) -> Vec<(String, String)> {
        let mut found = Vec::new();
        let entries = match fs::read_dir(self.dir.join("crates")) {
            Ok(entries) => entries,
            Err(e) => {
                problems.push(format!("cannot read the crates folder: {e}"));
                return found;
            }
        };
        for path in entries.filter_map(|e| Some(e.ok()?.path())) {
            let id = path.file_stem().and_then(|s| s.to_str());
            if path.extension().is_none_or(|e| e != "yml") {
                continue;
            }
            match (id, read(&path)) {
                (Some(id), Ok(Some(text))) => found.push((id.to_owned(), text)),
                (_, Err(e)) => problems.push(e),
                _ => problems.push(format!("{} has no usable name", path.display())),
            }
        }
        found.sort();
        found
    }

    /// The content of a data file; empty when there is none yet. A file that exists but cannot
    /// be read is an error, so that it is never overwritten with nothing.
    pub fn load(&self, file: DataFile) -> Result<String, String> {
        Ok(read(&self.dir.join(file.name()))?.unwrap_or_default())
    }

    /// Saves a data file in the background; the last content given wins.
    pub fn save(&self, file: DataFile, text: String) {
        let path = self.dir.join(file.name());
        let Ok(mut writer) = self.writer.lock() else {
            return;
        };
        if writer.is_none() {
            let (sender, jobs) = channel::<Job>();
            let thread = std::thread::spawn(move || {
                while let Ok((path, text)) = jobs.recv() {
                    if let Err(e) = write_atomic(&path, &text) {
                        soulshale_plugin::error!("cannot save {}: {e}", path.display());
                    }
                }
            });
            *writer = Some((sender, thread));
        }
        if let Some((sender, _)) = writer.as_ref()
            && sender.send((path, text)).is_err()
        {
            soulshale_plugin::error!("the writer thread is gone, {} is not saved", file.name());
        }
    }

    /// Waits until everything is written.
    pub fn flush(&self) {
        let writer = self.writer.lock().ok().and_then(|mut w| w.take());
        if let Some((sender, thread)) = writer {
            drop(sender);
            if thread.join().is_err() {
                soulshale_plugin::error!("the writer thread failed");
            }
        }
    }
}
