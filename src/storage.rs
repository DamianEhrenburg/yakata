use crate::models::{AppSettings, VisualNovel};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::{fs, io};

fn library_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn settings_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

pub fn yakata_data_dir() -> Result<PathBuf, io::Error> {
    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
        && exe_dir.join("portable.txt").exists()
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
    let kakera_dir = data_dir.join("kakera");
    if !yakata_dir.join("library_json").exists() && kakera_dir.join("library_json").exists() {
        let _ = fs::create_dir_all(&yakata_dir);
        let _ = fs::copy(kakera_dir.join("library_json"), yakata_dir.join("library_json"));
        if kakera_dir.join("settings.json").exists() && !yakata_dir.join("settings.json").exists() {
            let _ = fs::copy(kakera_dir.join("settings.json"), yakata_dir.join("settings.json"));
        }
    }
    Ok(yakata_dir)
}

pub fn library_file_path() -> Result<PathBuf, io::Error> {
    Ok(yakata_data_dir()?.join("library_json"))
}

fn parse_library_json(json_text: &str) -> Result<Vec<VisualNovel>, io::Error> {
    serde_json::from_str::<Vec<VisualNovel>>(json_text)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn write_json_atomic(target_path: &Path, json_text: &str) -> Result<(), io::Error> {
    let Some(parent_dir) = target_path.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Target file path has no parent directory",
        ));
    };
    fs::create_dir_all(parent_dir)?;
    let temp_file = target_path.with_extension("tmp");
    fs::write(&temp_file, json_text)?;
    fs::rename(&temp_file, target_path)?;
    Ok(())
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

pub fn export_library_backup(dest_path: &Path, library: &[VisualNovel]) -> Result<(), io::Error> {
    let json_text = serde_json::to_string_pretty(library)?;
    fs::write(dest_path, json_text)?;
    Ok(())
}

pub fn import_library_backup(src_path: &Path) -> Result<Vec<VisualNovel>, io::Error> {
    let json_text = fs::read_to_string(src_path)?;
    let library = parse_library_json(&json_text)?;
    let _guard = library_lock().lock().unwrap_or_else(|e| e.into_inner());
    write_library_unlocked(&library)?;
    Ok(library)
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

        export_library_backup(&backup_path, std::slice::from_ref(&vn)).unwrap();
        let raw = fs::read_to_string(&backup_path).unwrap();
        let restored = parse_library_json(&raw).unwrap();
        assert_eq!(restored, vec![vn]);

        let err = parse_library_json("{ not valid json").unwrap_err();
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
}
