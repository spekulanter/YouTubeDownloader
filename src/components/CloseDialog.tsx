import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { isRunning, isUnfinished, type Job } from "../downloads";

/** Asks before the window closes while something is downloaded. The backend ends yt-dlp with the app. */
export function CloseDialog({ jobs, onError }: { jobs: Job[]; onError: (message: string) => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const goOn = useRef<HTMLButtonElement>(null);
  const [asking, setAsking] = useState(false);
  const running = jobs.filter(isRunning).length;
  const unfinished = jobs.filter(isUnfinished).length;
  const latest = useRef(unfinished);
  latest.current = unfinished;

  useEffect(() => {
    const stop = getCurrentWindow().onCloseRequested((event) => {
      if (latest.current === 0) return;
      event.preventDefault();
      setAsking(true);
    });
    stop.catch((e) => onError(String(e)));
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
    // onError only reports and never changes what is listened to.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!asking) {
      dialog.current?.close();
      return;
    }
    dialog.current?.showModal();
    // Otherwise the first button has it and Enter would end the downloads.
    goOn.current?.focus();
  }, [asking]);

  // Everything ended while the question was open, so there is nothing to ask any more.
  useEffect(() => {
    if (unfinished === 0) setAsking(false);
  }, [unfinished]);

  const waiting = unfinished - running;
  return (
    <dialog className="close-dialog" ref={dialog} onClose={() => setAsking(false)} aria-labelledby="close-title">
      <h2 id="close-title">Zavrieť appku počas sťahovania?</h2>
      <p>
        Sťahuje sa: {running}{waiting > 0 && `, čaká vo fronte: ${waiting}`}. Po zavretí sa sťahovanie preruší.
        Pri ďalšom spustení v ňom môžeš pokračovať z histórie.
      </p>
      <div>
        <button className="secondary" onClick={() => getCurrentWindow().destroy().catch((e) => onError(String(e)))}>Zavrieť appku</button>
        <button className="primary" ref={goOn} onClick={() => setAsking(false)}>Sťahovať ďalej</button>
      </div>
    </dialog>
  );
}
