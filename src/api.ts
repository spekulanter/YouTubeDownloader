import { invoke } from "@tauri-apps/api/core";
import type { DownloadRequest, Playlist, ToolStatus, UpdateInfo, VideoMetadata } from "./types";

export const backend = {
  getToolStatus: () => invoke<ToolStatus>("get_tool_status"),
  getMetadata: (url: string, cookiesFromBrowser: string) =>
    invoke<VideoMetadata>("get_metadata", { url, cookiesFromBrowser }),
  getPlaylist: (url: string, cookiesFromBrowser: string) =>
    invoke<Playlist>("get_playlist", { url, cookiesFromBrowser }),
  startDownload: (request: DownloadRequest) => invoke<void>("start_download", { request }),
  cancelDownload: (id: string) => invoke<void>("cancel_download", { id }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  /** False when the file is gone and only its folder was opened. */
  revealFile: (path: string, folder: string) => invoke<boolean>("reveal_file", { path, folder }),
  updateYtDlp: () => invoke<string>("update_yt_dlp"),
  /** Only a YouTube link, never anything else from the clipboard. */
  copiedLink: () => invoke<string | null>("copied_link"),
  /** Shown only while another window is in front. */
  notify: (title: string, text: string) => invoke<void>("notify", { title, text }),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  /** Ends the app when all goes well. */
  installUpdate: () => invoke<void>("install_update"),
  openReleasePage: () => invoke<void>("open_release_page"),
};
