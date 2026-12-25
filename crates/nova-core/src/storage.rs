use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW};
use windows::Win32::System::WindowsProgramming::{DRIVE_CDROM, DRIVE_REMOTE};
use windows::core::HSTRING;

use crate::config::{load_json, save_json};

const FOLDER: &str = "Nova data";
const POINTER: &str = "location.json";
const LOCK_FILE: &str = "lockfile";
const KEPT: [&str; 9] =
    ["knowledge", "models", "browser", "index.db", "index.db-wal", "settings.json", "router.json", "phones.json", "keys.json"];
const REBUILT: [&str; 4] = ["index.db-shm", "index.corrupt", "logs", "EBWebView"];
const SPARE_BYTES: u64 = 200 * 1024 * 1024;
const BUSY_FOR: Duration = Duration::from_secs(10);
const BUSY_STEP: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Pointer {
    folder: Option<PathBuf>,
    next: Option<Next>,
    old: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Next {
    folder: Option<PathBuf>,
    adopt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Ready,
    Occupied,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct StorageView {
    pub folder: String,
    pub usual: bool,
    pub bytes: u64,
    pub free: u64,
    pub missing: Option<String>,
    pub moved: bool,
    pub problem: Option<String>,
}

pub struct Storage {
    home: PathBuf,
    root: PathBuf,
    missing: Option<PathBuf>,
    problem: Option<String>,
    moved: bool,
    told: AtomicBool,
}

impl Storage {
    pub fn is_moving(home: &Path) -> bool {
        load_json::<Pointer>(&home.join(POINTER)).is_some_and(|p| p.next.is_some())
    }

    pub fn open(home: &Path, patience: Duration) -> Result<Self> {
        fs::create_dir_all(home).with_context(|| format!("cannot create {}", home.display()))?;
        let mut pointer: Pointer = load_json(&home.join(POINTER)).unwrap_or_default();
        let place = |folder: &Option<PathBuf>| folder.clone().unwrap_or_else(|| home.to_path_buf());
        let (mut moved, mut problem) = (false, None);

        let started = Instant::now();
        while pointer.folder.as_ref().is_some_and(|f| !f.is_dir()) && started.elapsed() < patience {
            std::thread::sleep(BUSY_STEP);
        }

        if let Some(next) = pointer.next.take() {
            let (from, to) = (place(&pointer.folder), place(&next.folder));
            let result = if next.adopt { usable(&to) } else { copy(&from, &to) };
            match result {
                Ok(()) => {
                    pointer.folder = next.folder;
                    pointer.old = (!next.adopt).then_some(from);
                    moved = true;
                }
                Err(e) => {
                    problem = Some(format!("{e:#}"));
                    if !next.adopt {
                        discard(&to);
                    }
                }
            }
            save_json(&home.join(POINTER), &pointer)?;
        }

        let root = place(&pointer.folder);
        let missing = usable(&root).is_err() && root != home;
        if !missing
            && let Some(old) = pointer.old.clone()
            && !same(&old, &root)
            && discard(&old)
        {
            pointer.old = None;
            save_json(&home.join(POINTER), &pointer)?;
        }
        Ok(Self {
            home: home.into(),
            root: if missing { home.into() } else { root.clone() },
            missing: missing.then_some(root),
            problem,
            moved,
            told: AtomicBool::new(false),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn has_news(&self) -> bool {
        self.moved || self.problem.is_some() || self.missing.is_some()
    }

    pub fn view(&self, first: bool) -> StorageView {
        let news = first && !self.told.swap(true, Ordering::SeqCst);
        StorageView {
            folder: self.root.display().to_string(),
            usual: same(&self.root, &self.home),
            bytes: held(&self.root),
            free: free_space(&self.root).unwrap_or(0),
            missing: self.missing.as_ref().map(|m| m.display().to_string()),
            moved: self.moved && news,
            problem: self.problem.clone().filter(|_| news),
        }
    }

    pub fn request(&self, folder: Option<&Path>, adopt: bool) -> Result<Choice> {
        let target = match folder {
            None => self.home.clone(),
            Some(f) if f.file_name().is_some_and(|n| n.eq_ignore_ascii_case(FOLDER)) => f.to_path_buf(),
            Some(f) => f.join(FOLDER),
        };
        ensure!(!same(&target, &self.root), "Nova already keeps its data there.");
        ensure!(!inside(&target, &self.root), "Choose a folder outside the one Nova uses now.");
        check_drive(&target)?;
        let occupied = KEPT.iter().any(|name| target.join(name).exists());
        if occupied && !adopt {
            return Ok(Choice::Occupied);
        }
        let new = !target.exists();
        let checked = fs::create_dir_all(&target).map_err(Into::into).and_then(|()| usable(&target)).and_then(|()| {
            let needed = if occupied { 0 } else { held(&self.root) + SPARE_BYTES };
            let free = free_space(&target)?;
            ensure!(free >= needed, "That drive needs {} MB free and has {} MB.", needed >> 20, free >> 20);
            Ok(())
        });
        if let Err(e) = checked {
            if new {
                let _ = fs::remove_dir(&target);
            }
            return Err(e.context("Nova cannot use that folder"));
        }
        let path = self.home.join(POINTER);
        let mut pointer: Pointer = load_json(&path).unwrap_or_default();
        if self.missing.is_some() {
            pointer.folder = None;
        }
        pointer.next = Some(Next { folder: folder.map(|_| target), adopt: occupied });
        save_json(&path, &pointer)?;
        Ok(Choice::Ready)
    }
}

pub fn forget(home: &Path) -> bool {
    let pointer: Pointer = load_json(&home.join(POINTER)).unwrap_or_default();
    [pointer.folder, pointer.old].into_iter().flatten().filter(|folder| folder.exists() && !discard(folder)).count() == 0
}

fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

fn same(a: &Path, b: &Path) -> bool {
    plain(a) == plain(b)
}

fn inside(path: &Path, folder: &Path) -> bool {
    plain(path).starts_with(&format!("{}\\", plain(folder)))
}

fn check_drive(target: &Path) -> Result<()> {
    let letter = match target.components().next() {
        Some(Component::Prefix(p)) => match p.kind() {
            Prefix::Disk(letter) => letter,
            _ => bail!("Choose a folder on a drive of this PC, not on the network."),
        },
        _ => bail!("Choose a folder on a drive of this PC."),
    };
    let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!("{}:\\", char::from(letter)))) };
    ensure!(kind != DRIVE_REMOTE && kind != DRIVE_CDROM, "Choose a folder on a drive of this PC, not on the network or a disc.");
    Ok(())
}

fn usable(folder: &Path) -> Result<()> {
    ensure!(folder.is_dir(), "{} was not found", folder.display());
    let probe = folder.join(".nova-check");
    fs::write(&probe, b"nova").and_then(|()| fs::remove_file(&probe)).with_context(|| format!("{} cannot be written to", folder.display()))
}

fn free_space(folder: &Path) -> Result<u64> {
    let mut free = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), None, None)? };
    Ok(free)
}

fn held(root: &Path) -> u64 {
    fn size(path: &Path) -> u64 {
        let Ok(meta) = fs::symlink_metadata(path) else { return 0 };
        if meta.is_dir() { fs::read_dir(path).into_iter().flatten().flatten().map(|e| size(&e.path())).sum() } else { meta.len() }
    }
    KEPT.iter().map(|name| size(&root.join(name))).sum()
}

fn when_free<T>(mut act: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    let started = Instant::now();
    loop {
        match act() {
            Err(e)
                if started.elapsed() < BUSY_FOR
                    && (e.kind() == io::ErrorKind::PermissionDenied
                        || matches!(e.raw_os_error(), Some(SHARING_VIOLATION | LOCK_VIOLATION))) =>
            {
                std::thread::sleep(BUSY_STEP);
            }
            result => return result,
        }
    }
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    usable(from)?;
    fs::create_dir_all(to)?;
    usable(to)?;
    for name in KEPT {
        let source = from.join(name);
        if source.exists() {
            copy_all(&source, &to.join(name))?;
        }
    }
    Ok(())
}

fn copy_all(from: &Path, to: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(from).with_context(|| format!("cannot read {}", from.display()))?;
    if meta.is_symlink() || from.file_name().is_some_and(|n| n == LOCK_FILE) {
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_all(&entry.path(), &to.join(entry.file_name()))?;
        }
        return Ok(());
    }
    let copied = when_free(|| fs::copy(from, to)).with_context(|| format!("{} could not be copied", from.display()))?;
    ensure!(copied == meta.len() && fs::metadata(to)?.len() == copied, "{} was not copied completely", from.display());
    Ok(())
}

fn discard(root: &Path) -> bool {
    let mut clean = true;
    for name in KEPT.into_iter().chain(REBUILT) {
        let path = root.join(name);
        let removed = when_free(|| if path.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) });
        if let Err(e) = removed
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(path = %path.display(), error = %e, "old data not removed yet");
            clean = false;
        }
    }
    if clean {
        let _ = fs::remove_dir(root);
    }
    clean
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let (home, other) = (d.path().join("home"), d.path().join("drive"));
        fs::create_dir_all(home.join("knowledge")).unwrap();
        fs::create_dir_all(home.join("models/search")).unwrap();
        fs::create_dir_all(home.join("logs")).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(home.join("knowledge/notes.txt"), "chai").unwrap();
        fs::write(home.join("models/search/model.onnx"), vec![7; 70_000]).unwrap();
        fs::write(home.join("settings.json"), "{}").unwrap();
        fs::write(home.join("keys.json"), "{}").unwrap();
        fs::write(home.join("logs/nova.log"), "x").unwrap();
        (d, home, other)
    }

    fn open(home: &Path) -> Storage {
        Storage::open(home, Duration::ZERO).unwrap()
    }

    #[test]
    fn everything_moves_and_the_old_copy_goes_away() {
        let (_d, home, other) = filled();
        let first = open(&home);
        assert!(first.view(true).usual);
        assert_eq!(first.request(Some(&other), false).unwrap(), Choice::Ready);
        assert!(Storage::is_moving(&home));
        assert!(home.join("knowledge/notes.txt").exists());

        let after = open(&home);
        let target = other.join(FOLDER);
        assert_eq!(after.root(), target);
        assert_eq!(fs::read_to_string(target.join("knowledge/notes.txt")).unwrap(), "chai");
        assert_eq!(fs::metadata(target.join("models/search/model.onnx")).unwrap().len(), 70_000);
        assert!(target.join("keys.json").exists() && target.join("settings.json").exists());
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
        let view = after.view(true);
        assert!(view.moved && !view.usual && view.free > 0 && view.bytes > 70_000);
        assert!(!after.view(true).moved);

        let again = open(&home);
        assert_eq!(again.root(), target);
        assert!(!again.has_news());
        assert_eq!(again.request(None, false).unwrap(), Choice::Ready);
        let back = open(&home);
        assert_eq!(back.root(), home);
        assert!(home.join("knowledge/notes.txt").exists());
        assert!(!target.exists());
    }

    #[test]
    fn files_that_are_not_ours_are_never_removed() {
        let (_d, home, other) = filled();
        open(&home).request(Some(&other), false).unwrap();
        let target = open(&home).root().to_path_buf();
        fs::write(target.join("my photo.jpg"), "mine").unwrap();
        assert!(forget(&home));
        assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
        assert!(target.join("my photo.jpg").exists());
    }

    #[test]
    fn a_folder_with_nova_data_is_used_only_when_agreed() {
        let (_d, home, other) = filled();
        let target = other.join(FOLDER);
        fs::create_dir_all(target.join("knowledge")).unwrap();
        fs::write(target.join("knowledge/older.txt"), "older").unwrap();
        let storage = open(&home);
        assert_eq!(storage.request(Some(&other), false).unwrap(), Choice::Occupied);
        assert!(!Storage::is_moving(&home));
        assert_eq!(storage.request(Some(&target), true).unwrap(), Choice::Ready);
        assert_eq!(open(&home).root(), target);
        assert!(target.join("knowledge/older.txt").exists());
        assert!(!target.join("knowledge/notes.txt").exists());
        assert!(home.join("knowledge/notes.txt").exists());
    }

    #[test]
    fn a_missing_drive_does_not_stop_nova_and_is_found_again() {
        let (_d, home, other) = filled();
        open(&home).request(Some(&other), false).unwrap();
        let target = open(&home).root().to_path_buf();
        let away = other.join("away");
        fs::rename(&target, &away).unwrap();
        let without = open(&home);
        assert_eq!(without.root(), home);
        assert_eq!(without.view(true).missing.as_deref(), Some(target.to_str().unwrap()));
        fs::rename(&away, &target).unwrap();
        assert_eq!(open(&home).root(), target);
    }

    #[test]
    fn a_failed_move_keeps_the_old_folder() {
        let (_d, home, other) = filled();
        open(&home).request(Some(&other), false).unwrap();
        fs::remove_dir_all(&other).unwrap();
        fs::write(&other, "in the way").unwrap();
        let after = open(&home);
        assert_eq!(after.root(), home);
        assert!(after.view(true).problem.is_some());
        assert!(home.join("knowledge/notes.txt").exists());
        assert!(!Storage::is_moving(&home));
    }

    #[test]
    fn unsuitable_folders_are_refused() {
        let (_d, home, _) = filled();
        let storage = open(&home);
        for bad in [&home.join("knowledge"), Path::new(r"\\server\share"), Path::new("somewhere"), Path::new(r"Q:\nowhere")] {
            assert!(storage.request(Some(bad), false).is_err(), "{}", bad.display());
        }
        assert!(storage.request(None, false).is_err());
        assert!(!Storage::is_moving(&home));
        assert!(!home.join("knowledge").join(FOLDER).exists());
    }
}
