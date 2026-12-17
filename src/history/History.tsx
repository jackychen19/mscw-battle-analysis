import { useCallback, useEffect, useState } from "react";
import { deleteSession, getHistory } from "../api";
import { formatDate, formatInt, formatRoughDuration } from "../format";
import type { HistoryData, SessionGroup, SessionRow } from "../types";

const ALL = "all";

/** Stable across reloads, unlike a position in the sorted list. */
const keyOf = (g: SessionGroup) => (g.map ? JSON.stringify([g.map.area, g.map.name]) : "unrecorded");
const titleOf = (g: SessionGroup) => g.map?.name ?? "Map not recorded";
/** `~` marks a projection from under 5 minutes. */
const rate = (perHour: number | null, rough: boolean) => (perHour === null ? "—" : `${rough ? "~" : ""}${formatInt(perHour)}`);

export function History() {
  const [data, setData] = useState<HistoryData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [showShort, setShowShort] = useState(false);

  const refresh = useCallback(() => {
    getHistory().then(
      (d) => {
        setData(d);
        setError(null);
      },
      (e) => setError(String(e)),
    );
  }, []);

  // A session may have finished while the window was in the background.
  useEffect(() => {
    refresh();
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [refresh]);

  const onDelete = (startedAt: number) => {
    deleteSession(startedAt).then(
      (d) => {
        setData(d);
        setError(null);
      },
      (e) => setError(`Couldn't delete the session: ${String(e)}`),
    );
  };

  if (data === null) return <div className="history">{error ? <div className="error">{error}</div> : "Loading…"}</div>;

  // Open on the best map, or on everything while no maps are recorded.
  const initial = data.maps.find((g) => g.map !== null);
  const key = selected ?? (initial ? keyOf(initial) : ALL);
  const group = data.maps.find((g) => keyOf(g) === key);

  return (
    <div className="history">
      <h1>SESSION HISTORY</h1>
      {error && <div className="error">{error}</div>}
      {data.all.sessions.length === 0 ? (
        <p className="history-muted">No sessions yet. Record one for at least 10 seconds and it shows up here.</p>
      ) : (
        <div className="history-cols">
          <nav className="history-box" aria-label="Maps">
            {data.maps.map((g) => (
              <GroupButton key={keyOf(g)} title={titleOf(g)} group={g} active={g === group} onClick={() => setSelected(keyOf(g))} />
            ))}
            <GroupButton title="All sessions" group={data.all} active={!group} onClick={() => setSelected(ALL)} />
          </nav>
          <Details
            title={group ? titleOf(group) : "All sessions"}
            group={group ?? data.all}
            showMaps={!group && data.maps.some((g) => g.map !== null)}
            showShort={showShort}
            onShowShort={setShowShort}
            onDelete={onDelete}
          />
        </div>
      )}
    </div>
  );
}

function GroupButton({ title, group, active, onClick }: { title: string; group: SessionGroup; active: boolean; onClick: () => void }) {
  const n = group.ratedCount;
  return (
    <button className="history-group" aria-pressed={active} onClick={onClick}>
      <span>{title}</span>
      <span className="history-value">{rate(group.expPerHour, group.projected)}</span>
      <small>{`${n} ${n === 1 ? "session" : "sessions"} · ${formatRoughDuration(group.ratedMs)}`}</small>
      <small>EXP/hr</small>
    </button>
  );
}

interface DetailsProps {
  title: string;
  group: SessionGroup;
  showMaps: boolean;
  showShort: boolean;
  onShowShort: (show: boolean) => void;
  onDelete: (startedAt: number) => void;
}

function Details({ title, group, showMaps, showShort, onShowShort, onDelete }: DetailsProps) {
  const { projected } = group;
  const short = projected ? 0 : group.sessions.length - group.ratedCount;
  const rows = showShort || projected ? group.sessions : group.sessions.filter((s) => !s.short);
  return (
    <section className="history-box history-details">
      <h2>{title}</h2>
      {group.map && <div className="history-muted">{group.map.area}</div>}
      <dl className="history-totals">
        <Total label="EXP per hour" value={rate(group.expPerHour, projected)} />
        <Total label="% per hour" value={group.pctPerHour === null ? "—" : `${projected ? "~" : ""}${group.pctPerHour.toFixed(2)}%`} />
        <Total label="Time recorded" value={formatRoughDuration(group.ratedMs)} />
      </dl>
      {group.monsters.length > 0 && (
        <p className="history-monsters">
          Monsters <span>{group.monsters.map((m) => `${m.name} Lv. ${m.level}`).join(", ")}</span>
        </p>
      )}
      {projected && <p className="history-muted">Projected from under 5 minutes. Record longer for a steadier rate.</p>}
      {rows.length > 0 && (
        <table>
          <thead>
            <tr>
              <th>Session</th>
              {showMaps && <th>Map</th>}
              <th>Level</th>
              <th>Duration</th>
              <th>EXP</th>
              <th>EXP/hr</th>
              <th aria-label="Delete" />
            </tr>
          </thead>
          <tbody>
            {rows.map((s) => (
              <Session key={s.startedAt} session={s} showMap={showMaps} onDelete={() => onDelete(s.startedAt)} />
            ))}
          </tbody>
        </table>
      )}
      {short > 0 && (
        <label>
          <input type="checkbox" checked={showShort} onChange={(e) => onShowShort(e.target.checked)} />
          Show {short} under 5 minutes (not counted above)
        </label>
      )}
    </section>
  );
}

function Total({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt>{label}</dt>
      <dd>{value}</dd>
    </div>
  );
}

function Session({ session: s, showMap, onDelete }: { session: SessionRow; showMap: boolean; onDelete: () => void }) {
  const [confirming, setConfirming] = useState(false);
  if (confirming) {
    return (
      <tr>
        <td colSpan={showMap ? 7 : 6}>
          <div className="history-confirm">
            <span>Delete the {formatDate(s.startedAt)} session? It&apos;s removed from every map and can&apos;t be undone.</span>
            <button onClick={() => setConfirming(false)} autoFocus>
              Keep
            </button>
            <button className="history-danger" onClick={onDelete}>
              Delete
            </button>
          </div>
        </td>
      </tr>
    );
  }
  return (
    <tr className={s.short ? "history-short" : undefined}>
      <td>{formatDate(s.startedAt)}</td>
      {showMap && <td>{s.map?.name ?? "—"}</td>}
      <td>{s.level}</td>
      <td>{formatRoughDuration(s.activeMs)}</td>
      <td title={s.approximate ? "Approximate: a level's max EXP was unknown" : undefined}>
        {s.approximate && "≈"}
        {formatInt(s.expGained)}
      </td>
      <td>{rate(s.expPerHour, s.short)}</td>
      <td>
        <button className="history-delete" aria-label={`Delete the ${formatDate(s.startedAt)} session`} title="Delete" onClick={() => setConfirming(true)}>
          ×
        </button>
      </td>
    </tr>
  );
}
