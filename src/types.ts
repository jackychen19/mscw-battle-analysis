// Mirrors battle_core::stats::Snapshot and the app's View (serde camelCase).

export type SessionState = "idle" | "recording" | "paused" | "stopped";

export interface Snapshot {
  state: SessionState;
  startLevel: number | null;
  level: number | null;
  exp: number | null;
  pctHundredths: number | null;
  durationMs: number;
  pausedMs: number;
  expGained: number;
  expPerMin: number;
  expPerMinRecent: number;
  /** Percent of the current level per minute; null until its max EXP is known. */
  pctPerMin: number | null;
  mesoGained: number;
  mesoPerMin: number;
  mesoPerMinRecent: number;
  nextLevelMs: number | null;
  expApproximate: boolean;
  mesoPossibleUndercount: boolean;
  /** Meso total last read off the item inventory; null until it's been open while recording. */
  mesoTotal: number | null;
}

export type Permission = "granted" | "denied";

export interface CaptureStatus {
  permission: Permission;
  /** Title of the game window, when it's open. */
  game: string | null;
  /** Calibrated for this window at its current scale. */
  calibrated: boolean;
  /** Automatic calibration in progress. */
  learning: Learning | null;
}

export interface Learning {
  /** The EXP text and level were found on screen. */
  found: boolean;
  /** Distinct EXP readings seen so far, and how many a solution needs. */
  samples: number;
  needed: number;
}

export interface View {
  snapshot: Snapshot;
  lastSession: Snapshot | null;
  /** True while the numbers come from a synthetic feed rather than the game. */
  mock: boolean;
  capture: CaptureStatus;
  /** Game found and calibrated (always true with the mock feed). */
  canStart: boolean;
  /** Paused automatically because the game window went away. */
  autoPaused: boolean;
}

// Mirrors battle_core::capture / calibration and the app's calibration commands.

/** Points, relative to the top-left of the game window. */
export interface RectPt {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface WindowInfo {
  id: number;
  title: string;
  owner: string;
  bounds: RectPt;
  scale: number;
  onScreen: boolean;
}

export interface Regions {
  expText: RectPt;
  level: RectPt;
}

/** Characters not taught yet. */
export interface Missing {
  exp: string;
  level: string;
}

export interface SetupStatus {
  permission: Permission;
  windows: WindowInfo[];
  game: WindowInfo | null;
  regions: Regions | null;
  missing: Missing | null;
}

export interface Sample {
  level: number;
  exp: number;
  pctHundredths: number;
}

/** An RGBA image decoded from the backend's `[w][h][rgba…]` encoding. */
export interface Image {
  width: number;
  height: number;
  rgba: Uint8ClampedArray;
}

// Mirrors battle_core::history.

export interface MapName {
  area: string;
  name: string;
}

/** Seen with its tag up, which the game only shows on monsters being fought. */
export interface Monster {
  name: string;
  level: number;
  seen: number;
}

export interface SessionRow {
  /** Unix milliseconds. */
  startedAt: number;
  activeMs: number;
  expGained: number;
  level: number;
  pctGained: number | null;
  approximate: boolean;
  /** Null when the map wasn't recorded. */
  map: MapName | null;
  /** Party size most of the session was spent in, 1 for solo; null when not recorded. */
  party: number | null;
  /** Written by hand. */
  note: string | null;
  expPerHour: number | null;
  /** Under 5 minutes: the rate is a projection from little time. */
  short: boolean;
}

export interface Rates {
  ratedCount: number;
  ratedMs: number;
  /** Only short sessions: the rates are projected from those. */
  projected: boolean;
  expPerHour: number | null;
  pctPerHour: number | null;
}

export interface PartyRates extends Rates {
  /** 1 for solo; null for time when it wasn't recorded. */
  party: number | null;
}

export interface SessionGroup extends Rates {
  map: MapName | null;
  /** What was hunted on this map, most seen first. */
  monsters: Monster[];
  /** The monsters were corrected by hand. */
  monstersEdited: boolean;
  sessions: SessionRow[];
  /** Rates per party size, smallest first, unrecorded last. */
  parties: PartyRates[];
}

/** A monster as the history lists it. */
export interface MonsterTag {
  name: string;
  level: number;
}

export interface HistoryData {
  all: SessionGroup;
  maps: SessionGroup[];
}

export type SessionCommand = "start" | "pause" | "resume" | "stop" | "new" | "discard";
