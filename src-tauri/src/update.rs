//! A newer version of this app: look on GitHub, fetch its installer and start it.
//!
//! Only a normal release counts, never a draft or a pre-release. Looking is an ordinary
//! request for a public page and can be switched off. GitHub's API would tell everything at
//! once, but it answers one address only 60 times an hour, and a whole company or a block
//! of flats can share one. The installer comes from the releases
//! of this project only and has to match the `.sha256` file published beside it. That finds
//! a damaged download; it does not protect from a release that was itself forged.
//!
//! On macOS the app only tells about the new version and opens its page: a copy that is not
//! signed by Apple has to be allowed by the person again anyway.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use reqwest::{header, redirect::Policy, StatusCode};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{DownloadState, YtDlpUse};

/// Leads on to the page of the newest normal release.
const LATEST: &str = "https://github.com/spekulanter/YouTubeDownloader/releases/latest";
const PAGES: &str = "https://github.com/spekulanter/YouTubeDownloader/releases/tag/";
const FILES: &str = "https://github.com/spekulanter/YouTubeDownloader/releases/download/";
const SOURCES: &str = "https://raw.githubusercontent.com/spekulanter/YouTubeDownloader/";
/// The installer has about 110 MB; anything near this is something else.
const MOST_BYTES: u64 = 600 << 20;
const MOST_NOTES: usize = 6_000;
/// For a short answer. The installer may take as long as it keeps coming.
const PATIENCE: Duration = Duration::from_secs(20);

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
    /// This copy can be replaced by the installer. A portable one, one from the MSI or one on
    /// macOS cannot.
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

/// Where the releases are. Tests bring their own place on this computer.
struct Origin {
    latest: String,
    files: String,
    sources: String,
    /// A file may be handed on to GitHub's own storage and nowhere else.
    github: bool,
}

impl Origin {
    fn here() -> Self {
        match trial() {
            Some(place) => Self { latest: format!("{place}/latest"), files: format!("{place}/files/"), sources: format!("{place}/sources/"), github: false },
            None => Self { latest: LATEST.into(), files: FILES.into(), sources: SOURCES.into(), github: true },
        }
    }

    fn http(&self) -> Result<reqwest::Client, String> {
        let github = self.github;
        client(Policy::custom(move |next| {
            let known = next.url().scheme() == "https"
                && next.url().host_str().is_some_and(|host| {
                    host == "github.com" || host.ends_with(".githubusercontent.com")
                });
            if github && known && next.previous().len() < 6 { next.follow() } else { next.stop() }
        }))
    }

    /// The newest normal release, when it is newer than this app.
    async fn look(&self, mine: &str) -> Result<Option<Release>, String> {
        let answer = client(Policy::none())?.get(&self.latest).timeout(PATIENCE).send().await.map_err(|_| UNREACHABLE)?;
        match answer.status() {
            StatusCode::NOT_FOUND => return Ok(None), // nothing was released yet
            StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => return Err(LIMITED.into()),
            status if !status.is_redirection() => return Err(UNREACHABLE.into()),
            _ => {}
        }
        let page = answer.headers().get(header::LOCATION).and_then(|page| page.to_str().ok()).unwrap_or_default();
        // Only the number is taken from the answer; every address is ours.
        match page.rsplit_once("/releases/tag/v") {
            Some((_, version)) if is_newer(version, mine) => self.release(version).await,
            _ => Ok(None),
        }
    }

    /// What is known about a version. None when it has nothing for this system, or when it is
    /// as old as 0.1.4, whose files had other names and no sum.
    async fn release(&self, version: &str) -> Result<Option<Release>, String> {
        let http = self.http()?;
        let file = package(version);
        let url = format!("{}v{version}/{file}", self.files);
        let sum_url = format!("{url}.sha256");
        let changes = format!("{}v{version}/CHANGELOG.md", self.sources);
        let (bytes, sum, changes) = tokio::join!(size_of(&http, &url), size_of(&http, &sum_url), async {
            get(&http, &changes).await?.text().await.map_err(|_| UNREACHABLE.to_owned())
        });
        let (Some(bytes), Some(_)) = (bytes?, sum?) else { return Ok(None) };
        // An update without its notes is still an update.
        let notes = changes.map(|all| notes_in(&all, version)).unwrap_or_default();
        Ok(Some(Release { version: version.to_owned(), notes, file, url, sum_url, bytes }))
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

/// The file of a release that is meant for this system.
fn package(version: &str) -> String {
    let end = if cfg!(target_os = "macos") { "macos-arm64.dmg" } else { "setup.exe" };
    format!("YouTubeDownloader-{version}-{end}")
}

fn client(onward: Policy) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("YouTubeDownloader")
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .redirect(onward)
        .build()
        .map_err(|_| UNREACHABLE.into())
}

/// How big a file is, None when it is not there.
async fn size_of(http: &reqwest::Client, url: &str) -> Result<Option<u64>, String> {
    let answer = http.head(url).timeout(PATIENCE).send().await.map_err(|_| UNREACHABLE)?;
    if answer.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let size = answer.headers().get(header::CONTENT_LENGTH).and_then(|size| size.to_str().ok()?.parse().ok());
    if answer.status().is_success() && size > Some(0) { Ok(size) } else { Err(UNREACHABLE.into()) }
}

/// The section of one version in CHANGELOG.md, without its heading.
fn notes_in(changelog: &str, version: &str) -> String {
    let start = format!("## [{version}]");
    let section = changelog.lines().skip_while(|line| !line.starts_with(&start)).skip(1).take_while(|line| !line.starts_with("## ["));
    section.collect::<Vec<_>>().join("\n").trim().chars().take(MOST_NOTES).collect()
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

/// The NSIS installer leaves its uninstaller beside the app. There is none on macOS.
pub fn is_installed() -> bool {
    if cfg!(not(windows)) {
        return false;
    }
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

    /// Serves `(path, status, body)` on this computer. The body of a 302 is where it leads.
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
                let onward = if status == 302 { format!("Location: {}\r\n", String::from_utf8_lossy(body)) } else { String::new() };
                let _ = write!(stream, "HTTP/1.1 {status} X\r\n{onward}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                if !asked.starts_with("HEAD") {
                    let _ = stream.write_all(body);
                }
            }
        });
        origin(&address)
    }

    fn origin(address: &str) -> Origin {
        Origin { latest: format!("{address}/latest"), files: format!("{address}/files/"), sources: format!("{address}/sources/"), github: false }
    }

    /// The pages of a release with everything it needs.
    fn released(address: &str, version: &str) -> Vec<(String, u16, Vec<u8>)> {
        let setup = format!("/files/v{version}/{}", package(version));
        let sum = format!("{}  setup\n", hex(&Sha256::digest(b"installer")));
        vec![
            ("/latest".into(), 302, format!("{address}/releases/tag/v{version}").into_bytes()),
            (format!("{setup}.sha256"), 200, sum.into_bytes()),
            (setup, 200, b"installer".to_vec()),
            (format!("/sources/v{version}/CHANGELOG.md"), 200, format!("# Zmeny\n\n## [{version}] dnes\n\n### Nové\n- Novinka\n\n## [0.0.1]\n- Staré\n").into_bytes()),
        ]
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

    #[tokio::test(flavor = "current_thread")]
    async fn a_newer_release_is_found_with_its_notes() {
        let newest = serve(|address| released(address, "0.3.0"));
        let found = newest.look("0.2.0").await.unwrap().unwrap();
        assert_eq!((found.version.as_str(), found.notes.as_str(), found.bytes), ("0.3.0", "### Nové\n- Novinka", 9));
        assert_eq!(newest.look("0.3.0").await, Ok(None));
        assert_eq!(newest.look("0.4.0").await, Ok(None));
        // The notes are not worth an error, the installer and its sum are needed.
        for (missing, fine) in [("CHANGELOG.md", true), (package("0.3.0").as_str(), false), (".sha256", false)] {
            let partly = serve(|address| released(address, "0.3.0").into_iter().filter(|page| !page.0.ends_with(missing)).collect());
            let found = partly.look("0.2.0").await.unwrap();
            assert_eq!(found.is_some(), fine, "{missing}");
            assert!(found.is_none_or(|release| release.notes.is_empty()));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn an_odd_answer_offers_nothing_and_silence_is_trouble() {
        for odd in ["https://github.com/x/releases", "/releases/tag/v0.3.0-rc1", "/releases/tag/0.3.0", "/releases/tag/v0.3.0/../../evil", ""] {
            assert_eq!(serve(|_| vec![("/latest".into(), 302, odd.into())]).look("0.2.0").await, Ok(None), "{odd}");
        }
        assert_eq!(serve(|_| Vec::new()).look("0.2.0").await, Ok(None));
        for (status, trouble) in [(500, UNREACHABLE), (200, UNREACHABLE), (403, LIMITED), (429, LIMITED)] {
            assert_eq!(serve(|_| vec![("/latest".into(), status, Vec::new())]).look("0.2.0").await, Err(trouble.into()), "{status}");
        }
        assert_eq!(origin("http://127.0.0.1:1").look("0.2.0").await, Err(UNREACHABLE.into()));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_installer_is_kept_only_when_it_matches_its_sum() {
        let setup = b"installer".to_vec();
        let good = format!("{}  {}\n", hex(&Sha256::digest(&setup)), package("0.3.0"));
        for (i, (sum, fine)) in [(good, true), ("0".repeat(64), false), ("odd".into(), false)].into_iter().enumerate() {
            let origin = serve(|address| {
                let mut pages = released(address, "0.3.0");
                pages.iter_mut().find(|page| page.0.ends_with(".sha256")).unwrap().2 = sum.into_bytes();
                pages
            });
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
                assert!(!folder.join(package("0.3.0")).exists());
            }
            let _ = fs::remove_dir_all(&folder);
        }
    }
}
