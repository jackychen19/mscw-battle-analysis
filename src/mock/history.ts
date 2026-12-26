import type { HistoryData, MapName, Monster, MonsterTag, Rates, SessionGroup, SessionRow } from "../types";

const MIN = 60_000;
const HOUR = 60 * MIN;

/** Made-up sessions for the browser mock; the real summary is battle_core::history. */
function row(daysAgo: number, minutes: number, expGained: number, map: MapName | null, party: number | null): SessionRow {
  const activeMs = minutes * MIN;
  return {
    startedAt: Date.now() - daysAgo * 24 * HOUR,
    activeMs,
    expGained,
    level: 35,
    pctGained: expGained / 1_743,
    approximate: false,
    map,
    party,
    note: null,
    expPerHour: (expGained / activeMs) * HOUR,
    short: minutes < 5,
  };
}

function rates(sessions: SessionRow[]): Rates {
  const projected = sessions.length > 0 && sessions.every((s) => s.short);
  const rated = sessions.filter((s) => projected || !s.short);
  const ratedMs = rated.reduce((sum, s) => sum + s.activeMs, 0);
  const perHour = (total: number) => (ratedMs === 0 ? null : (total / ratedMs) * HOUR);
  return {
    ratedCount: rated.length,
    ratedMs,
    projected,
    expPerHour: perHour(rated.reduce((sum, s) => sum + s.expGained, 0)),
    pctPerHour: perHour(rated.reduce((sum, s) => sum + (s.pctGained ?? 0), 0)),
  };
}

let edits: { map: MapName; from: MonsterTag; to: MonsterTag | null }[] = [];

function monstersOf(map: MapName | null): Monster[] {
  if (map !== transfer) return [];
  let list: Monster[] = [
    { name: "Stirge", level: 20, seen: 40 },
    { name: "Stirqe", level: 20, seen: 6 },
  ];
  for (const e of edits.filter((e) => e.map === map)) {
    const isFrom = (m: Monster) => m.name === e.from.name && m.level === e.from.level;
    list = e.to ? list.map((m) => (isFrom(m) ? { ...m, ...e.to } : m)) : list.filter((m) => !isFrom(m));
  }
  return list;
}

function group(map: MapName | null, sessions: SessionRow[]): SessionGroup {
  const sizes = [...new Set(sessions.map((s) => s.party))].sort((a, b) => (a ?? 99) - (b ?? 99));
  return {
    map,
    monsters: monstersOf(map),
    monstersEdited: edits.some((e) => e.map === map),
    sessions,
    ...rates(sessions),
    parties: sizes.map((party) => ({ party, ...rates(sessions.filter((s) => s.party === party)) })),
  };
}

let transfer: MapName = { area: "Kerning City Subway", name: "Transfer Area" };
const other: MapName = { area: "Sample area", name: "Sample map" };
let rows = [
  row(0.05, 14, 11_204, transfer, 2),
  row(0.1, 16, 19_997, transfer, 1),
  row(0.2, 2, 1_344, transfer, 1),
  row(1, 12, 16_959, transfer, null),
  row(1.5, 3, 4_230, other, 1),
  row(40, 11, 12_361, null, null),
  row(41, 5, 4_242, null, null),
];

export function mockHistory(): HistoryData {
  const maps = [transfer, other, null].map((map) => group(map, rows.filter((r) => r.map === map)));
  return { all: group(null, rows), maps: maps.filter((g) => g.sessions.length > 0) };
}

export function mockEditMonster(map: MapName, from: MonsterTag, to: MonsterTag | null): HistoryData {
  edits.push({ map: map.name === transfer.name ? transfer : map, from, to });
  return mockHistory();
}

export function mockUndoMonsterEdits(map: MapName): HistoryData {
  edits = edits.filter((e) => e.map.name !== map.name);
  return mockHistory();
}

export function mockDeleteSession(startedAt: number): HistoryData {
  rows = rows.filter((r) => r.startedAt !== startedAt);
  return mockHistory();
}

export function mockEditSession(startedAt: number, map: MapName | null, party: number | null, note: string | null): HistoryData {
  const known = map && [transfer, other].find((m) => m.name === map.name && m.area === map.area);
  rows = rows.map((r) => (r.startedAt === startedAt ? { ...r, map: known ?? map ?? r.map, party: party ?? r.party, note: note === null ? r.note : note.trim() || null } : r));
  return mockHistory();
}

export function mockRenameMap(from: MapName, to: MapName): HistoryData {
  if (from.name !== transfer.name) return mockHistory();
  const old = transfer;
  transfer = to;
  rows = rows.map((r) => (r.map === old ? { ...r, map: to } : r));
  edits = edits.map((e) => (e.map === old ? { ...e, map: to } : e));
  return mockHistory();
}
