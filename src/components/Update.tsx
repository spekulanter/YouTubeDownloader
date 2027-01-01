import { useState } from "react";
import { ExternalLink, LoaderCircle, RefreshCw, Sparkles, X } from "lucide-react";
import { version } from "../../package.json";
import { noteLines } from "../notes";
import { isMac } from "../platform";
import type { Update } from "../useUpdate";
import { CheckRow } from "./CheckRow";

const megabytes = (bytes: number) => `${Math.round(bytes / 1_000_000)} MB`;

/** Tells about a newer version and installs it. Nothing when there is none. */
export function UpdateCard({ update, downloading }: { update: Update; downloading: boolean }) {
  const { info, done, trouble } = update;
  const [notes, setNotes] = useState(false);
  const [later, setLater] = useState("");
  const newer = info?.newer;
  if (!newer || newer.version === later) return null;
  const going = done !== null;
  const ready = going && done >= newer.bytes;
  const lines = noteLines(newer.notes);

  return (
    <section className="update-card" aria-label="Nová verzia appky">
      <div className="update-head">
        <Sparkles size={18} />
        <strong>Vyšla verzia {newer.version}</strong>
        {!going && <button className="icon-button small" onClick={() => setLater(newer.version)} title="Neskôr" aria-label="Neskôr"><X size={16} /></button>}
      </div>
      {going ? (
        <>
          <div className="progress-track" role="progressbar" aria-label="Sťahovanie novej verzie" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round((done / newer.bytes) * 100)}>
            <div style={{ width: `${Math.min(100, (done / newer.bytes) * 100)}%` }} />
          </div>
          <p role="status">{ready ? "Inštalujem, appka sa o chvíľu otvorí znova." : `Sťahujem novú verziu, ${megabytes(done)} z ${megabytes(newer.bytes)}`}</p>
        </>
      ) : (
        <p>
          {!info.installed
            ? isMac
              ? "Stiahni si zo stránky vydania súbor .dmg, zavri appku a presuň novú do priečinka Aplikácie. História aj nastavenia ostanú."
              : "Táto kópia nie je z inštalátora, preto si novú verziu stiahni zo stránky vydania."
            : downloading
              ? "Aktualizovať sa dá, keď sa dokončí sťahovanie videí."
              : "Appka ju stiahne, nainštaluje a otvorí sa znova. História aj nastavenia ostanú."}
        </p>
      )}
      {trouble && <p className="failure-detail" role="alert">{trouble}</p>}
      {notes && !going && (
        <div className="update-notes">
          {lines.map((line, i) => line.kind === "head" ? <h3 key={i}>{line.text}</h3> : <p key={i} className={line.kind}>{line.text}</p>)}
        </div>
      )}
      {!going && (
        <div className="update-actions">
          {info.installed
            ? <button className="primary" disabled={downloading} onClick={() => void update.install()}>Aktualizovať ({megabytes(newer.bytes)})</button>
            : <button className="primary" onClick={update.openPage}><ExternalLink size={15} /> Otvoriť stránku vydania</button>}
          {lines.length > 0 && <button className="text-button" onClick={() => setNotes((shown) => !shown)} aria-expanded={notes}>{notes ? "Skryť novinky" : "Čo je nové"}</button>}
        </div>
      )}
    </section>
  );
}

/** The part of the settings about the version of the app. */
export function UpdateSettings({ update, atStart, onAtStart }: { update: Update; atStart: boolean; onAtStart: (on: boolean) => void }) {
  const { info, checking, trouble, done } = update;
  const [asked, setAsked] = useState(false);
  const answer = info?.newer ? `Vyšla verzia ${info.newer.version}, pozri hore.` : "Máš najnovšiu verziu.";
  return (
    <CheckRow label="Hľadať novú verziu appky pri spustení" hint={`Máš verziu ${version}. Appka sa len spýta GitHubu na poslednú verziu, nič o tebe neposiela.`}
      checked={atStart} onChange={onAtStart}>
      {asked && !checking && <span role="status" className={trouble ? "failure-detail" : ""}>{trouble || answer}</span>}
      <button className="text-button" disabled={checking || done !== null} onClick={() => void update.check().then(() => setAsked(true))}>
        {checking ? <LoaderCircle className="spin" size={15} /> : <RefreshCw size={15} />} Skontrolovať teraz
      </button>
    </CheckRow>
  );
}
