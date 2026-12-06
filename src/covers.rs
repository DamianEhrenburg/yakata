use crate::storage::yakata_data_dir;
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};

const MAX_LOCAL_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_COVER_DOWNLOAD_BYTES: usize = 15 * 1024 * 1024;

static COVER_TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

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

fn cover_revisions() -> &'static Mutex<HashMap<String, u64>> {
    static REVISIONS: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();
    REVISIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn allowed_image_paths() -> &'static RwLock<HashSet<String>> {
    static ALLOWED: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();
    ALLOWED.get_or_init(|| RwLock::new(HashSet::new()))
}

fn cover_download_locks() -> &'static Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>> {
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
    LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn cover_cache_stem(cover_url: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in cover_url.trim().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("url_{hash:016x}")
}

pub fn is_unc_path(path: &Path) -> bool {
    path.components().any(|component| {
        matches!(
            component,
            Component::Prefix(prefix)
                if matches!(prefix.kind(), Prefix::UNC(_, _) | Prefix::VerbatimUNC(_, _))
        )
    })
}

fn normalize_allowlist_key(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let raw = resolved.to_string_lossy();
    let stripped = if cfg!(target_os = "windows") {
        raw.strip_prefix(r"\\?\").unwrap_or(&raw)
    } else {
        &raw
    };
    if cfg!(target_os = "windows") {
        stripped.to_lowercase()
    } else {
        stripped.to_string()
    }
}

pub fn register_allowed_image_path(path: &Path) {
    if is_unc_path(path) {
        return;
    }
    let key = normalize_allowlist_key(path);
    if !key.is_empty()
        && let Ok(mut guard) = allowed_image_paths().write()
    {
        guard.insert(key);
    }
}

fn is_allowed_image_path(path: &Path) -> bool {
    let key = normalize_allowlist_key(path);
    allowed_image_paths()
        .read()
        .is_ok_and(|guard| guard.contains(&key))
}

pub fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

pub fn invalidate_cover_cache(path: &str) {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut map) = cover_revisions().lock() {
        let rev = map.entry(trimmed.to_string()).or_insert(0);
        *rev = rev.saturating_add(1);
    }
}

pub fn local_path_to_asset_url(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let p = Path::new(trimmed);
    if is_unc_path(p) {
        return None;
    }
    register_allowed_image_path(p);

    let encoded = crate::system::percent_encode(trimmed);
    let rev = cover_revisions()
        .lock()
        .ok()
        .and_then(|map| map.get(trimmed).copied())
        .unwrap_or(0);
    #[cfg(target_os = "windows")]
    {
        Some(format!("http://yakata.localhost/local?path={encoded}&v={rev}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Some(format!("yakata://localhost/local?path={encoded}&v={rev}"))
    }
}

pub fn validate_and_read_local_image(path_str: &str) -> Result<(Vec<u8>, &'static str), u16> {
    let path = Path::new(path_str.trim());
    if is_unc_path(path) {
        return Err(403);
    }
    let meta = fs::symlink_metadata(path).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => 404u16,
        io::ErrorKind::PermissionDenied => 403u16,
        _ => 404u16,
    })?;
    if meta.file_type().is_symlink() {
        return Err(403);
    }
    if !meta.is_file() {
        return Err(404);
    }
    if meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err(413);
    }

    let canonical = fs::canonicalize(path).map_err(|_| 404u16)?;
    if is_unc_path(&canonical) {
        return Err(403);
    }

    let in_cover_cache = cover_cache_dir()
        .ok()
        .and_then(|dir| fs::canonicalize(dir).ok())
        .is_some_and(|canon_dir| canonical.starts_with(&canon_dir));
    if !in_cover_cache && !is_allowed_image_path(&canonical) && !is_allowed_image_path(path) {
        return Err(403);
    }

    let bytes = fs::read(&canonical).map_err(|_| 404u16)?;
    let mime = detect_image_mime(&bytes).ok_or(415u16)?;
    Ok((bytes, mime))
}

pub fn is_safe_cover_download_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() {
        return false;
    }
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port
            .strip_prefix('[')
            .and_then(|s| s.split(']').next())
            .unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    if host.is_empty() {
        return false;
    }
    let lower = host.to_ascii_lowercase();
    if lower == "localhost" || lower.ends_with(".localhost") || lower.ends_with(".local") {
        return false;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                !(v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
                    || v4.is_multicast())
            }
            IpAddr::V6(v6) => {
                let first = v6.segments()[0];
                let is_unique_local = (first & 0xfe00) == 0xfc00;
                let is_link_local = (first & 0xffc0) == 0xfe80;
                !(v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_multicast()
                    || is_unique_local
                    || is_link_local)
            }
        };
    }
    true
}

pub fn cover_cache_dir() -> Result<PathBuf, io::Error> {
    let cache_dir = yakata_data_dir()?.join("covers");
    fs::create_dir_all(&cache_dir)?;
    Ok(cache_dir)
}

pub fn find_cached_cover_for_url(cover_url: &str) -> Option<PathBuf> {
    let trimmed = cover_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cache_dir = cover_cache_dir().ok()?;
    let stem = cover_cache_stem(trimmed);
    for ext in ["jpg", "png", "webp", "gif", "bmp"] {
        let candidate = cache_dir.join(format!("{stem}.{ext}"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub async fn cache_cover_image(
    cover_url: String,
    force_refresh: bool,
) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
    if !is_safe_cover_download_url(&cover_url) {
        return Err("Unsupported or unsafe cover URL".into());
    }

    let stem = cover_cache_stem(&cover_url);
    let id_lock = {
        let mut map = cover_download_locks()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        Arc::clone(
            map.entry(stem.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        )
    };
    let _per_id_guard = id_lock.lock().await;

    if !force_refresh
        && let Some(existing) = find_cached_cover_for_url(&cover_url)
    {
        register_allowed_image_path(&existing);
        return Ok(existing.to_string_lossy().to_string());
    }

    let client = crate::vndb::http_client();
    let mut response = client.get(cover_url).send().await?.error_for_status()?;
    if let Some(len) = response.content_length()
        && len > MAX_COVER_DOWNLOAD_BYTES as u64
    {
        return Err("Cover image exceeds maximum allowed size".into());
    }

    let mut image_bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if image_bytes.len().saturating_add(chunk.len()) > MAX_COVER_DOWNLOAD_BYTES {
            return Err("Cover image exceeds maximum allowed size".into());
        }
        image_bytes.extend_from_slice(&chunk);
    }

    let mime = detect_image_mime(&image_bytes).ok_or("Downloaded file is not a supported image")?;
    let ext = match mime {
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        _ => "jpg",
    };

    let saved_path = tokio::task::spawn_blocking(move || -> Result<PathBuf, io::Error> {
        let cache_dir = cover_cache_dir()?;
        let cover_file = cache_dir.join(format!("{stem}.{ext}"));
        let seq = COVER_TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let temp_file = cache_dir.join(format!("{stem}.{}.{seq}.tmp", std::process::id()));

        let write_result = (|| -> io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_file)?;
            file.write_all(&image_bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_file, &cover_file)?;
            Ok(())
        })();

        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp_file);
            return Err(err);
        }

        register_allowed_image_path(&cover_file);
        Ok(cover_file)
    })
    .await??;

    Ok(saved_path.to_string_lossy().to_string())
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
        if !meta.is_file()
            || path.extension().and_then(|e| e.to_str()) == Some("tmp")
        {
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

    #[test]
    fn test_detect_image_mime_and_download_url_checks() {
        assert_eq!(detect_image_mime(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(detect_image_mime(b"RIFF1234WEBPVP8 "), Some("image/webp"));
        assert_eq!(detect_image_mime(b"GIF89a..."), Some("image/gif"));
        assert_eq!(detect_image_mime(b"<html>bad</html>"), None);

        assert!(is_safe_cover_download_url("https://t.vndb.org/cv/12/123.jpg"));
        assert!(!is_safe_cover_download_url("http://t.vndb.org/cv/12/123.jpg"));
        assert!(!is_safe_cover_download_url("https://127.0.0.1/secret.png"));
        assert!(!is_safe_cover_download_url("https://localhost:8080/x.png"));
        assert!(!is_safe_cover_download_url("https://192.168.1.1/a.jpg"));
    }

    #[test]
    fn test_validate_and_read_local_image_enforces_allowlist_and_magic() {
        let root = temp_cache_dir("validate_img");
        let allowed_img = root.join("cover.png");
        let unallowed_img = root.join("other.png");
        let spoofed_img = root.join("fake.png");
        fs::write(&allowed_img, b"\x89PNG\r\n\x1a\npayload").unwrap();
        fs::write(&unallowed_img, b"\x89PNG\r\n\x1a\npayload").unwrap();
        fs::write(&spoofed_img, b"not actually a png").unwrap();

        assert_eq!(
            validate_and_read_local_image(&unallowed_img.to_string_lossy()),
            Err(403)
        );

        assert!(local_path_to_asset_url(&allowed_img.to_string_lossy()).is_some());
        let ok = validate_and_read_local_image(&allowed_img.to_string_lossy()).unwrap();
        assert_eq!(ok.1, "image/png");

        register_allowed_image_path(&spoofed_img);
        assert_eq!(
            validate_and_read_local_image(&spoofed_img.to_string_lossy()),
            Err(415)
        );
        assert_eq!(
            validate_and_read_local_image(r"\\server\share\cover.png"),
            Err(403)
        );

        let p = r"C:\Games\Yakata\test_cover_rev.jpg";
        let u1 = local_path_to_asset_url(p).unwrap();
        assert!(u1.contains("/local?path="));
        invalidate_cover_cache(p);
        let u2 = local_path_to_asset_url(p).unwrap();
        assert_ne!(u1, u2);
        assert_eq!(local_path_to_asset_url("   "), None);
        assert_eq!(
            cover_cache_stem("https://t.vndb.org/cv/01/12345.jpg"),
            cover_cache_stem("  https://t.vndb.org/cv/01/12345.jpg  ")
        );
        assert_ne!(
            cover_cache_stem("https://t.vndb.org/cv/01/12345.jpg"),
            cover_cache_stem("https://t.vndb.org/cv/01/54321.jpg")
        );

        let _ = fs::remove_dir_all(&root);
    }
}
