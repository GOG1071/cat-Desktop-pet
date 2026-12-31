//! GitHub releases lookup: pure parsing and version logic plus the two HTTP calls (list, download).

use serde_json::Value;
use std::fs::File;
use std::io;
use std::path::Path;
use std::time::Duration;

pub const REPO: &str = "GOG1071/cat-cursor-linux-focus";
const USER_AGENT: &str = "cat-cursor-pet-updater";

/// Which release asset belongs to this install.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Asset {
    Deb,
    Pacman,
    WinZip,
    MacDmg,
}

impl Asset {
    fn matches(self, name: &str) -> bool {
        match self {
            Asset::Deb => name.starts_with("cat-cursor-pet_") && name.ends_with("_amd64.deb"),
            Asset::Pacman => name.starts_with("cat-cursor-pet-") && name.ends_with(".pkg.tar.zst"),
            Asset::WinZip => name == "CatCursorPet-Windows-x64.zip",
            Asset::MacDmg => name == "CatCursorPet-macOS-M4.dmg",
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Found {
    pub version: String,
    pub url: String,
}

/// "2.1.1", "v2.1.1" or "linux-v2.1.1" -> (2, 1, 1). Pre-release suffixes are ignored.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches(|c: char| !c.is_ascii_digit());
    let core = s.split(|c| c == '-' || c == '+').next()?;
    let mut it = core.split('.');
    let n = |p: Option<&str>| p?.parse::<u64>().ok();
    let v = (n(it.next())?, n(it.next())?, n(it.next())?);
    it.next().is_none().then_some(v)
}

/// The newest non-draft, non-prerelease release that ships `asset`.
pub fn pick_latest(releases: &Value, asset: Asset) -> Option<Found> {
    let mut best: Option<((u64, u64, u64), Found)> = None;
    for r in releases.as_array()? {
        if r["draft"].as_bool() == Some(true) || r["prerelease"].as_bool() == Some(true) {
            continue;
        }
        let Some(ver) = r["tag_name"].as_str().and_then(parse_version) else { continue };
        let url = r["assets"].as_array().into_iter().flatten().find_map(|a| {
            let name = a["name"].as_str()?;
            asset.matches(name).then(|| a["browser_download_url"].as_str()).flatten()
        });
        let Some(url) = url else { continue };
        if best.as_ref().map_or(true, |(b, _)| ver > *b) {
            let version = format!("{}.{}.{}", ver.0, ver.1, ver.2);
            best = Some((ver, Found { version, url: url.to_string() }));
        }
    }
    best.map(|(_, f)| f)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(15)))
        .build()
        .into()
}

/// Newest release with `asset`. Tries the API; when it is rate limited (403/429) falls back to the
/// web pages, which are not under the API's 60-per-hour-per-IP limit. Errors name what failed.
pub fn latest(asset: Asset) -> Result<Found, String> {
    match latest_from_api(asset) {
        Err(ApiError::RateLimited(api)) => latest_from_web(asset)
            .map_err(|web| format!("Could not reach GitHub releases: {api}; the web fallback also failed: {web}")),
        Err(ApiError::Other(msg)) => Err(msg),
        Ok(found) => Ok(found),
    }
}

enum ApiError {
    /// HTTP 403 or 429: the text names the status.
    RateLimited(String),
    Other(String),
}

fn latest_from_api(asset: Asset) -> Result<Found, ApiError> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=30");
    let mut resp = agent().get(&url).header("Accept", "application/vnd.github+json").call().map_err(|e| match e {
        ureq::Error::StatusCode(code @ (403 | 429)) => ApiError::RateLimited(format!("API http status: {code}")),
        e => ApiError::Other(format!("Could not reach GitHub releases: {e}")),
    })?;
    let other = |m: String| ApiError::Other(m);
    let body = resp.body_mut().read_to_string().map_err(|e| other(format!("Could not read the releases list: {e}")))?;
    let json: Value =
        serde_json::from_str(&body).map_err(|e| other(format!("GitHub sent an unreadable releases list: {e}")))?;
    pick_latest(&json, asset)
        .ok_or_else(|| other(format!("No release of {REPO} has a download for this install ({asset:?})")))
}

/// "https://github.com/{REPO}/releases/tag/v2.3.1" (or the path alone) -> "v2.3.1".
pub fn tag_from_location(location: &str) -> Option<String> {
    let tag = location.trim().split_once("/releases/tag/")?.1;
    let tag = tag.split(|c| c == '?' || c == '#' || c == '/').next()?;
    let ok = !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'));
    ok.then(|| tag.to_string())
}

/// The first `/{REPO}/releases/download/{tag}/{name}` href in `html` whose name belongs to `asset`.
pub fn asset_url_from_html(html: &str, tag: &str, asset: Asset) -> Option<String> {
    let prefix = format!("href=\"/{REPO}/releases/download/{tag}/");
    html.match_indices(&prefix).find_map(|(i, _)| {
        let rest = &html[i + prefix.len()..];
        let name = &rest[..rest.find('"')?];
        asset.matches(name).then(|| format!("https://github.com/{REPO}/releases/download/{tag}/{name}"))
    })
}

fn latest_from_web(asset: Asset) -> Result<Found, String> {
    let no_redirect: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build()
        .into();
    let resp = no_redirect
        .get(&format!("https://github.com/{REPO}/releases/latest"))
        .call()
        .map_err(|e| format!("latest release page: {e}"))?;
    let location = resp.headers().get("location").and_then(|v| v.to_str().ok());
    let tag = location
        .and_then(tag_from_location)
        .ok_or_else(|| format!("latest release page gave no release tag (http status: {})", resp.status().as_u16()))?;
    let version = parse_version(&tag).ok_or_else(|| format!("latest release tag {tag:?} is not a version"))?;

    let mut resp = agent()
        .get(&format!("https://github.com/{REPO}/releases/expanded_assets/{tag}"))
        .call()
        .map_err(|e| format!("release assets page: {e}"))?;
    let html = resp.body_mut().read_to_string().map_err(|e| format!("release assets page unreadable: {e}"))?;
    let url = asset_url_from_html(&html, &tag, asset)
        .filter(|u| trusted(u))
        .ok_or_else(|| format!("latest release {tag} has no download for this install ({asset:?})"))?;
    Ok(Found { version: format!("{}.{}.{}", version.0, version.1, version.2), url })
}

/// Only ever download from this repo's release assets.
fn trusted(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
}

pub fn download(url: &str, dest: &Path) -> Result<u64, String> {
    if !trusted(url) {
        return Err(format!("Refusing to download from an unexpected address: {url}"));
    }
    let mut resp = agent().get(url).call().map_err(|e| format!("Download failed: {e}"))?;
    let mut out = File::create(dest).map_err(|e| format!("Cannot write {}: {e}", dest.display()))?;
    let n = io::copy(&mut resp.body_mut().as_reader(), &mut out).map_err(|e| format!("Download interrupted: {e}"))?;
    if n == 0 {
        return Err("Downloaded file is empty".into());
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Value {
        let dl = |n: &str, t: &str| json!({"name": n, "browser_download_url": format!("https://github.com/{REPO}/releases/download/{t}/{n}")});
        json!([
            {"tag_name": "v2.2.0", "assets": [dl("CatCursorPet-Windows-x64.zip", "v2.2.0"), dl("CatCursorPet-macOS-M4.dmg", "v2.2.0"),
                dl("cat-cursor-pet_2.2.0_amd64.deb", "v2.2.0"), dl("cat-cursor-pet-2.2.0-1-x86_64.pkg.tar.zst", "v2.2.0")]},
            {"tag_name": "v2.3.0", "prerelease": true, "assets": [dl("CatCursorPet-Windows-x64.zip", "v2.3.0")]},
            {"tag_name": "linux-v2.1.9", "assets": [dl("cat-cursor-pet_2.1.9_amd64.deb", "linux-v2.1.9")]},
            {"tag_name": "v2.1.10", "assets": [dl("CatCursorPet-Windows-x64.zip", "v2.1.10")]},
            {"tag_name": "nightly", "assets": [dl("CatCursorPet-Windows-x64.zip", "nightly")]}
        ])
    }

    #[test]
    fn versions_compare_numerically() {
        assert_eq!(parse_version("linux-v2.1.1"), Some((2, 1, 1)));
        assert_eq!(parse_version("v2.10.0-rc1"), Some((2, 10, 0)));
        assert!(parse_version("2.10.0") > parse_version("2.9.9"));
        assert_eq!(parse_version("nightly"), None);
        assert_eq!(parse_version("2.1"), None);
    }

    #[test]
    fn picks_newest_stable_release_with_the_platform_asset() {
        let r = sample();
        assert_eq!(pick_latest(&r, Asset::WinZip).unwrap().version, "2.2.0");
        assert_eq!(pick_latest(&r, Asset::Pacman).unwrap().version, "2.2.0");
        assert!(pick_latest(&r, Asset::Deb).unwrap().url.ends_with("cat-cursor-pet_2.2.0_amd64.deb"));
        assert_eq!(pick_latest(&json!([]), Asset::MacDmg), None);
    }

    #[test]
    fn linux_only_release_is_found_for_deb_but_not_for_mac() {
        let r = json!([sample()[2].clone()]);
        assert_eq!(pick_latest(&r, Asset::Deb).unwrap().version, "2.1.9");
        assert_eq!(pick_latest(&r, Asset::MacDmg), None);
    }

    #[test]
    fn only_this_repos_release_urls_are_trusted() {
        assert!(trusted(&format!("https://github.com/{REPO}/releases/download/v1/a.deb")));
        assert!(!trusted("https://evil.example/releases/download/v1/a.deb"));
    }

    const HTML_V231: &str = r#"<ul><li><a href="/GOG1071/cat-cursor-linux-focus/releases/download/v2.3.1/CatCursorPet-Windows-x64.zip" rel="nofollow">x</a></li>
<li><a href="/GOG1071/cat-cursor-linux-focus/releases/download/v2.3.1/cat-cursor-pet-2.3.1-1-x86_64.pkg.tar.zst" rel="nofollow">y</a></li>
<li><a href="/GOG1071/cat-cursor-linux-focus/releases/download/v2.3.1/cat-cursor-pet_2.3.1_amd64.deb" rel="nofollow">z</a></li>"#;

    #[test]
    fn tag_is_read_from_the_redirect_location() {
        let loc = format!("https://github.com/{REPO}/releases/tag/v2.3.1");
        assert_eq!(tag_from_location(&loc).as_deref(), Some("v2.3.1"));
        assert_eq!(tag_from_location(&format!("/{REPO}/releases/tag/linux-v2.1.9?x=1")).as_deref(), Some("linux-v2.1.9"));
        assert_eq!(tag_from_location("https://github.com/login"), None);
        assert_eq!(tag_from_location(&format!("{loc}\"><script>")), None);
    }

    #[test]
    fn asset_url_is_picked_from_expanded_assets_html() {
        let url = |a| asset_url_from_html(HTML_V231, "v2.3.1", a);
        let base = format!("https://github.com/{REPO}/releases/download/v2.3.1/");
        assert_eq!(url(Asset::Deb), Some(format!("{base}cat-cursor-pet_2.3.1_amd64.deb")));
        assert_eq!(url(Asset::Pacman), Some(format!("{base}cat-cursor-pet-2.3.1-1-x86_64.pkg.tar.zst")));
        assert_eq!(url(Asset::WinZip), Some(format!("{base}CatCursorPet-Windows-x64.zip")));
        assert!(trusted(&url(Asset::Deb).unwrap()));
        assert_eq!(url(Asset::MacDmg), None);
        assert_eq!(asset_url_from_html(HTML_V231, "v2.2.0", Asset::Deb), None);
    }

    /// Real network; run with `cargo test -p cat_cursor_pet updater -- --ignored`.
    #[test]
    #[ignore]
    fn live_web_fallback_finds_the_latest_release() {
        let f = latest_from_web(Asset::Deb).expect("fallback");
        println!("{f:?}");
        assert!(trusted(&f.url));
    }
}
