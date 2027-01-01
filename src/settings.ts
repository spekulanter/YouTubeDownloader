import { useCallback, useEffect, useState } from "react";
import { cookieBrowsers } from "./platform";
import type { AudioFormat, Codec, CookieBrowser, Quality, VideoContainer } from "./types";

const SETTINGS_KEY = "streamforge.settings.v1";

export interface Settings {
  outputDir: string;
  mode: "video" | "audio";
  quality: Quality;
  container: VideoContainer;
  audioFormat: AudioFormat;
  codec: Codec;
  subtitles: boolean;
  autoSubtitles: boolean;
  subtitleLanguages: string;
  thumbnail: boolean;
  cookies: CookieBrowser;
  /** How many downloads run at the same time. */
  parallel: number;
  /** Look for a newer version of the app at every start. */
  checkUpdates: boolean;
  /** Tell about finished downloads while another window is in front. */
  notifications: boolean;
  /** Offer a YouTube link that was copied elsewhere. */
  offerCopied: boolean;
  /** Update yt-dlp by itself once a day. */
  updateYtDlp: boolean;
}

export const defaultSettings: Settings = {
  outputDir: "",
  mode: "video",
  quality: "auto",
  container: "mp4",
  audioFormat: "mp3",
  codec: "auto",
  subtitles: false,
  autoSubtitles: false,
  subtitleLanguages: "sk.*,en.*",
  thumbnail: true,
  cookies: "none",
  parallel: 2,
  checkUpdates: true,
  notifications: true,
  offerCopied: true,
  updateYtDlp: true,
};

const isBoolean = (value: unknown) => typeof value === "boolean";
const oneOf = (...allowed: string[]) => (value: unknown) => allowed.includes(value as string);

// The same limits as validate_request in lib.rs, so a damaged or outdated value
// is replaced here and never blocks a download.
const isValid: Record<keyof Settings, (value: unknown) => boolean> = {
  outputDir: (value) => typeof value === "string",
  mode: oneOf("video", "audio"),
  quality: oneOf("auto", "best", "4320", "2160", "1440", "1080", "720"),
  container: oneOf("mp4", "mp4-h264", "mkv", "webm"),
  audioFormat: oneOf("mp3", "m4a", "opus"),
  codec: oneOf("auto", "av1", "vp9", "h264"),
  subtitles: isBoolean,
  autoSubtitles: isBoolean,
  subtitleLanguages: (value) => typeof value === "string" && /^[A-Za-z0-9.,*_-]{1,120}$/.test(value),
  thumbnail: isBoolean,
  cookies: oneOf("none", ...cookieBrowsers.map(([id]) => id)),
  parallel: (value) => value === 1 || value === 2 || value === 3,
  checkUpdates: isBoolean,
  notifications: isBoolean,
  offerCopied: isBoolean,
  updateYtDlp: isBoolean,
};

/** Every value is checked on its own: one bad value does not lose the others. */
export function parseSettings(raw: string | null): Settings {
  let saved: unknown;
  try {
    saved = JSON.parse(raw ?? "null");
  } catch {
    saved = null;
  }
  if (typeof saved !== "object" || saved === null) return { ...defaultSettings };
  const values = saved as Record<string, unknown>;
  const kept = (Object.keys(isValid) as (keyof Settings)[])
    .filter((key) => isValid[key](values[key]))
    .map((key) => [key, values[key]]);
  return { ...defaultSettings, ...Object.fromEntries(kept) };
}

function loadSettings(): Settings {
  try {
    return parseSettings(localStorage.getItem(SETTINGS_KEY));
  } catch {
    return { ...defaultSettings };
  }
}

export function useSettings() {
  const [settings, setSettings] = useState(loadSettings);

  useEffect(() => {
    try {
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
    } catch {
      // The choices still work until the app is closed.
    }
  }, [settings]);

  const change = useCallback(
    (values: Partial<Settings>) => setSettings((current) => ({ ...current, ...values })),
    [],
  );

  return [settings, change] as const;
}
