/** The same hosts as validate_youtube_url in lib.rs, which has the last word. */
function isYouTubeHost(host: string) {
  return host === "youtu.be" || ["youtube.com", "youtube-nocookie.com"].some((name) => host === name || host.endsWith(`.${name}`));
}

/** A link whose preview can be loaded by itself: YouTube, and more than its home page. */
export function isVideoLink(text: string): boolean {
  let url: URL;
  try {
    url = new URL(text.trim());
  } catch {
    return false;
  }
  return url.protocol === "https:" && isYouTubeHost(url.hostname) && url.pathname.length > 1;
}
