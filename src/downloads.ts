import type { DownloadProgress, DownloadRequest, HistoryItem, JobStatus } from "./types";

const KEPT_IN_HISTORY = 40;

/** One download from the moment it is added until it stands in the history. */
export interface Job extends HistoryItem {
  /** Shown in the queue. The others are shown in the history. */
  current: boolean;
  cancelling?: boolean;
  percent?: number;
  speed?: string;
  eta?: string;
  message?: string;
  attempt?: string;
}

export type JobAction =
  | { type: "added"; jobs: Job[] }
  | { type: "started"; id: string }
  | { type: "progress"; payload: DownloadProgress }
  | { type: "failed"; id: string; error: string }
  | { type: "cancelled"; id: string }
  | { type: "cancelFailed"; id: string }
  | { type: "retried"; id: string; newId: string; createdAt: string }
  | { type: "finishedHidden" }
  | { type: "historyCleared" };

export const isRunning = (job: { status: JobStatus }) =>
  ["starting", "downloading", "processing", "retrying"].includes(job.status);
export const isUnfinished = (job: { status: JobStatus }) => job.status === "queued" || isRunning(job);

export function newJob(request: DownloadRequest, video: { title: string; thumbnail?: string | null }, createdAt: string): Job {
  return {
    id: request.id,
    title: video.title,
    thumbnail: video.thumbnail ?? undefined,
    outputDir: request.outputDir,
    status: "queued",
    createdAt,
    request,
    current: true,
  };
}

/** Jobs are kept in the order they were added; a retried one goes to the end. */
export function reduceJobs(jobs: Job[], action: JobAction): Job[] {
  const change = (id: string, values: (job: Job) => Partial<Job>) =>
    jobs.map((job) => (job.id === id ? { ...job, ...values(job) } : job));

  switch (action.type) {
    case "added":
      return [...jobs, ...action.jobs];
    case "started":
      return change(action.id, () => ({ status: "starting", percent: 0, message: "Pripravujem sťahovanie…" }));
    case "progress": {
      const { payload } = action;
      return change(payload.id, (job) => ({
        status: payload.status,
        // After the page was loaded again the backend still goes on with its jobs.
        current: job.current || isRunning(payload),
        percent: payload.percent ?? job.percent,
        speed: payload.speed ?? job.speed,
        eta: payload.eta ?? job.eta,
        message: payload.message ?? job.message,
        attempt: payload.attempt ?? job.attempt,
        filePath: payload.filePath ?? job.filePath,
        alreadyThere: payload.alreadyThere || undefined,
        errorCode: payload.errorCode ?? undefined,
        error: payload.errorDetail ?? undefined,
      }));
    }
    case "failed":
      return change(action.id, () => ({ status: "failed", error: action.error }));
    case "cancelled":
      // A waiting one ends at once, a running one when the backend says so.
      return change(action.id, (job) => (job.status === "queued" ? { status: "cancelled" } : { cancelling: true }));
    case "cancelFailed":
      return change(action.id, () => ({ cancelling: false }));
    case "retried": {
      const old = jobs.find((job) => job.id === action.id);
      if (!old?.request || isUnfinished(old)) return jobs;
      const again = newJob({ ...old.request, id: action.newId }, old, action.createdAt);
      return [...jobs.filter((job) => job !== old), again];
    }
    case "finishedHidden":
      return jobs.map((job) => (job.current && !isUnfinished(job) ? { ...job, current: false } : job));
    case "historyCleared":
      return jobs.filter((job) => job.current);
  }
}

// yt-dlp writes its unfinished files beside the target, so the same video never
// goes into the same folder twice at the same time.
const place = (job: Job) => `${job.outputDir.toLowerCase()}\n${job.request?.url}`;

/** The waiting jobs that may start now, the one added first goes first. */
export function nextToStart(jobs: Job[], limit: number): Job[] {
  const running = jobs.filter(isRunning);
  const taken = new Set(running.map(place));
  const next: Job[] = [];
  for (const job of jobs) {
    if (running.length + next.length >= limit) break;
    if (job.status !== "queued" || taken.has(place(job))) continue;
    taken.add(place(job));
    next.push(job);
  }
  return next;
}

/** The same video with the same choices is waiting or running already. */
export function isInQueue(jobs: Job[], request: DownloadRequest): boolean {
  const key = (one: DownloadRequest) => JSON.stringify({ ...one, id: "" });
  return jobs.some((job) => isUnfinished(job) && job.request && key(job.request) === key(request));
}

/** Running first, then waiting in their order, then finished with the newest first. */
export function queueOrder(jobs: Job[]): Job[] {
  const current = jobs.filter((job) => job.current);
  return [
    ...current.filter(isRunning),
    ...current.filter((job) => job.status === "queued"),
    ...current.filter((job) => !isUnfinished(job)).reverse(),
  ];
}

/** What is saved, the newest first as in the versions before the queue. */
export function toHistory(jobs: Job[]): HistoryItem[] {
  const items = [...jobs].reverse();
  // What was interrupted can still be continued, however long the playlist was.
  const isOpen = (job: Job) => isUnfinished(job) || job.status === "interrupted";
  const kept = new Set(items.filter((job) => !isOpen(job)).slice(0, KEPT_IN_HISTORY));
  return items
    .filter((job) => isOpen(job) || kept.has(job))
    .map(({ id, title, thumbnail, outputDir, status, createdAt, filePath, alreadyThere, errorCode, error, request }) =>
      ({ id, title, thumbnail, outputDir, status, createdAt, filePath, alreadyThere, errorCode, error, request }));
}

/** Nothing runs when the app starts, so what was going on then was interrupted. */
export function fromHistory(raw: string | null): Job[] {
  let saved: unknown;
  try {
    saved = JSON.parse(raw ?? "[]");
  } catch {
    saved = [];
  }
  if (!Array.isArray(saved)) return [];
  return (saved as (HistoryItem | null)[])
    .filter((item): item is HistoryItem => typeof item?.id === "string" && typeof item.title === "string" && typeof item.outputDir === "string")
    .map((item) => ({ ...item, status: isUnfinished(item) ? "interrupted" as const : item.status, current: false }))
    .reverse();
}
