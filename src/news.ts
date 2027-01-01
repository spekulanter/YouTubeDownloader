import { isRunning, isUnfinished, type Job } from "./downloads";

export interface News {
  title: string;
  text: string;
}

const isOver = (job: Job) => job.status === "completed" || job.status === "failed";

function summary(batch: Job[]): News {
  const [first] = batch;
  if (batch.length === 1) {
    const title = first.status === "failed" ? "Sťahovanie zlyhalo" : first.alreadyThere ? "Video už v priečinku je" : "Stiahnuté";
    return { title, text: first.title };
  }
  const failed = batch.filter((job) => job.status === "failed").length;
  if (failed === batch.length) return { title: "Sťahovanie zlyhalo", text: `Nepodarilo sa stiahnuť: ${failed}` };
  return { title: "Sťahovanie je dokončené", text: `Hotové: ${batch.length - failed}${failed > 0 ? `, zlyhalo: ${failed}` : ""}` };
}

/**
 * What changed is worth telling when the whole queue is done, or at once when the first one
 * fails and the others go on. `batch` holds what ended since the queue was empty; what was cancelled
 * is no news.
 */
export function follow(batch: Job[], before: Job[], now: Job[]): { batch: Job[]; news?: News } {
  const went = new Set(before.filter(isUnfinished).map((job) => job.id));
  const ended = now.filter((job) => isOver(job) && went.has(job.id));
  const all = [...batch, ...ended];
  if (!now.some(isUnfinished)) return { batch: [], news: all.length > 0 ? summary(all) : undefined };
  const failed = ended.filter((job) => job.status === "failed");
  const told = batch.some((job) => job.status === "failed");
  return { batch: all, news: failed.length > 0 && !told ? summary(failed) : undefined };
}

/** How much of the whole queue is done, from 0 to 100; null when nothing is going on. */
export function overall(batch: Job[], now: Job[]): number | null {
  const unfinished = now.filter(isUnfinished);
  if (unfinished.length === 0) return null;
  const sum = unfinished.filter(isRunning).reduce((all, job) => all + (job.percent ?? 0), batch.length * 100);
  return Math.round(sum / (batch.length + unfinished.length));
}
