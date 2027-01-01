import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { backend } from "./api";
import type { UpdateInfo } from "./types";

/** A newer version of the app. With `atStart` it is looked for by itself, quietly. */
export function useUpdate(atStart: boolean) {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [checking, setChecking] = useState(false);
  const [trouble, setTrouble] = useState("");
  /** How many bytes of the installer are here; null when nothing is going on. */
  const [done, setDone] = useState<number | null>(null);
  const looked = useRef(false);

  useEffect(() => {
    const stop = listen<number>("update-progress", ({ payload }) => setDone(payload));
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    if (looked.current) return;
    looked.current = true;
    // Without the internet there is nothing to say at the start.
    if (atStart) backend.checkUpdate().then(setInfo, () => undefined);
  }, [atStart]);

  async function check() {
    setChecking(true);
    setTrouble("");
    try {
      setInfo(await backend.checkUpdate());
    } catch (e) {
      setTrouble(String(e));
    } finally {
      setChecking(false);
    }
  }

  async function install() {
    setTrouble("");
    setDone(0);
    try {
      // When all goes well the app closes and the new version opens.
      await backend.installUpdate();
    } catch (e) {
      setTrouble(String(e));
      setDone(null);
    }
  }

  const openPage = () => void backend.openReleasePage().catch((e) => setTrouble(String(e)));

  return { info, checking, trouble, done, check, install, openPage };
}

export type Update = ReturnType<typeof useUpdate>;
