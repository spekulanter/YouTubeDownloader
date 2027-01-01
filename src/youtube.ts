/** The same hosts as validate_youtube_url in lib.rs, which has the last word. */
function isYouTubeHost(host: string) {
  return host === "youtu.be" || ["youtube.com", "youtube-nocookie.com"].some((name) => host === name || host.endsWith(`.${name}`));
}

function youTubeUrl(text: string): URL | null {
  try {
    const url = new URL(text.trim());
    return url.protocol === "https:" && isYouTubeHost(url.hostname) ? url : null;
  } catch {
    return null;
  }
}

/** A link whose preview can be loaded by itself: YouTube, and more than its home page. */
export function isVideoLink(text: string): boolean {
  return (youTubeUrl(text)?.pathname.length ?? 0) > 1;
}

/**
 * "only" for a link to a playlist or a channel, "also" for a video that is opened in a
 * playlist. Mixes, whose lists start with RD, are made for everyone anew and cannot be read.
 */
export function playlistIn(text: string): "only" | "also" | null {
  const url = youTubeUrl(text);
  if (!url) return null;
  const list = url.searchParams.get("list");
  const [first] = url.pathname.split("/").filter(Boolean);
  if (first?.startsWith("@") || ["channel", "c", "user"].includes(first)) return "only";
  if (!list) return null;
  if (first === "playlist") return "only";
  return first && !list.startsWith("RD") ? "also" : null;
}
