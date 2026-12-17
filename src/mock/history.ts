import type { HistoryData, MapName, SessionGroup, SessionRow } from "../types";

const MIN = 60_000;
const HOUR = 60 * MIN;

/** Made-up sessions for the browser mock; the real summary is battle_core::history. */
function row(daysAgo: number, minutes: number, expGained: number, map: MapName | null): SessionRow {
  const activeMs = minutes * MIN;
  return {
    startedAt: Date.now() - daysAgo * 24 * HOUR,
    activeMs,
    expGained,
    level: 35,
    pctGained: expGained / 1_743,
    approximate: false,
    map,
    expPerHour: (expGained / activeMs) * HOUR,
    short: minutes < 5,
  };
}

function group(map: MapName | null, sessions: SessionRow[]): SessionGroup {
  const projected = sessions.length > 0 && sessions.every((s) => s.short);
  const rated = sessions.filter((s) => projected || !s.short);
  const ratedMs = rated.reduce((sum, s) => sum + s.activeMs, 0);
  const perHour = (total: number) => (ratedMs === 0 ? null : (total / ratedMs) * HOUR);
  return {
    map,
    monsters: map === transfer ? [{ name: "Stirge", level: 20, seen: 40 }] : [],
    sessions,
    ratedCount: rated.length,
    ratedMs,
    projected,
    expPerHour: perHour(rated.reduce((sum, s) => sum + s.expGained, 0)),
    pctPerHour: perHour(rated.reduce((sum, s) => sum + (s.pctGained ?? 0), 0)),
  };
}

const transfer: MapName = { area: "Kerning City Subway", name: "Transfer Area" };
const other: MapName = { area: "Sample area", name: "Sample map" };
let rows = [
  row(0.1, 16, 19_997, transfer),
  row(0.2, 2, 1_344, transfer),
  row(1, 12, 16_959, transfer),
  row(1.5, 3, 4_230, other),
  row(40, 11, 12_361, null),
  row(41, 5, 4_242, null),
];

export function mockHistory(): HistoryData {
  const maps = [transfer, other, null].map((map) => group(map, rows.filter((r) => r.map === map)));
  return { all: group(null, rows), maps: maps.filter((g) => g.sessions.length > 0) };
}

export function mockDeleteSession(startedAt: number): HistoryData {
  rows = rows.filter((r) => r.startedAt !== startedAt);
  return mockHistory();
}
