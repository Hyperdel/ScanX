//! Lightweight update check against the GitHub Releases API.
//!
//! Check-and-notify only. ScanX ships as an NSIS installer, an AppImage and a
//! tarball, so replacing the running executable in place would be fragile (the
//! installed copy is per-user, may be read-only, and on Windows a running
//! `.exe` cannot be overwritten). When a newer release exists the window shows
//! its notes and opens the release page in the default browser.
//!
//! The check runs on a background thread with a short timeout; every failure
//! (offline, rate limit, timeout, malformed answer) is silent.

use std::time::Duration;

use serde_json::Value;

/// Fallback link when the API answer has no usable `html_url`.
pub const RELEASES_URL: &str = "https://github.com/Hyperdel/ScanX/releases/latest";
const API_URL: &str = "https://api.github.com/repos/Hyperdel/ScanX/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Version without the `v` prefix, for example `1.2.0`.
    pub version: String,
    /// Tag as published, for example `v1.2.0`.
    pub tag: String,
    /// `html_url` of the release (always https).
    pub url: String,
    /// Release notes (GitHub-flavoured Markdown).
    pub notes: String,
}

fn version_parts(version: &str) -> [u64; 3] {
    let core = version.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next().unwrap_or(core);
    let mut parts = [0u64; 3];
    for (slot, piece) in parts.iter_mut().zip(core.split('.')) {
        *slot = piece.trim().parse().unwrap_or(0);
    }
    parts
}

/// `true` when `latest` is a strictly newer semantic version than `current`.
/// A pre-release suffix (`1.2.0-rc1`) compares as its numeric core.
pub fn is_newer(latest: &str, current: &str) -> bool {
    version_parts(latest) > version_parts(current)
}

/// Turn a GitHub "latest release" JSON object into [`ReleaseInfo`].
pub fn parse_release(value: &Value) -> Option<ReleaseInfo> {
    if value.get("draft").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let tag = value.get("tag_name")?.as_str()?.trim().to_string();
    if tag.is_empty() {
        return None;
    }
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    let url = value
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://github.com/"))
        .unwrap_or(RELEASES_URL)
        .to_string();
    let notes = value
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Some(ReleaseInfo {
        version,
        tag,
        url,
        notes,
    })
}

/// Fetch the latest published release. Blocking: call from a worker thread.
/// Returns `None` for every error so callers never have to show one.
pub fn fetch_latest(timeout: Duration) -> Option<ReleaseInfo> {
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout)
        .user_agent(concat!("ScanX/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let response = client
        .get(API_URL)
        .header("Accept", "application/vnd.github+json")
        .send()
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    // Read the body as text and parse it with serde_json: reqwest is built
    // without its optional `json` feature.
    let body = response.text().ok()?;
    let value: Value = serde_json::from_str(&body).ok()?;
    parse_release(&value)
}

/// Open a URL in the default browser.
pub fn open_url(url: &str) -> bool {
    if !url.starts_with("https://") {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn().is_ok()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions() {
        assert!(is_newer("1.2.0", "1.0.0"));
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("2.0.0", "1.99.99"));
        assert!(is_newer("1.2.1", "1.2.0"));
        assert!(!is_newer("1.2.0", "1.2.0"));
        assert!(!is_newer("1.0.0", "1.2.0"));
        assert!(!is_newer("1.2.0-rc1", "1.2.0"));
        assert!(is_newer("1.2.0-rc1", "1.1.0"));
        assert!(!is_newer("garbage", "1.0.0"));
    }

    #[test]
    fn parses_release_payload_and_rejects_drafts() {
        let payload = serde_json::json!({
            "tag_name": "v1.2.0",
            "html_url": "https://github.com/Hyperdel/ScanX/releases/tag/v1.2.0",
            "body": "## ScanX 1.2.0\n\n- Arabic text renders correctly",
            "draft": false
        });
        let release = parse_release(&payload).expect("release");
        assert_eq!(release.version, "1.2.0");
        assert_eq!(release.tag, "v1.2.0");
        assert_eq!(
            release.url,
            "https://github.com/Hyperdel/ScanX/releases/tag/v1.2.0"
        );
        assert!(release.notes.contains("Arabic"));

        let draft = serde_json::json!({ "tag_name": "v9.9.9", "draft": true });
        assert!(parse_release(&draft).is_none());
        let bad_url = serde_json::json!({
            "tag_name": "v1.3.0",
            "html_url": "file:///etc/passwd"
        });
        assert_eq!(parse_release(&bad_url).unwrap().url, RELEASES_URL);
        assert!(parse_release(&serde_json::json!({})).is_none());
    }
}
