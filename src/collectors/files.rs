use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Instant;
use walkdir::WalkDir;

use crate::model::{FileEntry, FileScanResult, FileSort, ScanStatus};

#[derive(Debug, Clone)]
pub enum FileScanMsg {
    Progress {
        scan_id: u64,
        files_seen: usize,
        dirs_seen: usize,
        bytes_seen: u64,
    },
    Finished {
        scan_id: u64,
        result: FileScanResult,
    },
}

pub fn spawn_file_scan(
    scan_id: u64,
    root: PathBuf,
    include_hidden: bool,
    max_entries: usize,
    cancel: Arc<AtomicBool>,
    tx: Sender<FileScanMsg>,
) {
    std::thread::spawn(move || {
        let start = Instant::now();
        let mut entries: Vec<FileEntry> = Vec::with_capacity(4096);
        let mut total_bytes = 0u64;
        let mut total_files = 0usize;
        let mut total_dirs = 0usize;
        let mut skipped_errors = 0usize;

        let walker = WalkDir::new(&root)
            .follow_links(false)
            .same_file_system(true)
            .into_iter()
            .filter_entry(|e| {
                if cancel.load(Ordering::Relaxed) {
                    return false;
                }
                let p = e.path();
                if p == root {
                    return true;
                }
                if !include_hidden {
                    if let Some(name) = e.file_name().to_str() {
                        if name.starts_with('.') {
                            return false;
                        }
                    }
                }
                !is_virtual_or_loop_path(p)
            });

        for item in walker {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            match item {
                Ok(entry) => {
                    if entry.path() == root {
                        continue;
                    }
                    let ft = entry.file_type();
                    if ft.is_dir() {
                        total_dirs += 1;
                    } else if ft.is_file() {
                        total_files += 1;
                        match entry.metadata() {
                            Ok(meta) => {
                                let size = meta.len();
                                total_bytes = total_bytes.saturating_add(size);
                                let name = entry.file_name().to_string_lossy().to_string();
                                let ext = entry
                                    .path()
                                    .extension()
                                    .map(|e| e.to_string_lossy().to_ascii_lowercase())
                                    .unwrap_or_default();
                                entries.push(FileEntry {
                                    name,
                                    path: entry.path().to_path_buf(),
                                    size_bytes: size,
                                    is_dir: false,
                                    modified: meta.modified().ok(),
                                    extension: ext,
                                });
                            }
                            Err(_) => skipped_errors += 1,
                        }
                    }

                    if (total_files + total_dirs) % 1000 == 0 {
                        let _ = tx.send(FileScanMsg::Progress {
                            scan_id,
                            files_seen: total_files,
                            dirs_seen: total_dirs,
                            bytes_seen: total_bytes,
                        });
                    }
                }
                Err(_) => skipped_errors += 1,
            }
        }

        // Default sort largest-first and cap stored entries for snappy UI rendering
        sort_file_entries(&mut entries, FileSort::SizeDesc);
        if entries.len() > max_entries {
            entries.truncate(max_entries);
        }

        let result = FileScanResult {
            root,
            entries,
            total_bytes,
            total_files,
            total_dirs,
            status: ScanStatus::Complete {
                elapsed: start.elapsed(),
                skipped_errors,
            },
        };
        let _ = tx.send(FileScanMsg::Finished { scan_id, result });
    });
}

pub fn sort_file_entries(entries: &mut [FileEntry], sort: FileSort) {
    match sort {
        FileSort::SizeDesc => entries.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes)),
        FileSort::SizeAsc => entries.sort_by(|a, b| a.size_bytes.cmp(&b.size_bytes)),
        FileSort::NameAsc => entries.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        }),
        FileSort::ModifiedDesc => entries.sort_by(|a, b| b.modified.cmp(&a.modified)),
    }
}

fn is_virtual_or_loop_path(path: &Path) -> bool {
    let s = path.to_string_lossy();
    #[cfg(target_os = "linux")]
    {
        if s == "/proc" || s == "/sys" || s == "/dev" || s == "/run" {
            return true;
        }
    }
    #[cfg(target_os = "macos")]
    {
        if s == "/dev" || s == "/System/Volumes/Data" || s == "/System/Volumes/Preboot" {
            return true;
        }
    }
    let _ = s;
    false
}

pub fn default_scan_root() -> PathBuf {
    std::env::current_dir()
        .or_else(|_| std::env::var("HOME").map(PathBuf::from))
        .unwrap_or_else(|_| PathBuf::from("/"))
}

pub fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sort_file_entries_by_size() {
        let mut items = vec![
            FileEntry {
                name: "small.txt".into(),
                path: PathBuf::from("small.txt"),
                size_bytes: 100,
                is_dir: false,
                modified: None,
                extension: "txt".into(),
            },
            FileEntry {
                name: "huge.bin".into(),
                path: PathBuf::from("huge.bin"),
                size_bytes: 5_000_000,
                is_dir: false,
                modified: None,
                extension: "bin".into(),
            },
            FileEntry {
                name: "med.log".into(),
                path: PathBuf::from("med.log"),
                size_bytes: 10_000,
                is_dir: false,
                modified: None,
                extension: "log".into(),
            },
        ];
        sort_file_entries(&mut items, FileSort::SizeDesc);
        assert_eq!(items[0].name, "huge.bin");
        assert_eq!(items[1].name, "med.log");
        assert_eq!(items[2].name, "small.txt");

        sort_file_entries(&mut items, FileSort::SizeAsc);
        assert_eq!(items[0].name, "small.txt");
    }
}
