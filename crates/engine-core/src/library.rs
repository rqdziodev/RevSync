use super::Command;
use anyhow::{Context, Result, ensure};
use audio_engine::{Clip, decode, restore};
use config::Settings;
use parking_lot::Mutex;
use std::{
    fs,
    io::{BufReader, Read},
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
};

#[derive(Default, Clone)]
pub struct Catalog {
    pub names: Arc<Vec<String>>,
    pub message: String,
    pub loading: bool,
}
pub enum Job {
    Import(Vec<PathBuf>),
    Select(String),
    Remove(String),
    Quit,
}
pub struct Library {
    state: Arc<Mutex<Catalog>>,
    tx: mpsc::Sender<Job>,
    handle: Option<thread::JoinHandle<()>>,
}
impl Library {
    pub(super) fn new(root: PathBuf, settings: Settings, commands: mpsc::Sender<Command>) -> Self {
        let state = Arc::new(Mutex::new(Catalog::default()));
        let catalog = state.clone();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let store = Store(root.join("sounds"));
            let mut active = settings.audio.clone();
            let init = store.init(&settings);
            let mut status = String::new();
            if let Err(e) = init {
                status = format!("Błąd biblioteki. {e}");
            }
            let loaded = active.as_ref().and_then(|name| match store.load(name) {
                Ok(c) => Some((name.clone(), Arc::new(c))),
                Err(e) => {
                    status = format!("Nie można otworzyć {name}. {e}");
                    None
                }
            });
            if loaded.is_none() {
                active = None;
            }
            let _ = commands.send(Command::Switch(loaded));
            store.refresh(&catalog, status);
            while let Ok(job) = rx.recv() {
                catalog.lock().loading = true;
                match job {
                    Job::Quit => break,
                    Job::Select(name) => match store.load(&name) {
                        Ok(c) => {
                            active = Some(name.clone());
                            let _ = commands.send(Command::Switch(Some((name, Arc::new(c)))));
                            catalog.lock().message.clear();
                        }
                        Err(e) => {
                            catalog.lock().message = format!("Nie można zmienić dźwięku. {e}")
                        }
                    },
                    Job::Remove(name) => {
                        let result = store.remove(&name);
                        if result.is_ok() {
                            if active.as_ref() == Some(&name) {
                                active = None;
                                let _ = commands.send(Command::Switch(None));
                            }
                            let _ = commands.send(Command::Forget(name));
                        }
                        store.refresh(
                            &catalog,
                            match result {
                                Ok(()) => "Usunięto kopię z biblioteki.".into(),
                                Err(e) => format!("Usuwanie nie powiodło się. {e}"),
                            },
                        );
                    }
                    Job::Import(paths) => {
                        let total = paths.len();
                        let (mut ok, mut failed, mut message) = (0, 0, String::new());
                        for (i, path) in paths.into_iter().enumerate() {
                            catalog.lock().message = format!("Importowanie   {} / {total}", i + 1);
                            match store.add(&path) {
                                Ok((name, clip)) => {
                                    if ok == 0 {
                                        active = Some(name.clone());
                                        let _ = commands
                                            .send(Command::Switch(Some((name, Arc::new(clip)))));
                                    }
                                    ok += 1;
                                }
                                Err(e) => {
                                    failed += 1;
                                    if failed == 1 {
                                        message = format!(
                                            "{} · {e}",
                                            path.file_name().unwrap_or_default().to_string_lossy()
                                        );
                                    }
                                }
                            }
                        }
                        store.refresh(
                            &catalog,
                            if failed == 0 {
                                format!("Zaimportowano plików: {ok}")
                            } else {
                                format!("Dodano {ok}, pominięto {failed}. {message}")
                            },
                        );
                    }
                }
                catalog.lock().loading = false;
            }
        });
        Self {
            state,
            tx,
            handle: Some(handle),
        }
    }
    pub fn catalog(&self) -> Catalog {
        self.state.lock().clone()
    }
    pub fn send(&self, job: Job) {
        let _ = self.tx.send(job);
    }
    pub(super) fn close(&mut self) {
        self.send(Job::Quit);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
struct Store(PathBuf);
fn valid(name: &str) -> bool {
    let p = Path::new(name);
    !name.contains(['/', '\\', ':'])
        && p.file_name().and_then(|n| n.to_str()) == Some(name)
        && p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "wav" | "ogg" | "mp3"))
}
fn identical(a: &Path, b: &Path) -> Result<bool> {
    if fs::metadata(a)?.len() != fs::metadata(b)?.len() {
        return Ok(false);
    }
    let mut x = BufReader::new(fs::File::open(a)?);
    let mut y = BufReader::new(fs::File::open(b)?);
    let (mut left, mut right) = ([0u8; 8192], [0u8; 8192]);
    loop {
        let n = x.read(&mut left)?;
        if n == 0 {
            return Ok(true);
        }
        y.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}
impl Store {
    fn path(&self, name: &str) -> Result<PathBuf> {
        ensure!(valid(name), "Nieprawidłowa nazwa pliku");
        Ok(self.0.join(format!("{name}.bin")))
    }
    fn init(&self, s: &Settings) -> Result<()> {
        fs::create_dir_all(&self.0)?;
        if !s.library_ready
            && let Some(name) = &s.audio
        {
            let old = self.0.parent().context("Brak folderu")?.join("sample.bin");
            let dest = self.path(name)?;
            if old.try_exists()? && !dest.try_exists()? {
                self.copy(&old, &dest)?;
            }
        }
        Ok(())
    }
    fn load(&self, name: &str) -> Result<Clip> {
        restore(&self.path(name)?, Path::new(name))
    }
    fn list(&self) -> Result<Vec<String>> {
        let mut names = vec![];
        for entry in fs::read_dir(&self.0)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && let Some(name) = entry
                    .file_name()
                    .to_str()
                    .and_then(|s| s.strip_suffix(".bin"))
                && valid(name)
            {
                names.push(name.to_owned());
            }
        }
        names.sort_by_cached_key(|n| n.to_lowercase());
        Ok(names)
    }
    fn refresh(&self, state: &Mutex<Catalog>, message: String) {
        let result = self.list();
        let mut s = state.lock();
        match result {
            Ok(items) => {
                s.names = Arc::new(items);
                s.message = message
            }
            Err(e) => s.message = format!("Błąd odczytu biblioteki. {e}"),
        }
    }
    fn copy(&self, source: &Path, dest: &Path) -> Result<()> {
        let tmp = self.0.join(format!(".import-{}.tmp", std::process::id()));
        fs::copy(source, &tmp)?;
        // Publish only the complete copy, never overwrite a file from another instance.
        let result = fs::hard_link(&tmp, dest).or_else(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                return Err(e);
            }
            fs::rename(&tmp, dest)
        });
        let _ = fs::remove_file(tmp);
        result?;
        Ok(())
    }
    fn add(&self, path: &Path) -> Result<(String, Clip)> {
        let original = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("Brak nazwy")?;
        ensure!(valid(original), "Wybierz WAV, MP3 lub OGG Vorbis");
        let clip = decode(path)?;
        let (stem, ext) = original.rsplit_once('.').context("Brak rozszerzenia")?;
        let mut name = original.to_owned();
        let mut i = 1;
        loop {
            let dest = self.path(&name)?;
            if !dest.try_exists()? {
                self.copy(path, &dest)?;
                break;
            }
            if identical(path, &dest)? {
                name = dest
                    .canonicalize()?
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_suffix(".bin"))
                    .unwrap_or(&name)
                    .to_owned();
                break;
            }
            i += 1;
            name = format!("{stem} ({i}).{ext}");
        }
        Ok((name, clip))
    }
    fn remove(&self, name: &str) -> Result<()> {
        let path = self.path(name)?;
        ensure!(
            path.symlink_metadata()?.file_type().is_file(),
            "Nieprawidłowy plik"
        );
        fs::remove_file(path)?;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn wave(value: i16) -> Vec<u8> {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend(3236u32.to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend([1, 0, 1, 0]);
        bytes.extend(8000u32.to_le_bytes());
        bytes.extend(16000u32.to_le_bytes());
        bytes.extend([2, 0, 16, 0]);
        bytes.extend(b"data");
        bytes.extend(3200u32.to_le_bytes());
        for i in 0..1600 {
            bytes.extend((if i % 2 == 0 { value } else { -value }).to_le_bytes());
        }
        bytes
    }
    #[test]
    fn library_import_migration_and_removal() -> Result<()> {
        let root = std::env::temp_dir().join(format!(
            "revsync-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&root)?;
        let store = Store(root.join("sounds"));
        let first = root.join("sample.bin");
        let song = root.join("Silnik.wav");
        fs::write(&first, wave(800))?;
        let settings = Settings {
            audio: Some("Silnik.wav".into()),
            ..Settings::default()
        };
        store.init(&settings)?;
        store.init(&settings)?;
        assert_eq!(store.list()?, vec!["Silnik.wav"]);
        fs::write(&song, wave(800))?;
        assert_eq!(store.add(&song)?.0, "Silnik.wav");
        fs::write(&song, wave(600))?;
        let second = store.add(&song)?.0;
        assert_eq!(second, "Silnik (2).wav");
        assert_eq!(store.list()?.len(), 2);
        let invalid = root.join("invalid.wav");
        fs::write(&invalid, b"broken")?;
        assert!(store.add(&invalid).is_err());
        assert!(store.remove("../Silnik.wav").is_err());
        store.remove("Silnik.wav")?;
        assert_eq!(fs::read(&first)?, wave(800));
        assert_eq!(fs::read(&song)?, wave(600));
        fs::remove_file(&song)?;
        store.load(&second)?;
        let (tx, rx) = mpsc::channel();
        let mut lib = Library::new(
            root.clone(),
            Settings {
                audio: Some(second.clone()),
                library_ready: true,
                ..Default::default()
            },
            tx,
        );
        lib.send(Job::Remove(second.clone()));
        lib.close();
        assert!(matches!(rx.recv()?,Command::Switch(Some((n,_))) if n==second));
        assert!(matches!(rx.recv()?, Command::Switch(None)));
        assert!(store.list()?.is_empty());
        fs::remove_file(first)?;
        fs::remove_file(invalid)?;
        fs::remove_dir(&store.0)?;
        fs::remove_dir(root)?;
        Ok(())
    }
}
