pub mod add_vn;
pub mod detail;
pub mod dropdown;
pub mod icons;
pub mod library;
pub mod settings;
pub use add_vn::{AddVnForm, NewVN};
pub use detail::DetailView;
pub use dropdown::{Dropdown, DropdownOption};
pub use library::{LibraryView, invalidate_cover_cache, local_path_to_data_url};
pub use settings::SettingsView;

use crate::models::LaunchMode;
use dioxus::html::HasFileData;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PendingAddPayload {
    pub executable_path: Option<String>,
    pub cover_path: Option<String>,
    pub folder_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DroppedFileKind {
    Image(String),
    Executable(String),
    Folder(String),
}

pub fn launch_mode_options() -> Vec<DropdownOption> {
    LaunchMode::available_modes()
        .into_iter()
        .map(|mode| DropdownOption::new(mode.key(), mode.as_str()))
        .collect()
}

pub fn is_image_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif")
    )
}

pub fn is_executable_path(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref(),
        Some("exe" | "bat" | "cmd" | "lnk" | "sh" | "bin" | "appimage")
    )
}

/// Picks the most likely game executable inside a dropped folder.
pub fn find_primary_executable_in_folder(folder: &Path) -> Option<PathBuf> {
    let skip_fragments = [
        "unins",
        "setup",
        "redist",
        "vcredist",
        "dxsetup",
        "crash",
        "updater",
        "config",
        "notification_helper",
    ];
    let folder_name = folder
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    let mut candidates: Vec<(i32, PathBuf)> = Vec::new();
    let entries = fs::read_dir(folder).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && is_executable_path(&path) {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if skip_fragments.iter().any(|frag| stem.contains(frag)) {
                continue;
            }
            let score = if !folder_name.is_empty() && stem == folder_name {
                3
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
            {
                2
            } else {
                1
            };
            candidates.push((score, path));
        } else if path.is_dir()
            && let Ok(sub_entries) = fs::read_dir(&path)
        {
            for sub in sub_entries.flatten() {
                let sub_path = sub.path();
                if sub_path.is_file() && is_executable_path(&sub_path) {
                    let stem = sub_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    if !skip_fragments.iter().any(|frag| stem.contains(frag)) {
                        candidates.push((0, sub_path));
                    }
                }
            }
        }
    }

    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    candidates.into_iter().next().map(|(_, p)| p)
}

pub fn classify_dropped_paths(paths: &[PathBuf]) -> Option<DroppedFileKind> {
    for path in paths {
        if path.is_dir() {
            return Some(DroppedFileKind::Folder(path.to_string_lossy().to_string()));
        }
        if is_image_path(path) {
            return Some(DroppedFileKind::Image(path.to_string_lossy().to_string()));
        }
        if is_executable_path(path) {
            return Some(DroppedFileKind::Executable(path.to_string_lossy().to_string()));
        }
    }
    None
}

pub fn extract_dropped_paths(evt: &dioxus::prelude::DragEvent) -> Vec<PathBuf> {
    evt.data().files().into_iter().map(|f| f.path()).collect()
}

static FILE_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

struct ActiveFileDialogGuard;

impl Drop for ActiveFileDialogGuard {
    fn drop(&mut self) {
        FILE_DIALOG_OPEN.store(false, Ordering::Release);
    }
}

/// Runs a native file or folder dialog asynchronously outside Dioxus event dispatch.
pub fn spawn_file_dialog<Open, Fut, OnPick>(open_dialog: Open, mut on_pick: OnPick)
where
    Open: FnOnce() -> Fut,
    Fut: Future<Output = Option<rfd::FileHandle>> + 'static,
    OnPick: FnMut(PathBuf) + 'static,
{
    if FILE_DIALOG_OPEN
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    let dialog_fut = open_dialog();
    dioxus::prelude::spawn(async move {
        let _guard = ActiveFileDialogGuard;
        if let Some(file) = dialog_fut.await {
            on_pick(file.path().to_path_buf());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_dropped_paths_recognizes_types() {
        let img = PathBuf::from(r"C:\Art\cover.webp");
        let exe = PathBuf::from(r"D:\Games\FataMorgana\FataMorgana.exe");
        assert_eq!(
            classify_dropped_paths(&[img]),
            Some(DroppedFileKind::Image(r"C:\Art\cover.webp".to_string()))
        );
        assert_eq!(
            classify_dropped_paths(&[exe]),
            Some(DroppedFileKind::Executable(
                r"D:\Games\FataMorgana\FataMorgana.exe".to_string()
            ))
        );
        assert_eq!(
            classify_dropped_paths(&[PathBuf::from(r"C:\Docs\readme.txt")]),
            None
        );
    }
}
