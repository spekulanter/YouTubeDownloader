import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertCircle,
  ChevronDown,
  ClipboardPaste,
  Clock3,
  Download,
  FileAudio,
  FileVideo2,
  FolderOpen,
  History,
  Image,
  ListVideo,
  LoaderCircle,
  Moon,
  RefreshCw,
  RotateCcw,
  Settings2,
  Subtitles,
  Sun,
  X,
} from "lucide-react";
import { backend } from "./api";
import { CheckRow } from "./components/CheckRow";
import { CloseDialog } from "./components/CloseDialog";
import { PlaylistCard } from "./components/PlaylistCard";
import { Queue } from "./components/Queue";
import { TitleBar } from "./components/TitleBar";
import { UpdateCard, UpdateSettings } from "./components/Update";
import { isUpdateDue, planUpdate } from "./daily";
import { isUnfinished } from "./downloads";
import { errorText, formatDuration, statusText } from "./labels";
import { cookieBrowsers, isMac } from "./platform";
import { useSettings } from "./settings";
import { useTheme } from "./theme";
import { useCopiedLink } from "./useCopiedLink";
import { useDownloads } from "./useDownloads";
import { useNews } from "./useNews";
import { useUpdate } from "./useUpdate";
import { isVideoLink, playlistIn } from "./youtube";
import type {
  AudioFormat,
  Codec,
  CookieBrowser,
  HistoryItem,
  Playlist,
  Quality,
  ToolStatus,
  VideoContainer,
  VideoMetadata,
} from "./types";

function App() {
  const { theme, toggleTheme } = useTheme();
  const [url, setUrl] = useState("");
  const [metadata, setMetadata] = useState<VideoMetadata | null>(null);
  const [playlist, setPlaylist] = useState<Playlist | null>(null);
  const [selected, setSelected] = useState(new Set<string>());
  const [loadingMetadata, setLoadingMetadata] = useState(false);
  const [previewAttempt, setPreviewAttempt] = useState("");
  const [settings, changeSettings] = useSettings();
  const {
    outputDir, mode, quality, container, audioFormat, codec,
    subtitles, autoSubtitles, subtitleLanguages, thumbnail, cookies,
  } = settings;
  const [advanced, setAdvanced] = useState(false);
  const [tools, setTools] = useState<ToolStatus | null>(null);
  const [error, setError] = useState("");
  const [updating, setUpdating] = useState(false);
  const metadataGeneration = useRef(0);
  const update = useUpdate(settings.checkUpdates);
  const copied = useCopiedLink(url, settings.offerCopied);
  const started = useRef(false);

  const { jobs, add, cancel, cancelAll, retry, retryInterrupted, hideFinished, clearHistory } = useDownloads(settings.parallel, setError);
  useNews(jobs, settings.notifications);
  const history = jobs.filter((job) => !job.current).reverse();
  const unfinished = jobs.filter(isUnfinished).length;
  const interrupted = history.filter((job) => job.status === "interrupted" && job.request).length;

  useEffect(() => {
    if (!started.current) {
      started.current = true;
      backend.getToolStatus().then((status) => {
        setTools(status);
        // Only after the versions are known: both would use yt-dlp at the same time.
        if (settings.updateYtDlp && status.ytDlp.available && isUpdateDue()) void updateYtDlp(true);
      }).catch((e) => setError(String(e)));
    }
    const stop = listen<string>("preview-attempt", ({ payload }) => setPreviewAttempt(payload));
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
    // What is set at the start decides about the update.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      if (isVideoLink(url)) void fetchMetadata();
    }, 650);
    return () => window.clearTimeout(timer);
    // Deliberately react only to URL edits; cookie changes are applied on the next explicit load.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  const toolIssues = useMemo(() => {
    if (!tools) return [];
    return [
      !tools.ytDlp.available && "yt-dlp",
      !tools.ffmpeg.available && "FFmpeg",
      !tools.deno.available && "Deno",
    ].filter(Boolean) as string[];
  }, [tools]);

  function changeUrl(value: string) {
    metadataGeneration.current += 1;
    setMetadata(null);
    setPlaylist(null);
    setLoadingMetadata(false);
    setError("");
    setUrl(value);
  }

  async function fetchMetadata(asPlaylist = playlistIn(url) === "only") {
    if (!url.trim()) return;
    const generation = ++metadataGeneration.current;
    setLoadingMetadata(true);
    setPreviewAttempt("");
    setError("");
    setMetadata(null);
    setPlaylist(null);
    try {
      if (asPlaylist) {
        const result = await backend.getPlaylist(url.trim(), cookies);
        if (generation !== metadataGeneration.current) return;
        setSelected(new Set(result.entries.filter((entry) => entry.available).map((entry) => entry.url)));
        setPlaylist(result);
      } else {
        const result = await backend.getMetadata(url.trim(), cookies);
        if (generation === metadataGeneration.current) setMetadata(result);
      }
    } catch (e) {
      if (generation === metadataGeneration.current) setError(String(e));
    } finally {
      if (generation === metadataGeneration.current) setLoadingMetadata(false);
    }
  }

  async function chooseFolder() {
    try {
      const selected = await open({ directory: true, multiple: false, title: "Vyber cieľový priečinok", defaultPath: outputDir || undefined });
      if (typeof selected === "string") changeSettings({ outputDir: selected });
    } catch (e) {
      setError(String(e));
    }
  }

  function startDownload() {
    if (!outputDir) return;
    const videos = playlist
      ? playlist.entries.filter((entry) => selected.has(entry.url))
      : metadata ? [{ ...metadata, url: metadata.webpageUrl }] : [];
    const added = add(videos.map((video) => ({
      video,
      request: {
        id: crypto.randomUUID(),
        url: video.url,
        outputDir,
        mode,
        quality,
        container,
        audioFormat,
        codec,
        subtitles,
        autoSubtitles,
        subtitleLanguages,
        thumbnail,
        cookiesFromBrowser: cookies,
      },
    })));
    const known = videos.length - added;
    if (known === 0) setError("");
    else if (!playlist) setError("Toto video s rovnakým nastavením už je vo fronte.");
    else setError(added > 0 ? `Do fronty pridané: ${added}. Už v nej boli: ${known}.` : "Vybrané videá s rovnakým nastavením už sú vo fronte.");
  }

  async function showDownload({ filePath, outputDir: folder }: HistoryItem) {
    setError("");
    try {
      if (!filePath) await backend.openFolder(folder);
      else if (!await backend.revealFile(filePath, folder)) setError("Súbor už v priečinku nie je, bol presunutý, premenovaný alebo zmazaný. Otvoril som aspoň priečinok.");
    } catch (e) {
      setError(String(e));
    }
  }

  /** `quiet` is the daily one, whose trouble is not worth an error: the old version still works. */
  async function updateYtDlp(quiet = false) {
    setUpdating(true);
    if (!quiet) setError("");
    try {
      await backend.updateYtDlp();
      planUpdate(true);
      setTools(await backend.getToolStatus());
    } catch (e) {
      if (quiet) planUpdate(false);
      else setError(String(e));
    } finally {
      setUpdating(false);
    }
  }

  return (
    <div className="app-shell">
      <TitleBar onError={setError}>
        <button className="icon-button theme-button" onClick={toggleTheme}
          aria-label="Tmavý režim" aria-pressed={theme === "dark"}
          title={theme === "dark" ? "Prepnúť na svetlý režim" : "Prepnúť na tmavý režim"}>
          {theme === "dark" ? <Sun size={19} /> : <Moon size={19} />}
        </button>
        <button className="icon-button" onClick={() => setAdvanced((v) => !v)} title="Rozšírené nastavenia" aria-label="Rozšírené nastavenia" aria-expanded={advanced}>
          <Settings2 size={19} />
        </button>
      </TitleBar>

      <div className="content">
        <main>
          <UpdateCard update={update} downloading={unfinished > 0} />
          {toolIssues.length > 0 && (
            <div className="notice warning">
              <AlertCircle size={18} />
              <span>{tools?.ffmpeg.error || `Nedostupné nástroje: ${toolIssues.join(", ")}. Pozri README alebo spusti prípravu závislostí.`}</span>
            </div>
          )}
          {error && <div className="notice error"><AlertCircle size={18} /><span>{error}</span><button onClick={() => setError("")}><X size={16} /></button></div>}

          <section className="url-card">
            <label htmlFor="video-url">Odkaz na YouTube video</label>
            <div className="url-row">
              <input
                id="video-url"
                value={url}
                onChange={(e) => changeUrl(e.target.value)}
                onFocus={(e) => e.target.select()}
                placeholder="https://www.youtube.com/watch?v=…"
                spellCheck={false}
              />
              <button className="secondary" onClick={() => void fetchMetadata()} disabled={!url.trim() || loadingMetadata}>
                {loadingMetadata ? <LoaderCircle className="spin" size={18} /> : "Načítať"}
              </button>
            </div>
            {copied.link && (
              <div className="copied-link">
                <button onClick={() => changeUrl(copied.link)} title="Vložiť odkaz zo schránky">
                  <ClipboardPaste size={15} /> <b>Vložiť skopírovaný odkaz</b> <span>{copied.link.replace("https://", "")}</span>
                </button>
                <button onClick={copied.dismiss} title="Neponúkať tento odkaz" aria-label="Neponúkať tento odkaz"><X size={15} /></button>
              </div>
            )}
          </section>

          {advanced && (
            <section className="advanced-panel">
              <Select label="Cookies z prehliadača" value={cookies} onChange={(v) => changeSettings({ cookies: v as CookieBrowser })} options={[["none", "Nepoužiť"], ...cookieBrowsers]} />
              <p>
                {cookies === "safari"
                  ? "Cookies zo Safari macOS chráni: appke treba povoliť prístup k celému disku (Systémové nastavenia, Súkromie a bezpečnosť, Full Disk Access). Jednoduchšie a bezpečnejšie je prihlásiť sa vo Firefoxe a vybrať ten."
                  : "Použi vlastnú prihlásenú reláciu. Cookies spracuje priamo yt-dlp a aplikácia ich neukladá."}
              </p>
              <CheckRow label="Aktualizovať yt-dlp raz denne pri spustení" hint={`${tools?.ytDlp.version ? `Máš verziu ${tools.ytDlp.version}. ` : ""}Keď YouTube niečo zmení, staršia verzia prestane sťahovať.`}
                checked={settings.updateYtDlp} onChange={(on) => changeSettings({ updateYtDlp: on })}>
                <button className="text-button" onClick={() => void updateYtDlp()} disabled={updating || unfinished > 0 || !tools?.ytDlp.available}>
                  <RefreshCw className={updating ? "spin" : ""} size={15} /> {updating ? "Aktualizujem yt-dlp…" : "Aktualizovať teraz"}
                </button>
              </CheckRow>
              <CheckRow label="Ponúknuť skopírovaný odkaz" hint="Keď sa vrátiš do appky, pozrie sa, či je v schránke odkaz na YouTube. Nič iné zo schránky nečíta ani neukladá."
                checked={settings.offerCopied} onChange={(on) => changeSettings({ offerCopied: on })} />
              <CheckRow label="Oznámiť, keď sa sťahovanie dokončí alebo zlyhá" hint={`Oznámenie sa ukáže, len keď máš v popredí iné okno. Kliknutím naň sa vrátiš do appky.${isMac ? " Pri prvom ťa macOS požiada o povolenie." : ""}`}
                checked={settings.notifications} onChange={(on) => changeSettings({ notifications: on })} />
              <UpdateSettings update={update} atStart={settings.checkUpdates} onAtStart={(checkUpdates) => changeSettings({ checkUpdates })} />
            </section>
          )}

          {loadingMetadata && (
            <section className="video-card skeleton-card">
              <div className="skeleton thumb" />
              <div className="skeleton-lines"><i /><i /><i />
                {updating && <span role="status">Aktualizujem yt-dlp, náhľad sa načíta hneď potom…</span>}
                {previewAttempt && <span role="status">YouTube požiadavku odmietol, skúšam znova (pokus {previewAttempt})…</span>}
              </div>
            </section>
          )}

          {(metadata || playlist) && !loadingMetadata && (
            <>
              {playlist && <PlaylistCard playlist={playlist} selected={selected} onSelect={setSelected} onOnlyVideo={playlistIn(url) === "also" ? () => void fetchMetadata(false) : undefined} />}
              {metadata && (
                <section className="video-card">
                  <div className="thumbnail-wrap">
                    {metadata.thumbnail ? <img src={metadata.thumbnail} alt="Náhľad videa" /> : <FileVideo2 size={42} />}
                    <span><Clock3 size={13} /> {formatDuration(metadata.duration)}</span>
                  </div>
                  <div className="video-copy">
                    <p className="eyebrow">{metadata.isLive ? "Živé vysielanie" : "Pripravené na stiahnutie"}</p>
                    <h2>{metadata.title}</h2>
                    <p>{metadata.uploader ?? "YouTube"}</p>
                  </div>
                </section>
              )}
              {metadata && playlistIn(url) === "also" && (
                <button className="playlist-offer" onClick={() => void fetchMetadata(true)}><ListVideo size={16} /> Video je v playliste. <b>Zobraziť celý playlist</b></button>
              )}

              <section className="settings-card">
                <div className="mode-switch" role="tablist">
                  <button className={mode === "video" ? "active" : ""} onClick={() => changeSettings({ mode: "video" })}><FileVideo2 size={17} /> Video</button>
                  <button className={mode === "audio" ? "active" : ""} onClick={() => changeSettings({ mode: "audio" })}><FileAudio size={17} /> Iba audio</button>
                </div>

                <div className="settings-grid">
                  {mode === "video" ? (
                    <>
                      <Select label="Kvalita" value={quality} onChange={(v) => changeSettings({ quality: v as Quality })} options={[
                        ["auto", "Auto (odporúčané)"], ["best", "Najlepšia"], ["4320", "8K"], ["2160", "4K"],
                        ["1440", "1440p"], ["1080", "1080p"], ["720", "720p"],
                      ]} />
                      <Select label="Kontajner" value={container} onChange={(v) => changeSettings({ container: v as VideoContainer })} options={[["mp4", "MP4"], ["mp4-h264", "MP4 kompatibilné"], ["mkv", "MKV"], ["webm", "WebM"]]} />
                      {container === "mp4-h264" ? (
                        <div className="select-field"><span>Video kodek</span><p>H.264 + AAC</p></div>
                      ) : <Select label="Video kodek" value={codec} onChange={(v) => changeSettings({ codec: v as Codec })} options={[["auto", "Auto"], ["av1", "AV1"], ["vp9", "VP9"], ["h264", "H.264"]]} />}
                    </>
                  ) : (
                    <Select label="Audio formát" value={audioFormat} onChange={(v) => changeSettings({ audioFormat: v as AudioFormat })} options={[["mp3", "MP3"], ["m4a", "M4A"], ["opus", "Opus"]]} />
                  )}
                </div>

                {mode === "video" && container === "mp4-h264" && (
                  <p className="settings-hint">Prehrá ho aj televízor, iPhone, starší počítač či strihový program. YouTube ponúka H.264 zvyčajne najviac v 1080p, pri vyššej kvalite sa preto stiahne najlepšia dostupná.</p>
                )}

                <div className="option-row">
                  {mode === "video" && <Toggle checked={subtitles} onChange={(v) => changeSettings({ subtitles: v })} icon={<Subtitles size={18} />} label="Titulky" description="Stiahnuť a vložiť do súboru" />}
                  <Toggle checked={thumbnail} onChange={(v) => changeSettings({ thumbnail: v })} icon={<Image size={18} />} label="Thumbnail" description={(mode === "video" && container === "webm") || (mode === "audio" && audioFormat === "opus") ? "Uložiť náhľad vedľa súboru" : "Uložiť a vložiť náhľad"} />
                </div>

                {subtitles && mode === "video" && (
                  <div className="sub-options">
                    <label>Jazyky <input value={subtitleLanguages} onChange={(e) => changeSettings({ subtitleLanguages: e.target.value })} placeholder="sk.*,en.*" /></label>
                    <label className="check"><input type="checkbox" checked={autoSubtitles} onChange={(e) => changeSettings({ autoSubtitles: e.target.checked })} /> Aj automatické titulky</label>
                  </div>
                )}

                <div className="folder-row">
                  <div><span>Cieľový priečinok</span><strong>{outputDir || "Zatiaľ nevybraný"}</strong></div>
                  <button className="secondary" onClick={chooseFolder}><FolderOpen size={17} /> Vybrať</button>
                </div>

                <button className="primary download-button" onClick={startDownload} disabled={!outputDir || (playlist !== null && selected.size === 0)}>
                  <Download size={19} /> {playlist ? `Stiahnuť vybrané (${selected.size})` : unfinished >= settings.parallel ? "Pridať do fronty" : mode === "video" ? "Stiahnuť video" : "Stiahnuť audio"}
                </button>
              </section>
            </>
          )}

          <Queue jobs={jobs} parallel={settings.parallel} onParallel={(parallel) => changeSettings({ parallel })}
            onCancel={cancel} onCancelAll={cancelAll} onRetry={retry} onShow={showDownload} onHideFinished={hideFinished} />

          <section className="history-card">
            <div className="section-title"><div><History size={19} /><h2>História</h2></div>
              <div>
                {interrupted > 0 && <button className="text-button" onClick={retryInterrupted}><RotateCcw size={14} /> Pokračovať v prerušených ({interrupted})</button>}
                {history.length > 0 && <button className="quiet-button" onClick={clearHistory}>Vymazať</button>}
              </div>
            </div>
            {history.length === 0 ? <p className="empty">{jobs.length === 0 ? "Stiahnuté videá sa zobrazia tu." : "Staršie sťahovania sa zobrazia tu."}</p> : history.slice(0, 8).map((item) => (
              <article className="history-item" key={item.id}>
                {item.thumbnail ? <img src={item.thumbnail} alt="" /> : <div className="history-placeholder"><FileVideo2 size={18} /></div>}
                <div><strong>{item.title}</strong><span title={item.status === "failed" ? errorText(item) : undefined}>{new Date(item.createdAt).toLocaleString("sk-SK")}{item.status !== "completed" && ` · ${statusText(item)}`}</span></div>
                <span className={`status-dot ${item.status}`} title={statusText(item)} />
                {item.status !== "completed" && item.request ? <button className="icon-button small" onClick={() => retry(item.id)} title="Skúsiť znova"><RotateCcw size={15} /></button> : <i />}
                <button className="icon-button small" onClick={() => showDownload(item)} title={item.filePath ? "Ukázať súbor v priečinku" : "Otvoriť priečinok"}><FolderOpen size={15} /></button>
              </article>
            ))}
          </section>
        </main>
        <footer>YouTube Downloader je nezávislá aplikácia používajúca yt-dlp a FFmpeg, bez prepojenia na YouTube. Sťahuj iba obsah, na ktorý máš právo.</footer>
      </div>
      <CloseDialog jobs={jobs} onError={setError} />
    </div>
  );
}

function Select({ label, value, onChange, options }: { label: string; value: string; onChange: (value: string) => void; options: string[][] }) {
  return <label className="select-field"><span>{label}</span><div><select value={value} onChange={(e) => onChange(e.target.value)}>{options.map(([v, text]) => <option key={v} value={v}>{text}</option>)}</select><ChevronDown size={15} /></div></label>;
}

function Toggle({ checked, onChange, icon, label, description }: { checked: boolean; onChange: (v: boolean) => void; icon: ReactNode; label: string; description: string }) {
  return <label className="toggle-card"><span className="option-icon">{icon}</span><span className="option-copy"><strong>{label}</strong><small>{description}</small></span><input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} /><i /></label>;
}

export default App;
