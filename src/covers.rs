use crate::storage::yakata_data_dir;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoverCacheStats {
    pub file_count: usize,
    pub total_bytes: u64,
    pub unused_count: usize,
    pub unused_bytes: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoverCacheClearResult {
    pub removed_count: usize,
    pub freed_bytes: u64,
}

pub fn cover_cache_dir() -> Result<PathBuf, io::Error> {
    let cache_dir = yakata_data_dir()?.join("covers");
    fs::create_dir_all(&cache_dir)?;
    Ok(cache_dir)
}

pub async fn cache_cover_image(
    vn_id: u64,
    cover_url: String,
) -> Result<String, Box<dyn std::error::Error>> {
    let cache_dir = cover_cache_dir()?;
    let cover_file = cache_dir.join(format!("{vn_id}.jpg"));
    let client = crate::vndb::http_client();
    let image_bytes = client
        .get(cover_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    let temp_file = cover_file.with_extension("tmp");
    fs::write(&temp_file, image_bytes)?;
    fs::rename(&temp_file, &cover_file)?;
    Ok(cover_file.to_string_lossy().to_string())
}

pub fn format_byte_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

pub fn cover_cache_stats(active_paths: &[String]) -> CoverCacheStats {
    let Ok(cache_dir) = cover_cache_dir() else {
        return CoverCacheStats::default();
    };
    collect_cover_cache_stats_in(&cache_dir, active_paths)
}

pub fn clear_unused_cached_covers(
    active_paths: &[String],
) -> Result<(CoverCacheClearResult, Vec<PathBuf>), io::Error> {
    let cache_dir = cover_cache_dir()?;
    clear_unused_cached_covers_in(&cache_dir, active_paths)
}

fn normalized_active_set(active_paths: &[String]) -> HashSet<PathBuf> {
    active_paths
        .iter()
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| {
            let p = Path::new(raw);
            p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
        })
        .collect()
}

fn scan_cover_cache_entries(
    cache_dir: &Path,
    active_paths: &[String],
) -> Result<(CoverCacheStats, Vec<(PathBuf, u64)>), io::Error> {
    let entries = fs::read_dir(cache_dir)?;
    let active = normalized_active_set(active_paths);
    let mut stats = CoverCacheStats::default();
    let mut unused = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let size = meta.len();
        stats.file_count += 1;
        stats.total_bytes += size;

        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !active.contains(&canonical) {
            stats.unused_count += 1;
            stats.unused_bytes += size;
            unused.push((path, size));
        }
    }

    Ok((stats, unused))
}

fn collect_cover_cache_stats_in(cache_dir: &Path, active_paths: &[String]) -> CoverCacheStats {
    scan_cover_cache_entries(cache_dir, active_paths)
        .map(|(stats, _)| stats)
        .unwrap_or_default()
}

fn clear_unused_cached_covers_in(
    cache_dir: &Path,
    active_paths: &[String],
) -> Result<(CoverCacheClearResult, Vec<PathBuf>), io::Error> {
    let (_, unused) = scan_cover_cache_entries(cache_dir, active_paths)?;
    let mut result = CoverCacheClearResult::default();
    let mut removed_paths = Vec::new();

    for (path, size) in unused {
        if fs::remove_file(&path).is_ok() {
            result.removed_count += 1;
            result.freed_bytes += size;
            removed_paths.push(path);
        }
    }

    Ok((result, removed_paths))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_cache_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("yakata_{name}_{}_{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_format_byte_size_units() {
        assert_eq!(format_byte_size(0), "0 B");
        assert_eq!(format_byte_size(512), "512 B");
        assert_eq!(format_byte_size(1536), "1.5 KB");
        assert_eq!(format_byte_size(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn test_cover_cache_stats_and_prune_keeps_active_files() {
        let root = temp_cache_dir("cover_prune");
        let cache = root.join("covers");
        let external = root.join("custom");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(&external).unwrap();

        let active_cached = cache.join("1.jpg");
        let stale_cached = cache.join("2.jpg");
        let external_file = external.join("custom.png");
        fs::write(&active_cached, vec![1u8; 400]).unwrap();
        fs::write(&stale_cached, vec![2u8; 600]).unwrap();
        fs::write(&external_file, vec![3u8; 800]).unwrap();

        let active = vec![
            active_cached.to_string_lossy().to_string(),
            external_file.to_string_lossy().to_string(),
        ];

        let before = collect_cover_cache_stats_in(&cache, &active);
        assert_eq!(
            before,
            CoverCacheStats {
                file_count: 2,
                total_bytes: 1000,
                unused_count: 1,
                unused_bytes: 600,
            }
        );

        let (cleared, removed) = clear_unused_cached_covers_in(&cache, &active).unwrap();
        assert_eq!(cleared.removed_count, 1);
        assert_eq!(cleared.freed_bytes, 600);
        assert_eq!(removed.len(), 1);
        assert!(active_cached.exists());
        assert!(!stale_cached.exists());
        assert!(external_file.exists());

        let after = collect_cover_cache_stats_in(&cache, &active);
        assert_eq!(after.file_count, 1);
        assert_eq!(after.unused_count, 0);

        let _ = fs::remove_dir_all(&root);
    }
}
