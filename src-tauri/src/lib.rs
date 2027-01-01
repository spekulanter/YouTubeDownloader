mod children;
#[cfg(target_os = "macos")]
mod mac;
mod notify;
mod update;

use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{atomic::{AtomicU64, Ordering}, Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use url::Url;

const PROGRESS_PREFIX: &str = "__SF_PROGRESS__";
const FILE_PREFIX: &str = "__SF_FILE__";
/// yt-dlp may use only what it knows about YouTube. Some links there lead on to any address,
/// such as `consent.youtube.com/m?continue=`, and it would follow them even into a home network.
const ONLY_YOUTUBE: [&str; 2] = ["--use-extractors", "youtube.*"];
/// How much of a playlist is read.
const MOST_ENTRIES: usize = 200;
/// An MP4 with H.264 and AAC, which every player, television and editor can read.
const COMPATIBLE_MP4: &str = "mp4-h264";
/// Finds the resolution for the file name, each step better than the one before: the height,
/// the usual name for the longer side (a film of 1920x800 is 1080p), and what YouTube says.
/// The last one is missing for some formats, such as the one called Premium.
const RESOLUTION_STEPS: [&str; 3] = [
    r"video:%(height)s:(?P<sf_res>\d+)",
    concat!(
        "video:%(width)s %(height)s 7680=4320 4096=2160 3840=2160 2560=1440 1920=1080 1280=720 854=480 640=360 426=240 256=144",
        r":\b(?P<sf_side>\d+) .*\b(?P=sf_side)=(?P<sf_res>\d+)",
    ),
    r"video:%(format_note)s:(?P<sf_res>\d+)p",
];
/// YouTube now and then refuses a request it accepts a moment later, sometimes twice in
/// a row. These are the pauses before the second, third and fourth try, in seconds.
const DOWNLOAD_PAUSES: [u64; 3] = [2, 6, 15];
/// Somebody waits for the preview, so it is asked for again sooner.
const PREVIEW_PAUSES: [u64; 3] = [1, 3, 6];

fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    // Its own group, so it can be ended with everything it starts (children.rs).
    #[cfg(unix)]
    command.process_group(0);
    command
}

/// The downloads that are going on now, by the id the UI gave them.
#[derive(Default)]
struct DownloadState(Mutex<HashMap<String, ActiveJob>>);

#[derive(Clone, Default)]
struct ActiveJob {
    /// None while yt-dlp does not run: at the start and between two tries.
    pid: Option<u32>,
    cancelled: bool,
    /// Ends the pause between two tries when the job is cancelled.
    wake: Arc<tokio::sync::Notify>,
}

impl DownloadState {
    fn jobs(&self) -> MutexGuard<'_, HashMap<String, ActiveJob>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A job is known from its very start, so it can be cancelled before yt-dlp runs.
    fn begin(&self, id: &str) -> Result<(), String> {
        let mut jobs = self.jobs();
        if jobs.contains_key(id) {
            return Err("Toto sťahovanie už prebieha.".into());
        }
        jobs.insert(id.to_owned(), ActiveJob::default());
        Ok(())
    }

    /// Remember the process. False means the job was cancelled in the meantime.
    fn runs_as(&self, id: &str, pid: u32) -> bool {
        match self.jobs().get_mut(id) {
            Some(job) => {
                job.pid = Some(pid);
                !job.cancelled
            }
            None => false,
        }
    }

    /// Mark the job as cancelled and tell which process has to end, if it runs already.
    fn cancel(&self, id: &str) -> Result<Option<u32>, String> {
        let mut jobs = self.jobs();
        let job = jobs.get_mut(id).ok_or_else(|| "Sťahovanie už nie je aktívne.".to_string())?;
        job.cancelled = true;
        job.wake.notify_one();
        Ok(job.pid)
    }

    /// The process ended. Its number may belong to another program from now on.
    fn stopped(&self, id: &str) {
        if let Some(job) = self.jobs().get_mut(id) {
            job.pid = None;
        }
    }

    /// Wait before the next try. False means the job was cancelled.
    async fn pause(&self, id: &str, time: Duration) -> bool {
        let wake = self.jobs().get(id).map(|job| job.wake.clone());
        let Some(wake) = wake else { return false };
        let _ = tokio::time::timeout(time, wake.notified()).await;
        !self.is_cancelled(id)
    }

    fn is_cancelled(&self, id: &str) -> bool {
        self.jobs().get(id).is_some_and(|job| job.cancelled)
    }

    /// Forget the job. True means it was cancelled.
    fn finish(&self, id: &str) -> bool {
        self.jobs().remove(id).is_some_and(|job| job.cancelled)
    }
}

/// Whoever runs yt-dlp holds this for reading. An update replaces the program file, so it
/// needs the lock for writing: nothing runs then and nothing starts.
#[derive(Default)]
struct YtDlpUse(tokio::sync::RwLock<()>);

/// Counts the previews that were asked for. Only the last one is still wanted.
#[derive(Default)]
struct PreviewState(AtomicU64);

/// How one run of yt-dlp ended.
enum Outcome {
    /// `already_there` means that the folder had the file and nothing was downloaded.
    Completed { file: Option<String>, already_there: bool },
    Failed { code: String, detail: String },
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DownloadRequest {
    id: String,
    url: String,
    output_dir: String,
    mode: String,
    quality: String,
    container: String,
    audio_format: String,
    codec: String,
    subtitles: bool,
    auto_subtitles: bool,
    subtitle_languages: String,
    thumbnail: bool,
    cookies_from_browser: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoMetadata {
    id: String,
    title: String,
    uploader: Option<String>,
    thumbnail: Option<String>,
    duration: Option<f64>,
    webpage_url: String,
    is_live: bool,
}

#[derive(Serialize)]
struct Playlist {
    title: String,
    uploader: Option<String>,
    /// There can be more than what was read.
    more: bool,
    entries: Vec<PlaylistEntry>,
}

#[derive(Debug, PartialEq, Serialize)]
struct PlaylistEntry {
    url: String,
    title: String,
    thumbnail: Option<String>,
    duration: Option<f64>,
    /// A private or a deleted video still has its place in the list.
    available: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProgressPayload {
    id: String,
    status: String,
    percent: Option<f64>,
    speed: Option<String>,
    eta: Option<String>,
    message: Option<String>,
    file_path: Option<String>,
    error_code: Option<String>,
    error_detail: Option<String>,
    /// Which try this is, such as 2/4. Nothing for the first one.
    attempt: Option<String>,
    /// The folder had the file before, so nothing was downloaded.
    already_there: bool,
}

impl ProgressPayload {
    fn status(id: &str, status: &str, message: impl Into<String>) -> Self {
        Self {
            id: id.to_owned(),
            status: status.to_owned(),
            percent: None,
            speed: None,
            eta: None,
            message: Some(message.into()),
            file_path: None,
            error_code: None,
            error_detail: None,
            attempt: None,
            already_there: false,
        }
    }
}

/// `tried` is how many pauses there were already.
fn attempt_label(tried: usize, pauses: &[u64]) -> Option<String> {
    (tried > 0).then(|| format!("{}/{}", tried + 1, pauses.len() + 1))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolInfo {
    available: bool,
    version: Option<String>,
    path: Option<String>,
    source: Option<String>,
    error: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolStatus {
    yt_dlp: ToolInfo,
    ffmpeg: ToolInfo,
    deno: ToolInfo,
}

impl ToolStatus {
    /// Every tool was found and is still where it was.
    fn is_usable(&self) -> bool {
        [&self.yt_dlp, &self.ffmpeg, &self.deno].into_iter().all(|tool| {
            tool.available && tool.path.as_deref().map(Path::new).is_some_and(|path| path.components().count() == 1 || path.is_file())
        })
    }
}

/// What was found out about the tools. Asking yt-dlp for its version takes seconds,
/// so it is not repeated before every preview and download.
#[derive(Default)]
struct KnownTools(tokio::sync::Mutex<Option<ToolStatus>>);

fn validate_youtube_url(value: &str) -> Result<String, String> {
    let parsed = Url::parse(value.trim()).map_err(|_| "Zadaj platnú HTTPS YouTube URL.".to_string())?;
    if parsed.scheme() != "https" {
        return Err("Z bezpečnostných dôvodov je povolená iba HTTPS URL.".into());
    }
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let allowed = host == "youtu.be"
        || host == "youtube.com"
        || host.ends_with(".youtube.com")
        || host == "youtube-nocookie.com"
        || host.ends_with(".youtube-nocookie.com");
    if !allowed {
        return Err("Aplikácia prijíma iba odkazy z YouTube.".into());
    }
    Ok(parsed.to_string())
}

/// The YouTube link in the clipboard, if that is all it holds. Anything else stays here and
/// the window never gets it.
#[tauri::command]
async fn copied_link() -> Option<String> {
    // Windows has one clipboard for the whole program. Two threads that read it at once damage
    // the memory and the app crashes, which happened when it was asked twice at the start.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _reading = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    link_in(&arboard::Clipboard::new().ok()?.get_text().ok()?)
}

fn link_in(text: &str) -> Option<String> {
    let text = text.trim();
    (text.len() <= 500 && !text.contains(char::is_whitespace)).then(|| validate_youtube_url(text).ok()).flatten()
}

fn validate_choice(value: &str, allowed: &[&str], label: &str) -> Result<(), String> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!("Neplatná hodnota pre {label}."))
    }
}

fn validate_request(request: &DownloadRequest) -> Result<PathBuf, String> {
    if request.id.len() < 8 || request.id.len() > 80 || !request.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Neplatné ID úlohy.".into());
    }
    validate_youtube_url(&request.url)?;
    validate_choice(&request.mode, &["video", "audio"], "režim")?;
    validate_choice(&request.quality, &["auto", "best", "4320", "2160", "1440", "1080", "720"], "kvalitu")?;
    validate_choice(&request.container, &["mp4", COMPATIBLE_MP4, "mkv", "webm"], "kontajner")?;
    validate_choice(&request.audio_format, &["mp3", "m4a", "opus"], "audio formát")?;
    validate_choice(&request.codec, &["auto", "av1", "vp9", "h264"], "kodek")?;
    if request.mode == "video" && request.container == "webm" && request.codec == "h264" {
        return Err("WebM nepodporuje H.264. Vyber Auto, AV1 alebo VP9, prípadne MP4/MKV.".into());
    }
    validate_choice(&request.cookies_from_browser, BROWSERS, "prehliadač")?;
    if request.subtitle_languages.len() > 120
        || !request.subtitle_languages.chars().all(|c| c.is_ascii_alphanumeric() || ".,*_-".contains(c))
    {
        return Err("Neplatný zoznam jazykov titulkov.".into());
    }
    let output = PathBuf::from(&request.output_dir);
    if !output.is_dir() {
        return Err("Cieľový priečinok neexistuje alebo nie je dostupný.".into());
    }
    Ok(output)
}

fn managed_tools_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|p| p.join("tools"))
}

/// The file of a tool: `deno.exe` on Windows, `deno` elsewhere.
fn program(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn seed_bundled_tools(app: &AppHandle) {
    let Some(target) = managed_tools_dir(app) else { return };
    let Ok(resources) = app.path().resource_dir() else { return };
    let direct = resources.join("tools");
    let nested = resources.join("resources").join("tools");
    let source = if direct.is_dir() { direct } else { nested };
    if !source.is_dir() || fs::create_dir_all(&target).is_err() {
        return;
    }
    for name in ["yt-dlp", "deno", "ffmpeg", "ffprobe"] {
        let from = source.join(program(name));
        let to = target.join(program(name));
        let dependency_changed = name != "yt-dlp"
            && from.metadata().ok().map(|m| m.len()) != to.metadata().ok().map(|m| m.len());
        if from.is_file() && (!to.exists() || dependency_changed) {
            let _ = place_tool(&from, &to);
        }
    }
}

#[cfg(windows)]
fn place_tool(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::copy(from, to).map(|_| ())
}

/// A new file with the same content that may be started. `fs::copy` would also copy the mark
/// macOS gives to everything inside a downloaded app, and the system would then refuse to
/// start the tool although the person has allowed the app. The old file is replaced and not
/// rewritten, because macOS ends a program whose signed file has changed under its hands.
#[cfg(not(windows))]
fn place_tool(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let part = to.with_extension("part");
    std::io::copy(&mut fs::File::open(from)?, &mut fs::File::create(&part)?)?;
    fs::set_permissions(&part, fs::Permissions::from_mode(0o755))?;
    fs::rename(part, to)
}

fn tool_candidates(app: &AppHandle, env_name: &str, command_name: &str) -> Vec<(PathBuf, &'static str)> {
    let file_name = program(command_name);
    let mut result = Vec::new();
    if let Some(value) = std::env::var_os(env_name) {
        result.push((PathBuf::from(value), "environment"));
    }
    if let Some(dir) = managed_tools_dir(app) {
        result.push((dir.join(&file_name), "managed"));
    }
    if let Ok(dir) = app.path().resource_dir() {
        result.push((dir.join("tools").join(&file_name), "bundled"));
        result.push((dir.join("resources").join("tools").join(&file_name), "bundled"));
    }
    result.push((PathBuf::from(command_name), "PATH"));
    result
}

/// Why the system did not let a tool start that is there, if that was the reason.
fn refused_start(command_name: &str, error: &std::io::Error) -> Option<String> {
    if cfg!(windows) {
        return matches!(error.raw_os_error(), Some(1260 | 577)).then(|| format!("Windows politika zablokovala spustenie {command_name}: {error}"));
    }
    (error.kind() != std::io::ErrorKind::NotFound).then(|| format!("Systém nedovolil spustiť {command_name}: {error}"))
}

async fn inspect_tool(app: &AppHandle, env_name: &str, command_name: &str, version_arg: &str) -> ToolInfo {
    let mut launch_error = None;
    for (candidate, source) in tool_candidates(app, env_name, command_name) {
        if candidate.components().count() > 1 && !candidate.is_file() {
            continue;
        }
        let output = hidden_command(&candidate)
            .arg(version_arg)
            .stdin(Stdio::null())
            .output()
            .await;
        match output {
            Ok(output) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                let version = stdout.lines().chain(stderr.lines()).find(|l| !l.trim().is_empty()).map(|s| s.trim().to_string());
                return ToolInfo {
                    available: true,
                    version,
                    path: Some(candidate.to_string_lossy().into_owned()),
                    source: Some(source.to_string()),
                    error: None,
                };
            }
            // Without an exit code it was ended by a signal, as macOS does with a file it does not trust.
            Ok(output) if output.status.code().is_none() => launch_error = Some(format!("Systém ukončil {command_name} hneď po spustení.")),
            Ok(_) => {}
            Err(error) => launch_error = refused_start(command_name, &error).or(launch_error),
        }
    }
    ToolInfo { available: false, version: None, path: None, source: None, error: launch_error }
}

async fn tool_status(app: &AppHandle) -> ToolStatus {
    let tools = app.state::<KnownTools>();
    let mut known = tools.0.lock().await;
    if let Some(status) = known.as_ref().filter(|status| status.is_usable()) {
        return status.clone();
    }
    let status = inspect_tools(app).await;
    *known = Some(status.clone());
    status
}

async fn inspect_tools(app: &AppHandle) -> ToolStatus {
    let (yt_dlp, ffmpeg, deno) = tokio::join!(
        inspect_tool(app, "STREAMFORGE_YTDLP", "yt-dlp", "--version"),
        inspect_tool(app, "STREAMFORGE_FFMPEG", "ffmpeg", "-version"),
        inspect_tool(app, "STREAMFORGE_DENO", "deno", "--version")
    );
    ToolStatus { yt_dlp, ffmpeg, deno }
}

fn add_runtime_args(args: &mut Vec<String>, status: &ToolStatus) {
    if let Some(path) = &status.deno.path {
        args.push("--js-runtimes".into());
        args.push(format!("deno:{path}"));
    }
    if let Some(path) = &status.ffmpeg.path {
        let ffmpeg = Path::new(path);
        if ffmpeg.components().count() > 1 {
            if let Some(parent) = ffmpeg.parent() {
                args.push("--ffmpeg-location".into());
                args.push(parent.to_string_lossy().into_owned());
            }
        }
    }
}

fn add_cookie_args(args: &mut Vec<String>, browser: &str) {
    if browser != "none" {
        args.push("--cookies-from-browser".into());
        args.push(browser.to_owned());
    }
}

#[tauri::command]
async fn get_tool_status(app: AppHandle) -> Result<ToolStatus, String> {
    Ok(tool_status(&app).await)
}

#[tauri::command]
async fn get_metadata(app: AppHandle, previews: State<'_, PreviewState>, url: String, cookies_from_browser: String) -> Result<VideoMetadata, String> {
    let safe_url = validate_youtube_url(&url)?;
    validate_choice(&cookies_from_browser, BROWSERS, "prehliadač")?;
    let value = ask_patiently(&app, &previews, &safe_url, &cookies_from_browser, &["--no-playlist", "--skip-download"]).await?;
    let text = |name: &str| value.get(name).and_then(|v| v.as_str()).map(str::to_string);
    Ok(VideoMetadata {
        id: text("id").unwrap_or_default(),
        title: text("title").unwrap_or_else(|| "Video bez názvu".into()),
        uploader: text("uploader"),
        thumbnail: text("thumbnail"),
        duration: value.get("duration").and_then(|v| v.as_f64()),
        webpage_url: text("webpage_url").unwrap_or(safe_url),
        is_live: value.get("is_live").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

/// The videos of a playlist or a channel, without asking for each of them.
#[tauri::command]
async fn get_playlist(app: AppHandle, previews: State<'_, PreviewState>, url: String, cookies_from_browser: String) -> Result<Playlist, String> {
    let safe_url = validate_youtube_url(&url)?;
    validate_choice(&cookies_from_browser, BROWSERS, "prehliadač")?;
    let most = format!("1:{MOST_ENTRIES}");
    let value = ask_patiently(&app, &previews, &safe_url, &cookies_from_browser, &["--flat-playlist", "--yes-playlist", "-I", &most]).await?;
    let playlist = playlist_in(&value);
    if playlist.entries.is_empty() {
        return Err("V tomto odkaze nie je zoznam videí, ktorý by sa dal načítať.".into());
    }
    Ok(playlist)
}

fn playlist_in(value: &serde_json::Value) -> Playlist {
    fn collect(value: &serde_json::Value, seen: &mut HashSet<String>, all: &mut Vec<PlaylistEntry>) {
        for entry in value.get("entries").and_then(|v| v.as_array()).into_iter().flatten() {
            if all.len() >= MOST_ENTRIES {
                return;
            }
            // A channel has a list for its videos, one for its streams and one for its Shorts.
            if entry.get("entries").is_some() {
                collect(entry, seen, all);
                continue;
            }
            let text = |name: &str| entry.get(name).and_then(|v| v.as_str());
            let Some(url) = text("url").and_then(|url| validate_youtube_url(url).ok()) else { continue };
            if !seen.insert(url.clone()) {
                continue;
            }
            let title = text("title").unwrap_or_default();
            let thumbnails = entry.get("thumbnails").and_then(|v| v.as_array());
            all.push(PlaylistEntry {
                url,
                available: !matches!(title, "" | "[Private video]" | "[Deleted video]"),
                title: if title.is_empty() { "Nedostupné video".into() } else { title.into() },
                thumbnail: thumbnails.and_then(|all| all.first()).and_then(|one| one.get("url")).and_then(|v| v.as_str()).map(str::to_string),
                duration: entry.get("duration").and_then(|v| v.as_f64()),
            });
        }
    }
    let text = |name: &str| value.get(name).and_then(|v| v.as_str()).map(str::to_string);
    let mut entries = Vec::new();
    collect(value, &mut HashSet::new(), &mut entries);
    Playlist {
        title: text("title").unwrap_or_else(|| "Playlist".into()),
        uploader: text("uploader").or_else(|| text("channel")),
        more: entries.len() >= MOST_ENTRIES,
        entries,
    }
}

/// Ask yt-dlp about a link, again when YouTube refuses only for the moment, and until another
/// link is asked for.
async fn ask_patiently(app: &AppHandle, previews: &PreviewState, url: &str, cookies_from_browser: &str, how: &[&str]) -> Result<serde_json::Value, String> {
    let this = previews.0.fetch_add(1, Ordering::Relaxed) + 1;
    for (tried, pause) in PREVIEW_PAUSES.iter().enumerate() {
        match ask(app, url, cookies_from_browser, how).await {
            Err(Refusal { code, .. }) if is_temporary(code) => {}
            ended => return ended.map_err(|refusal| refusal.text),
        }
        let still_wanted = || previews.0.load(Ordering::Relaxed) == this;
        if still_wanted() {
            app.emit("preview-attempt", attempt_label(tried + 1, &PREVIEW_PAUSES)).ok();
            tokio::time::sleep(Duration::from_secs(*pause)).await;
        }
        if !still_wanted() {
            return Err("Medzitým bol zadaný iný odkaz.".into());
        }
    }
    ask(app, url, cookies_from_browser, how).await.map_err(|refusal| refusal.text)
}

/// Why there is no preview. An empty code is trouble on this computer.
struct Refusal {
    code: &'static str,
    text: String,
}

impl From<String> for Refusal {
    fn from(text: String) -> Self {
        Self { code: "", text }
    }
}

async fn ask(app: &AppHandle, url: &str, cookies_from_browser: &str, how: &[&str]) -> Result<serde_json::Value, Refusal> {
    let yt_dlp_use = app.state::<YtDlpUse>();
    let _running = yt_dlp_use.0.read().await;
    let status = tool_status(app).await;
    let yt_dlp = status.yt_dlp.path.clone().ok_or_else(|| "yt-dlp sa nenašiel. Spusti scripts/prepare-tools.ps1 alebo ho pridaj do PATH.".to_string())?;
    let mut args = vec![
        "--no-config".into(),
        "--encoding".into(),
        "utf-8".into(),
        "--dump-single-json".into(),
        "--no-warnings".into(),
    ];
    args.extend(ONLY_YOUTUBE.iter().chain(how).map(|one| one.to_string()));
    add_runtime_args(&mut args, &status);
    add_cookie_args(&mut args, cookies_from_browser);
    args.push(url.to_owned());
    let child = hidden_command(yt_dlp)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Nepodarilo sa spustiť yt-dlp: {e}"))?;
    let tied = children::end_with_app(&child);
    let output = child.wait_with_output().await.map_err(|e| format!("Čakanie na yt-dlp zlyhalo: {e}"))?;
    tied.finished();
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let code = classify_error(&detail);
        return Err(Refusal { code, text: format!("{}: {}", friendly_error(code), error_line(&detail)) });
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("Neplatná odpoveď yt-dlp: {e}").into())
}

/// Whose cookies can be used, the same as in platform.ts.
#[cfg(target_os = "macos")]
const BROWSERS: &[&str] = &["none", "safari", "edge", "chrome", "firefox"];
#[cfg(not(target_os = "macos"))]
const BROWSERS: &[&str] = &["none", "edge", "chrome", "firefox"];

/// The container as FFmpeg and yt-dlp call it.
fn container_name(request: &DownloadRequest) -> &str {
    if request.container == COMPATIBLE_MP4 { "mp4" } else { &request.container }
}

/// The longest side a picture of this quality can have. The height alone says little: 1080p is
/// 1920 high in a vertical video, and in a film of 2560x1066 even 1440p is lower than 1080.
fn longest_side(quality: &str) -> Option<u32> {
    match quality {
        "2160" => Some(4096),
        "1440" => Some(2560),
        "1080" => Some(1920),
        "720" => Some(1280),
        _ => None, // 8K is the most there is
    }
}

/// The codec that was asked for, as it stands in the file name. Without it the same video in
/// another codec would count as downloaded already.
fn codec_name(request: &DownloadRequest) -> Option<&'static str> {
    if request.container == COMPATIBLE_MP4 {
        return Some("H.264");
    }
    match request.codec.as_str() {
        "av1" => Some("AV1"),
        "vp9" => Some("VP9"),
        "h264" => Some("H.264"),
        _ => None,
    }
}

/// Such as `Title [id] 1080p.mp4`, with the resolution that was really downloaded.
fn file_name(request: &DownloadRequest) -> String {
    let title = "%(title).180B [%(id)s]";
    if request.mode == "audio" {
        return format!("{title}.%(ext)s");
    }
    let codec = codec_name(request).map(|name| format!(" {name}")).unwrap_or_default();
    format!("{title}{codec}%(sf_res& {{}}p|)s.%(ext)s")
}

fn format_selector(request: &DownloadRequest) -> String {
    let size = longest_side(&request.quality).map(|side| format!("[width<=?{side}][height<=?{side}]")).unwrap_or_default();
    if request.container == COMPATIBLE_MP4 {
        // Nothing is converted, so both streams have to be right already at YouTube.
        let video = format!("{size}[vcodec^=avc1]");
        return format!("bv*{video}+ba[acodec^=mp4a]/b{video}[acodec^=mp4a]");
    }
    let codec = match request.codec.as_str() {
        "av1" => Some("av01"),
        "vp9" => Some("vp9"),
        "h264" => Some("avc1"),
        _ => None,
    };
    let mut filters = format!(
        "{size}{}",
        codec.map(|c| format!("[vcodec^={c}]")).unwrap_or_default()
    );
    let audio_selector = if request.container == "webm" {
        if codec.is_none() { filters.push_str("[vcodec~='^(vp9|vp09|av01)']"); }
        "ba[acodec^=opus]/ba[acodec^=vorbis]"
    } else { "ba" };
    if filters.is_empty() {
        if request.quality == "best" { "bv+ba/b".into() } else { "bv*+ba/b".into() }
    } else {
        format!("bv*{filters}+({audio_selector})/b{filters}")
    }
}

fn download_args(request: &DownloadRequest, output: &Path, status: &ToolStatus) -> Vec<String> {
    let mut args = vec![
        "--no-config".into(),
        "--encoding".into(),
        "utf-8".into(),
        "--no-playlist".into(),
        "--newline".into(),
        "--progress".into(),
        "--no-quiet".into(),
        "--no-simulate".into(),
        "--windows-filenames".into(),
        "--trim-filenames".into(),
        "180".into(),
        "--progress-template".into(),
        format!("download:{PROGRESS_PREFIX}%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s"),
        "--print".into(),
        format!("after_move:{FILE_PREFIX}%(filepath)s"),
        "-P".into(),
        output.to_string_lossy().into_owned(),
        "-o".into(),
        file_name(request),
    ];
    add_runtime_args(&mut args, status);
    add_cookie_args(&mut args, &request.cookies_from_browser);
    if request.mode == "audio" {
        args.extend(["-f".into(), "ba/b".into(), "-x".into(), "--audio-format".into(), request.audio_format.clone(), "--audio-quality".into(), "0".into()]);
    } else {
        args.extend([
            "-f".into(), format_selector(request),
            "--merge-output-format".into(), container_name(request).into(),
            "--remux-video".into(), container_name(request).into(),
        ]);
        if longest_side(&request.quality).is_some() {
            args.extend(["-S".into(), format!("res:{}", request.quality)]);
        }
        for step in RESOLUTION_STEPS {
            args.extend(["--parse-metadata".into(), step.into()]);
        }
    }
    if request.subtitles && request.mode == "video" {
        let subtitle_format = if request.container == "webm" { "vtt" } else { "srt" };
        args.extend(["--write-subs".into(), "--sub-langs".into(), request.subtitle_languages.clone(), "--convert-subs".into(), subtitle_format.into(), "--embed-subs".into()]);
        if request.auto_subtitles {
            args.push("--write-auto-subs".into());
        }
    }
    if request.thumbnail {
        args.push("--write-thumbnail".into());
        if (request.mode == "video" && request.container != "webm")
            || (request.mode == "audio" && request.audio_format != "opus") {
            args.push("--embed-thumbnail".into());
        }
    }
    args.extend(ONLY_YOUTUBE.map(String::from));
    args.push(request.url.clone());
    args
}

// Keep draining subprocess pipes even if a tool emits an unexpected non-UTF-8 byte.
// yt-dlp itself is launched with --encoding utf-8 for lossless titles and paths.
async fn read_output_line<R: tokio::io::AsyncBufRead + Unpin>(reader: &mut R) -> std::io::Result<Option<String>> {
    let mut bytes = Vec::new();
    if reader.read_until(b'\n', &mut bytes).await? == 0 {
        return Ok(None);
    }
    while matches!(bytes.last(), Some(b'\n' | b'\r')) {
        bytes.pop();
    }
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// The file yt-dlp did not download because it is there already.
fn skipped_file(line: &str) -> Option<&str> {
    line.strip_prefix("[download] ")?.strip_suffix(" has already been downloaded")
}

fn parse_progress(id: &str, line: &str) -> Option<ProgressPayload> {
    let raw = line.strip_prefix(PROGRESS_PREFIX)?;
    let mut fields = raw.splitn(3, '|');
    let percent = fields.next().and_then(|v| v.trim().trim_end_matches('%').trim().parse::<f64>().ok());
    let speed = fields.next().map(str::trim).filter(|v| !v.is_empty() && *v != "NA").map(str::to_string);
    let eta = fields.next().map(str::trim).filter(|v| !v.is_empty() && *v != "NA").map(str::to_string);
    Some(ProgressPayload {
        id: id.to_owned(), status: "downloading".into(), percent, speed, eta,
        message: None, file_path: None, error_code: None, error_detail: None, attempt: None, already_there: false,
    })
}

#[tauri::command]
async fn start_download(app: AppHandle, state: State<'_, DownloadState>, mut request: DownloadRequest) -> Result<(), String> {
    let output = validate_request(&request)?;
    // yt-dlp gets exactly the link that was checked.
    request.url = validate_youtube_url(&request.url)?;
    state.begin(&request.id)?;
    let ended = download_with_retries(&app, &state, &request, &output).await;
    let payload = if state.finish(&request.id) {
        ProgressPayload::status(&request.id, "cancelled", "Sťahovanie bolo zrušené.")
    } else {
        match ended? {
            Outcome::Completed { file, already_there } => {
                let mut payload = ProgressPayload::status(&request.id, "completed", "Súbor je pripravený.");
                payload.percent = Some(100.0);
                payload.file_path = file;
                payload.already_there = already_there;
                payload
            }
            Outcome::Failed { code, detail } => ProgressPayload {
                id: request.id, status: "failed".into(), percent: None, speed: None, eta: None,
                message: None, file_path: None, error_code: Some(code), error_detail: Some(detail), attempt: None, already_there: false,
            },
        }
    };
    app.emit("download-progress", payload).ok();
    Ok(())
}

/// Every try asks YouTube for new addresses; yt-dlp goes on with what it has already.
async fn download_with_retries(app: &AppHandle, state: &DownloadState, request: &DownloadRequest, output: &Path) -> Result<Outcome, String> {
    for (tried, pause) in DOWNLOAD_PAUSES.iter().enumerate() {
        let ended = run_download(app, state, request, output, tried).await?;
        let Outcome::Failed { code, .. } = &ended else { return Ok(ended) };
        if !is_temporary(code) || state.is_cancelled(&request.id) {
            return Ok(ended);
        }
        let waiting = |message: &str| {
            let mut payload = ProgressPayload::status(&request.id, "retrying", message);
            payload.attempt = attempt_label(tried + 1, &DOWNLOAD_PAUSES);
            app.emit("download-progress", payload).ok();
        };
        waiting(friendly_error(code));
        if !state.pause(&request.id, Duration::from_secs(*pause)).await {
            return Ok(ended);
        }
        // An outdated yt-dlp is the usual reason for a 403 that does not go away.
        if code == "forbidden" && tried + 1 == DOWNLOAD_PAUSES.len() {
            let yt_dlp_use = app.state::<YtDlpUse>();
            let free = yt_dlp_use.0.try_write();
            if let Ok(_alone) = free {
                waiting("Aktualizujem yt-dlp");
                let _ = replace_yt_dlp(app).await;
            }
        }
    }
    run_download(app, state, request, output, DOWNLOAD_PAUSES.len()).await
}

async fn run_download(app: &AppHandle, state: &DownloadState, request: &DownloadRequest, output: &Path, tried: usize) -> Result<Outcome, String> {
    let mut starting = ProgressPayload::status(&request.id, "starting", "Pripravujem yt-dlp…");
    starting.attempt = attempt_label(tried, &DOWNLOAD_PAUSES);
    app.emit("download-progress", starting).ok();
    let yt_dlp_use = app.state::<YtDlpUse>();
    let _running = yt_dlp_use.0.read().await;
    let status = tool_status(app).await;
    let Some(yt_dlp) = status.yt_dlp.path.clone() else {
        return Err("yt-dlp sa nenašiel. Spusti scripts/prepare-tools.ps1 alebo ho pridaj do PATH.".into());
    };
    if !status.ffmpeg.available {
        return Err(status.ffmpeg.error.unwrap_or_else(|| "FFmpeg sa nenašiel. Je potrebný na spojenie a konverziu streamov.".into()));
    }
    if state.is_cancelled(&request.id) {
        return Ok(Outcome::Completed { file: None, already_there: false });
    }
    let args = download_args(request, output, &status);
    let mut child = hidden_command(yt_dlp)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Nepodarilo sa spustiť yt-dlp: {e}"))?;
    let tied = children::end_with_app(&child);
    let pid = child.id().ok_or_else(|| "Proces yt-dlp nemá platné PID.".to_string())?;
    if !state.runs_as(&request.id, pid) {
        children::end_tree(pid).await?;
    }

    let stdout = child.stdout.take().ok_or_else(|| "Nepodarilo sa čítať výstup yt-dlp.".to_string())?;
    let stderr = child.stderr.take().ok_or_else(|| "Nepodarilo sa čítať chyby yt-dlp.".to_string())?;
    let app_out = app.clone();
    let id_out = request.id.clone();
    let stdout_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout);
        let mut final_file = None;
        let mut skipped = None;
        while let Ok(Some(line)) = read_output_line(&mut reader).await {
            if let Some(payload) = parse_progress(&id_out, &line) {
                app_out.emit("download-progress", payload).ok();
            } else if let Some(path) = line.strip_prefix(FILE_PREFIX) {
                final_file = Some(path.trim().to_string());
            } else if let Some(path) = skipped_file(&line) {
                skipped = Some(path.to_string());
            } else if is_processing_line(&line) {
                app_out.emit("download-progress", ProgressPayload::status(&id_out, "processing", line.trim())).ok();
            }
        }
        // A resumed download skips its finished parts too, but those have other names.
        let already_there = final_file.is_some() && final_file == skipped;
        (final_file, already_there)
    });
    let app_err = app.clone();
    let id_err = request.id.clone();
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr);
        let mut captured = Vec::new();
        while let Ok(Some(line)) = read_output_line(&mut reader).await {
            if let Some(payload) = parse_progress(&id_err, &line) {
                app_err.emit("download-progress", payload).ok();
            } else if is_processing_line(&line) {
                app_err.emit("download-progress", ProgressPayload::status(&id_err, "processing", line.trim())).ok();
            }
            if !line.trim().is_empty() {
                captured.push(line);
                if captured.len() > 80 { captured.remove(0); }
            }
        }
        captured.join("\n")
    });

    let exit = child.wait().await.map_err(|e| format!("Čakanie na yt-dlp zlyhalo: {e}"))?;
    state.stopped(&request.id);
    tied.finished();
    let (file, already_there) = stdout_task.await.unwrap_or((None, false));
    let error_text = stderr_task.await.unwrap_or_else(|_| "Výstup chybového kanála nie je dostupný.".into());
    if exit.success() {
        Ok(Outcome::Completed { file, already_there })
    } else {
        Ok(Outcome::Failed { code: classify_error(&error_text).to_string(), detail: error_line(&error_text) })
    }
}

#[tauri::command]
async fn cancel_download(state: State<'_, DownloadState>, id: String) -> Result<(), String> {
    match state.cancel(&id)? {
        Some(pid) => children::end_tree(pid).await,
        None => Ok(()),
    }
}

#[tauri::command]
async fn open_folder(path: String) -> Result<(), String> {
    let directory = PathBuf::from(path);
    if !directory.is_dir() {
        return Err("Priečinok už neexistuje alebo nie je dostupný.".into());
    }
    tauri_plugin_opener::open_path(&directory, None::<&str>).map_err(|e| format!("Priečinok sa nepodarilo otvoriť: {e}"))
}

/// Open the folder with the downloaded file selected. False means the file is not there
/// any more and only its folder was opened.
#[tauri::command]
async fn reveal_file(path: String, folder: String) -> Result<bool, String> {
    let file = PathBuf::from(path);
    if !file.is_file() {
        open_folder(folder).await?;
        return Ok(false);
    }
    tauri_plugin_opener::reveal_item_in_dir(&file).map_err(|e| format!("Súbor sa nepodarilo ukázať: {e}"))?;
    Ok(true)
}

#[tauri::command]
async fn update_yt_dlp(app: AppHandle) -> Result<String, String> {
    if !app.state::<DownloadState>().jobs().is_empty() {
        return Err("Aktualizácia nie je dostupná počas sťahovania.".into());
    }
    let yt_dlp_use = app.state::<YtDlpUse>();
    let _alone = yt_dlp_use.0.write().await;
    replace_yt_dlp(&app).await
}

/// Let yt-dlp update itself. The caller holds `YtDlpUse` for writing.
async fn replace_yt_dlp(app: &AppHandle) -> Result<String, String> {
    let info = inspect_tool(app, "STREAMFORGE_YTDLP", "yt-dlp", "--version").await;
    let path = info.path.ok_or_else(|| "yt-dlp sa nenašiel.".to_string())?;
    let output = hidden_command(path).args(["--no-config", "--encoding", "utf-8", "--update-to", "stable"]).stdin(Stdio::null()).output().await.map_err(|e| format!("Aktualizácia sa nedá spustiť: {e}"))?;
    *app.state::<KnownTools>().0.lock().await = None;
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    if output.status.success() { Ok(text.trim().to_string()) }
    else if text.contains("rate limit exceeded") { Err(update::LIMITED.into()) }
    else { Err(format!("Aktualizácia zlyhala: {}", last_meaningful_line(&text))) }
}

/// What went wrong, told by the error itself. yt-dlp also prints warnings, and a common one
/// about PO Tokens would hide the real reason.
fn classify_error(text: &str) -> &'static str {
    match classify_line(&error_line(text)) {
        // Without its runtime yt-dlp finds few formats and only a warning says why.
        code @ ("unknown" | "no_format") => match classify_line(text) {
            cause @ ("missing_ffmpeg" | "missing_js_runtime") => cause,
            _ => code,
        },
        code => code,
    }
}

fn classify_line(line: &str) -> &'static str {
    let lower = line.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    if has(&["not a bot", "http error 429", "too many requests", "page needs to be reloaded"]) { "bot_check" }
    else if has(&["po token", "proof of origin"]) { "po_token" }
    else if has(&["age-restricted", "age restricted", "confirm your age"]) { "age_restricted" }
    else if has(&["sign in", "login required", "members-only", "private video"]) { "login_required" }
    else if has(&["cookie"]) { "cookies_required" }
    else if has(&["http error 403", "forbidden"]) { "forbidden" }
    else if has(&["ffmpeg"]) && has(&["not found", "not installed"]) { "missing_ffmpeg" }
    else if has(&["javascript runtime", "no supported javascript"]) || has(&["deno"]) && has(&["not found"]) { "missing_js_runtime" }
    else if has(&["unsupported url", "invalid url", "no suitable extractor"]) { "unsupported" }
    else if has(&["requested format is not available"]) { "no_format" }
    else if has(&["playlist does not exist", "playlist is private"]) { "no_playlist" }
    else if has(&[
        "timed out", "getaddrinfo", "failed to resolve", "network is unreachable", "unable to connect", "connection reset",
        "connection aborted", "connection refused", "connection broken", "remote end closed", "incompleteread",
        "winerror 10054", "winerror 10060", "http error 500", "http error 502", "http error 503", "http error 504",
    ]) { "network" }
    else { "unknown" }
}

/// The same request may well succeed in a moment.
fn is_temporary(code: &str) -> bool {
    matches!(code, "forbidden" | "bot_check" | "network")
}

fn is_processing_line(line: &str) -> bool {
    ["[Merger]", "[ExtractAudio]", "[EmbedSubtitle]", "[EmbedThumbnail]", "[VideoRemuxer]", "[SubtitlesConvertor]"].iter().any(|prefix| line.contains(prefix))
}

fn friendly_error(code: &str) -> &'static str {
    match code {
        "po_token" => "YouTube vyžaduje PO Token",
        "age_restricted" => "Video je vekovo obmedzené",
        "login_required" => "Video vyžaduje prihlásenie",
        "cookies_required" => "Cookies nie sú dostupné",
        "forbidden" => "YouTube odmietol požiadavku (403)",
        "bot_check" => "YouTube požiadavku dočasne odmietol",
        "network" => "Spojenie s YouTube zlyhalo",
        "missing_ffmpeg" => "FFmpeg sa nenašiel",
        "missing_js_runtime" => "Chýba JavaScript runtime/Deno",
        "unsupported" => "Odkaz nie je podporovaný",
        "no_playlist" => "Playlist neexistuje alebo je súkromný",
        "no_format" => "Zvolený formát nie je dostupný",
        _ => "yt-dlp vrátil chybu",
    }
}

/// The last error of yt-dlp, or its last line when there is none.
fn error_line(text: &str) -> String {
    let error = text.lines().rev().find(|line| line.trim_start().starts_with("ERROR:"));
    last_meaningful_line(error.unwrap_or(text))
}

fn last_meaningful_line(value: &str) -> String {
    value.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("Neznáma chyba.").trim().chars().take(500).collect()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(mac::menu).on_menu_event(mac::chosen);
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(DownloadState::default())
        .manage(KnownTools::default())
        .manage(YtDlpUse::default())
        .manage(PreviewState::default())
        .manage(update::UpdateState::default())
        .setup(|app| {
            seed_bundled_tools(app.handle());
            update::tidy(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_tool_status,
            get_metadata,
            get_playlist,
            start_download,
            cancel_download,
            open_folder,
            reveal_file,
            update_yt_dlp,
            copied_link,
            notify::notify,
            update::check_update,
            update::install_update,
            update::open_release_page
        ])
        .build(tauri::generate_context!())
        .expect("error while running StreamForge")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            mac::happened(_app, _event);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> DownloadRequest {
        DownloadRequest {
            id: "12345678-abcd".into(),
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            output_dir: ".".into(),
            mode: "video".into(),
            quality: "2160".into(),
            container: "mkv".into(),
            audio_format: "mp3".into(),
            codec: "av1".into(),
            subtitles: false,
            auto_subtitles: false,
            subtitle_languages: "sk.*,en.*".into(),
            thumbnail: true,
            cookies_from_browser: "none".into(),
        }
    }

    #[test]
    fn download_uses_utf8_and_preserves_unicode_output_directory() {
        let unavailable = ToolInfo { available: false, version: None, path: None, source: None, error: None };
        let status = ToolStatus { yt_dlp: unavailable.clone(), ffmpeg: unavailable.clone(), deno: unavailable };
        let directory = Path::new("C:\\Stiahnuté\\české videá");
        for mode in ["video", "audio"] {
            let mut options = request();
            options.mode = mode.into();
            let args = download_args(&options, directory, &status);
            assert!(args.windows(2).any(|pair| pair[0] == "--encoding" && pair[1] == "utf-8"));
            assert!(args.windows(2).any(|pair| pair[0] == "-P" && pair[1] == directory.to_string_lossy()));
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn subprocess_reader_keeps_draining_after_non_utf8_text() {
        let bytes: &[u8] = b"Destination: Pro\xe8 je kod\r\n__SF_PROGRESS__ 12.5%|4.2MiB/s|00:42\n";
        let mut reader = BufReader::new(bytes);
        assert!(read_output_line(&mut reader).await.unwrap().unwrap().contains('\u{fffd}'));
        let progress = read_output_line(&mut reader).await.unwrap().unwrap();
        assert_eq!(parse_progress("job", &progress).unwrap().percent, Some(12.5));
        assert!(read_output_line(&mut reader).await.unwrap().is_none());
    }

    #[tokio::test(flavor = "current_thread")]
    async fn subprocess_reader_preserves_utf8_filepath() {
        let line = "__SF_FILE__C:\\Stiahnuté\\Proč je funkční kód.mp4\r\n";
        let mut reader = BufReader::new(line.as_bytes());
        assert_eq!(read_output_line(&mut reader).await.unwrap().as_deref(), Some(line.trim_end()));
    }

    #[test]
    fn known_tools_are_looked_for_again_when_one_is_gone() {
        let found = |path: &str| ToolInfo { available: true, version: None, path: Some(path.into()), source: None, error: None };
        let here = std::env::current_exe().unwrap();
        let here = here.to_string_lossy();
        let status = |yt_dlp: ToolInfo| ToolStatus { yt_dlp, ffmpeg: found("ffmpeg"), deno: found(&here) };
        assert!(status(found(&here)).is_usable());
        let gone = std::env::temp_dir().join("nowhere").join(program("yt-dlp"));
        assert!(!status(found(&gone.to_string_lossy())).is_usable());
        assert!(!status(ToolInfo { available: false, ..found(&here) }).is_usable());
    }

    #[test]
    fn several_downloads_are_kept_apart() {
        let state = DownloadState::default();
        state.begin("first").unwrap();
        state.begin("second").unwrap();
        assert!(state.begin("first").is_err());
        assert!(state.runs_as("first", 11));
        assert!(state.runs_as("second", 22));
        assert_eq!(state.cancel("first"), Ok(Some(11)));
        assert!(state.finish("first"));
        assert!(!state.finish("second"));
        assert!(state.jobs().is_empty());
        assert!(state.cancel("first").is_err());
    }

    #[test]
    fn a_download_can_be_cancelled_before_its_process_runs() {
        let state = DownloadState::default();
        state.begin("job").unwrap();
        assert_eq!(state.cancel("job"), Ok(None));
        assert!(state.is_cancelled("job"));
        assert!(!state.runs_as("job", 11));
        assert!(state.finish("job"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_file_that_is_gone_with_its_folder_is_reported() {
        let gone = std::env::temp_dir().join("nowhere").join("at all");
        let text = |path: PathBuf| path.to_string_lossy().into_owned();
        assert!(open_folder(text(gone.clone())).await.is_err());
        assert!(reveal_file(text(gone.join("video.mp4")), text(gone)).await.is_err());
    }

    #[test]
    fn only_allows_https_youtube_hosts() {
        assert!(validate_youtube_url("https://youtu.be/abc").is_ok());
        assert!(validate_youtube_url("https://music.youtube.com/watch?v=abc").is_ok());
        assert!(validate_youtube_url("http://youtube.com/watch?v=abc").is_err());
        assert!(validate_youtube_url("https://youtube.com.example.test/watch?v=abc").is_err());
    }

    #[test]
    fn selector_applies_resolution_and_codec_as_strict_filters() {
        assert_eq!(format_selector(&request()), "bv*[width<=?4096][height<=?4096][vcodec^=av01]+(ba)/b[width<=?4096][height<=?4096][vcodec^=av01]");
    }

    #[test]
    fn compatible_mp4_takes_only_h264_and_aac() {
        let mut options = request();
        options.container = COMPATIBLE_MP4.into();
        // The codec is hidden then and keeps its last value.
        options.codec = "av1".into();
        options.quality = "1080".into();
        assert_eq!(format_selector(&options), "bv*[width<=?1920][height<=?1920][vcodec^=avc1]+ba[acodec^=mp4a]/b[width<=?1920][height<=?1920][vcodec^=avc1][acodec^=mp4a]");
        options.quality = "auto".into();
        assert_eq!(format_selector(&options), "bv*[vcodec^=avc1]+ba[acodec^=mp4a]/b[vcodec^=avc1][acodec^=mp4a]");

        let unavailable = ToolInfo { available: false, version: None, path: None, source: None, error: None };
        let status = ToolStatus { yt_dlp: unavailable.clone(), ffmpeg: unavailable.clone(), deno: unavailable };
        let args = download_args(&options, Path::new("."), &status);
        for name in ["--merge-output-format", "--remux-video"] {
            assert!(args.windows(2).any(|pair| pair[0] == name && pair[1] == "mp4"), "{name}");
        }
        assert!(args.contains(&"--embed-thumbnail".into()));
        assert!(validate_request(&options).is_ok());
        assert_eq!(classify_error("ERROR: [youtube] x: Requested format is not available. Use --list-formats"), "no_format");
    }

    #[test]
    fn a_playlist_is_read_without_repeats_and_with_its_gaps() {
        let video = |id: &str, title: &str| serde_json::json!({
            "_type": "url", "url": format!("https://www.youtube.com/watch?v={id}"), "title": title, "duration": 61,
            "thumbnails": [{ "url": format!("https://i.ytimg.com/vi/{id}/small.jpg") }, { "url": "https://i.ytimg.com/big.jpg" }],
        });
        let read = playlist_in(&serde_json::json!({ "title": "Hudba", "channel": "Kanál", "entries": [
            video("a", "Prvé"), video("b", "[Private video]"), video("a", "Prvé"),
            { "url": "https://example.test/", "title": "Inde" },
            { "_type": "playlist", "title": "Kanál - Shorts", "entries": [video("c", "Krátke")] },
        ]}));
        assert_eq!((read.title.as_str(), read.uploader.as_deref(), read.more), ("Hudba", Some("Kanál"), false));
        assert_eq!(read.entries.iter().map(|one| (one.title.as_str(), one.available)).collect::<Vec<_>>(), [("Prvé", true), ("[Private video]", false), ("Krátke", true)]);
        assert_eq!(read.entries[0].thumbnail.as_deref(), Some("https://i.ytimg.com/vi/a/small.jpg"));

        let many: Vec<_> = (0..250).map(|i| video(&i.to_string(), "Video")).collect();
        let read = playlist_in(&serde_json::json!({ "entries": many }));
        assert_eq!((read.entries.len(), read.more), (200, true));
        // A mix made by YouTube comes back as a single video.
        assert!(playlist_in(&serde_json::json!({ "_type": "video", "title": "Video" })).entries.is_empty());
        assert_eq!(classify_error("ERROR: [youtube:tab] PLx: YouTube said: The playlist does not exist."), "no_playlist");
    }

    #[test]
    fn a_tool_is_placed_whole_over_an_older_one() {
        assert_eq!(program("deno"), if cfg!(windows) { "deno.exe" } else { "deno" });
        let folder = std::env::temp_dir().join(format!("streamforge-place-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (from, to) = (folder.join("new"), folder.join(program("deno")));
        fs::write(&from, b"new tool").unwrap();
        for older in [None, Some("a much longer older tool")] {
            if let Some(older) = older { fs::write(&to, older).unwrap(); }
            place_tool(&from, &to).unwrap();
            assert_eq!(fs::read(&to).unwrap(), b"new tool");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&to).unwrap().permissions().mode() & 0o777, 0o755);
        }
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2, "nothing else stays behind");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_missing_tool_is_not_a_refused_one() {
        use std::io::{Error, ErrorKind};
        assert_eq!(refused_start("deno", &Error::from(ErrorKind::NotFound)), None);
        // Blocked by a policy on Windows, "operation not permitted" elsewhere.
        let refused = Error::from_raw_os_error(if cfg!(windows) { 1260 } else { 1 });
        assert!(refused_start("deno", &refused).unwrap().contains("deno"));
    }

    #[test]
    fn a_link_cannot_lead_out_of_youtube() {
        let unavailable = ToolInfo { available: false, version: None, path: None, source: None, error: None };
        let status = ToolStatus { yt_dlp: unavailable.clone(), ffmpeg: unavailable.clone(), deno: unavailable };
        let args = download_args(&request(), Path::new("."), &status);
        let limit = args.iter().position(|one| one == "--use-extractors").unwrap();
        assert_eq!(args[limit + 1], "youtube.*");
        assert_eq!(args.last(), Some(&request().url));
        assert_eq!(classify_error("ERROR: No suitable extractor found for URL http://127.0.0.1:8765/"), "unsupported");
    }

    #[test]
    fn only_a_youtube_link_leaves_the_clipboard() {
        assert_eq!(link_in(" https://youtu.be/aqz-KE-bpKQ?si=x\r\n").as_deref(), Some("https://youtu.be/aqz-KE-bpKQ?si=x"));
        let long = format!("https://youtu.be/{}", "a".repeat(600));
        for other in ["", "heslo123", "https://example.test/", "http://youtu.be/a", "pozri https://youtu.be/a", "https://youtu.be/a https://youtu.be/b", &long] {
            assert_eq!(link_in(other), None, "{other}");
        }
    }

    #[test]
    fn every_quality_gets_its_own_file() {
        let unavailable = ToolInfo { available: false, version: None, path: None, source: None, error: None };
        let status = ToolStatus { yt_dlp: unavailable.clone(), ffmpeg: unavailable.clone(), deno: unavailable };
        let after = |options: &DownloadRequest, name: &str| -> Vec<String> {
            let args = download_args(options, Path::new("."), &status);
            args.windows(2).filter(|pair| pair[0] == name).map(|pair| pair[1].clone()).collect()
        };
        let mut options = request();
        options.codec = "auto".into();
        options.quality = "1080".into();
        assert_eq!(after(&options, "-o"), ["%(title).180B [%(id)s]%(sf_res& {}p|)s.%(ext)s"]);
        assert_eq!(after(&options, "-S"), ["res:1080"]);
        assert_eq!(after(&options, "--parse-metadata"), RESOLUTION_STEPS);
        for (quality, sorted) in [("auto", false), ("best", false), ("4320", false), ("2160", true), ("720", true)] {
            options.quality = quality.into();
            assert_eq!(!after(&options, "-S").is_empty(), sorted, "{quality}");
        }

        // The same resolution in another codec is another file as well.
        options.codec = "vp9".into();
        assert_eq!(file_name(&options), "%(title).180B [%(id)s] VP9%(sf_res& {}p|)s.%(ext)s");
        options.container = COMPATIBLE_MP4.into();
        assert_eq!(file_name(&options), "%(title).180B [%(id)s] H.264%(sf_res& {}p|)s.%(ext)s");

        options.mode = "audio".into();
        assert_eq!(after(&options, "-o"), ["%(title).180B [%(id)s].%(ext)s"]);
        assert!(after(&options, "--parse-metadata").is_empty());
    }

    #[test]
    fn a_skipped_file_is_recognised() {
        assert_eq!(skipped_file("[download] D:\\Videá\\a [x] 1080p.mp4 has already been downloaded"), Some("D:\\Videá\\a [x] 1080p.mp4"));
        assert_eq!(skipped_file("[download] Destination: a.mp4"), None);
        assert_eq!(skipped_file("[download] 100% of 1.00MiB"), None);
    }

    #[test]
    fn known_failures_are_classified() {
        assert_eq!(classify_error("HTTP Error 403: Forbidden"), "forbidden");
        assert_eq!(classify_error("Sign in to confirm your age"), "age_restricted");
        assert_eq!(classify_error("A PO Token is required"), "po_token");
        assert_eq!(classify_error("ERROR: [youtube] x: Private video. Sign in if you've been granted access"), "login_required");
        // Safari on a Mac that did not allow the app to read the whole disk.
        for text in [
            "FileNotFoundError: could not find safari cookies database",
            "PermissionError: [Errno 1] Operation not permitted: '/Users/x/Library/Containers/com.apple.Safari/Data/Library/Cookies/Cookies.binarycookies'",
        ] {
            assert_eq!(classify_error(text), "cookies_required", "{text}");
        }
    }

    #[test]
    fn only_passing_trouble_is_tried_again() {
        for text in [
            "ERROR: unable to download video data: HTTP Error 403: Forbidden",
            "ERROR: [youtube] aqz-KE-bpKQ: Sign in to confirm you’re not a bot. Use --cookies-from-browser or --cookies for the authentication",
            "ERROR: [youtube] x: Unable to download API page: HTTP Error 429: Too Many Requests",
            "ERROR: [youtube] x: The page needs to be reloaded.",
            "ERROR: [youtube] x: Unable to download webpage: [Errno 11001] getaddrinfo failed",
            "ERROR: [download] Got error: The read operation timed out",
        ] {
            assert!(is_temporary(classify_error(text)), "{text}");
        }
        for text in [
            "ERROR: [youtube] x: Sign in to confirm your age. This video may be inappropriate for some users.",
            "ERROR: [youtube] x: Private video. Sign in if you've been granted access to this video",
            "ERROR: [youtube] x: This video is unavailable",
            "ERROR: Could not copy Chrome cookie database",
            "ERROR: [youtube] x: Requested format is not available",
            "ERROR: Postprocessing: ffprobe and ffmpeg not found",
            "ERROR: unable to write data: [Errno 28] No space left on device",
        ] {
            assert!(!is_temporary(classify_error(text)), "{text}");
        }
    }

    #[test]
    fn warnings_do_not_hide_the_error() {
        let text = "WARNING: [youtube] x: ios client https formats require a GVS PO Token which was not provided\n\
            ERROR: unable to download video data: HTTP Error 403: Forbidden\nDestination: 403.mp4\n";
        assert_eq!(classify_error(text), "forbidden");
        assert_eq!(error_line(text), "ERROR: unable to download video data: HTTP Error 403: Forbidden");
        let text = "WARNING: [youtube] No supported JavaScript runtime could be found\nERROR: [youtube] x: Requested format is not available";
        assert_eq!(classify_error(text), "missing_js_runtime");
    }

    #[test]
    fn tries_are_counted_from_the_second_one() {
        let labels: Vec<_> = (0..=3).map(|tried| attempt_label(tried, &DOWNLOAD_PAUSES)).collect();
        assert_eq!(labels, [None, Some("2/4".into()), Some("3/4".into()), Some("4/4".into())]);
    }

    #[tokio::test(flavor = "current_thread", start_paused = true)]
    async fn the_pause_between_tries_ends_when_the_job_is_cancelled() {
        let state = DownloadState::default();
        state.begin("job").unwrap();
        state.runs_as("job", 11);
        state.stopped("job");
        assert!(state.pause("job", Duration::from_secs(15)).await);
        let start = tokio::time::Instant::now();
        let (went_on, process) = tokio::join!(state.pause("job", Duration::from_secs(15)), async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            state.cancel("job").unwrap()
        });
        assert!(!went_on);
        assert_eq!(process, None);
        assert_eq!(start.elapsed(), Duration::from_secs(1));
    }

    #[test]
    fn progress_parses_percent_speed_and_eta() {
        let payload = parse_progress("job", "__SF_PROGRESS__ 12.5%| 4.2MiB/s|00:42").unwrap();
        assert_eq!(payload.percent, Some(12.5));
        assert_eq!(payload.speed.as_deref(), Some("4.2MiB/s"));
        assert_eq!(payload.eta.as_deref(), Some("00:42"));
        assert!(parse_progress("job", "WARNING: unrelated output").is_none());
    }

    #[test]
    fn webm_selects_supported_video_and_audio_codecs() {
        let mut options = request();
        options.container = "webm".into();
        options.codec = "auto".into();
        let selector = format_selector(&options);
        assert!(selector.contains("vcodec~='^(vp9|vp09|av01)'"));
        assert!(selector.contains("ba[acodec^=opus]"));
    }
}
