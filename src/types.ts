export type Quality = "auto" | "best" | "4320" | "2160" | "1440" | "1080" | "720";
/** "mp4-h264" is an MP4 with H.264 and AAC only, for every player. */
export type VideoContainer = "mp4" | "mp4-h264" | "mkv" | "webm";
export type AudioFormat = "mp3" | "m4a" | "opus";
export type Codec = "auto" | "av1" | "vp9" | "h264";
export type CookieBrowser = "none" | "safari" | "edge" | "chrome" | "firefox";

export interface VideoMetadata {
  id: string;
  title: string;
  uploader?: string;
  thumbnail?: string;
  duration?: number;
  webpageUrl: string;
  isLive: boolean;
}

/** The videos of a playlist or a channel. */
export interface Playlist {
  title: string;
  uploader?: string | null;
  /** There can be more than what was read. */
  more: boolean;
  entries: PlaylistEntry[];
}

export interface PlaylistEntry {
  url: string;
  title: string;
  thumbnail?: string | null;
  duration?: number | null;
  /** A private or a deleted video still has its place in the list. */
  available: boolean;
}

export interface ToolStatus {
  ytDlp: ToolInfo;
  ffmpeg: ToolInfo;
  deno: ToolInfo;
}

export interface ToolInfo {
  available: boolean;
  version?: string;
  path?: string;
  source?: string;
  error?: string;
}

export interface UpdateInfo {
  /** This copy can be replaced by the installer. A portable one, one from the MSI or one on a Mac cannot. */
  installed: boolean;
  newer?: { version: string; notes: string; bytes: number } | null;
}

export interface DownloadRequest {
  id: string;
  url: string;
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
  cookiesFromBrowser: CookieBrowser;
}

export interface DownloadProgress {
  id: string;
  status: "starting" | "downloading" | "processing" | "retrying" | "completed" | "cancelled" | "failed";
  percent?: number;
  speed?: string;
  eta?: string;
  message?: string;
  filePath?: string;
  errorCode?: string;
  errorDetail?: string;
  /** Which try this is, such as 2/4. Missing for the first one. */
  attempt?: string;
  /** The folder had the file before, so nothing was downloaded. */
  alreadyThere?: boolean;
}

/** A download also waits in the queue, and one that was going on when the app ended was interrupted. */
export type JobStatus = DownloadProgress["status"] | "queued" | "interrupted";

export interface HistoryItem {
  id: string;
  title: string;
  thumbnail?: string;
  outputDir: string;
  status: JobStatus;
  createdAt: string;
  filePath?: string;
  /** The folder had the file before, so nothing was downloaded. */
  alreadyThere?: boolean;
  errorCode?: string;
  error?: string;
  /** What was asked for, so it can be tried again. Missing in items from before the queue. */
  request?: DownloadRequest;
}
