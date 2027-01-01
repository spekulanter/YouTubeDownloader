import { useEffect, useReducer, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { backend } from "./api";
import { fromHistory, isInQueue, isRunning, isUnfinished, newJob, nextToStart, reduceJobs, toHistory } from "./downloads";
import type { DownloadProgress, DownloadRequest } from "./types";

// The name from the first version, so nobody loses the history.
const HISTORY_KEY = "streamforge.history.v1";

function loadJobs() {
  try {
    return fromHistory(localStorage.getItem(HISTORY_KEY));
  } catch {
    return [];
  }
}

/** The queue and the history. At most `limit` downloads run at the same time. */
export function useDownloads(limit: number, onError: (message: string) => void) {
  const [jobs, dispatch] = useReducer(reduceJobs, undefined, loadJobs);
  const [listening, setListening] = useState(false);
  const started = useRef(new Set<string>());
  const saved = useRef("");

  useEffect(() => {
    const stop = listen<DownloadProgress>("download-progress", ({ payload }) => dispatch({ type: "progress", payload }));
    stop.then(() => setListening(true)).catch((e) => onError(String(e)));
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
    // onError only reports and never changes what is listened to.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!listening) return;
    for (const { id, request } of nextToStart(jobs, limit)) {
      if (!request || started.current.has(id)) continue;
      started.current.add(id);
      dispatch({ type: "started", id });
      backend.startDownload(request).catch((e) => dispatch({ type: "failed", id, error: String(e) }));
    }
  }, [jobs, limit, listening]);

  useEffect(() => {
    // Progress changes several times a second but is not a part of the history.
    const text = JSON.stringify(toHistory(jobs));
    if (text === saved.current) return;
    saved.current = text;
    try {
      localStorage.setItem(HISTORY_KEY, text);
    } catch {
      // The queue still works if persistent storage is unavailable.
    }
  }, [jobs]);

  const retry = (id: string) => dispatch({ type: "retried", id, newId: crypto.randomUUID(), createdAt: new Date().toISOString() });

  function cancel(id: string) {
    const known = started.current.has(id) || jobs.some((job) => job.id === id && isRunning(job));
    dispatch({ type: "cancelled", id });
    if (!known) return;
    backend.cancelDownload(id).catch((e) => {
      dispatch({ type: "cancelFailed", id });
      onError(String(e));
    });
  }

  return {
    jobs,
    /** How many were added. What is waiting or running with the same choices already is left out. */
    add(items: { request: DownloadRequest; video: { title: string; thumbnail?: string | null } }[]) {
      const fresh = items.filter(({ request }) => !isInQueue(jobs, request));
      const createdAt = new Date().toISOString();
      if (fresh.length > 0) dispatch({ type: "added", jobs: fresh.map(({ request, video }) => newJob(request, video, createdAt)) });
      return fresh.length;
    },
    cancel,
    cancelAll: () => jobs.filter((job) => isUnfinished(job) && !job.cancelling).forEach((job) => cancel(job.id)),
    retry,
    /** In the order they were added. */
    retryInterrupted: () => jobs.filter((job) => job.status === "interrupted" && job.request).forEach((job) => retry(job.id)),
    hideFinished: () => dispatch({ type: "finishedHidden" }),
    clearHistory: () => dispatch({ type: "historyCleared" }),
  };
}
