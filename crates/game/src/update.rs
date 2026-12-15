//! Asking GitHub whether a newer Emberfall has been released.
//!
//! At start the program asks once, in the background, for the newest
//! release of the official repository. If its version is newer than this
//! one, the main menu says so. Nothing is downloaded or installed, and if
//! the question fails (no internet, the page can't be reached) nothing is
//! shown.

use std::sync::mpsc::{self, Receiver};

/// The official repository.
pub const REPOSITORY: &str = "jrk025/Emberfall";

/// Starts asking in the background. The answer comes only if there is a
/// newer release: its version, like "v0.2.0".
pub fn start() -> Receiver<String> {
    let (send, receive) = mpsc::channel();
    let asking = std::thread::Builder::new()
        .name("update check".to_string())
        .spawn(move || {
            let Some(tag) = latest_tag() else {
                log::info!("Could not ask GitHub for the newest release");
                return;
            };
            if newer(&tag, env!("CARGO_PKG_VERSION")) {
                log::info!("A newer Emberfall is out: {tag}");
                let _ = send.send(tag);
            }
        });
    if let Err(e) = asking {
        log::warn!("cannot start the update check: {e}");
    }
    receive
}

/// True if the release `tag` ("v0.2.0") is a newer version than `current`
/// ("0.1.0").
fn newer(tag: &str, current: &str) -> bool {
    match (version(tag), version(current)) {
        (Some(tag), Some(current)) => tag > current,
        _ => false,
    }
}

/// The numbers of a version like "v1.2.3" or "1.2.3".
fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.trim().trim_start_matches(['v', 'V']).split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        *number = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

/// The value of `"tag_name"` in GitHub's answer about a release.
fn tag_of(answer: &str) -> Option<String> {
    let after = answer.split_once("\"tag_name\"")?.1;
    let value = after.trim_start().strip_prefix(':')?.trim_start();
    let value = value.strip_prefix('"')?;
    let tag = &value[..value.find('"')?];
    Some(tag.to_string())
}

/// The newest release's version, as GitHub says it.
#[cfg(windows)]
fn latest_tag() -> Option<String> {
    let path = format!("/repos/{REPOSITORY}/releases/latest");
    let answer = windows_http::get("api.github.com", &path)?;
    tag_of(&String::from_utf8_lossy(&answer))
}

/// Only the Windows version asks.
#[cfg(not(windows))]
fn latest_tag() -> Option<String> {
    None
}

/// A small HTTPS GET with the web client Windows has built in (WinHTTP).
#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_http {
    use std::ffi::c_void;
    use std::ptr::null;

    use windows_sys::Win32::Networking::WinHttp::{
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };

    /// Milliseconds to wait for each step before giving up.
    const WAIT: i32 = 5000;
    /// The most that is read: a release's description is far smaller.
    const MOST: usize = 1 << 20;

    /// A WinHTTP handle, closed when dropped.
    struct Handle(*mut c_void);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle came from WinHTTP and is closed only here.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }

    /// `handle`, if WinHTTP gave one.
    fn handle(handle: *mut c_void) -> Option<Handle> {
        (!handle.is_null()).then_some(Handle(handle))
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// The body of `https://{host}{path}`, if the answer is 200 OK.
    pub fn get(host: &str, path: &str) -> Option<Vec<u8>> {
        let agent = wide(concat!("Emberfall/", env!("CARGO_PKG_VERSION")));
        let (host, path, verb) = (wide(host), wide(path), wide("GET"));
        let headers = wide("Accept: application/vnd.github+json\r\n");
        // SAFETY: every text ends with a zero and lives until the calls
        // return; every handle is checked before use and closed by `Handle`.
        unsafe {
            let access = WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY;
            let session = handle(WinHttpOpen(agent.as_ptr(), access, null(), null(), 0))?;
            WinHttpSetTimeouts(session.0, WAIT, WAIT, WAIT, WAIT);
            let port = INTERNET_DEFAULT_HTTPS_PORT;
            let connection = handle(WinHttpConnect(session.0, host.as_ptr(), port, 0))?;
            let request = handle(WinHttpOpenRequest(
                connection.0,
                verb.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            let length = (headers.len() - 1) as u32;
            let sent = WinHttpSendRequest(request.0, headers.as_ptr(), length, null(), 0, 0, 0);
            if sent == 0 || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
                return None;
            }
            let mut status: u32 = 0;
            let mut size = std::mem::size_of::<u32>() as u32;
            let asked = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
            let status_ptr = (&mut status as *mut u32).cast::<c_void>();
            let found = WinHttpQueryHeaders(
                request.0,
                asked,
                null(),
                status_ptr,
                &mut size,
                std::ptr::null_mut(),
            );
            if found == 0 || status != 200 {
                return None;
            }
            let mut body = Vec::new();
            let mut chunk = [0u8; 8192];
            loop {
                let mut read: u32 = 0;
                let ok = WinHttpReadData(
                    request.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut read,
                );
                if ok == 0 {
                    return None;
                }
                if read == 0 {
                    return Some(body);
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > MOST {
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_higher_version_is_newer() {
        assert!(newer("v0.2.0", "0.1.0"));
        assert!(newer("v1.0.0", "0.9.9"));
        assert!(newer("0.1.1", "0.1.0"));
        assert!(!newer("v0.1.0", "0.1.0"));
        assert!(!newer("v0.0.9", "0.1.0"));
        assert!(!newer("latest", "0.1.0"), "not a version");
        assert!(!newer("v0.2", "0.1.0"), "three numbers or nothing");
    }

    #[test]
    fn the_version_is_read_from_githubs_answer() {
        let answer = r#"{"url":"x","tag_name": "v0.2.0","name":"Emberfall 0.2.0"}"#;
        assert_eq!(tag_of(answer).as_deref(), Some("v0.2.0"));
        assert_eq!(tag_of(r#"{"message":"Not Found"}"#), None);
    }
}
