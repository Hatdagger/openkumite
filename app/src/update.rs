//! UPDATE on the Game data screen (the desktops and Android): the newest release of the repository this build came
//! from (`OPENKUMITE_UPDATE_REPO` when it was built, else openkumite/openkumite) is looked up on GitHub, and installed
//! over this one when it is newer: so a new version needs no reinstall, and the game data and the save stay.
//!
//! - Windows: the release's .zip for this machine (windows-amd64, windows-arm64), its SHA-256 checked against the
//!   release's SHA256SUMS; its openkumite.exe written beside the running one, which is renamed `openkumite.exe.old`
//!   (Windows lets a running program be renamed, not written over) and removed at the next start ([`cleanup`]).
//!   Then RESTART starts the new one.
//! - Android: the release's APK downloaded into the app's files folder and given to the system's installer
//!   (OpenKumiteActivity.installApk): Android asks once to allow installs from OpenKumite, then to update. It installs
//!   over this one only when the APK is signed with the same key, which keeps the game data and the save.
//! - Linux and macOS: the release's page in the browser (packages and app bundles update in their own ways).
//!
//! The look-up and the download run on a thread of their own; the screen shows [`view`] each frame and calls
//! [`press`] when the row is chosen.

use std::sync::Mutex;
use std::time::Duration;

/// The repository whose releases this build follows.
pub const REPO: &str = match option_env!("OPENKUMITE_UPDATE_REPO") {
    Some(r) => r,
    None => "openkumite/openkumite",
};

/// This build's version: its release's tag (`OPENKUMITE_TAG`, set by release.yml), else Cargo.toml's.
pub const VERSION: &str = match option_env!("OPENKUMITE_TAG") {
    Some(t) => t,
    None => concat!("v", env!("CARGO_PKG_VERSION")),
};

/// What the updater is doing.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    /// This build is the newest.
    Current,
    /// A newer release, with a download for this device.
    Available(Release),
    /// Newer, but no file of it is for this device (or it opens in the browser).
    Page(Release),
    Downloading {
        tag: String,
        done: u64,
        total: u64,
    },
    /// Installed (Windows: restart to use it) or handed to the installer (Android).
    Ready(String),
    Failed(String),
}

/// A release found newer.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub tag: String,
    /// Its page on GitHub.
    pub page: String,
    /// The file for this device: its name, its URL, its size.
    pub asset: Option<(String, String, u64)>,
    /// The release's SHA256SUMS, when it has one.
    pub sums: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State::Idle);

fn set(s: State) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

fn get() -> State {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The row as the screen shows it: its text, the note on its right, whether it can be chosen now.
pub fn view() -> (String, String, bool) {
    let mb = |b: u64| b as f64 / 1e6;
    match get() {
        State::Idle => ("CHECK FOR UPDATES".into(), VERSION.into(), true),
        State::Checking => ("CHECK FOR UPDATES".into(), "CHECKING...".into(), false),
        State::Current => ("CHECK FOR UPDATES".into(), format!("{VERSION} · UP TO DATE"), true),
        State::Available(r) => (format!("UPDATE TO {}", r.tag), r.asset.map_or(String::new(), |(_, _, size)| format!("{:.0} MB", mb(size))), true),
        State::Page(r) => (format!("GET {}", r.tag), "OPENS ITS PAGE".into(), true),
        State::Downloading { done, total, .. } => ("DOWNLOADING".into(), format!("{:.0} / {:.0} MB", mb(done), mb(total)), false),
        State::Ready(tag) if cfg!(target_os = "android") => ("UPDATE".into(), format!("{tag}: FOLLOW THE INSTALLER"), true),
        State::Ready(tag) => ("RESTART".into(), format!("{tag} INSTALLED"), true),
        State::Failed(e) => ("CHECK FOR UPDATES".into(), e, true),
    }
}

/// The row chosen: look the newest release up, install it, or restart into it.
pub fn press() {
    match get() {
        State::Checking | State::Downloading { .. } => {}
        State::Available(r) => {
            set(State::Downloading { tag: r.tag.clone(), done: 0, total: r.asset.as_ref().map_or(0, |a| a.2) });
            std::thread::spawn(move || {
                let tag = r.tag.clone();
                set(match install(r) {
                    Ok(()) => State::Ready(tag),
                    Err(e) => {
                        log::warn!("update: {e:#}");
                        State::Failed(short(&e))
                    }
                })
            });
        }
        State::Page(r) => open_page(&r.page),
        #[cfg(not(target_os = "android"))]
        State::Ready(_) => restart(),
        #[cfg(target_os = "android")]
        State::Ready(_) => set(State::Idle),
        State::Idle | State::Current | State::Failed(_) => {
            set(State::Checking);
            std::thread::spawn(|| {
                set(match check() {
                    Ok(s) => s,
                    Err(e) => {
                        log::warn!("update check: {e:#}");
                        State::Failed(short(&e))
                    }
                })
            });
        }
    }
}

/// An error as the row's note: its first line, upper case, cut short.
fn short(e: &anyhow::Error) -> String {
    let s = e.to_string();
    let line = s.lines().next().unwrap_or_default().to_uppercase();
    if line.chars().count() > 44 {
        format!("{}...", line.chars().take(41).collect::<String>())
    } else {
        line
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .user_agent(concat!("OpenKumite/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The file of a release for this device: its name's ending.
fn asset_suffix() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("-windows-amd64.zip"),
        ("windows", "aarch64") => Some("-windows-arm64.zip"),
        ("android", "aarch64") => Some("-android-arm64.apk"),
        _ => None,
    }
}

/// The newest release of [`REPO`] against this build.
fn check() -> anyhow::Result<State> {
    let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=30");
    let mut resp = agent().get(&url).header("Accept", "application/vnd.github+json").call().map_err(|e| match e {
        ureq::Error::StatusCode(404) => anyhow::anyhow!("no releases at {REPO}"),
        ureq::Error::StatusCode(403 | 429) => anyhow::anyhow!("GitHub is busy: try again later"),
        e => anyhow::anyhow!("no connection ({e})"),
    })?;
    let list: serde_json::Value = resp.body_mut().read_json()?;
    Ok(newest(&list, VERSION, asset_suffix()))
}

/// Of GitHub's list of releases, the newest one past `current` (pre-releases only when `current` is one), as a
/// [`State`].
fn newest(list: &serde_json::Value, current: &str, suffix: Option<&str>) -> State {
    let mine = parse(current);
    let pre_ok = mine.as_ref().is_none_or(|v| v.3.is_some());
    let best = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true && (pre_ok || r["prerelease"] != true))
        .filter_map(|r| Some((parse(r["tag_name"].as_str()?)?, r)))
        .max_by(|a, b| cmp(&a.0, &b.0));
    let Some((v, r)) = best else { return State::Current };
    if mine.as_ref().is_some_and(|m| cmp(&v, m) != std::cmp::Ordering::Greater) {
        return State::Current;
    }
    let assets: Vec<(String, String, u64)> = r["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a["name"].as_str()?.to_string(), a["browser_download_url"].as_str()?.to_string(), a["size"].as_u64().unwrap_or(0))))
        .collect();
    let release = Release {
        tag: r["tag_name"].as_str().unwrap_or_default().to_string(),
        page: r["html_url"].as_str().unwrap_or_default().to_string(),
        asset: suffix.and_then(|s| assets.iter().find(|a| a.0.ends_with(s)).cloned()),
        sums: assets.iter().find(|a| a.0 == "SHA256SUMS").map(|a| a.1.clone()),
    };
    if release.asset.is_some() {
        State::Available(release)
    } else {
        State::Page(release)
    }
}

/// A version: vMAJOR.MINOR.PATCH and its pre-release part (`-dev.abc1234`, `-rc.1`).
type Version = (u64, u64, u64, Option<String>);

fn parse(tag: &str) -> Option<Version> {
    let t = tag.trim().strip_prefix('v').unwrap_or(tag.trim());
    let (core, pre) = match t.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (t, None),
    };
    let mut n = core.split('.').map(|x| x.parse::<u64>().ok());
    Some((n.next()??, n.next()??, n.next()??, pre))
}

/// Semantic versioning's order: a pre-release before its release.
fn cmp(a: &Version, b: &Version) -> std::cmp::Ordering {
    (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)).then_with(|| match (&a.3, &b.3) {
        (None, None) => std::cmp::Ordering::Equal,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(x), Some(y)) => x.cmp(y),
    })
}

#[cfg_attr(not(any(windows, target_os = "android")), allow(dead_code))]
/// The release's file downloaded into `to` (the progress in [`STATE`]), its SHA-256 checked when the release lists it.
fn download(r: &Release, to: &std::path::Path) -> anyhow::Result<()> {
    use sha2::Digest;
    use std::io::{Read, Write};
    let (name, url, size) = r.asset.clone().ok_or_else(|| anyhow::anyhow!("no file for this device"))?;
    let want = match &r.sums {
        Some(u) => {
            let text = agent().get(u).call()?.body_mut().read_to_string()?;
            text.lines().find_map(|l| l.split_once(char::is_whitespace).filter(|(_, n)| n.trim().trim_start_matches('*') == name).map(|(h, _)| h.to_ascii_lowercase()))
        }
        None => None,
    };
    let mut resp = agent().get(&url).call().map_err(|e| anyhow::anyhow!("download failed ({e})"))?;
    let mut body = resp.body_mut().with_config().limit(4_000_000_000).reader();
    let mut file = std::fs::File::create(to)?;
    let mut hash = sha2::Sha256::new();
    let mut buf = vec![0; 1 << 16];
    let mut done = 0u64;
    loop {
        let n = body.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
        done += n as u64;
        set(State::Downloading { tag: r.tag.clone(), done, total: size.max(done) });
    }
    file.sync_all()?;
    let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if let Some(want) = want {
        anyhow::ensure!(want == got, "the download is damaged: try again");
    }
    Ok(())
}

/// Windows: the new openkumite.exe (and serve.exe) put in place of this one's.
#[cfg(windows)]
fn install(r: Release) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let dir = exe.parent().ok_or_else(|| anyhow::anyhow!("no folder for the program"))?.to_path_buf();
    let zip_path = dir.join("openkumite-update.zip");
    let out = (|| {
        download(&r, &zip_path)?;
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
        let mut put = 0;
        for name in ["openkumite.exe", "serve.exe"] {
            let Some(index) = (0..zip.len()).find(|&i| zip.by_index(i).is_ok_and(|e| e.name().is_ok_and(|n| n.rsplit('/').next() == Some(name)))) else { continue };
            let target = if name == "openkumite.exe" { exe.clone() } else { dir.join(name) };
            let new = target.with_extension("exe.new");
            std::io::copy(&mut zip.by_index(index)?, &mut std::fs::File::create(&new)?)?;
            let old = target.with_extension("exe.old");
            let _ = std::fs::remove_file(&old);
            if target.exists() {
                std::fs::rename(&target, &old).map_err(|e| anyhow::anyhow!("cannot replace {name} ({e}): move OpenKumite to a folder of your own"))?;
            }
            if let Err(e) = std::fs::rename(&new, &target) {
                let _ = std::fs::rename(&old, &target);
                anyhow::bail!("cannot replace {name}: {e}");
            }
            put += 1;
        }
        anyhow::ensure!(put > 0, "the download has no openkumite.exe");
        Ok(())
    })();
    let _ = std::fs::remove_file(&zip_path);
    out
}

/// Android: the APK handed to the system's installer.
#[cfg(target_os = "android")]
fn install(r: Release) -> anyhow::Result<()> {
    let dir = kumite_assets::console::platform::android::files_dir().ok_or_else(|| anyhow::anyhow!("no files folder"))?;
    let apk = dir.join("update.apk");
    download(&r, &apk)?;
    crate::android::install_apk(&apk)
}

/// Elsewhere there is nothing to install (the row opens the page instead).
#[cfg(not(any(windows, target_os = "android")))]
fn install(r: Release) -> anyhow::Result<()> {
    open_page(&r.page);
    Ok(())
}

/// The release's page in the system's browser.
fn open_page(url: &str) {
    #[cfg(target_os = "android")]
    crate::android::open_url(url);
    #[cfg(not(target_os = "android"))]
    {
        let r = if cfg!(windows) {
            std::process::Command::new("explorer").arg(url).spawn()
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg(url).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(url).spawn()
        };
        if let Err(e) = r {
            set(State::Failed(format!("OPEN {url}")));
            log::warn!("no browser: {e}");
        }
    }
}

/// This program started again (the new version, with the same arguments), and this one ended.
#[cfg(not(target_os = "android"))]
pub fn restart() {
    match std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(std::env::args().skip(1)).spawn()) {
        Ok(_) => std::process::exit(0),
        Err(e) => set(State::Failed(format!("RESTART OPENKUMITE ({e})").to_uppercase())),
    }
}

/// At start: the program an update replaced, removed.
pub fn cleanup() {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        for p in [exe.with_extension("exe.old"), exe.with_file_name("serve.exe.old"), exe.with_file_name("openkumite-update.zip")] {
            let _ = std::fs::remove_file(p);
        }
    }
    #[cfg(target_os = "android")]
    if let Some(dir) = kumite_assets::console::platform::android::files_dir() {
        let _ = std::fs::remove_file(dir.join("update.apk"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions_in_order() {
        let v = |s| parse(s).unwrap();
        assert_eq!(cmp(&v("v0.11.0"), &v("v0.10.9")), std::cmp::Ordering::Greater);
        assert_eq!(cmp(&v("v0.10.0"), &v("v0.10.0-dev.e35b211")), std::cmp::Ordering::Greater);
        assert_eq!(cmp(&v("v1.0.0-rc.2"), &v("v1.0.0-rc.1")), std::cmp::Ordering::Greater);
        assert_eq!(parse("nightly"), None);
    }

    #[test]
    fn the_newest_release_for_this_device() {
        let list = json!([
            {"tag_name": "v0.12.0-rc.1", "prerelease": true, "html_url": "p12", "assets": []},
            {"tag_name": "v0.11.0", "html_url": "p11", "assets": [
                {"name": "openkumite-v0.11.0-windows-amd64.zip", "browser_download_url": "w", "size": 30},
                {"name": "openkumite-v0.11.0-android-arm64.apk", "browser_download_url": "a", "size": 40},
                {"name": "SHA256SUMS", "browser_download_url": "s", "size": 1}]},
            {"tag_name": "v0.10.0", "html_url": "p10", "assets": []},
            {"tag_name": "v0.13.0", "draft": true, "assets": []},
        ]);
        let State::Available(r) = newest(&list, "v0.10.0", Some("-android-arm64.apk")) else { panic!() };
        assert_eq!((r.tag.as_str(), r.asset.unwrap().1.as_str(), r.sums.as_deref()), ("v0.11.0", "a", Some("s")));
        assert!(matches!(newest(&list, "v0.10.0", None), State::Page(r) if r.page == "p11"));
        assert_eq!(newest(&list, "v0.11.0", Some("-windows-amd64.zip")), State::Current);
        // a pre-release build follows pre-releases
        assert!(matches!(newest(&list, "v0.11.0-dev.abc", None), State::Page(r) if r.tag == "v0.12.0-rc.1"));
    }
}
