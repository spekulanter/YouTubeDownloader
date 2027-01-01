import type { CookieBrowser } from "./types";

/** The page is shown by WebKit on a Mac and by Edge on Windows, and both tell the system. */
export const isMac = navigator.userAgent.includes("Macintosh");

/** The same as BROWSERS in lib.rs. */
export const cookieBrowsers: [CookieBrowser, string][] = [
  ...(isMac ? [["safari", "Safari"] as [CookieBrowser, string]] : []),
  ["edge", "Microsoft Edge"],
  ["chrome", "Google Chrome"],
  ["firefox", "Firefox"],
];
