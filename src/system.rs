use std::io;
use std::path::Path;
#[cfg(target_os = "windows")]
use std::path::{Component, Prefix};
use std::process::Command;

pub fn open_folder(path: &Path) -> Result<(), io::Error> {
    let canonical = std::fs::canonicalize(path)?;
    if !canonical.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Target path is not a directory",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        if canonical.components().any(|c| {
            matches!(
                c,
                Component::Prefix(p) if matches!(p.kind(), Prefix::UNC(_, _) | Prefix::VerbatimUNC(_, _))
            )
        }) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Network UNC paths are not allowed",
            ));
        }
        let raw = canonical.to_string_lossy();
        let display_path = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
        let mut command = Command::new("explorer");
        command.arg(display_path);
        command.spawn()?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(&canonical);
        let mut child = command.spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

pub fn find_host_command(command_name: String) -> Option<String> {
    if std::env::var_os("FLATPAK_ID").is_some() {
        let output = Command::new("flatpak-spawn")
            .args([
                "--host",
                "sh",
                "-c",
                "command -v -- \"$1\"",
                "sh",
                &command_name,
            ])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let path = String::from_utf8(output.stdout).ok()?;
        let path = path.trim();
        return (!path.is_empty()).then(|| path.to_string());
    }

    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(&command_name);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    None
}
#[cfg(target_os = "linux")]
pub fn umu_launcher_is_available() -> bool {
    if std::env::var_os("FLATPAK_ID").is_some() {
        Path::new("/app/bin/umu-run").exists() || find_host_command("umu-run".to_string()).is_some()
    } else {
        find_host_command("umu-run".to_string()).is_some()
    }
}

#[cfg(not(target_os = "linux"))]
pub fn umu_launcher_is_available() -> bool {
    false
}
pub fn is_flatpak_document_portal_path(path: &str) -> bool {
    if path.starts_with("/run/flatpak/doc/") {
        return true;
    }
    let Some(path_after_run_user) = path.strip_prefix("/run/user/") else {
        return false;
    };
    let Some((_user_id, path_after_user_id)) = path_after_run_user.split_once('/') else {
        return false;
    };
    path_after_user_id.starts_with("doc/")
}

pub fn is_safe_url(url: &str) -> bool {
    !url.chars().any(|c| c.is_control() || c.is_whitespace())
        && (url.starts_with("http://") || url.starts_with("https://") || url.starts_with("steam://"))
}

pub fn percent_encode(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(b as char);
            }
            b' ' => encoded.push('+'),
            _ => {
                encoded.push_str(&format!("%{b:02X}"));
            }
        }
    }
    encoded
}

pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn open_url(url: &str) -> Result<(), io::Error> {
    if !is_safe_url(url) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid URL scheme: only http, https, and steam are allowed",
        ));
    }

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;

        let wide_url: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
        let wide_op: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();

        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                wide_op.as_ptr(),
                wide_url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };

        if (result as isize) > 32 {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "ShellExecuteW failed with code {result:?}"
            )))
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let mut child = Command::new("xdg-open").arg(url).spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

pub fn extract_tag_from_redirect_location(location: &str) -> Option<&str> {
    let (_before, tag_part) = location.split_once("/releases/tag/")?;
    let tag = tag_part
        .split('?')
        .next()?
        .split('#')
        .next()?
        .trim_end_matches('/')
        .trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag)
    }
}

pub async fn check_latest_github_release() -> Option<String> {
    match check_latest_github_release_result().await {
        Ok(tag) => tag,
        Err(err) => {
            eprintln!("Failed to check for updates: {err}");
            None
        }
    }
}

pub async fn check_latest_github_release_result() -> Result<Option<String>, String> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .user_agent(concat!("yakata/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|err| format!("Could not initialize HTTP client: {err}"))?;

    let response = client
        .head("https://github.com/DamianEhrenburg/yakata/releases/latest")
        .send()
        .await
        .map_err(|err| format!("Network error: {err}"))?;

    let status = response.status();
    if !status.is_redirection() {
        return Err(format!("GitHub returned HTTP {status}"));
    }
    let Some(location_header) = response.headers().get(reqwest::header::LOCATION) else {
        return Err("GitHub redirect did not include a release tag".to_string());
    };
    let Ok(location) = location_header.to_str() else {
        return Err("GitHub redirect contained an invalid location header".to_string());
    };
    let Some(tag) = extract_tag_from_redirect_location(location) else {
        return Err("GitHub redirect did not point to a release tag".to_string());
    };

    let remote_ver_str = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    let Some((remote_ver, remote_is_pre)) = parse_semver(remote_ver_str) else {
        return Ok(None);
    };
    let Some((local_ver, local_is_pre)) = parse_semver(env!("CARGO_PKG_VERSION")) else {
        return Ok(None);
    };

    if (remote_ver > local_ver && (!remote_is_pre || local_is_pre))
        || (remote_ver == local_ver && local_is_pre && !remote_is_pre)
    {
        Ok(Some(tag.to_string()))
    } else {
        Ok(None)
    }
}

fn parse_semver(v: &str) -> Option<((u32, u32, u32), bool)> {
    let core_no_build = v.split('+').next()?;
    let (version_part, is_prerelease) = match core_no_build.split_once('-') {
        Some((main_part, _pre)) => (main_part, true),
        None => (core_no_build, false),
    };
    let mut parts = version_part.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(((major, minor, patch), is_prerelease))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_semver() {
        assert_eq!(parse_semver("0.3.0"), Some(((0, 3, 0), false)));
        assert_eq!(parse_semver("1.2.3-beta+build7"), Some(((1, 2, 3), true)));
        assert!(parse_semver("0.3.0").unwrap().0 > parse_semver("0.2.1").unwrap().0);
        assert_eq!(parse_semver("invalid"), None);
    }

    #[test]
    fn test_is_safe_url() {
        assert!(is_safe_url("https://vndb.org/v17"));
        assert!(is_safe_url("http://example.com"));
        assert!(is_safe_url("steam://rungameid/12345"));
        assert!(!is_safe_url("https://vndb.org/v17\ncalc"));
        assert!(!is_safe_url("https://vndb.org/v17 /bad"));
        assert!(!is_safe_url("file:///C:/Windows/notepad.exe"));
        assert!(!is_safe_url("javascript:alert(1)"));
        assert!(!is_safe_url("cmd.exe /c calc"));
    }

    #[test]
    fn test_open_folder_rejects_non_directory() {
        let tmp = std::env::temp_dir().join(format!("yakata_open_dir_test_{}.txt", std::process::id()));
        std::fs::write(&tmp, "not a dir").unwrap();
        let err = open_folder(&tmp).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_percent_encode() {
        assert_eq!(percent_encode("Hello World"), "Hello+World");
        assert_eq!(
            percent_encode("Fate/stay night & hollow"),
            "Fate%2Fstay+night+%26+hollow"
        );
        assert_eq!(percent_encode("桜"), "%E6%A1%9C");
        assert_eq!(
            percent_decode(&percent_encode(r"C:\Games\Fata Morgana\桜 cover (1).png")),
            r"C:\Games\Fata Morgana\桜 cover (1).png"
        );
    }

    #[test]
    fn test_extract_tag_from_redirect_location() {
        assert_eq!(
            extract_tag_from_redirect_location(
                "https://github.com/DamianEhrenburg/yakata/releases/tag/v0.3.2"
            ),
            Some("v0.3.2")
        );
        assert_eq!(
            extract_tag_from_redirect_location(
                "/DamianEhrenburg/yakata/releases/tag/v0.3.2?foo=1"
            ),
            Some("v0.3.2")
        );
        assert_eq!(
            extract_tag_from_redirect_location(
                "https://github.com/DamianEhrenburg/yakata/releases"
            ),
            None
        );
        assert_eq!(extract_tag_from_redirect_location(""), None);
    }
}
