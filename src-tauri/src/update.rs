//! A newer version of this app: look on GitHub, fetch its installer and start it.
//!
//! Only a normal release counts, never a draft or a pre-release. Looking is an ordinary
//! request for a public page and can be switched off. The installer comes from the releases
//! of this project only and has to match the `.sha256` file published beside it. That finds
//! a damaged download; it does not protect from a release that was itself forged.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{DownloadState, YtDlpUse};

const LATEST: &str = "https://api.github.com/repos/spekulanter/YouTubeDownloader/releases/latest";
const PAGES: &str = "https://github.com/spekulanter/YouTubeDownloader/releases/tag/";
const FILES: &str = "https://github.com/spekulanter/YouTubeDownloader/releases/download/";
/// The installer has about 110 MB; anything near this is something else.
const MOST_BYTES: u64 = 600 << 20;
const MOST_NOTES: usize = 6_000;

const UNREACHABLE: &str = "GitHub sa neozýva. Skontroluj internet a skús to znova.";
/// GitHub answers only so many questions from one address in an hour.
pub const LIMITED: &str = "GitHub teraz neodpovedá, lebo z tvojej siete prišlo priveľa otázok. Skús to o hodinu.";
const BROKEN: &str = "Sťahovanie novej verzie sa prerušilo. Skús to znova.";
const DAMAGED: &str = "Stiahnutý inštalátor je poškodený, preto som ho zahodil. Skús to znova.";
const NO_ROOM: &str = "Novú verziu sa nepodarilo uložiť. Skontroluj voľné miesto na disku.";
const BUSY: &str = "Najprv nechaj dokončiť sťahovanie videí, potom aktualizuj appku.";

#[derive(Clone, Debug, PartialEq, Eq)]
struct Release {
    version: String,
    notes: String,
    file: String,
    url: String,
    sum_url: String,
    bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// This copy can be replaced by the installer. A portable one or one from the MSI cannot.
    installed: bool,
    newer: Option<NewVersion>,
}

#[derive(Serialize)]
struct NewVersion {
    version: String,
    notes: String,
    bytes: u64,
}

#[derive(Default)]
pub struct UpdateState {
    release: Mutex<Option<Release>>,
    installing: tokio::sync::Mutex<()>,
}

impl UpdateState {
    fn release(&self) -> MutexGuard<'_, Option<Release>> {
        self.release.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[derive(Deserialize)]
struct Told {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    body: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// Where the releases are. Tests bring their own place on this computer.
struct Origin {
    latest: String,
    files: String,
    /// A file may be handed on to GitHub's own storage and nowhere else.
    github: bool,
}

impl Origin {
    fn here() -> Self {
        match trial() {
            Some(place) => Self { latest: format!("{place}/latest"), files: format!("{place}/files/"), github: false },
            None => Self { latest: LATEST.into(), files: FILES.into(), github: true },
        }
    }

    fn http(&self) -> Result<reqwest::Client, String> {
        let github = self.github;
        let onward = reqwest::redirect::Policy::custom(move |next| {
            let known = next.url().scheme() == "https"
                && next.url().host_str().is_some_and(|host| {
                    host == "github.com" || host == "api.github.com" || host.ends_with(".githubusercontent.com")
                });
            if github && known && next.previous().len() < 6 { next.follow() } else { next.stop() }
        });
        reqwest::Client::builder()
            .user_agent("YouTubeDownloader")
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(30))
            .redirect(onward)
            .build()
            .map_err(|_| UNREACHABLE.into())
    }

    /// The newest normal release, when it is newer than this app.
    async fn look(&self, mine: &str) -> Result<Option<Release>, String> {
        let answer = self
            .http()?
            .get(&self.latest)
            .header("Accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| UNREACHABLE)?;
        if answer.status().as_u16() == 404 {
            return Ok(None); // nothing was released yet
        }
        if matches!(answer.status().as_u16(), 403 | 429) {
            return Err(LIMITED.into());
        }
        if !answer.status().is_success() {
            return Err(UNREACHABLE.into());
        }
        let told = answer.json::<Told>().await.map_err(|_| UNREACHABLE)?;
        Ok(self.release(told).filter(|release| is_newer(&release.version, mine)))
    }

    fn release(&self, told: Told) -> Option<Release> {
        if told.draft || told.prerelease {
            return None;
        }
        let version = told.tag_name.strip_prefix('v')?.to_owned();
        numbers(&version)?;
        let file = format!("YouTubeDownloader-{version}-setup.exe");
        let asset = |name: &str| {
            let found = told.assets.iter().find(|asset| asset.name == name)?;
            // The address is ours, not whatever the answer names.
            let url = format!("{}v{version}/{name}", self.files);
            (found.browser_download_url == url).then_some((url, found.size))
        };
        let (url, bytes) = asset(&file)?;
        let (sum_url, _) = asset(&format!("{file}.sha256"))?;
        let notes = told.body.unwrap_or_default().chars().take(MOST_NOTES).collect();
        Some(Release { version, notes, file, url, sum_url, bytes })
    }

    /// Fetch the installer into `folder` and check it. One that is there already is kept.
    async fn fetch(&self, release: &Release, folder: &Path, mut done: impl FnMut(u64)) -> Result<PathBuf, String> {
        let http = self.http()?;
        let told = get(&http, &release.sum_url).await?.text().await.map_err(|_| BROKEN)?;
        let sum = sum_in(&told).ok_or(DAMAGED)?;
        let installer = folder.join(&release.file);
        if sum_of(&installer).is_ok_and(|one| one == sum) {
            done(release.bytes);
            return Ok(installer);
        }
        let _ = fs::remove_dir_all(folder);
        fs::create_dir_all(folder).map_err(|_| NO_ROOM)?;
        // It gets its name only after the check.
        let part = folder.join("setup.part");
        let saved = async {
            let mut answer = get(&http, &release.url).await?;
            let mut file = fs::File::create(&part).map_err(|_| NO_ROOM)?;
            let mut hash = Sha256::new();
            let mut all = 0;
            while let Some(piece) = answer.chunk().await.map_err(|_| BROKEN)? {
                all += piece.len() as u64;
                if all > MOST_BYTES {
                    return Err(DAMAGED.to_owned());
                }
                file.write_all(&piece).map_err(|_| NO_ROOM)?;
                hash.update(&piece);
                done(all);
            }
            file.sync_all().map_err(|_| NO_ROOM)?;
            drop(file);
            if hex(&hash.finalize()) != sum {
                return Err(DAMAGED.into());
            }
            fs::rename(&part, &installer).map_err(|_| NO_ROOM.to_owned())
        }
        .await;
        if let Err(trouble) = saved {
            let _ = fs::remove_dir_all(folder);
            return Err(trouble);
        }
        Ok(installer)
    }
}

async fn get(http: &reqwest::Client, url: &str) -> Result<reqwest::Response, String> {
    http.get(url).send().await.and_then(reqwest::Response::error_for_status).map_err(|_| UNREACHABLE.into())
}

/// `1.2.3` and nothing else, so `1.2.3-beta` is never offered.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<&str> = version.split('.').collect();
    let number = |part: &str| part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok()).flatten();
    match parts[..] {
        [a, b, c] => Some([number(a)?, number(b)?, number(c)?]),
        _ => None,
    }
}

fn is_newer(theirs: &str, mine: &str) -> bool {
    matches!((numbers(theirs), numbers(mine)), (Some(a), Some(b)) if a > b)
}

/// The first SHA-256 in a `.sha256` file.
fn sum_in(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|word| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
}

fn sum_of(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(hex(&hash.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A development build can try an update against releases on this computer.
fn trial() -> Option<String> {
    let place = std::env::var("STREAMFORGE_RELEASES").ok()?;
    (cfg!(debug_assertions) && place.starts_with("http://127.0.0.1:")).then_some(place)
}

/// The NSIS installer leaves its uninstaller beside the app.
pub fn is_installed() -> bool {
    let beside = || Some(std::env::current_exe().ok()?.parent()?.join("uninstall.exe").is_file());
    trial().is_some() || beside().unwrap_or(false)
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_cache_dir().map(|cache| cache.join("update")).map_err(|_| NO_ROOM.into())
}

/// The installer is not needed once the new version runs. One that is still closing stays
/// until the next start.
pub fn tidy(app: &AppHandle) {
    if let Ok(folder) = folder(app) {
        let _ = fs::remove_dir_all(folder);
    }
}

/// Ask GitHub for the newest version.
#[tauri::command]
pub async fn check_update(app: AppHandle, state: State<'_, UpdateState>) -> Result<UpdateInfo, String> {
    let found = Origin::here().look(&app.package_info().version.to_string()).await?;
    let newer = found.as_ref().map(|release| NewVersion {
        version: release.version.clone(),
        notes: release.notes.clone(),
        bytes: release.bytes,
    });
    *state.release() = found;
    Ok(UpdateInfo { installed: is_installed(), newer })
}

/// Fetch the new version, start its installer and close. The installer shows only its
/// progress, keeps the history and the settings, and opens the new version.
#[tauri::command]
pub async fn install_update(app: AppHandle, state: State<'_, UpdateState>) -> Result<(), String> {
    let _one = state.installing.try_lock().map_err(|_| "Aktualizácia už prebieha.")?;
    let release = state.release().clone().ok_or("Novšia verzia nie je k dispozícii.")?;
    if !is_installed() {
        return Err("Túto kópiu appky treba aktualizovať ručne zo stránky vydania.".into());
    }
    let is_busy = || !app.state::<DownloadState>().jobs().is_empty();
    if is_busy() {
        return Err(BUSY.into());
    }
    let folder = folder(&app)?;
    let mut told = 0;
    let installer = Origin::here()
        .fetch(&release, &folder, |done| {
            // Every piece would be thousands of events.
            if done - told >= 1 << 20 || done == release.bytes {
                told = done;
                app.emit("update-progress", done).ok();
            }
        })
        .await?;
    // A preview or an update of yt-dlp may end first; a download has to be finished.
    let yt_dlp_use = app.state::<YtDlpUse>();
    let _alone = if is_busy() { None } else { Some(yt_dlp_use.0.write().await) };
    if _alone.is_none() || is_busy() {
        return Err(BUSY.into());
    }
    Command::new(&installer)
        .args(["/P", "/R", "/UPDATE"])
        // Not the folder of the app, which is about to be replaced.
        .current_dir(&folder)
        .spawn()
        .map_err(|_| "Windows nedovolil spustiť inštalátor. Skús to znova.")?;
    app.exit(0);
    Ok(())
}

/// The page of the newer version, for a copy that cannot be replaced from here.
#[tauri::command]
pub async fn open_release_page(state: State<'_, UpdateState>) -> Result<(), String> {
    let release = state.release().clone().ok_or("Novšia verzia nie je k dispozícii.")?;
    tauri_plugin_opener::open_url(format!("{PAGES}v{}", release.version), None::<&str>)
        .map_err(|e| format!("Stránku sa nepodarilo otvoriť: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, net::TcpListener};

    /// Serves `(path, status, body)` on this computer.
    fn serve(pages: impl FnOnce(&str) -> Vec<(String, u16, Vec<u8>)>) -> Origin {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let pages = pages(&address);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut asked = [0; 2048];
                let n = stream.read(&mut asked).unwrap_or(0);
                let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                let path = asked.split(' ').nth(1).unwrap_or("");
                let (status, body) = pages.iter().find(|page| page.0 == path).map_or((404, &[][..]), |page| (page.1, &page.2));
                let _ = write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(body);
            }
        });
        origin(&address)
    }

    fn origin(address: &str) -> Origin {
        Origin { latest: format!("{address}/latest"), files: format!("{address}/files/"), github: false }
    }

    fn told(address: &str, version: &str, extra: &str) -> Vec<u8> {
        let file = format!("YouTubeDownloader-{version}-setup.exe");
        let asset = |name: &str| {
            format!(r#"{{"name":"{name}","size":9,"browser_download_url":"{address}/files/v{version}/{name}"}}"#)
        };
        format!(
            r#"{{"tag_name":"v{version}","body":"Novinky"{extra},"assets":[{},{}]}}"#,
            asset(&file),
            asset(&format!("{file}.sha256"))
        )
        .into_bytes()
    }

    #[test]
    fn versions_compare_as_numbers_and_only_whole_ones_count() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("0.1.9", "0.2.0"));
        for odd in ["0.3.0-beta", "0.3", "0.3.0.1", "", "0.3.", "0.3.x", "+1.0.0"] {
            assert!(!is_newer(odd, "0.2.0"), "{odd}");
        }
    }

    #[test]
    fn a_normal_release_is_found_and_a_pre_release_is_not() {
        let place = "http://here";
        let read = |body: Vec<u8>| origin(place).release(serde_json::from_slice(&body).unwrap());
        let found = read(told(place, "0.3.0", "")).unwrap();
        assert_eq!((found.version.as_str(), found.notes.as_str(), found.bytes), ("0.3.0", "Novinky", 9));
        assert_eq!(read(told(place, "0.3.0", r#","prerelease":true"#)), None);
        assert_eq!(read(told(place, "0.3.0", r#","draft":true"#)), None);
        assert_eq!(read(told(place, "0.3.0-rc1", "")), None);
        assert_eq!(read(told("http://elsewhere", "0.3.0", "")), None);
        // Such as 0.1.4, whose files had other names and no sum.
        assert_eq!(read(br#"{"tag_name":"v0.1.4","body":null}"#.to_vec()), None);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn nothing_released_is_no_trouble_but_silence_is() {
        assert_eq!(serve(|_| Vec::new()).look("0.2.0").await, Ok(None));
        assert_eq!(serve(|_| vec![("/latest".into(), 500, Vec::new())]).look("0.2.0").await, Err(UNREACHABLE.into()));
        assert_eq!(serve(|_| vec![("/latest".into(), 403, Vec::new())]).look("0.2.0").await, Err(LIMITED.into()));
        assert_eq!(origin("http://127.0.0.1:1").look("0.2.0").await, Err(UNREACHABLE.into()));
        let newest = serve(|address| vec![("/latest".into(), 200, told(address, "0.3.0", ""))]);
        assert_eq!(newest.look("0.2.0").await.unwrap().unwrap().version, "0.3.0");
        assert_eq!(newest.look("0.3.0").await, Ok(None));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_installer_is_kept_only_when_it_matches_its_sum() {
        let setup = b"installer".to_vec();
        let good = format!("{}  YouTubeDownloader-0.3.0-setup.exe\n", hex(&Sha256::digest(&setup)));
        for (i, (sum, fine)) in [(good, true), ("0".repeat(64), false), ("odd".into(), false)].into_iter().enumerate() {
            let at = "/files/v0.3.0/YouTubeDownloader-0.3.0-setup.exe";
            let origin = serve(|address| vec![
                ("/latest".into(), 200, told(address, "0.3.0", "")),
                (at.into(), 200, setup.clone()),
                (format!("{at}.sha256"), 200, sum.into_bytes()),
            ]);
            let release = origin.look("0.2.0").await.unwrap().unwrap();
            let folder = std::env::temp_dir().join(format!("youtube-downloader-update-{}-{i}", std::process::id()));
            let mut seen = 0;
            let ended = origin.fetch(&release, &folder, |done| seen = done).await;
            if fine {
                assert_eq!(fs::read(ended.unwrap()).unwrap(), setup);
                assert_eq!(seen, 9);
                assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
                // The second time only the sum is asked for.
                let gone = Release { url: "http://127.0.0.1:1/".into(), ..release };
                assert!(origin.fetch(&gone, &folder, |_| ()).await.is_ok());
            } else {
                assert_eq!(ended, Err(DAMAGED.into()));
                assert!(!folder.join("YouTubeDownloader-0.3.0-setup.exe").exists());
            }
            let _ = fs::remove_dir_all(&folder);
        }
    }
}
