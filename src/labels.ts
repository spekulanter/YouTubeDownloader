import { isRunning, type Job } from "./downloads";
import type { DownloadRequest } from "./types";

const errorMessages: Record<string, string> = {
  forbidden: "YouTube odmietol požiadavku (403) aj pri opakovaných pokusoch. Skús to neskôr alebo v rozšírených nastaveniach vyber prehliadač, v ktorom si prihlásený.",
  bot_check: "YouTube požiadavku dočasne odmieta, lebo si overuje, či nejde o robota. Skús to neskôr alebo v rozšírených nastaveniach vyber prehliadač, v ktorom si prihlásený.",
  network: "Spojenie s YouTube zlyhalo aj pri opakovaných pokusoch. Skontroluj internet a skús to znova.",
  age_restricted: "Video je vekovo obmedzené. Použi cookies z vlastného prihláseného prehliadača.",
  login_required: "Video vyžaduje prihlásenie. Zvoľ svoj prehliadač v rozšírených možnostiach.",
  cookies_required: "Relácia alebo cookies nie sú dostupné. Prihlás sa v prehliadači a skús ho vybrať.",
  po_token: "YouTube vyžaduje PO Token. Aplikácia ochranu neobchádza; skús najnovší yt-dlp alebo oficiálne podporovaný provider.",
  missing_ffmpeg: "FFmpeg sa nenašiel. Je potrebný na spájanie videa a zvuku aj konverziu audia.",
  missing_js_runtime: "Chýba kompatibilný JavaScript runtime. Nainštaluj Deno 2.3 alebo novší.",
  no_format: "YouTube pre toto video neponúka zvolenú kombináciu. Vyber iný kontajner, kodek Auto alebo inú kvalitu.",
  unsupported: "Odkaz nie je podporovaný alebo nie je platnou YouTube URL.",
};

/** Why a download failed, in words that say what to do. */
export const errorText = (job: Job) => errorMessages[job.errorCode ?? ""] ?? job.error ?? "Neznáma chyba yt-dlp.";

export function formatDuration(seconds?: number) {
  if (!seconds) return "—";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}` : `${m}:${String(s).padStart(2, "0")}`;
}

const qualityNames: Record<string, string> = { auto: "Auto", best: "Najlepšia", "4320": "8K", "2160": "4K" };
const codecNames: Record<string, string> = { av1: "AV1", vp9: "VP9", h264: "H.264" };

/** The choices of a download in a few words. */
export function describe({ mode, quality, container, codec, audioFormat }: DownloadRequest) {
  if (mode === "audio") return `Audio · ${audioFormat.toUpperCase()}`;
  const height = qualityNames[quality] ?? `${quality}p`;
  if (container === "mp4-h264") return `${height} · MP4 (H.264 + AAC)`;
  return [height, container.toUpperCase(), codecNames[codec]].filter(Boolean).join(" · ");
}

export function statusText(job: Job) {
  if (job.cancelling && isRunning(job)) return "Ruším…";
  switch (job.status) {
    case "queued": return "Čaká vo fronte";
    case "starting": return "Pripravujem…";
    case "processing": return "Spracúvam súbor";
    case "retrying": return "Skúšam znova";
    case "completed": return job.alreadyThere ? "Už je v priečinku" : "Hotovo";
    case "cancelled": return "Zrušené";
    case "failed": return "Sťahovanie zlyhalo";
    case "interrupted": return "Prerušené";
    default: return "Sťahujem";
  }
}
