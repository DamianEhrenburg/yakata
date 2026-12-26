use crate::models::{AppSettings, Collection, VisualNovel};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::{fs, io};

const MAX_IMPORT_JSON_BYTES: u64 = 32 * 1024 * 1024;
static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);
static LEGACY_MIGRATION_DONE: OnceLock<()> = OnceLock::new();

fn library_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn settings_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn is_portable_install() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("portable.txt").exists()))
        .unwrap_or(false)
}

pub fn yakata_data_dir() -> Result<PathBuf, io::Error> {
    if is_portable_install()
        && let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        let data_dir = exe_dir.join("data");
        fs::create_dir_all(&data_dir)?;
        return Ok(data_dir);
    }

    let data_dir = match dirs::data_dir() {
        Some(path) => path,
        None => {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Could not find an app data directory",
            ));
        }
    };
    let yakata_dir = data_dir.join("yakata");
    LEGACY_MIGRATION_DONE.get_or_init(|| {
        let kakera_dir = data_dir.join("kakera");
        if !yakata_dir.join("library_json").exists() && kakera_dir.join("library_json").exists() {
            let _ = fs::create_dir_all(&yakata_dir);
            let _ = fs::copy(
                kakera_dir.join("library_json"),
                yakata_dir.join("library_json"),
            );
            if kakera_dir.join("settings.json").exists()
                && !yakata_dir.join("settings.json").exists()
            {
                let _ = fs::copy(
                    kakera_dir.join("settings.json"),
                    yakata_dir.join("settings.json"),
                );
            }
        }
    });
    fs::create_dir_all(&yakata_dir)?;
    Ok(yakata_dir)
}

pub fn library_file_path() -> Result<PathBuf, io::Error> {
    Ok(yakata_data_dir()?.join("library_json"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct LibraryBackupBundle {
    version: u32,
    novels: Vec<VisualNovel>,
    #[serde(default)]
    collections: Vec<Collection>,
}

fn parse_library_json(json_text: &str) -> Result<Vec<VisualNovel>, io::Error> {
    serde_json::from_str::<Vec<VisualNovel>>(json_text)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn parse_backup_json(json_text: &str) -> Result<(Vec<VisualNovel>, Option<Vec<Collection>>), io::Error> {
    let trimmed = json_text.trim_start();
    if trimmed.starts_with('[') {
        let novels = parse_library_json(json_text)?;
        return Ok((novels, None));
    }
    let bundle = serde_json::from_str::<LibraryBackupBundle>(json_text)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok((bundle.novels, Some(bundle.collections)))
}

fn normalize_imported_collections(
    collections: &mut [Collection],
    valid_vn_ids: &HashSet<u64>,
) {
    let mut used_ids = HashSet::with_capacity(collections.len());
    let mut next_fallback = 1u64;
    for col in collections.iter() {
        if col.id != 0 && col.id != u64::MAX {
            used_ids.insert(col.id);
        }
    }
    let mut seen_ids = HashSet::with_capacity(collections.len());
    for col in collections.iter_mut() {
        if col.id == 0 || col.id == u64::MAX || !seen_ids.insert(col.id) {
            while used_ids.contains(&next_fallback) {
                next_fallback = next_fallback.saturating_add(1);
            }
            col.id = next_fallback;
            used_ids.insert(next_fallback);
            seen_ids.insert(next_fallback);
        }
        let trimmed = col.name.trim();
        if trimmed.is_empty() {
            col.name = "Untitled collection".to_string();
        } else if trimmed.len() != col.name.len() {
            col.name = trimmed.to_string();
        }
        clean_opt_string(&mut col.cover_path);
        let mut seen_vns = HashSet::with_capacity(col.vn_ids.len());
        col.vn_ids
            .retain(|id| valid_vn_ids.contains(id) && seen_vns.insert(*id));
    }
}

fn write_json_atomic(target_path: &Path, json_text: &str) -> Result<(), io::Error> {
    let Some(parent_dir) = target_path.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Target file path has no parent directory",
        ));
    };
    fs::create_dir_all(parent_dir)?;
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let base_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data");
    let temp_file = parent_dir.join(format!("{base_name}.{}.{seq}.tmp", std::process::id()));

    let write_res = (|| -> Result<(), io::Error> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_file)?;
        file.write_all(json_text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp_file, target_path)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&temp_file);
        return Err(err);
    }
    Ok(())
}

fn clean_opt_string(opt: &mut Option<String>) {
    if let Some(val) = opt {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            *opt = None;
        } else if trimmed.len() != val.len() {
            *val = trimmed.to_string();
        }
    }
}

pub fn normalize_imported_library(library: &mut [VisualNovel]) {
    let mut used_ids = HashSet::with_capacity(library.len());
    let mut next_fallback = 1u64;
    for vn in library.iter() {
        if vn.id != 0 && vn.id != u64::MAX {
            used_ids.insert(vn.id);
        }
    }
    for vn in library.iter_mut() {
        if vn.id == 0 || vn.id == u64::MAX {
            while used_ids.contains(&next_fallback) {
                next_fallback = next_fallback.saturating_add(1);
            }
            vn.id = next_fallback;
            used_ids.insert(next_fallback);
        }
        let trimmed_title = vn.title.trim();
        if trimmed_title.is_empty() {
            vn.title = "Untitled".to_string();
        } else if trimmed_title.len() != vn.title.len() {
            vn.title = trimmed_title.to_string();
        }
        vn.rating = vn.rating.map(|r| r.clamp(1, 10));
        clean_opt_string(&mut vn.cover_url);
        clean_opt_string(&mut vn.cover_path);
        clean_opt_string(&mut vn.executable_path);
        clean_opt_string(&mut vn.game_folder);
        for session in &mut vn.play_sessions {
            session.vn_id = vn.id;
        }
    }
    let mut seen_ids = HashSet::with_capacity(library.len());
    for vn in library.iter_mut() {
        if !seen_ids.insert(vn.id) {
            while seen_ids.contains(&next_fallback) || used_ids.contains(&next_fallback) {
                next_fallback = next_fallback.saturating_add(1);
            }
            vn.id = next_fallback;
            seen_ids.insert(vn.id);
            for session in &mut vn.play_sessions {
                session.vn_id = vn.id;
            }
        }
    }
}

fn read_library_unlocked() -> Result<Vec<VisualNovel>, io::Error> {
    let library_file = library_file_path()?;
    let json_text = match fs::read_to_string(&library_file) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() == io::ErrorKind::NotFound {
                return Ok(Vec::new());
            }
            return Err(error);
        }
    };
    parse_library_json(&json_text)
}

fn write_library_unlocked(library: &[VisualNovel]) -> Result<(), io::Error> {
    let library_file = library_file_path()?;
    let json_text = serde_json::to_string_pretty(library)?;
    write_json_atomic(&library_file, &json_text)
}

pub fn load_library() -> Result<Vec<VisualNovel>, io::Error> {
    let _guard = library_lock().lock().unwrap_or_else(|e| e.into_inner());
    read_library_unlocked()
}

pub fn save_library(library: Vec<VisualNovel>) -> Result<(), io::Error> {
    let _guard = library_lock().lock().unwrap_or_else(|e| e.into_inner());
    write_library_unlocked(&library)
}

pub fn export_library_backup(
    dest_path: &Path,
    library: &[VisualNovel],
    collections: &[Collection],
) -> Result<(), io::Error> {
    let bundle = LibraryBackupBundle {
        version: 2,
        novels: library.to_vec(),
        collections: collections.to_vec(),
    };
    let json_text = serde_json::to_string_pretty(&bundle)?;
    write_json_atomic(dest_path, &json_text)
}

pub fn import_library_backup(
    src_path: &Path,
) -> Result<(Vec<VisualNovel>, Option<Vec<Collection>>), io::Error> {
    let meta = fs::metadata(src_path)?;
    if meta.len() > MAX_IMPORT_JSON_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Backup file exceeds 32 MB size limit",
        ));
    }
    let json_text = fs::read_to_string(src_path)?;
    let (mut library, mut collections) = parse_backup_json(&json_text)?;
    normalize_imported_library(&mut library);
    let valid_ids: HashSet<u64> = library.iter().map(|vn| vn.id).collect();
    if let Some(ref mut cols) = collections {
        normalize_imported_collections(cols, &valid_ids);
    }
    let _guard = library_lock().lock().unwrap_or_else(|e| e.into_inner());
    write_library_unlocked(&library)?;
    Ok((library, collections))
}

pub fn settings_file_path() -> Result<PathBuf, io::Error> {
    Ok(yakata_data_dir()?.join("settings.json"))
}

pub fn load_settings() -> Result<AppSettings, io::Error> {
    let _guard = settings_lock().lock().unwrap_or_else(|e| e.into_inner());
    let settings_file = settings_file_path()?;
    let json_text = match fs::read_to_string(&settings_file) {
        Ok(text) => text,
        Err(error) => {
            if error.kind() == io::ErrorKind::NotFound {
                return Ok(AppSettings::default());
            }
            return Err(error);
        }
    };
    let settings = match serde_json::from_str::<AppSettings>(&json_text) {
        Ok(settings) => settings,
        Err(error) => {
            return Err(io::Error::new(io::ErrorKind::InvalidData, error));
        }
    };
    Ok(settings)
}

pub fn save_settings(settings: AppSettings) -> Result<(), io::Error> {
    let _guard = settings_lock().lock().unwrap_or_else(|e| e.into_inner());
    let settings_file = settings_file_path()?;
    let json_text = serde_json::to_string_pretty(&settings)?;
    write_json_atomic(&settings_file, &json_text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LaunchMode, NovelStatus, PlaySession, StoryRoute};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yakata_{name}_{}_{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_export_backup_roundtrip_preserves_fields() {
        let dir = temp_test_dir("backup_roundtrip");
        let backup_path = dir.join("backup.json");

        let vn = VisualNovel {
            id: 42,
            title: "Fata Morgana".to_string(),
            cover_url: Some("https://t.vndb.org/cv/12/123.jpg".to_string()),
            cover_path: Some(r"C:\Games\Fata\cover.jpg".to_string()),
            description: Some("A gothic tale.".to_string()),
            is_favourite: true,
            tags: vec!["Drama".to_string(), "Mystery".to_string()],
            executable_path: Some(r"C:\Games\Fata\game.exe".to_string()),
            game_folder: Some(r"C:\Games\Fata".to_string()),
            launch_mode: LaunchMode::Steam,
            steam_app_id: Some(303310),
            wine_binary: Some("/usr/bin/wine".to_string()),
            wine_prefix: Some("/home/user/.wine".to_string()),
            wine_locale: Some("ja_JP.UTF-8".to_string()),
            proton_path: Some("/opt/proton".to_string()),
            umu_game_id: "umu-303310".to_string(),
            launch_arguments: "--fullscreen".to_string(),
            launch_environment: "WINEDLLOVERRIDES=d3d9=n,b".to_string(),
            notes: "True end next".to_string(),
            routes: vec![StoryRoute {
                name: "Door 1".to_string(),
                completed: true,
                notes: Some("Done".to_string()),
            }],
            active_route: Some("Door 2".to_string()),
            play_sessions: vec![PlaySession {
                vn_id: 42,
                started_at: "2026-11-28T10:00:00Z".to_string(),
                duration_seconds: 3600,
                notes: Some("First session".to_string()),
            }],
            status: Some(NovelStatus::Reading),
            rating: Some(10),
            vndb_id: Some("v12402".to_string()),
            released: Some("2012-12-31".to_string()),
            developer: Some("Novectacle".to_string()),
            vndb_length_minutes: Some(2100),
            run_with_locale_emulator: true,
            is_nsfw: false,
        };

        let col = Collection {
            id: 1,
            name: "Fata Morgana".to_string(),
            collapse_in_all: true,
            cover_path: None,
            vn_ids: vec![42],
        };

        export_library_backup(&backup_path, std::slice::from_ref(&vn), std::slice::from_ref(&col))
            .unwrap();
        let raw = fs::read_to_string(&backup_path).unwrap();
        let (restored, restored_cols) = parse_backup_json(&raw).unwrap();
        assert_eq!(restored, vec![vn.clone()]);
        assert_eq!(restored_cols, Some(vec![col]));

        // Legacy v1 array backup still parses cleanly
        let legacy_json = serde_json::to_string(&vec![vn.clone()]).unwrap();
        let (legacy_novels, legacy_cols) = parse_backup_json(&legacy_json).unwrap();
        assert_eq!(legacy_novels, vec![vn]);
        assert_eq!(legacy_cols, None);

        let err = parse_backup_json("{ not valid json").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_write_json_atomic_overwrites_existing_file() {
        let dir = temp_test_dir("atomic_write");
        let target = dir.join("nested").join("library.json");

        write_json_atomic(&target, "[]").unwrap();
        write_json_atomic(&target, "[1, 2]").unwrap();

        assert_eq!(fs::read_to_string(&target).unwrap(), "[1, 2]");
        assert!(!target.with_extension("tmp").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_normalize_imported_library_fixes_duplicates_max_id_and_rating() {
        let base = VisualNovel {
            id: 5,
            title: "  Novel A  ".to_string(),
            cover_url: Some("   ".to_string()),
            cover_path: None,
            description: None,
            is_favourite: false,
            tags: Vec::new(),
            executable_path: Some("".to_string()),
            game_folder: None,
            launch_mode: LaunchMode::Native,
            steam_app_id: None,
            wine_binary: None,
            wine_prefix: None,
            wine_locale: None,
            proton_path: None,
            umu_game_id: String::new(),
            launch_arguments: String::new(),
            launch_environment: String::new(),
            notes: String::new(),
            routes: Vec::new(),
            active_route: None,
            play_sessions: Vec::new(),
            status: None,
            rating: Some(25),
            vndb_id: None,
            released: None,
            developer: None,
            vndb_length_minutes: None,
            run_with_locale_emulator: false,
            is_nsfw: false,
        };
        let mut dup = base.clone();
        dup.title = "  ".to_string();
        let mut max_vn = base.clone();
        max_vn.id = u64::MAX;

        let mut list = vec![base, dup, max_vn];
        normalize_imported_library(&mut list);

        let ids: HashSet<u64> = list.iter().map(|v| v.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(!ids.contains(&u64::MAX));
        assert_eq!(list[0].title, "Novel A");
        assert_eq!(list[0].cover_url, None);
        assert_eq!(list[0].executable_path, None);
        assert_eq!(list[0].rating, Some(10));
        assert_eq!(list[1].title, "Untitled");
    }

    #[test]
    fn test_normalize_imported_collections_fixes_ids_names_and_members() {
        let valid_vns: HashSet<u64> = [10, 20].into_iter().collect();
        let mut cols = vec![
            Collection {
                id: 0,
                name: "  Higurashi  ".to_string(),
                collapse_in_all: true,
                cover_path: Some("   ".to_string()),
                vn_ids: vec![10, 999, 10, 20],
            },
            Collection {
                id: u64::MAX,
                name: "   ".to_string(),
                collapse_in_all: false,
                cover_path: Some("  C:/cover.png  ".to_string()),
                vn_ids: vec![20],
            },
            Collection {
                id: 1,
                name: "Duplicate ID".to_string(),
                collapse_in_all: true,
                cover_path: None,
                vn_ids: vec![10],
            },
        ];

        normalize_imported_collections(&mut cols, &valid_vns);

        let ids: HashSet<u64> = cols.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), 3);
        assert!(!ids.contains(&0));
        assert!(!ids.contains(&u64::MAX));
        assert_eq!(cols[0].name, "Higurashi");
        assert_eq!(cols[0].cover_path, None);
        assert_eq!(cols[0].vn_ids, vec![10, 20]);
        assert_eq!(cols[1].name, "Untitled collection");
        assert_eq!(cols[1].cover_path.as_deref(), Some("C:/cover.png"));
    }
}
