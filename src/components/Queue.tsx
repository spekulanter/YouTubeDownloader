import { useEffect, useRef } from "react";
import { AlertCircle, CheckCircle2, Clock3, FileVideo2, FolderOpen, ListVideo, LoaderCircle, RotateCcw, X } from "lucide-react";
import { isRunning, isUnfinished, queueOrder, type Job } from "../downloads";
import type { DownloadRequest } from "../types";

const errorMessages: Record<string, string> = {
  forbidden: "YouTube odmietol požiadavku (403) aj pri opakovaných pokusoch. Skús to neskôr alebo v rozšírených nastaveniach vyber prehliadač, v ktorom si prihlásený.",
  bot_check: "YouTube požiadavku dočasne odmieta, lebo si overuje, či nejde o robota. Skús to neskôr alebo v rozšírených nastaveniach vyber prehliadač, v ktorom si prihlásený.",
  network: "Spojenie s YouTube zlyhalo aj pri opakovaných pokusoch. Skontroluj internet a skús to znova.",
  age_restricted: "Video je vekovo obmedzené. Použi cookies z vlastného prihláseného prehliadača.",
  login_required: "Video vyžaduje prihlásenie. Zvoľ svoj prehliadač v rozšírených možnostiach.",
  cookies_required: "Relácia alebo cookies nie sú dostupné. Prihlás sa v prehliadači a skús ho vybrať.",
  po_token: "YouTube vyžaduje PO Token. Aplikácia ochranu neobchádza; skús najnovší yt-dlp alebo oficiálne podporovaný provider.",
  missing_ffmpeg: "FFmpeg sa nenašiel. Je potrebný na spájanie videa a zvuku aj konverziu audia.",
  missing_js_runtime: "Chýba kompatibilný JavaScript runtime. Nainštaluj Deno 2.3 alebo novší.",
  unsupported: "Odkaz nie je podporovaný alebo nie je platnou YouTube URL.",
};

const qualityNames: Record<string, string> = { auto: "Auto", best: "Najlepšia", "4320": "8K", "2160": "4K" };
const codecNames: Record<string, string> = { av1: "AV1", vp9: "VP9", h264: "H.264" };

function describe({ mode, quality, container, codec, audioFormat }: DownloadRequest) {
  if (mode === "audio") return `Audio · ${audioFormat.toUpperCase()}`;
  return [qualityNames[quality] ?? `${quality}p`, container.toUpperCase(), codecNames[codec]].filter(Boolean).join(" · ");
}

function statusText(job: Job) {
  if (job.cancelling && isRunning(job)) return "Ruším…";
  switch (job.status) {
    case "queued": return "Čaká vo fronte";
    case "starting": return "Pripravujem…";
    case "processing": return "Spracúvam súbor";
    case "retrying": return "Skúšam znova";
    case "completed": return "Hotovo";
    case "cancelled": return "Zrušené";
    case "failed": return "Sťahovanie zlyhalo";
    case "interrupted": return "Prerušené";
    default: return "Sťahujem";
  }
}

function StatusIcon({ job }: { job: Job }) {
  if (isRunning(job)) return <LoaderCircle className="spin" size={15} />;
  if (job.status === "completed") return <CheckCircle2 size={15} />;
  if (job.status === "failed") return <AlertCircle size={15} />;
  if (job.status === "queued") return <Clock3 size={15} />;
  return <X size={15} />;
}

interface QueueProps {
  jobs: Job[];
  parallel: number;
  onParallel: (value: number) => void;
  onCancel: (id: string) => void;
  onRetry: (id: string) => void;
  onShow: (job: Job) => void;
  onHideFinished: () => void;
}

export function Queue({ jobs, parallel, onParallel, onCancel, onRetry, onShow, onHideFinished }: QueueProps) {
  const shown = queueOrder(jobs);
  const card = useRef<HTMLElement>(null);
  const before = useRef(0);

  // The card is below the settings: after the button is pressed the new item should be seen.
  useEffect(() => {
    if (shown.length > before.current) card.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
    before.current = shown.length;
  }, [shown.length]);

  if (shown.length === 0) return null;
  const running = shown.filter(isRunning).length;
  const waiting = shown.filter((job) => job.status === "queued").length;
  const summary = [running > 0 && `sťahuje sa ${running}`, waiting > 0 && `čaká ${waiting}`].filter(Boolean).join(", ");

  return (
    <section className="queue-card" ref={card} aria-label="Fronta sťahovania">
      <div className="section-title">
        <div><ListVideo size={19} /><h2>Sťahovanie</h2>{summary && <span className="queue-summary" role="status">{summary}</span>}</div>
        <div className="queue-tools">
          {shown.some((job) => !isUnfinished(job)) && <button className="quiet-button" onClick={onHideFinished}>Skryť dokončené</button>}
          <label>Naraz
            <select value={parallel} onChange={(e) => onParallel(Number(e.target.value))} title="Koľko videí sa sťahuje súčasne">
              {[1, 2, 3].map((count) => <option key={count} value={count}>{count}</option>)}
            </select>
          </label>
        </div>
      </div>
      {shown.map((job) => (
        <article className={`queue-item ${job.status}`} key={job.id}>
          {job.thumbnail ? <img src={job.thumbnail} alt="" /> : <div className="history-placeholder"><FileVideo2 size={18} /></div>}
          <div className="queue-copy">
            <strong title={job.title}>{job.title}</strong>
            <span className="queue-status"><StatusIcon job={job} /> <b>{statusText(job)}</b>{isRunning(job) && job.attempt && ` · pokus ${job.attempt}`}{job.request && ` · ${describe(job.request)}`}</span>
            {isRunning(job) && (
              <>
                <div className="progress-track" role="progressbar" aria-label={job.title} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(job.percent ?? 0)}>
                  <div style={{ width: `${job.percent ?? 0}%` }} />
                </div>
                <div className="progress-meta">
                  <b>{Math.round(job.percent ?? 0)} %</b>
                  <span>{job.status === "downloading" ? job.speed : job.status === "retrying" ? job.message : ""}</span>
                  <span>{job.status === "downloading" && job.eta ? `ETA ${job.eta}` : ""}</span>
                </div>
              </>
            )}
            {job.status === "failed" && <p className="failure-detail">{errorMessages[job.errorCode ?? ""] ?? job.error ?? "Neznáma chyba yt-dlp."}</p>}
          </div>
          <div className="queue-actions">
            {isUnfinished(job) && <button className="cancel" disabled={job.cancelling} onClick={() => onCancel(job.id)}>Zrušiť</button>}
            {(job.status === "failed" || job.status === "cancelled") && <button className="text-button" onClick={() => onRetry(job.id)}><RotateCcw size={14} /> Skúsiť znova</button>}
            {job.status === "completed" && <button className="text-button" onClick={() => onShow(job)}><FolderOpen size={15} /> {job.filePath ? "Ukázať súbor" : "Otvoriť priečinok"}</button>}
          </div>
        </article>
      ))}
    </section>
  );
}
