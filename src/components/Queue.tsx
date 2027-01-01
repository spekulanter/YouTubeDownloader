import { useEffect, useRef, useState } from "react";
import { AlertCircle, CheckCircle2, Clock3, FileVideo2, FolderOpen, ListVideo, LoaderCircle, RotateCcw, X } from "lucide-react";
import { isRunning, isUnfinished, queueOrder, type Job } from "../downloads";
import { describe, errorText, statusText } from "../labels";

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
  onCancelAll: () => void;
  onRetry: (id: string) => void;
  onShow: (job: Job) => void;
  onHideFinished: () => void;
}

/** A playlist can bring two hundred items, and the history is below them. */
const SHORT = 10;

export function Queue({ jobs, parallel, onParallel, onCancel, onCancelAll, onRetry, onShow, onHideFinished }: QueueProps) {
  const shown = queueOrder(jobs);
  const card = useRef<HTMLElement>(null);
  const before = useRef(0);
  const [long, setLong] = useState(false);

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
          {running + waiting > 1 && <button className="quiet-button" onClick={onCancelAll}>Zrušiť všetky</button>}
          {shown.some((job) => !isUnfinished(job)) && <button className="quiet-button" onClick={onHideFinished}>Skryť dokončené</button>}
          <label>Naraz
            <select value={parallel} onChange={(e) => onParallel(Number(e.target.value))} title="Koľko videí sa sťahuje súčasne">
              {[1, 2, 3].map((count) => <option key={count} value={count}>{count}</option>)}
            </select>
          </label>
        </div>
      </div>
      {(long ? shown : shown.slice(0, SHORT)).map((job) => (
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
            {job.status === "completed" && job.alreadyThere && <p className="queue-note">Toto video už v rovnakom rozlíšení v priečinku máš, nič nové sa nestiahlo.</p>}
            {job.status === "failed" && <p className="failure-detail">{errorText(job)}</p>}
          </div>
          <div className="queue-actions">
            {isUnfinished(job) && <button className="cancel" disabled={job.cancelling} onClick={() => onCancel(job.id)}>Zrušiť</button>}
            {(job.status === "failed" || job.status === "cancelled") && <button className="text-button" onClick={() => onRetry(job.id)}><RotateCcw size={14} /> Skúsiť znova</button>}
            {job.status === "completed" && <button className="text-button" onClick={() => onShow(job)}><FolderOpen size={15} /> {job.filePath ? "Ukázať súbor" : "Otvoriť priečinok"}</button>}
          </div>
        </article>
      ))}
      {shown.length > SHORT && <button className="text-button queue-more" onClick={() => setLong((now) => !now)}>{long ? "Zobraziť menej" : `Zobraziť všetky (${shown.length})`}</button>}
    </section>
  );
}
