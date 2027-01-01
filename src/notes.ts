export interface NoteLine {
  kind: "head" | "item" | "text";
  text: string;
}

const plain = (text: string) => text.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/(\*\*|__|`)/g, "").trim();

/** The notes of a release, written in Markdown, as plain lines. What follows a line of dashes is only for GitHub. */
export function noteLines(notes: string): NoteLine[] {
  const lines: NoteLine[] = [];
  for (const raw of notes.split(/\r?\n/)) {
    const line = raw.trim();
    if (/^-{3,}$/.test(line)) break;
    if (!line) continue;
    const head = /^#+\s+(.*)$/.exec(line);
    const item = /^[-*]\s+(.*)$/.exec(line);
    const last = lines[lines.length - 1];
    if (head) lines.push({ kind: "head", text: plain(head[1]) });
    else if (item) lines.push({ kind: "item", text: plain(item[1]) });
    else if (last?.kind === "item" && /^\s/.test(raw)) last.text += ` ${plain(line)}`;
    else lines.push({ kind: "text", text: plain(line) });
  }
  return lines;
}
