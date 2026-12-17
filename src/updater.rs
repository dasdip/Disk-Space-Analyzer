use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpQueryOption, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, URL_COMPONENTS, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_FLAG_SECURE, WINHTTP_OPTION_URL, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;

/// Set this to your GitHub repository, e.g. `"owner/repo"` or `"https://github.com/owner/repo"`.
pub const GITHUB_REPO: &str = "dasdip/Disk-Space-Analyzer";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub download_url: String,
    pub file_name: String,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckResult {
    UpToDate,
    UpdateAvailable(UpdateInfo),
    NotConfigured,
    Error(String),
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn parse_owner_repo(raw: &str) -> Option<(String, String)> {
    let s = raw.trim().trim_end_matches('/');
    if s.is_empty() {
        return None;
    }
    let s = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))
        .unwrap_or(s)
        .trim_end_matches(".git");
    let mut parts = s.split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse_nums = |v: &str| -> Vec<u64> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .filter_map(|p| p.parse::<u64>().ok())
            .collect()
    };
    let mut a = parse_nums(latest);
    let mut b = parse_nums(current);
    let len = a.len().max(b.len());
    a.resize(len, 0);
    b.resize(len, 0);
    a > b
}

fn extract_json_string(src: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let mut idx = 0;
    while let Some(pos) = src[idx..].find(&needle) {
        let after_key = idx + pos + needle.len();
        let rest = src[after_key..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_rest = after_colon.trim_start();
            if let Some(inner) = val_rest.strip_prefix('"') {
                return Some(unescape_json_str(inner));
            }
        }
        idx = after_key;
    }
    None
}

fn unescape_json_str(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => {}
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some(other) => out.push(other),
                None => break,
            },
            _ => out.push(c),
        }
    }
    out
}

pub fn parse_github_release_json(json: &str) -> Option<UpdateInfo> {
    let tag = extract_json_string(json, "tag_name")?;
    let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let notes = extract_json_string(json, "body").unwrap_or_default();

    // Find all browser_download_url entries and prefer .exe or .msi installers
    let mut urls: Vec<String> = Vec::new();
    let needle = "\"browser_download_url\"";
    let mut idx = 0;
    while let Some(pos) = json[idx..].find(needle) {
        let after = idx + pos + needle.len();
        let rest = json[after..].trim_start();
        if let Some(after_colon) = rest.strip_prefix(':') {
            let val_rest = after_colon.trim_start();
            if let Some(inner) = val_rest.strip_prefix('"') {
                urls.push(unescape_json_str(inner));
            }
        }
        idx = after;
    }

    let chosen = urls
        .iter()
        .find(|u| {
            let low = u.to_lowercase();
            low.ends_with(".exe") || low.ends_with(".msi")
        })
        .or_else(|| urls.first())?;

    let file_name = chosen
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("DiskSpaceAnalyzer-Update.exe")
        .to_string();

    Some(UpdateInfo {
        version,
        notes,
        download_url: chosen.clone(),
        file_name,
    })
}

pub fn parse_expanded_assets_html(html: &str, owner: &str, repo: &str, tag: &str) -> Option<UpdateInfo> {
    let prefix = format!("/{}/{}/releases/download/", owner, repo);
    let mut urls: Vec<String> = Vec::new();
    let mut idx = 0;
    while let Some(pos) = html[idx..].find(&prefix) {
        let start = idx + pos;
        let rest = &html[start..];
        let end = rest
            .find(['"', '\'', ' ', '<', '>'])
            .unwrap_or(rest.len());
        let rel = &rest[..end];
        urls.push(format!("https://github.com{}", rel));
        idx = start + end;
    }

    let chosen = urls
        .iter()
        .find(|u| {
            let low = u.to_lowercase();
            low.ends_with(".exe") || low.ends_with(".msi")
        })
        .or_else(|| urls.first())?;

    let file_name = chosen
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("DiskSpaceAnalyzer-Update.exe")
        .to_string();

    Some(UpdateInfo {
        version: tag.trim().trim_start_matches(['v', 'V']).to_string(),
        notes: format!("Release {} is available on GitHub.", tag),
        download_url: chosen.clone(),
        file_name,
    })
}

pub fn check_for_updates() -> UpdateCheckResult {
    let Some((owner, repo)) = parse_owner_repo(GITHUB_REPO) else {
        return UpdateCheckResult::NotConfigured;
    };
    let latest_url = format!("https://github.com/{}/{}/releases/latest", owner, repo);
    let (final_url, body) = match http_get_string_with_final_url(&latest_url) {
        Ok(res) => res,
        Err(e) => return UpdateCheckResult::Error(e),
    };

    let tag = final_url
        .split("/releases/tag/")
        .nth(1)
        .map(|s| s.split(['?', '#', '/']).next().unwrap_or("").to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let marker = format!("/{}/{}/releases/tag/", owner, repo);
            body.split(&marker)
                .nth(1)
                .map(|s| s.split(['"', '\'', '?', '#', '<', '>']).next().unwrap_or("").to_string())
                .filter(|s| !s.is_empty())
        });

    let Some(tag) = tag else {
        return UpdateCheckResult::UpToDate;
    };

    if !is_newer_version(&tag, CURRENT_VERSION) {
        return UpdateCheckResult::UpToDate;
    }

    let assets_url = format!(
        "https://github.com/{}/{}/releases/expanded_assets/{}",
        owner, repo, tag
    );
    match http_get_string_with_final_url(&assets_url) {
        Ok((_, assets_html)) => match parse_expanded_assets_html(&assets_html, &owner, &repo, &tag) {
            Some(info) => UpdateCheckResult::UpdateAvailable(info),
            None => UpdateCheckResult::Error("No downloadable installer found in release.".to_string()),
        },
        Err(e) => UpdateCheckResult::Error(e),
    }
}

struct WinHttpGuard(*mut core::ffi::c_void);
impl Drop for WinHttpGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

struct CrackedUrl {
    host: String,
    path: String,
    port: u16,
    is_https: bool,
}

fn crack_url(url: &str) -> Result<CrackedUrl, String> {
    let wurl = to_wide(url);
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut uc = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };
    unsafe {
        WinHttpCrackUrl(&wurl[..wurl.len() - 1], 0, &mut uc)
            .map_err(|e| format!("Invalid URL: {}", e))?;
    }
    let host = String::from_utf16_lossy(&host_buf[..uc.dwHostNameLength as usize]);
    let path = String::from_utf16_lossy(&path_buf[..uc.dwUrlPathLength as usize]);
    let is_https = uc.nScheme == windows::Win32::Networking::WinHttp::WINHTTP_INTERNET_SCHEME(2); // INTERNET_SCHEME_HTTPS
    Ok(CrackedUrl {
        host,
        path: if path.is_empty() { "/".to_string() } else { path },
        port: uc.nPort,
        is_https,
    })
}

fn open_http_request(url: &str, accept_json: bool) -> Result<(WinHttpGuard, WinHttpGuard, WinHttpGuard, u64), String> {
    let parsed = crack_url(url)?;
    let agent = to_wide("DiskSpaceAnalyzer/1.0");
    let whost = to_wide(&parsed.host);
    let wverb = to_wide("GET");
    let wpath = to_wide(&parsed.path);
    let wheaders = to_wide(if accept_json {
        "Accept: application/vnd.github+json\r\n"
    } else {
        "Accept: */*\r\n"
    });

    unsafe {
        let h_session = WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h_session.is_null() {
            return Err("WinHttpOpen failed".to_string());
        }
        let g_session = WinHttpGuard(h_session);

        let h_connect = WinHttpConnect(h_session, PCWSTR(whost.as_ptr()), parsed.port, 0);
        if h_connect.is_null() {
            return Err("WinHttpConnect failed".to_string());
        }
        let g_connect = WinHttpGuard(h_connect);

        let flags = if parsed.is_https {
            WINHTTP_FLAG_SECURE
        } else {
            windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let h_req = WinHttpOpenRequest(
            h_connect,
            PCWSTR(wverb.as_ptr()),
            PCWSTR(wpath.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if h_req.is_null() {
            return Err("WinHttpOpenRequest failed".to_string());
        }
        let g_req = WinHttpGuard(h_req);

        WinHttpSendRequest(
            h_req,
            Some(&wheaders[..wheaders.len() - 1]),
            None,
            0,
            0,
            0,
        )
        .map_err(|e| format!("Network request failed: {}", e))?;

        WinHttpReceiveResponse(h_req, std::ptr::null_mut())
            .map_err(|e| format!("Network response failed: {}", e))?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status >= 400 {
            return Err(format!("GitHub returned HTTP {}", status));
        }

        let mut total_bytes: u32 = 0;
        let mut len_sz = std::mem::size_of::<u32>() as u32;
        let _ = WinHttpQueryHeaders(
            h_req,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut total_bytes as *mut u32 as *mut _),
            &mut len_sz,
            std::ptr::null_mut(),
        );

        Ok((g_session, g_connect, g_req, total_bytes as u64))
    }
}

fn http_get_string_with_final_url(url: &str) -> Result<(String, String), String> {
    let (_s, _c, req, _) = open_http_request(url, false)?;
    let mut url_buf = vec![0u16; 2048];
    let mut url_bytes = (url_buf.len() * 2) as u32;
    let final_url = unsafe {
        if WinHttpQueryOption(
            req.0,
            WINHTTP_OPTION_URL,
            Some(url_buf.as_mut_ptr() as *mut _),
            &mut url_bytes,
        )
        .is_ok()
        {
            let chars = (url_bytes as usize / 2).min(url_buf.len());
            String::from_utf16_lossy(&url_buf[..chars])
                .trim_end_matches('\0')
                .to_string()
        } else {
            url.to_string()
        }
    };

    let mut out = Vec::with_capacity(8192);
    let mut buf = [0u8; 8192];
    unsafe {
        loop {
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(req.0, &mut avail)
                .map_err(|e| format!("Read check failed: {}", e))?;
            if avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(buf.len()) as u32;
            let mut read: u32 = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr() as *mut _, to_read, &mut read)
                .map_err(|e| format!("Read failed: {}", e))?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
    }
    let body = String::from_utf8_lossy(&out).into_owned();
    Ok((final_url, body))
}

pub fn download_file_with_progress<F>(
    url: &str,
    dest: &Path,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let (_s, _c, req, total) = open_http_request(url, false)?;
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = File::create(dest).map_err(|e| format!("Cannot create file: {}", e))?;
    let mut writer = BufWriter::new(file);
    let mut downloaded: u64 = 0;
    let mut buf = [0u8; 16384];

    unsafe {
        loop {
            if cancel.load(Ordering::Relaxed) {
                drop(writer);
                let _ = std::fs::remove_file(dest);
                return Err("Download cancelled".to_string());
            }
            let mut avail: u32 = 0;
            WinHttpQueryDataAvailable(req.0, &mut avail)
                .map_err(|e| format!("Download check failed: {}", e))?;
            if avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(buf.len()) as u32;
            let mut read: u32 = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr() as *mut _, to_read, &mut read)
                .map_err(|e| format!("Download read failed: {}", e))?;
            if read == 0 {
                break;
            }
            writer
                .write_all(&buf[..read as usize])
                .map_err(|e| format!("Write error: {}", e))?;
            downloaded += read as u64;
            on_progress(downloaded, total);
        }
    }
    writer.flush().map_err(|e| format!("Flush error: {}", e))?;
    Ok(())
}

pub fn update_download_path(file_name: &str) -> PathBuf {
    std::env::temp_dir()
        .join("DiskSpaceAnalyzerUpdate")
        .join(file_name)
}

pub fn launch_installer(path: &Path) -> Result<(), String> {
    let verb = to_wide("open");
    let file = to_wide(&path.to_string_lossy());
    unsafe {
        let h = ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOW,
        );
        if (h.0 as isize) <= 32 {
            return Err("Failed to launch installer.".to_string());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_owner_repo() {
        assert_eq!(parse_owner_repo(""), None);
        assert_eq!(
            parse_owner_repo("dipendu/disk-space-analyzer"),
            Some(("dipendu".into(), "disk-space-analyzer".into()))
        );
        assert_eq!(
            parse_owner_repo("https://github.com/dipendu/disk-space-analyzer/"),
            Some(("dipendu".into(), "disk-space-analyzer".into()))
        );
    }

    #[test]
    fn test_is_newer_version() {
        assert!(is_newer_version("v1.0.1", "1.0.0"));
        assert!(is_newer_version("1.2.0", "1.0.9"));
        assert!(!is_newer_version("v1.0.0", "1.0.0"));
        assert!(!is_newer_version("0.9.9", "1.0.0"));
    }

    #[test]
    fn test_parse_github_release_json() {
        let sample = r#"{
            "tag_name": "v1.1.0",
            "body": "Added drive cards\nFixed bugs",
            "assets": [
                { "browser_download_url": "https://github.com/u/r/releases/download/v1.1.0/source.zip" },
                { "browser_download_url": "https://github.com/u/r/releases/download/v1.1.0/DiskSpaceAnalyzer-Setup.exe" }
            ]
        }"#;
        let info = parse_github_release_json(sample).unwrap();
        assert_eq!(info.version, "1.1.0");
        assert_eq!(info.file_name, "DiskSpaceAnalyzer-Setup.exe");
        assert!(info.notes.contains("Added drive cards"));
    }

    #[test]
    fn test_parse_expanded_assets_html() {
        let html = r#"<a href="/dasdip/Disk-Space-Analyzer/releases/download/v1.0.1/DiskSpaceAnalyzer-Setup-1.0.1.exe">Setup</a>"#;
        let info = parse_expanded_assets_html(html, "dasdip", "Disk-Space-Analyzer", "v1.0.1").unwrap();
        assert_eq!(info.version, "1.0.1");
        assert_eq!(info.file_name, "DiskSpaceAnalyzer-Setup-1.0.1.exe");
        assert_eq!(
            info.download_url,
            "https://github.com/dasdip/Disk-Space-Analyzer/releases/download/v1.0.1/DiskSpaceAnalyzer-Setup-1.0.1.exe"
        );
    }
}
