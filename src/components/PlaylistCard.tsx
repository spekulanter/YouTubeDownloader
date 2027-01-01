import { useEffect, useRef } from "react";
import { FileVideo2 } from "lucide-react";
import { formatDuration } from "../labels";
import type { Playlist } from "../types";

interface PlaylistCardProps {
  playlist: Playlist;
  selected: Set<string>;
  onSelect: (urls: Set<string>) => void;
  /** The link also names one video of the list. */
  onOnlyVideo?: () => void;
}

/** The videos of a playlist with a choice which of them to download. */
export function PlaylistCard({ playlist, selected, onSelect, onOnlyVideo }: PlaylistCardProps) {
  const { title, uploader, entries, more } = playlist;
  const available = entries.filter((entry) => entry.available);
  const all = useRef<HTMLInputElement>(null);
  const some = selected.size > 0 && selected.size < available.length;

  useEffect(() => {
    if (all.current) all.current.indeterminate = some;
  }, [some]);

  function toggle(url: string) {
    const next = new Set(selected);
    if (!next.delete(url)) next.add(url);
    onSelect(next);
  }

  return (
    <section className="playlist-card">
      <div className="playlist-head">
        <div>
          <p className="eyebrow">Zoznam videí</p>
          <h2>{title}</h2>
          <p>{[uploader, more ? `prvých ${entries.length} videí, viac sa naraz nenačíta` : `videí: ${entries.length}`].filter(Boolean).join(" · ")}</p>
        </div>
        {onOnlyVideo && <button className="text-button" onClick={onOnlyVideo}>Len jedno video z odkazu</button>}
      </div>
      <label className="playlist-all">
        <input type="checkbox" ref={all} checked={available.length > 0 && selected.size === available.length}
          onChange={(e) => onSelect(new Set(e.target.checked ? available.map((entry) => entry.url) : []))} />
        <b>Vybrať všetky</b> <span role="status">vybrané {selected.size} z {available.length}</span>
      </label>
      <div className="playlist-list">
        {entries.map((entry) => (
          <label className={`playlist-entry ${entry.available ? "" : "missing"}`} key={entry.url}>
            <input type="checkbox" disabled={!entry.available} checked={selected.has(entry.url)} onChange={() => toggle(entry.url)} />
            {entry.thumbnail ? <img src={entry.thumbnail} alt="" loading="lazy" /> : <span className="history-placeholder"><FileVideo2 size={16} /></span>}
            <span title={entry.title}>{entry.available ? entry.title : "Súkromné alebo zmazané video"}</span>
            <small>{entry.duration ? formatDuration(entry.duration) : ""}</small>
          </label>
        ))}
      </div>
    </section>
  );
}
