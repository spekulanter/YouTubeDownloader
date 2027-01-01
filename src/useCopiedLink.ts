import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { backend } from "./api";
import { isVideoLink } from "./youtube";

/**
 * A YouTube link that was copied elsewhere, offered when the person comes to the app. One that
 * stands in the field already or was refused is not offered again. Nothing is stored.
 */
export function useCopiedLink(url: string, enabled: boolean) {
  const [link, setLink] = useState("");
  const known = useRef(new Set<string>());

  useEffect(() => {
    const text = url.trim();
    if (!isVideoLink(text)) return;
    // The backend writes a link its own way, so both have to be compared alike.
    known.current.add(new URL(text).href);
    setLink("");
  }, [url]);

  useEffect(() => {
    if (!enabled) {
      setLink("");
      return;
    }
    const look = () => backend.copiedLink().then((copied) => {
      setLink(copied && isVideoLink(copied) && !known.current.has(new URL(copied).href) ? copied : "");
    }, () => undefined);
    void look();
    const stop = getCurrentWindow().onFocusChanged(({ payload }) => {
      if (payload) void look();
    });
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [enabled]);

  const dismiss = () => {
    if (link) known.current.add(new URL(link).href);
    setLink("");
  };

  return { link, dismiss };
}
