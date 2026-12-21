//! Newer versions of CHYSTO from its GitHub releases.
//!
//! The check asks the GitHub API through the `curl.exe` that ships with
//! Windows; any failure, a private repository included, means "nothing new".
//! An installed copy updates itself: it downloads the release's exe and its
//! SHA-256, compares them, and swaps the program file. A copy run without
//! installing only points to the release page.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::setup;

const LATEST: &str = "https://api.github.com/repos/chysto-tweaks/chysto/releases/latest";
/// Where the release page opens. Fixed here, never taken from the interface or the API.
pub const RELEASES_PAGE: &str = "https://github.com/chysto-tweaks/chysto/releases/latest";
const ASSET: &str = "CHYSTO-portable.exe";
/// What the running program is renamed to while the new one takes its place.
pub const OLD_EXE: &str = "CHYSTO.old.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Available {
    pub version: String,
    /// The release notes, as written on GitHub.
    pub notes: String,
    exe: String,
    sha256: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// The API address. A development build may be pointed elsewhere to test updating.
fn latest_url() -> String {
    if cfg!(debug_assertions)
        && let Ok(url) = std::env::var("CHYSTO_UPDATE_API")
    {
        return url;
    }
    LATEST.to_string()
}

fn curl() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&root).join("System32").join("curl.exe")
}

/// Fetches an address; with `to`, into that file.
fn fetch(url: &str, to: Option<&Path>, seconds: u32) -> Result<Vec<u8>, String> {
    let mut command = Command::new(curl());
    command
        .args(["--silent", "--show-error", "--fail", "--location", "--proto", "=https,file"])
        .args(["--max-time", &seconds.to_string()])
        .args(["--header", "Accept: application/vnd.github+json", "--user-agent", "CHYSTO"]);
    if let Some(to) = to {
        command.arg("--output").arg(to);
    }
    let output = command.arg(url).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

/// `0.10.2` as numbers. A version with a suffix (`1.0.0-beta`) is not a release.
fn numbers(version: &str) -> Option<Vec<u64>> {
    let version = version.trim().trim_start_matches(['v', 'V']);
    if version.contains('-') {
        return None;
    }
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// Whether `tag` names a later release than `current`.
pub fn is_newer(current: &str, tag: &str) -> bool {
    match (numbers(current), numbers(tag)) {
        (Some(mut current), Some(mut tag)) => {
            let len = current.len().max(tag.len());
            current.resize(len, 0);
            tag.resize(len, 0);
            tag > current
        }
        _ => false,
    }
}

/// A newer release, if GitHub has one. Never an error: no network, no answer.
pub fn check() -> Option<Available> {
    let text = fetch(&latest_url(), None, 5).ok()?;
    let release: Release = serde_json::from_slice(&text).ok()?;
    if !is_newer(env!("CARGO_PKG_VERSION"), &release.tag_name) {
        return None;
    }
    let url = |name: &str| release.assets.iter().find(|asset| asset.name == name).map(|asset| asset.browser_download_url.clone());
    Some(Available {
        version: release.tag_name.trim_start_matches(['v', 'V']).to_string(),
        exe: url(ASSET)?,
        sha256: url(&format!("{ASSET}.sha256"))?,
        notes: release.body,
    })
}

/// The SHA-256 of a file, as lowercase hex.
pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The hash a `.sha256` file states: its first word.
pub fn stated_hash(text: &str) -> Option<String> {
    let word = text.split_whitespace().next()?.to_lowercase();
    (word.len() == 64 && word.chars().all(|c| c.is_ascii_hexdigit())).then_some(word)
}

/// Downloads the new version into `folder` and returns its path once its hash is right.
pub fn download(update: &Available, folder: &Path) -> Result<PathBuf, setup::Problem> {
    std::fs::create_dir_all(folder).map_err(|e| setup::Problem::new("update_download", e))?;
    let exe = folder.join(ASSET);
    fetch(&update.exe, Some(&exe), 600).map_err(|e| setup::Problem::new("update_download", e))?;
    let stated = fetch(&update.sha256, None, 30).map_err(|e| setup::Problem::new("update_download", e))?;
    let stated = stated_hash(&String::from_utf8_lossy(&stated)).ok_or_else(|| setup::Problem::new("update_hash", "no hash"))?;
    let actual = sha256_of(&exe).map_err(|e| setup::Problem::new("update_download", e))?;
    if actual != stated {
        let _ = std::fs::remove_file(&exe);
        return Err(setup::Problem::new("update_hash", format!("{actual} ≠ {stated}")));
    }
    Ok(exe)
}

/// Puts `new` in place of the installed program. The running file is moved
/// aside first (Windows lets a running program be renamed, not overwritten);
/// if the copy fails it is moved back.
pub fn replace(layout: &setup::Layout, new: &Path, version: &str) -> Result<(), setup::Problem> {
    let exe = layout.exe();
    let old = layout.dir.join(OLD_EXE);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| setup::Problem::new("update_replace", e))?;
    if let Err(error) = std::fs::copy(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(setup::Problem::new("update_replace", error));
    }
    if layout.registry {
        setup::register(layout, version).map_err(|e| setup::Problem::new("setup_registry", e))?;
    }
    Ok(())
}

/// Deletes what an earlier update left behind. Harmless when there is nothing.
pub fn tidy(layout: &setup::Layout, downloads: &Path) {
    let _ = std::fs::remove_file(layout.dir.join(OLD_EXE));
    let _ = std::fs::remove_dir_all(downloads);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_higher_release_number_counts_as_newer() {
        assert!(is_newer("0.1.0", "v0.2.0"));
        assert!(is_newer("0.1.0", "v0.1.1"));
        assert!(is_newer("0.9.0", "0.10.0"));
        assert!(is_newer("0.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "v0.1.0"));
        assert!(!is_newer("0.2.0", "v0.1.9"));
        assert!(!is_newer("0.1.0", "v0.2.0-beta"));
        assert!(!is_newer("0.1.0", "latest"));
    }

    #[test]
    fn the_hash_file_is_read_as_github_writes_it() {
        let hash = "a".repeat(64);
        assert_eq!(stated_hash(&format!("{hash}  CHYSTO-portable.exe\n")), Some(hash.clone()));
        assert_eq!(stated_hash(&hash.to_uppercase()), Some(hash));
        assert_eq!(stated_hash("nothing here"), None);
        assert_eq!(stated_hash(""), None);
    }

    fn sandbox(name: &str) -> (setup::Layout, PathBuf) {
        let root = std::env::temp_dir().join(format!("chysto-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Programs")).unwrap();
        let layout = setup::Layout {
            dir: root.join("Programs"),
            start_menu: root.join("Start"),
            desktop: root.join("Desktop"),
            portable_mark: root.join("portable"),
            registry: false,
        };
        (layout, root)
    }

    #[test]
    fn a_downloaded_file_with_the_wrong_hash_is_thrown_away() {
        let (layout, root) = sandbox("hash");
        let server = root.join("server");
        std::fs::create_dir_all(&server).unwrap();
        std::fs::write(server.join(ASSET), b"new program").unwrap();
        let good = sha256_of(&server.join(ASSET)).unwrap();
        let url = |name: &str| format!("file:///{}", server.join(name).display().to_string().replace('\\', "/"));

        std::fs::write(server.join("right.sha256"), format!("{good}  {ASSET}")).unwrap();
        std::fs::write(server.join("wrong.sha256"), format!("{}  {ASSET}", "0".repeat(64))).unwrap();
        let update = |sha: &str| Available { version: "9.0.0".into(), notes: String::new(), exe: url(ASSET), sha256: url(sha) };

        let bad = download(&update("wrong.sha256"), &root.join("dl"));
        assert_eq!(bad.unwrap_err().code, "update_hash");
        assert!(!root.join("dl").join(ASSET).exists());

        let new = download(&update("right.sha256"), &root.join("dl")).unwrap();
        std::fs::write(layout.exe(), b"old program").unwrap();
        replace(&layout, &new, "9.0.0").unwrap();
        assert_eq!(std::fs::read(layout.exe()).unwrap(), b"new program");
        assert_eq!(std::fs::read(layout.dir.join(OLD_EXE)).unwrap(), b"old program");
        tidy(&layout, &root.join("dl"));
        assert!(!layout.dir.join(OLD_EXE).exists() && !root.join("dl").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}