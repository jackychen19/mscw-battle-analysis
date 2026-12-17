import { useCallback, useEffect, useState } from "react";
import { deleteSession, editMonster, getHistory, undoMonsterEdits } from "../api";
import { formatDate, formatInt, formatRoughDuration } from "../format";
import type { HistoryData, MapName, Monster, MonsterTag, PartyRates, SessionGroup, SessionRow } from "../types";

const ALL = "all";

/** Stable across reloads, unlike a position in the sorted list. */
const keyOf = (g: SessionGroup) => (g.map ? JSON.stringify([g.map.area, g.map.name]) : "unrecorded");
const titleOf = (g: SessionGroup) => g.map?.name ?? "Map not recorded";
/** `~` marks a projection from under 5 minutes. */
const rate = (perHour: number | null, rough: boolean) => (perHour === null ? "—" : `${rough ? "~" : ""}${formatInt(perHour)}`);
const pct = (perHour: number | null, rough: boolean) => (perHour === null ? "—" : `${rough ? "~" : ""}${perHour.toFixed(2)}%`);
const partyName = (n: number | null) => (n === null ? "Not recorded" : n === 1 ? "Solo" : `${n} people`);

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

  const update = (request: Promise<HistoryData>, failed: string) =>
    request.then(
      (d) => {
        setData(d);
        setError(null);
      },
      (e) => setError(`${failed}: ${String(e)}`),
    );
  const onDelete = (startedAt: number) => update(deleteSession(startedAt), "Couldn't delete the session");
  const onEditMonster = (map: MapName, from: MonsterTag, to: MonsterTag | null) => update(editMonster(map, from, to), "Couldn't change the monster");
  const onUndoMonsters = (map: MapName) => update(undoMonsterEdits(map), "Couldn't undo the changes");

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
            onEditMonster={onEditMonster}
            onUndoMonsters={onUndoMonsters}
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
  onEditMonster: (map: MapName, from: MonsterTag, to: MonsterTag | null) => void;
  onUndoMonsters: (map: MapName) => void;
}

function Details({ title, group, showMaps, showShort, onShowShort, onDelete, onEditMonster, onUndoMonsters }: DetailsProps) {
  const { projected } = group;
  const short = projected ? 0 : group.sessions.length - group.ratedCount;
  const rows = showShort || projected ? group.sessions : group.sessions.filter((s) => !s.short);
  const showParty = group.parties.some((p) => p.party !== null);
  const columns = 6 + (showMaps ? 1 : 0) + (showParty ? 1 : 0);
  return (
    <section className="history-box history-details">
      <h2>{title}</h2>
      {group.map && <div className="history-muted">{group.map.area}</div>}
      <dl className="history-totals">
        <Total label="EXP per hour" value={rate(group.expPerHour, projected)} />
        <Total label="% per hour" value={pct(group.pctPerHour, projected)} />
        <Total label="Time recorded" value={formatRoughDuration(group.ratedMs)} />
      </dl>
      {group.map && (group.monsters.length > 0 || group.monstersEdited) && (
        <Monsters key={keyOfMap(group.map)} map={group.map} monsters={group.monsters} edited={group.monstersEdited} onEdit={onEditMonster} onUndo={onUndoMonsters} />
      )}
      {showParty && <Parties parties={group.parties} />}
      {projected && <p className="history-muted">Projected from under 5 minutes. Record longer for a steadier rate.</p>}
      {rows.length > 0 && (
        <table>
          <thead>
            <tr>
              <th>Session</th>
              {showMaps && <th>Map</th>}
              {showParty && <th>Party</th>}
              <th>Level</th>
              <th>Duration</th>
              <th>EXP</th>
              <th>EXP/hr</th>
              <th aria-label="Delete" />
            </tr>
          </thead>
          <tbody>
            {rows.map((s) => (
              <Session key={s.startedAt} session={s} showMap={showMaps} showParty={showParty} columns={columns} onDelete={() => onDelete(s.startedAt)} />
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

const keyOfMap = (m: MapName) => JSON.stringify([m.area, m.name]);

interface MonstersProps {
  map: MapName;
  monsters: Monster[];
  edited: boolean;
  onEdit: (map: MapName, from: MonsterTag, to: MonsterTag | null) => void;
  onUndo: (map: MapName) => void;
}

/** What was hunted on a map; click one to fix a misread name or level, or to remove it. */
function Monsters({ map, monsters, edited, onEdit, onUndo }: MonstersProps) {
  const [editing, setEditing] = useState<Monster | null>(null);
  return (
    <div className="history-monsters">
      <span className="history-monsters-label">Monsters</span>
      {monsters.map((m) => (
        <button
          key={`${m.name} ${m.level}`}
          className="history-monster"
          aria-pressed={editing === m}
          title="Edit or remove"
          onClick={() => setEditing(editing === m ? null : m)}
        >
          {m.name} Lv. {m.level}
        </button>
      ))}
      {monsters.length === 0 && <span className="history-muted">None left</span>}
      {edited && (
        <button className="history-link" onClick={() => onUndo(map)}>
          Undo changes
        </button>
      )}
      {editing && (
        <MonsterForm
          key={`${editing.name} ${editing.level}`}
          monster={editing}
          onSave={(to) => {
            setEditing(null);
            if (to.name !== editing.name || to.level !== editing.level) onEdit(map, editing, to);
          }}
          onRemove={() => {
            setEditing(null);
            onEdit(map, editing, null);
          }}
          onCancel={() => setEditing(null)}
        />
      )}
    </div>
  );
}

interface MonsterFormProps {
  monster: Monster;
  onSave: (to: MonsterTag) => void;
  onRemove: () => void;
  onCancel: () => void;
}

function MonsterForm({ monster, onSave, onRemove, onCancel }: MonsterFormProps) {
  const [name, setName] = useState(monster.name);
  const [level, setLevel] = useState(String(monster.level));
  const lv = Number(level);
  const valid = name.trim() !== "" && Number.isInteger(lv) && lv >= 1 && lv <= 200;
  return (
    <form
      className="history-monster-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (valid) onSave({ name: name.trim().replace(/\s+/g, " "), level: lv });
      }}
      onKeyDown={(e) => e.key === "Escape" && onCancel()}
    >
      <label>
        Name
        <input value={name} onChange={(e) => setName(e.target.value)} autoFocus maxLength={30} />
      </label>
      <label>
        Lv.
        <input className="history-level-input" value={level} onChange={(e) => setLevel(e.target.value)} inputMode="numeric" maxLength={3} />
      </label>
      <button type="submit" disabled={!valid}>
        Save
      </button>
      <button type="button" className="history-danger" onClick={onRemove}>
        Remove
      </button>
      <button type="button" onClick={onCancel}>
        Cancel
      </button>
    </form>
  );
}

/** The rates in each party size: how much a party changes them. */
function Parties({ parties }: { parties: PartyRates[] }) {
  return (
    <table className="history-parties">
      <thead>
        <tr>
          <th>By party size</th>
          <th>EXP/hr</th>
          <th>% per hour</th>
          <th>Time recorded</th>
        </tr>
      </thead>
      <tbody>
        {parties.map((p) => (
          <tr key={p.party ?? "unknown"} className={p.party === null ? "history-short" : undefined}>
            <td>{partyName(p.party)}</td>
            <td className="history-rate">{rate(p.expPerHour, p.projected)}</td>
            <td>{pct(p.pctPerHour, p.projected)}</td>
            <td>{formatRoughDuration(p.ratedMs)}</td>
          </tr>
        ))}
      </tbody>
    </table>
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

interface SessionProps {
  session: SessionRow;
  showMap: boolean;
  showParty: boolean;
  columns: number;
  onDelete: () => void;
}

function Session({ session: s, showMap, showParty, columns, onDelete }: SessionProps) {
  const [confirming, setConfirming] = useState(false);
  if (confirming) {
    return (
      <tr>
        <td colSpan={columns}>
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
      {showParty && <td>{s.party === null ? "—" : s.party === 1 ? "Solo" : s.party}</td>}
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
