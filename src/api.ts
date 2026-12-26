import type { HistoryData, Image, MapName, MonsterTag, Permission, RectPt, Regions, Missing, Sample, SessionCommand, SetupStatus, View, WindowInfo } from "./types";
import { mockBackend, mockSetup } from "./mock/backend";
import { mockDeleteSession, mockEditMonster, mockEditSession, mockHistory, mockRenameMap, mockUndoMonsterEdits } from "./mock/history";

export const inTauri = "__TAURI_INTERNALS__" in window;

export interface Backend {
  getView(): Promise<View>;
  command(command: SessionCommand): Promise<View>;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const core = await import("@tauri-apps/api/core");
  return core.invoke<T>(cmd, args);
}

const tauriBackend: Backend = {
  getView: () => invoke<View>("get_view"),
  command: (command) => invoke<View>("session_command", { command }),
};

/** The real engine under Tauri; a scripted stand-in in a plain browser. */
export const backend: Backend = inTauri ? tauriBackend : mockBackend;

/** Calibration window commands. */
export interface Setup {
  status(): Promise<SetupStatus>;
  requestPermission(): Promise<Permission>;
  openPermissionSettings(): Promise<void>;
  chooseWindow(id: number): Promise<WindowInfo>;
  windowPreview(): Promise<Image>;
  regionPreview(region: RectPt): Promise<Image>;
  teach(regions: Regions, sample: Sample): Promise<Missing>;
  reset(): Promise<void>;
}

function decodeImage(buf: ArrayBuffer): Image {
  const head = new DataView(buf, 0, 8);
  const width = head.getUint32(0, true);
  const height = head.getUint32(4, true);
  return { width, height, rgba: new Uint8ClampedArray(buf, 8, width * height * 4) };
}

const tauriSetup: Setup = {
  status: () => invoke("setup_status"),
  requestPermission: () => invoke("request_permission"),
  openPermissionSettings: () => invoke("open_permission_settings"),
  chooseWindow: (id) => invoke("choose_window", { id }),
  windowPreview: async () => decodeImage(await invoke<ArrayBuffer>("window_preview")),
  regionPreview: async (region) => decodeImage(await invoke<ArrayBuffer>("region_preview", { region })),
  teach: (regions, sample) => invoke("teach_sample", { regions, sample }),
  reset: () => invoke("reset_calibration"),
};

export const setup: Setup = inTauri ? tauriSetup : mockSetup;

export async function getHistory(): Promise<HistoryData> {
  return inTauri ? invoke<HistoryData>("get_history") : mockHistory();
}

/** Deletes a saved session for good; resolves to what's left. */
export async function deleteSession(startedAt: number): Promise<HistoryData> {
  return inTauri ? invoke<HistoryData>("delete_session", { startedAt }) : mockDeleteSession(startedAt);
}

/** Renames or re-levels one of a map's monsters, or with `to` null removes it. */
export async function editMonster(map: MapName, from: MonsterTag, to: MonsterTag | null): Promise<HistoryData> {
  return inTauri ? invoke<HistoryData>("edit_monster", { map, from, to }) : mockEditMonster(map, from, to);
}

/** Undoes every hand correction to a map's monsters. */
export async function undoMonsterEdits(map: MapName): Promise<HistoryData> {
  return inTauri ? invoke<HistoryData>("undo_monster_edits", { map }) : mockUndoMonsterEdits(map);
}

/** Puts all of a session's time on `map`, and in a party of `party`, and sets its note (empty removes it); null leaves any as it is. */
export async function editSession(startedAt: number, map: MapName | null, party: number | null, note: string | null): Promise<HistoryData> {
  return inTauri ? invoke<HistoryData>("edit_session", { startedAt, map, party, note }) : mockEditSession(startedAt, map, party, note);
}

/** Renames a map in every session. */
export async function renameMap(from: MapName, to: MapName): Promise<HistoryData> {
  return inTauri ? invoke<HistoryData>("rename_map", { from, to }) : mockRenameMap(from, to);
}

export async function openHistory(): Promise<void> {
  if (!inTauri) {
    window.open("?window=history", "_blank");
    return;
  }
  await invoke("open_history");
}

/** Label of the current window (`main`, `calibrate` or `history`); `?window=` in a plain browser. */
export async function windowLabel(): Promise<string> {
  if (!inTauri) return new URLSearchParams(window.location.search).get("window") ?? "main";
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow().label;
}

export async function openCalibration(): Promise<void> {
  if (!inTauri) {
    window.open("?window=calibrate", "_blank");
    return;
  }
  await invoke("open_calibration");
}

/** The cursor's `[x, y]` in the panel, or null when it's elsewhere. */
export async function panelCursor(): Promise<[number, number] | null> {
  return invoke("panel_cursor");
}

export async function closeWindow(): Promise<void> {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}

export async function fitWindowHeight(width: number, height: number): Promise<void> {
  if (!inTauri) return;
  const [{ getCurrentWindow }, { LogicalSize }] = await Promise.all([
    import("@tauri-apps/api/window"),
    import("@tauri-apps/api/dpi"),
  ]);
  await getCurrentWindow().setSize(new LogicalSize(width, Math.ceil(height)));
}
