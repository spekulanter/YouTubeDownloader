const KEY = "streamforge.ytdlp-update.v1";
const HOUR = 3_600_000;

/** Whether the time written down has come. A damaged one, or one too far ahead after the clock was changed, counts as come. */
export function isDue(saved: string | null, now: number): boolean {
  const next = Number(saved);
  return !saved || !Number.isFinite(next) || next <= now || next > now + 24 * HOUR;
}

export function isUpdateDue(): boolean {
  try {
    return isDue(localStorage.getItem(KEY), Date.now());
  } catch {
    return false;
  }
}

/** The next one comes in a day, or in an hour when this one failed, such as without the internet. */
export function planUpdate(succeeded: boolean) {
  try {
    localStorage.setItem(KEY, String(Date.now() + (succeeded ? 24 : 1) * HOUR));
  } catch {
    // Then it is asked again at the next start.
  }
}
