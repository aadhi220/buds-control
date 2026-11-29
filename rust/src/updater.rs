//! In-app updates from the project's GitHub releases.
//!
//! The newest release is read from the GitHub API; its exe is downloaded together with
//! `SHA256SUMS.txt` and installed only if the checksum matches. The running exe is renamed
//! aside (Windows allows that), the new one takes its place, and the app restarts.
//! Uses WinHTTP and BCrypt from Windows itself, so no extra libraries are needed.

use std::path::{Path, PathBuf};

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

pub const REPO: &str = "aadhi220/buds-control";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// HTTPS GET; redirects (GitHub sends downloads to another host) are followed by WinHTTP.
fn get(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("only https is supported")?;
    let (host, path) = rest.split_once('/').map_or((rest, "/".to_string()), |(h, p)| (h, format!("/{p}")));
    unsafe {
        let session = WinHttpOpen(wide("BudsControl-Updater").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            return Err("could not open a network session".into());
        }
        let close = |h| {
            WinHttpCloseHandle(h);
        };
        let connect = WinHttpConnect(session, wide(host).as_ptr(), 443, 0);
        if connect.is_null() {
            close(session);
            return Err("could not reach GitHub".into());
        }
        let request = WinHttpOpenRequest(
            connect, wide("GET").as_ptr(), wide(&path).as_ptr(), std::ptr::null(), std::ptr::null(),
            std::ptr::null(), WINHTTP_FLAG_SECURE,
        );
        let result = (|| {
            if request.is_null() {
                return Err("could not create the request".to_string());
            }
            if WinHttpSendRequest(request, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(request, std::ptr::null_mut()) == 0
            {
                return Err("no connection to GitHub (offline?)".into());
            }
            let mut status: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            WinHttpQueryHeaders(
                request, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(),
                &mut status as *mut u32 as *mut _, &mut size, std::ptr::null_mut(),
            );
            if status != 200 {
                return Err(format!("GitHub answered {status}"));
            }
            let mut body = Vec::new();
            loop {
                let mut available = 0u32;
                if WinHttpQueryDataAvailable(request, &mut available) == 0 {
                    return Err("download interrupted".into());
                }
                if available == 0 {
                    break;
                }
                let start = body.len();
                body.resize(start + available as usize, 0);
                let mut read = 0u32;
                if WinHttpReadData(request, body[start..].as_mut_ptr() as *mut _, available, &mut read) == 0 {
                    return Err("download interrupted".into());
                }
                body.truncate(start + read as usize);
            }
            Ok(body)
        })();
        if !request.is_null() {
            close(request);
        }
        close(connect);
        close(session);
        result
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let mut out = [0u8; 32];
    unsafe {
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32);
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

/// The value of `"key": "..."` in a JSON text (enough for the GitHub release object).
fn json_string(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))?;
    let rest = &json[at + key.len() + 2..];
    let rest = &rest[rest.find(':')? + 1..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(rest[..rest.find('"')?].to_string())
}

fn parse_version(v: &str) -> Vec<u32> {
    v.trim_start_matches('v').split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_version(latest) > parse_version(current)
}

/// Latest released version, e.g. "1.3.1".
pub fn check() -> Result<String, String> {
    let body = get(&format!("https://api.github.com/repos/{REPO}/releases/latest"))?;
    let text = String::from_utf8_lossy(&body);
    let tag = json_string(&text, "tag_name").ok_or("no release found")?;
    Ok(tag.trim_start_matches('v').to_string())
}

/// Download `version`, verify it, and put it in place of the running exe.
/// Returns the path to start; the caller restarts the app.
pub fn download_and_install(version: &str) -> Result<PathBuf, String> {
    let base = format!("https://github.com/{REPO}/releases/download/v{version}");
    let name = format!("BudsControl-{version}-windows-x64.exe");
    let sums = String::from_utf8_lossy(&get(&format!("{base}/SHA256SUMS.txt"))?).into_owned();
    let expected = sums
        .lines()
        .find(|l| l.trim_end().ends_with(&name))
        .and_then(|l| l.split_whitespace().next())
        .ok_or("the release has no checksum for the Windows app")?
        .to_lowercase();
    let exe = get(&format!("{base}/{name}"))?;
    if sha256_hex(&exe) != expected {
        return Err("the download didn't match its checksum, so it wasn't installed".into());
    }
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    replace_exe(&current, &exe)?;
    Ok(current)
}

fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("exe.old")
}

fn replace_exe(current: &Path, new_bytes: &[u8]) -> Result<(), String> {
    let staged = current.with_extension("exe.new");
    std::fs::write(&staged, new_bytes).map_err(|e| format!("couldn't save the update: {e}"))?;
    let old = old_path(current);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(current, &old).map_err(|e| format!("couldn't replace the app: {e}"))?;
    if let Err(e) = std::fs::rename(&staged, current) {
        let _ = std::fs::rename(&old, current); // put the working version back
        return Err(format!("couldn't replace the app: {e}"));
    }
    Ok(())
}

/// After an update the previous exe is left as `*.exe.old`; remove it once the new one runs.
pub fn cleanup_previous() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
    }
}

/// A freshly updated copy waits for the old process to exit before it starts (single instance).
pub fn wait_for_previous(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 15_000);
            CloseHandle(h);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_json() {
        assert!(is_newer("1.3.1", "1.3.0"));
        assert!(is_newer("v2.0.0", "1.9.9"));
        assert!(!is_newer("1.3.0", "1.3.0"));
        assert!(!is_newer("1.2.9", "1.3.0"));
        let json = r#"{"url":"x","tag_name": "v1.3.1","name":"Buds Control 1.3.1"}"#;
        assert_eq!(json_string(json, "tag_name").as_deref(), Some("v1.3.1"));
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

#[cfg(test)]
mod network_tests {
    /// Talks to GitHub, so it only runs when asked: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn reads_a_public_release() {
        let body = super::get("https://api.github.com/repos/rust-lang/rust/releases/latest").expect("https get");
        let text = String::from_utf8_lossy(&body);
        let tag = super::json_string(&text, "tag_name").expect("tag_name");
        assert!(tag.chars().next().unwrap().is_ascii_digit(), "{tag}");
        // follow GitHub's redirect to its download host
        let readme = super::get("https://github.com/rust-lang/rust/raw/main/README.md").expect("redirected get");
        assert!(readme.len() > 1000);
    }

    /// The project's own latest release: found by `check`, and its exe matches SHA256SUMS.txt.
    #[test]
    #[ignore]
    fn own_release_downloads_and_verifies() {
        let v = super::check().expect("latest release");
        let base = format!("https://github.com/{}/releases/download/v{v}", super::REPO);
        let name = format!("BudsControl-{v}-windows-x64.exe");
        let sums = String::from_utf8(super::get(&format!("{base}/SHA256SUMS.txt")).unwrap()).unwrap();
        let expected = sums.lines().find(|l| l.ends_with(&name)).and_then(|l| l.split_whitespace().next()).unwrap();
        let exe = super::get(&format!("{base}/{name}")).unwrap();
        assert_eq!(super::sha256_hex(&exe), expected);
        println!("latest {v}: {} bytes, checksum ok", exe.len());
    }
}
