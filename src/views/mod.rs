pub mod add_vn;
pub mod collection_modal;
pub mod detail;
pub mod dropdown;
pub mod icons;
pub mod library;
pub mod settings;
pub use add_vn::{AddTab, AddVnForm, NewVN};
pub use collection_modal::{CollectionModal, CollectionSavePayload};
pub use detail::DetailView;
pub use dropdown::{Dropdown, DropdownOption};
pub use crate::covers::{invalidate_cover_cache, local_path_to_asset_url};
pub use library::{CollectionCardItem, LibraryCardItem, LibraryEntry, LibraryView};
pub use settings::SettingsView;

use crate::models::LaunchMode;
use dioxus::html::HasFileData;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PendingAddPayload {
    pub executable_paths: Vec<String>,
    pub folder_paths: Vec<String>,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DroppedBatch {
    pub folders: Vec<String>,
    pub executables: Vec<String>,
    pub images: Vec<String>,
}

impl DroppedBatch {
    pub fn is_empty(&self) -> bool {
        self.folders.is_empty() && self.executables.is_empty() && self.images.is_empty()
    }
}

pub fn collect_dropped_batch(paths: &[PathBuf]) -> DroppedBatch {
    let mut batch = DroppedBatch::default();
    for path in paths {
        if path.is_dir() {
            batch.folders.push(path.to_string_lossy().to_string());
        } else if is_image_path(path) {
            batch.images.push(path.to_string_lossy().to_string());
        } else if is_executable_path(path) {
            batch.executables.push(path.to_string_lossy().to_string());
        }
    }
    batch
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
        Some("exe" | "bat" | "cmd" | "sh" | "bin" | "appimage")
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedGameFolder {
    pub raw_folder_name: String,
    pub executable_path: String,
    pub cover_path: Option<String>,
}

/// Picks an explicitly named local cover image inside the root of a game folder, if present.
pub fn find_cover_image_in_folder(folder: &Path) -> Option<PathBuf> {
    let preferred_stems = ["cover", "folder", "poster", "boxart", "art", "front", "thumb"];
    let entries = fs::read_dir(folder).ok()?;
    let mut best: Option<(usize, PathBuf)> = None;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_image_path(&path) {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(priority) = preferred_stems.iter().position(|&name| name == stem) else {
            continue;
        };
        let replace = match &best {
            None => true,
            Some((best_priority, best_path)) => {
                priority < *best_priority || (priority == *best_priority && path < *best_path)
            }
        };
        if replace {
            best = Some((priority, path));
        }
    }

    best.map(|(_, path)| path)
}

fn is_technical_game_subdir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || lower.ends_with(".app")
        || matches!(
            lower.as_str(),
            "lib"
                | "bin"
                | "binaries"
                | "renpy"
                | "game"
                | "data"
                | "system"
                | "engine"
                | "win32"
                | "win64"
                | "x86"
                | "x64"
                | "content"
                | "app"
                | "release"
                | "redist"
                | "_commonredist"
                | "directx"
                | "support"
                | "steam_shader_cache"
        )
}

/// Scans immediate subdirectories of `root_folder` for visual novel executables.
/// Falls back to checking `root_folder` itself if no subdirectories contain games.
pub fn scan_game_folders(root_folder: &Path) -> Vec<ScannedGameFolder> {
    let Ok(entries) = fs::read_dir(root_folder) else {
        return Vec::new();
    };

    let mut subdirs: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    subdirs.sort();

    let mut found = Vec::new();
    for dir in subdirs {
        let Some(folder_name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if is_technical_game_subdir(folder_name) {
            continue;
        }
        if let Some(exe) = find_primary_executable_in_folder(&dir) {
            let cover_path =
                find_cover_image_in_folder(&dir).map(|p| p.to_string_lossy().to_string());
            found.push(ScannedGameFolder {
                raw_folder_name: folder_name.to_string(),
                executable_path: exe.to_string_lossy().to_string(),
                cover_path,
            });
        }
    }

    if found.is_empty()
        && let Some(folder_name) = root_folder.file_name().and_then(|n| n.to_str())
        && let Some(exe) = find_primary_executable_in_folder(root_folder)
    {
        let cover_path =
            find_cover_image_in_folder(root_folder).map(|p| p.to_string_lossy().to_string());
        found.push(ScannedGameFolder {
            raw_folder_name: folder_name.to_string(),
            executable_path: exe.to_string_lossy().to_string(),
            cover_path,
        });
    }

    found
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

    let guard = ActiveFileDialogGuard;
    let dialog_fut = open_dialog();
    dioxus::prelude::spawn(async move {
        let _guard = guard;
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

    #[test]
    fn test_scan_game_folders_detects_subdirectories_and_skips_installers() {
        let root = std::env::temp_dir().join(format!(
            "yakata_scan_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let game_a = root.join("Fata Morgana");
        let game_b = root.join("Subarashiki Hibi").join("bin");
        let empty_dir = root.join("Docs");
        fs::create_dir_all(&game_a).unwrap();
        fs::create_dir_all(&game_b).unwrap();
        fs::create_dir_all(&empty_dir).unwrap();

        fs::write(game_a.join("unins000.exe"), b"").unwrap();
        fs::write(game_a.join("Fata Morgana.exe"), b"").unwrap();
        fs::write(game_a.join("cover.png"), b"").unwrap();
        fs::write(game_b.join("SubaHibi.exe"), b"").unwrap();
        fs::write(root.join("Subarashiki Hibi").join("light_banner.jpg"), b"").unwrap();

        let results = scan_game_folders(&root);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].raw_folder_name, "Fata Morgana");
        assert!(results[0].executable_path.ends_with("Fata Morgana.exe"));
        assert!(
            results[0]
                .cover_path
                .as_deref()
                .is_some_and(|p| p.ends_with("cover.png"))
        );
        assert_eq!(results[1].raw_folder_name, "Subarashiki Hibi");
        assert!(results[1].executable_path.ends_with("SubaHibi.exe"));
        assert!(results[1].cover_path.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_scan_game_folders_ignores_renpy_lib_subdir_on_single_game_folder() {
        let root = std::env::temp_dir().join(format!(
            "yakata_renpy_scan_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let game_root = root.join("Sweetest Monster_v18.10.02");
        let renpy_lib = game_root.join("lib").join("windows-i686");
        fs::create_dir_all(&renpy_lib).unwrap();
        fs::write(game_root.join("Sweetest Monster.exe"), b"").unwrap();
        fs::write(renpy_lib.join("Sweetest Monster.exe"), b"").unwrap();

        let results = scan_game_folders(&game_root);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].raw_folder_name, "Sweetest Monster_v18.10.02");
        assert_eq!(
            PathBuf::from(&results[0].executable_path),
            game_root.join("Sweetest Monster.exe")
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn test_collect_dropped_batch_keeps_all_valid_items() {
        let tmp = std::env::temp_dir().join(format!(
            "yakata_batch_drop_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let dir_a = tmp.join("GameA");
        let dir_b = tmp.join("GameB");
        fs::create_dir_all(&dir_a).unwrap();
        fs::create_dir_all(&dir_b).unwrap();

        let real_paths = [
            dir_a,
            dir_b,
            PathBuf::from(r"E:\Games\Dies irae\DiesIrae.exe"),
            PathBuf::from(r"E:\Art\cover.png"),
            PathBuf::from(r"E:\Docs\readme.txt"),
        ];
        let batch = collect_dropped_batch(&real_paths);
        assert_eq!(batch.folders.len(), 2);
        assert_eq!(batch.executables.len(), 1);
        assert_eq!(batch.images.len(), 1);

        let _ = fs::remove_dir_all(&tmp);
    }
}
