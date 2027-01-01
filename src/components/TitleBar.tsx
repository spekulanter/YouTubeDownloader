import { useEffect, useState, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Download } from "lucide-react";
import { version } from "../../package.json";
import { isMac } from "../platform";

/** Thin lines on whole pixels, like the buttons Windows draws. */
function Glyph({ children }: { children: ReactNode }) {
  return <svg width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden="true">{children}</svg>;
}

interface TitleBarProps {
  onError: (message: string) => void;
  /** The app's own buttons, left of those for the window. */
  children: ReactNode;
}

/**
 * Replaces the bar of the system, so it has the colours of the app. Dragging and the double
 * click come from Tauri. A Mac draws its three buttons over the left end by itself.
 */
export function TitleBar({ onError, children }: TitleBarProps) {
  const [maximized, setMaximized] = useState(false);
  const [fullScreen, setFullScreen] = useState(false);

  useEffect(() => {
    const appWindow = getCurrentWindow();
    const update = () => isMac
      ? appWindow.isFullscreen().then(setFullScreen, () => undefined)
      : appWindow.isMaximized().then(setMaximized, () => undefined);
    void update();
    const stop = appWindow.onResized(update);
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, []);

  const press = (action: () => Promise<void>) => () => void action().catch((e) => onError(String(e)));
  const appWindow = getCurrentWindow();

  return (
    <header className={`titlebar${isMac && !fullScreen ? " beside-mac-buttons" : ""}${isMac ? " mac" : ""}`} data-tauri-drag-region="deep">
      <div className="brand-mark"><Download size={16} /></div>
      <h1>YouTube Downloader</h1>
      <span className="version-badge" aria-label={`Verzia ${version}`}>v{version}</span>
      <div className="header-actions">{children}</div>
      {/* Not in the tab order, the same as in every other window. */}
      {!isMac && (
        <div className="window-buttons">
          <button tabIndex={-1} title="Minimalizovať" aria-label="Minimalizovať" onClick={press(() => appWindow.minimize())}>
            <Glyph><path d="M0 5.5h10" /></Glyph>
          </button>
          <button tabIndex={-1} title={maximized ? "Obnoviť" : "Maximalizovať"} aria-label={maximized ? "Obnoviť" : "Maximalizovať"} onClick={press(() => appWindow.toggleMaximize())}>
            {maximized
              ? <Glyph><path d="M.5 2.5h7v7h-7z" /><path d="M2.5 2.5v-2h7v7h-2" /></Glyph>
              : <Glyph><path d="M.5.5h9v9h-9z" /></Glyph>}
          </button>
          <button tabIndex={-1} className="close-window" title="Zavrieť" aria-label="Zavrieť" onClick={press(() => appWindow.close())}>
            <Glyph><path d="M.5.5l9 9M9.5.5l-9 9" /></Glyph>
          </button>
        </div>
      )}
    </header>
  );
}
