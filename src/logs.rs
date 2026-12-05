use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static LOG_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn launch_logs_dir() -> Result<PathBuf, io::Error> {
    let logs_dir = crate::storage::yakata_data_dir()?.join("logs");
    fs::create_dir_all(&logs_dir)?;
    Ok(logs_dir)
}

pub fn latest_launch_log_path() -> Result<PathBuf, io::Error> {
    Ok(launch_logs_dir()?.join("latest.log"))
}

pub fn update_latest_launch_log(log_path: &Path) -> Result<(), io::Error> {
    let latest_log = latest_launch_log_path()?;
    let seq = LOG_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_log = latest_log.with_extension(format!("{}.{seq}.tmp", std::process::id()));
    let res = (|| -> Result<(), io::Error> {
        fs::copy(log_path, &temp_log)?;
        fs::rename(&temp_log, &latest_log)?;
        Ok(())
    })();
    if res.is_err() {
        let _ = fs::remove_file(&temp_log);
    }
    res
}

pub fn new_launch_log_path(vn_id: u64, vn_title: String) -> Result<PathBuf, io::Error> {
    let logs_dir = launch_logs_dir()?;
    prune_old_launch_logs(&logs_dir, 49);
    let timestamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let safe_title = safe_filename(vn_title);
    Ok(logs_dir.join(format!("{timestamp}-vn-{vn_id}-{safe_title}.log")))
}

fn prune_old_launch_logs(logs_dir: &Path, keep_count: usize) {
    let Ok(entries) = fs::read_dir(logs_dir) else {
        return;
    };
    let mut logs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()) == Some("log")
                && p.file_name().and_then(|n| n.to_str()) != Some("latest.log")
        })
        .collect();
    if logs.len() <= keep_count {
        return;
    }
    logs.sort();
    let remove_count = logs.len() - keep_count;
    for path in logs.into_iter().take(remove_count) {
        let _ = fs::remove_file(path);
    }
}

fn safe_filename(title: String) -> String {
    let mut safe = String::new();
    for character in title.chars().take(48) {
        if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
            safe.push(character);
        } else if character.is_whitespace() {
            safe.push('-');
        } else {
            safe.push('_');
        }
    }
    if safe.is_empty() {
        "untitled".to_string()
    } else {
        safe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safe_filename() {
        assert_eq!(safe_filename("Hello World".to_string()), "Hello-World");
        assert_eq!(safe_filename("Fate/stay night (魔法使い)".to_string()), "Fate_stay-night-______");

        let long_title = "a".repeat(100);
        let result = safe_filename(long_title);
        assert_eq!(result.len(), 48);
        assert_eq!(result, "a".repeat(48));

        assert_eq!(safe_filename("".to_string()), "untitled");
    }
}
