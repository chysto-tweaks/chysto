//! Disk cleanup: files Windows and programs leave behind that nothing needs.
//!
//! Unlike tweaks this is not journaled and cannot be undone: deleted files
//! are gone. Only places that hold throwaway copies are offered, a file in
//! use is skipped, and links to other folders are never followed.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spot {
    /// The user's and Windows' temporary folders.
    Temp,
    /// Updates Windows Update has downloaded; it downloads them again if it needs them.
    UpdateCache,
    /// Copies of updates kept to share with other computers.
    DeliveryOptimization,
    /// Picture previews Explorer draws again when it needs them.
    Thumbnails,
    /// Error reports and memory dumps from crashes.
    CrashReports,
    RecycleBin,
    /// The previous Windows, kept after a major update to go back to it.
    WindowsOld,
}

pub const SPOTS: [Spot; 7] = [
    Spot::Temp,
    Spot::UpdateCache,
    Spot::DeliveryOptimization,
    Spot::Thumbnails,
    Spot::CrashReports,
    Spot::RecycleBin,
    Spot::WindowsOld,
];

/// What the weekly cleanup empties: never the Recycle Bin or Windows.old,
/// where a person may still want something back.
pub const SCHEDULED: [Spot; 5] = [Spot::Temp, Spot::UpdateCache, Spot::DeliveryOptimization, Spot::Thumbnails, Spot::CrashReports];

/// What one spot holds right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Found {
    pub spot: Spot,
    pub bytes: u64,
    pub files: u64,
}

/// What cleaning one spot did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cleaned {
    pub spot: Spot,
    pub freed: u64,
    /// Files left in place, mostly because a program had them open.
    pub skipped: u64,
    /// Why the spot could not be cleaned at all, if it could not.
    pub error: Option<String>,
}

/// Where the cleanup reads and deletes. The real one is in `windows.rs`.
pub trait Cleaner {
    fn scan(&self) -> Vec<Found>;
    fn clean(&mut self, spots: &[Spot]) -> Vec<Cleaned>;
}

/// How old a file has to be before the real cleanup takes it: a program
/// that is running now, an installer above all, may still need it.
pub const MIN_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether a file was last changed at least `min_age` ago.
fn old_enough(meta: &fs::Metadata, min_age: Duration) -> bool {
    min_age.is_zero()
        || meta.modified().ok().and_then(|time| SystemTime::now().duration_since(time).ok()).is_some_and(|age| age >= min_age)
}

/// Size and number of the files in a folder that cleanup would take, its
/// subfolders included.
pub fn measure(folder: &Path, name_starts: Option<&str>, min_age: Duration) -> (u64, u64) {
    let mut total = (0, 0);
    let Ok(entries) = fs::read_dir(folder) else { return total };
    for entry in entries.filter_map(Result::ok) {
        let Ok(meta) = entry.path().symlink_metadata() else { continue };
        if is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            if name_starts.is_none() {
                let (bytes, files) = measure(&entry.path(), None, min_age);
                total.0 += bytes;
                total.1 += files;
            }
        } else if matches(&entry.file_name().to_string_lossy(), name_starts) && old_enough(&meta, min_age) {
            total.0 += meta.len();
            total.1 += 1;
        }
    }
    total
}

/// Deletes what is inside a folder and keeps the folder itself. Returns the
/// bytes freed and the number of files that could not be deleted.
pub fn empty(folder: &Path, name_starts: Option<&str>, min_age: Duration) -> (u64, u64) {
    let mut done = (0, 0);
    let Ok(entries) = fs::read_dir(folder) else { return done };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(meta) = path.symlink_metadata() else { continue };
        if is_link(&meta) {
            continue;
        }
        if meta.is_dir() {
            if name_starts.is_none() {
                let (freed, skipped) = empty(&path, None, min_age);
                done.0 += freed;
                done.1 += skipped;
                // Fails while something is left inside, which is fine.
                let _ = fs::remove_dir(&path);
            }
        } else if matches(&entry.file_name().to_string_lossy(), name_starts) && old_enough(&meta, min_age) {
            if fs::remove_file(&path).is_ok() || clear_read_only(&path) {
                done.0 += meta.len();
            } else {
                done.1 += 1;
            }
        }
    }
    done
}

fn matches(name: &str, name_starts: Option<&str>) -> bool {
    name_starts.is_none_or(|start| name.to_lowercase().starts_with(start))
}

/// A read-only file is deleted once the flag is cleared.
fn clear_read_only(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else { return false };
    let mut permissions = meta.permissions();
    if !permissions.readonly() {
        return false;
    }
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions).is_ok() && fs::remove_file(path).is_ok()
}

/// A symbolic link, a junction or any other pointer to elsewhere.
fn is_link(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Folders, each with an optional start of the file names to take.
pub type Places = Vec<(PathBuf, Option<&'static str>)>;

/// A cleaner over plain folders, for tests and for the folder spots of the real one.
#[derive(Debug, Default)]
pub struct FolderCleaner {
    pub places: Vec<(Spot, Places)>,
    /// Files changed more recently are left alone; zero takes them all.
    pub min_age: Duration,
}

impl Cleaner for FolderCleaner {
    fn scan(&self) -> Vec<Found> {
        self.places
            .iter()
            .map(|(spot, places)| {
                let (bytes, files) = places.iter().fold((0, 0), |(b, f), (folder, start)| {
                    let (bytes, files) = measure(folder, *start, self.min_age);
                    (b + bytes, f + files)
                });
                Found { spot: *spot, bytes, files }
            })
            .collect()
    }

    fn clean(&mut self, spots: &[Spot]) -> Vec<Cleaned> {
        self.places
            .iter()
            .filter(|(spot, _)| spots.contains(spot))
            .map(|(spot, places)| {
                let (freed, skipped) = places.iter().fold((0, 0), |(b, s), (folder, start)| {
                    let (freed, skipped) = empty(folder, *start, self.min_age);
                    (b + freed, s + skipped)
                });
                Cleaned { spot: *spot, freed, skipped, error: None }
            })
            .collect()
    }
}