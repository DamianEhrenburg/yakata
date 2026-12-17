use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const REPO_RELEASES_DOWNLOAD_BASE: &str =
    "https://github.com/DamianEhrenburg/yakata/releases/download";
const MAX_CHECKSUMS_BYTES: usize = 64 * 1024;
const MAX_ASSET_BYTES: u64 = 128 * 1024 * 1024;
static UPDATE_ATTEMPT_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallKind {
    Installer,
    Portable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Downloading { tag: String, percent: Option<u8> },
    Installing(String),
}

impl UpdateState {
    pub fn available_tag(&self) -> Option<&str> {
        match self {
            Self::Available(tag)
            | Self::Downloading { tag, .. }
            | Self::Installing(tag) => Some(tag.as_str()),
            Self::Idle | Self::Checking | Self::UpToDate => None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Installing(_)
        )
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedUpdate {
    kind: InstallKind,
    pub file_path: PathBuf,
}

fn detect_install_kind() -> InstallKind {
    if crate::storage::is_portable_install() {
        InstallKind::Portable
    } else {
        InstallKind::Installer
    }
}

fn is_valid_release_tag(tag: &str) -> bool {
    let trimmed = tag.trim();
    let ver = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if ver.is_empty() || ver.len() > 48 {
        return false;
    }
    let core = ver.split_once('-').map_or(ver, |(head, _)| head);
    let mut parts = core.split('.');
    let valid_parts = parts
        .next()
        .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && parts
            .next()
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && parts
            .next()
            .is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        && parts.next().is_none();
    if !valid_parts {
        return false;
    }
    ver.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

fn release_asset_name(tag: &str, kind: InstallKind) -> Option<String> {
    if !is_valid_release_tag(tag) {
        return None;
    }
    let version = tag
        .trim()
        .strip_prefix('v')
        .or_else(|| tag.trim().strip_prefix('V'))
        .unwrap_or(tag.trim());
    Some(match kind {
        InstallKind::Installer => format!("yakata-{version}-setup.exe"),
        InstallKind::Portable => format!("yakata-{version}-portable.zip"),
    })
}

pub fn release_tag_page_url(tag: &str) -> String {
    if is_valid_release_tag(tag) {
        format!(
            "https://github.com/DamianEhrenburg/yakata/releases/tag/{}",
            tag.trim()
        )
    } else {
        "https://github.com/DamianEhrenburg/yakata/releases/latest".to_string()
    }
}

fn is_allowed_release_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    match url.host_str() {
        Some("github.com") => url.path().starts_with("/DamianEhrenburg/yakata/"),
        Some(
            "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "github-releases.githubusercontent.com",
        ) => true,
        _ => false,
    }
}

fn parse_sha256_for_asset(sums_text: &str, asset_name: &str) -> Option<String> {
    let cleaned_text = sums_text.strip_prefix('\u{feff}').unwrap_or(sums_text);
    for raw_line in cleaned_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(file) = parts.next() else {
            continue;
        };
        let cleaned_file = file
            .trim_start_matches('*')
            .trim_start_matches("./")
            .trim_start_matches(".\\");
        if cleaned_file.eq_ignore_ascii_case(asset_name)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn format_sha256_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn build_updater_client() -> Result<reqwest::Client, String> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("Too many redirects while downloading update")
        } else if !is_allowed_release_url(attempt.url()) {
            attempt.error("Blocked redirect to untrusted host")
        } else {
            attempt.follow()
        }
    });
    reqwest::Client::builder()
        .redirect(redirect_policy)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(180))
        .user_agent(concat!("yakata/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| format!("Could not initialize HTTP client: {err}"))
}

async fn read_bounded_bytes(
    mut response: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(len) = response.content_length()
        && len > max_bytes as u64
    {
        return Err("Checksum file is unexpectedly large".to_string());
    }
    let mut buf = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| format!("Could not read checksums: {err}"))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err("Checksum file is unexpectedly large".to_string());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn stream_and_hash_to_file<F>(
    mut response: reqwest::Response,
    dest_path: &Path,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(Option<u8>),
{
    let total_bytes = response.content_length();
    let mut downloaded: u64 = 0;
    let mut last_percent: Option<u8> = None;
    let mut sent_indeterminate = false;
    let mut hasher = Sha256::new();

    let file = File::create(dest_path)
        .map_err(|err| format!("Could not create temp update file: {err}"))?;
    let mut writer = BufWriter::new(file);

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|err| format!("Download interrupted: {err}"))?
    {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_ASSET_BYTES {
            return Err("Update file exceeds maximum allowed size".to_string());
        }
        writer
            .write_all(&chunk)
            .map_err(|err| format!("Could not write update file: {err}"))?;
        hasher.update(&chunk);
        if let Some(total) = total_bytes
            && total > 0
        {
            let pct = ((downloaded.saturating_mul(100)) / total).min(100) as u8;
            if last_percent != Some(pct) {
                last_percent = Some(pct);
                on_progress(Some(pct));
            }
        } else if !sent_indeterminate {
            sent_indeterminate = true;
            on_progress(None);
        }
    }

    writer
        .flush()
        .map_err(|err| format!("Could not flush update file: {err}"))?;
    Ok(format_sha256_hex(&hasher.finalize()))
}

pub async fn download_and_verify_release<F>(
    tag: &str,
    on_progress: F,
) -> Result<VerifiedUpdate, String>
where
    F: FnMut(Option<u8>),
{
    if !cfg!(target_os = "windows") {
        return Err(
            "In-app updates are only supported on Windows. Download the latest release from GitHub"
                .to_string(),
        );
    }

    let trimmed_tag = tag.trim();
    let kind = detect_install_kind();
    let asset_name = release_asset_name(trimmed_tag, kind)
        .ok_or_else(|| "Invalid release version tag".to_string())?;
    let client = build_updater_client()?;

    let sums_url = format!("{REPO_RELEASES_DOWNLOAD_BASE}/{trimmed_tag}/SHA256SUMS.txt");
    let sums_resp = client
        .get(&sums_url)
        .send()
        .await
        .map_err(|err| format!("Could not download checksums: {err}"))?;
    if !sums_resp.status().is_success() {
        return Err(format!(
            "SHA256SUMS.txt was not found for {trimmed_tag} (HTTP {})",
            sums_resp.status()
        ));
    }
    let sums_bytes = read_bounded_bytes(sums_resp, MAX_CHECKSUMS_BYTES).await?;
    let sums_text = std::str::from_utf8(&sums_bytes)
        .map_err(|_| "Checksum file is not valid UTF-8".to_string())?;
    let expected_hash = parse_sha256_for_asset(sums_text, &asset_name)
        .ok_or_else(|| format!("No SHA-256 entry found for {asset_name}"))?;

    let asset_url = format!("{REPO_RELEASES_DOWNLOAD_BASE}/{trimmed_tag}/{asset_name}");
    let asset_resp = client
        .get(&asset_url)
        .send()
        .await
        .map_err(|err| format!("Could not download update: {err}"))?;
    if !asset_resp.status().is_success() {
        return Err(format!(
            "Could not download {asset_name} (HTTP {})",
            asset_resp.status()
        ));
    }
    if let Some(len) = asset_resp.content_length()
        && len > MAX_ASSET_BYTES
    {
        return Err("Update file exceeds maximum allowed size".to_string());
    }

    let seq = UPDATE_ATTEMPT_SEQ.fetch_add(1, Ordering::Relaxed);
    let update_dir = std::env::temp_dir().join(format!(
        "yakata-update-{trimmed_tag}-{}-{seq}",
        std::process::id()
    ));
    fs::create_dir_all(&update_dir)
        .map_err(|err| format!("Could not create temp update folder: {err}"))?;
    let dest_path = update_dir.join(&asset_name);

    // stream_and_hash_to_file owns and drops the File handle before returning,
    // ensuring remove_dir_all succeeds cleanly on Windows if any error occurs.
    let actual_hash = match stream_and_hash_to_file(asset_resp, &dest_path, on_progress).await {
        Ok(hash) => hash,
        Err(err) => {
            let _ = fs::remove_dir_all(&update_dir);
            return Err(err);
        }
    };

    if actual_hash != expected_hash {
        let _ = fs::remove_dir_all(&update_dir);
        return Err("SHA-256 verification failed. The downloaded file was discarded".to_string());
    }

    Ok(VerifiedUpdate {
        kind,
        file_path: dest_path,
    })
}

#[cfg(target_os = "windows")]
pub fn launch_verified_update(update: &VerifiedUpdate) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    match update.kind {
        InstallKind::Installer => {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;

            let wide_op: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
            let wide_path: Vec<u16> = update
                .file_path
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(Some(0))
                .collect();

            // SAFETY: wide_op and wide_path are NUL-terminated UTF-16 buffers valid for the duration of ShellExecuteW.
            let result = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    wide_op.as_ptr(),
                    wide_path.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    1,
                )
            };
            let code = result as isize;
            if code > 32 {
                Ok(())
            } else if code == 5 {
                Err("Installer launch was cancelled or blocked".to_string())
            } else {
                Err(format!("Could not launch installer (Windows error {code})"))
            }
        }
        InstallKind::Portable => {
            let exe_path = std::env::current_exe()
                .map_err(|err| format!("Could not locate current executable: {err}"))?;
            let target_dir = exe_path
                .parent()
                .ok_or_else(|| "Could not locate Yakata folder".to_string())?;
            let exe_name = exe_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("yakata.exe");
            let script_dir = update
                .file_path
                .parent()
                .unwrap_or_else(|| Path::new("."));
            let script_path = script_dir.join("apply-update.ps1");

            const PORTABLE_UPDATE_SCRIPT: &str = r#"param(
    [int]$PidToWait,
    [string]$ZipPath,
    [string]$TargetDir,
    [string]$ExeName
)
$ErrorActionPreference = 'Stop'
$workDir = Split-Path -Parent $ZipPath
$extractDir = Join-Path $workDir 'extracted'
try {
    for ($i = 0; $i -lt 80; $i++) {
        if (-not (Get-Process -Id $PidToWait -ErrorAction SilentlyContinue)) { break }
        Start-Sleep -Milliseconds 250
    }
    Start-Sleep -Milliseconds 300
    if (Test-Path -LiteralPath $extractDir) {
        Remove-Item -LiteralPath $extractDir -Recurse -Force
    }
    Expand-Archive -LiteralPath $ZipPath -DestinationPath $extractDir -Force
    Get-ChildItem -LiteralPath $extractDir -Force | ForEach-Object {
        if ($_.Name -ieq 'data') { return }
        if ($_.Name -ieq 'portable.txt' -and (Test-Path -LiteralPath (Join-Path $TargetDir 'portable.txt'))) { return }
        $copied = $false
        for ($attempt = 0; $attempt -lt 10; $attempt++) {
            try {
                Copy-Item -LiteralPath $_.FullName -Destination $TargetDir -Recurse -Force
                $copied = $true
                break
            } catch {
                Start-Sleep -Milliseconds 300
            }
        }
        if (-not $copied) {
            Copy-Item -LiteralPath $_.FullName -Destination $TargetDir -Recurse -Force
        }
    }
} finally {
    $exePath = Join-Path $TargetDir $ExeName
    if (Test-Path -LiteralPath $exePath) {
        Start-Process -FilePath $exePath -WorkingDirectory $TargetDir
    }
    Remove-Item -LiteralPath $extractDir -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $ZipPath -Force -ErrorAction SilentlyContinue
    $escapedWorkDir = $workDir -replace "'", "''"
    Start-Process -WindowStyle Hidden -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-Command', "Start-Sleep -Seconds 2; Remove-Item -LiteralPath '$escapedWorkDir' -Recurse -Force -ErrorAction SilentlyContinue") | Out-Null
}
"#;

            fs::write(&script_path, PORTABLE_UPDATE_SCRIPT)
                .map_err(|err| format!("Could not write portable update helper: {err}"))?;

            Command::new("powershell.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
                .arg(&script_path)
                .args(["-PidToWait", &std::process::id().to_string(), "-ZipPath"])
                .arg(&update.file_path)
                .arg("-TargetDir")
                .arg(target_dir)
                .args(["-ExeName", exe_name])
                .spawn()
                .map_err(|err| format!("Could not start portable update helper: {err}"))?;

            Ok(())
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn launch_verified_update(_update: &VerifiedUpdate) -> Result<(), String> {
    Err(
        "In-app updates are only supported on Windows. Download the latest release from GitHub"
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_release_asset_name_validates_tags_and_install_kind() {
        assert_eq!(
            release_asset_name("v0.5.0", InstallKind::Installer),
            Some("yakata-0.5.0-setup.exe".to_string())
        );
        assert_eq!(
            release_asset_name("v0.5.0", InstallKind::Portable),
            Some("yakata-0.5.0-portable.zip".to_string())
        );
        assert_eq!(release_asset_name("../evil", InstallKind::Installer), None);
        assert_eq!(
            release_asset_name("v0.5.0/../../x", InstallKind::Portable),
            None
        );
        assert_eq!(
            release_asset_name("not-a-version", InstallKind::Installer),
            None
        );
    }

    #[test]
    fn test_parse_sha256_for_asset_matches_release_format_and_handles_bom_and_noise() {
        let hash_setup = "c06017e7db7243475754d2888de911234567890abcdef1234567890abcdef123";
        let hash_portable = "53754b2871079f7987240e48b67841234567890abcdef1234567890abcdef456";
        let content = format!(
            "\u{feff}SINGLE_TOKEN_NOISE\n{hash_setup}  yakata-0.5.0-setup.exe\n{hash_portable} *./yakata-0.5.0-portable.zip\n"
        );
        assert_eq!(
            parse_sha256_for_asset(&content, "yakata-0.5.0-setup.exe"),
            Some(hash_setup.to_string())
        );
        assert_eq!(
            parse_sha256_for_asset(&content, "yakata-0.5.0-portable.zip"),
            Some(hash_portable.to_string())
        );
        assert_eq!(
            parse_sha256_for_asset("short  yakata-0.5.0-setup.exe", "yakata-0.5.0-setup.exe"),
            None
        );
        assert_eq!(parse_sha256_for_asset(&content, "other.exe"), None);
    }

    #[test]
    fn test_is_allowed_release_url_restricts_scheme_hosts_and_repo_path() {
        let ok_github = reqwest::Url::parse(
            "https://github.com/DamianEhrenburg/yakata/releases/download/v0.5.0/SHA256SUMS.txt",
        )
        .unwrap();
        let bad_other_repo = reqwest::Url::parse(
            "https://github.com/other-user/other-repo/releases/download/v1.0.0/evil.exe",
        )
        .unwrap();
        let ok_cdn = reqwest::Url::parse(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123",
        )
        .unwrap();
        let ok_objects =
            reqwest::Url::parse("https://objects.githubusercontent.com/foo/bar").unwrap();
        let bad_http = reqwest::Url::parse("http://github.com/DamianEhrenburg/yakata").unwrap();
        let bad_host =
            reqwest::Url::parse("https://evil.example.com/yakata-0.5.0-setup.exe").unwrap();

        assert!(is_allowed_release_url(&ok_github));
        assert!(!is_allowed_release_url(&bad_other_repo));
        assert!(is_allowed_release_url(&ok_cdn));
        assert!(is_allowed_release_url(&ok_objects));
        assert!(!is_allowed_release_url(&bad_http));
        assert!(!is_allowed_release_url(&bad_host));
    }
}
