import { useEffect, useRef } from "react";
import { getCurrentWindow, ProgressBarStatus } from "@tauri-apps/api/window";
import { backend } from "./api";
import type { Job } from "./downloads";
import { follow, overall } from "./news";

/** Progress on the icon in the taskbar and, when it is on, a notification about what ended. */
export function useNews(jobs: Job[], notifications: boolean) {
  const before = useRef(jobs);
  const batch = useRef<Job[]>([]);
  const shown = useRef<number | null>(null);

  useEffect(() => {
    const step = follow(batch.current, before.current, jobs);
    before.current = jobs;
    batch.current = step.batch;
    // Neither is worth an error in the window: the downloads go on without them.
    if (step.news && notifications) backend.notify(step.news.title, step.news.text).catch(() => undefined);
    const progress = overall(step.batch, jobs);
    if (progress === shown.current) return;
    shown.current = progress;
    const status = progress === null ? ProgressBarStatus.None : progress === 0 ? ProgressBarStatus.Indeterminate : ProgressBarStatus.Normal;
    getCurrentWindow().setProgressBar({ status, progress: progress ?? 0 }).catch(() => undefined);
  }, [jobs, notifications]);
}
