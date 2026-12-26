use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use battle_core::calibration::{Missing, Regions, Sample};
use battle_core::capture::{Frame, RectPt, WindowInfo};
use battle_core::parse::MAX_PARTY;
use battle_core::history::{summarize, Entry, History, MonsterEdit, MonsterTag};
use battle_core::stats::{Command, MapName, Monster, Observation, Session, SessionConfig, SessionState, Snapshot};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::capture::{self, Permission};
use crate::history::{self, SavedSession};
use crate::live::{CaptureStatus, Capturer, Tick};
use crate::mock_feed::MockFeed;
use crate::window;

pub struct AppState {
    origin: Instant,
    /// Unix time (ms) of `origin`, to date saved sessions.
    origin_unix_ms: u64,
    /// Where finished sessions are saved; set once the app's data dir is known.
    history_dir: Option<PathBuf>,
    session: Session,
    last_session: Option<Snapshot>,
    /// Synthetic feed instead of the game (`BATTLE_MOCK=1`).
    feed: Option<MockFeed>,
    capture: CaptureStatus,
    /// Paused by us because the game window went away.
    auto_paused: bool,
    /// When the stopped session saved to history started, so discarding it
    /// can delete it.
    saved: Option<u64>,
}

/// What the panel renders.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    snapshot: Snapshot,
    /// Results of the previous session, shown while idle.
    last_session: Option<Snapshot>,
    /// True while the numbers come from the synthetic feed.
    mock: bool,
    capture: CaptureStatus,
    /// Start is possible: game found and calibrated (always, with the mock feed).
    can_start: bool,
    auto_paused: bool,
}

impl AppState {
    pub fn new(mock: bool) -> Self {
        Self {
            origin: Instant::now(),
            origin_unix_ms: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
            history_dir: None,
            session: Session::new(SessionConfig::default()),
            last_session: None,
            feed: mock.then(MockFeed::new),
            capture: CaptureStatus { permission: capture::permission(), game: None, calibrated: false, learning: None },
            auto_paused: false,
            saved: None,
        }
    }

    pub fn set_history_dir(&mut self, dir: PathBuf) {
        self.history_dir = Some(dir);
    }

    /// Saves the stopped session to history. Mock-feed sessions and ones
    /// under 10 s of active time aren't saved.
    fn save_session(&mut self) {
        self.saved = None;
        let (Some(dir), Some(record), None) = (&self.history_dir, self.session.record(), &self.feed) else { return };
        if !history::worth_saving(&record) {
            return;
        }
        let saved = SavedSession::new(record, |t| self.origin_unix_ms + t);
        match history::save(dir, &saved) {
            Ok(path) => {
                eprintln!("[history] saved {}", path.display());
                self.saved = Some(saved.started_at);
            }
            Err(e) => eprintln!("[history] couldn't save the session: {e}"),
        }
    }

    fn now_ms(&self) -> u64 {
        self.origin.elapsed().as_millis() as u64
    }

    fn view(&self) -> View {
        let mock = self.feed.is_some();
        View {
            snapshot: self.session.snapshot(self.now_ms()),
            last_session: self.last_session.clone(),
            mock,
            capture: self.capture.clone(),
            can_start: mock || (self.capture.game.is_some() && self.capture.calibrated),
            auto_paused: self.auto_paused,
        }
    }

    pub fn recording(&self) -> bool {
        self.session.state() == SessionState::Recording
    }

    pub fn tick_mock(&mut self) {
        let t = self.now_ms();
        if let Some(feed) = &mut self.feed {
            feed.tick(t, &mut self.session);
        }
    }

    /// Applies one live capture result.
    pub fn on_capture(&mut self, status: CaptureStatus, tick: Option<Tick>) {
        self.capture = status;
        let t = self.now_ms();
        match tick {
            Some(Tick::Observed(o)) if self.recording() => self.session.observe(t, o),
            Some(Tick::WindowLost) if self.recording() => {
                self.auto_paused = self.session.apply(t, Command::Pause).is_ok();
            }
            _ => {}
        }
    }

    /// The map the minimap shows, or `None` if it couldn't be read.
    pub fn on_map(&mut self, map: Option<MapName>) {
        let t = self.now_ms();
        self.session.observe(t, Observation::Map(map));
    }

    /// Monsters being fought right now.
    pub fn on_monsters(&mut self, monsters: Vec<Monster>) {
        let t = self.now_ms();
        self.session.observe(t, Observation::Monsters(monsters));
    }

    /// The meso total the item inventory shows right now.
    pub fn on_meso_total(&mut self, total: u64) {
        let t = self.now_ms();
        self.session.observe(t, Observation::MesoTotal(total));
    }

    /// How many are in the party right now, 1 for solo.
    pub fn on_party(&mut self, size: u32) {
        let t = self.now_ms();
        self.session.observe(t, Observation::Party(size));
    }

    /// Throws the session away: unsaved if it's still going, deleted from
    /// history if it was stopped (and saved). Back to idle, showing the
    /// session before it.
    fn discard(&mut self) -> Result<(), String> {
        if self.session.state() == SessionState::Idle {
            return Err("no session to discard".into());
        }
        if let (SessionState::Stopped, Some(dir), Some(started_at)) = (self.session.state(), &self.history_dir, self.saved) {
            history::delete(dir, started_at)?;
            eprintln!("[history] discarded {started_at}");
        }
        self.saved = None;
        let t = self.now_ms();
        self.session.apply(t, Command::Reset).map_err(|e| e.to_string())?;
        self.auto_paused = false;
        Ok(())
    }

    fn apply(&mut self, command: Command) -> Result<(), String> {
        let t = self.now_ms();
        if command == Command::Reset && self.session.state() == SessionState::Stopped {
            self.last_session = Some(self.session.snapshot(t));
        }
        self.session.apply(t, command).map_err(|e| e.to_string())?;
        self.auto_paused = false;
        if command == Command::Stop {
            self.save_session();
        }
        Ok(())
    }
}

#[tauri::command]
pub fn get_view(state: State<'_, Mutex<AppState>>) -> View {
    state.lock().unwrap().view()
}

/// `start` | `pause` | `resume` | `stop` | `new` (reset, then start) |
/// `discard` (throw the session away, unsaved or deleted).
#[tauri::command]
pub fn session_command(state: State<'_, Mutex<AppState>>, command: &str) -> Result<View, String> {
    let mut app = state.lock().unwrap();
    let starting = matches!(command, "start" | "resume" | "new");
    if starting && !app.view().can_start {
        return Err("MapleStory not detected".into());
    }
    match command {
        "start" => app.apply(Command::Start)?,
        "pause" => app.apply(Command::Pause)?,
        "resume" => app.apply(Command::Resume)?,
        "stop" => app.apply(Command::Stop)?,
        "discard" => app.discard()?,
        "new" => {
            app.apply(Command::Reset)?;
            app.apply(Command::Start)?;
        }
        other => return Err(format!("unknown command {other:?}")),
    }
    Ok(app.view())
}

/// Where the cursor is over the panel, for hover effects (see
/// [`window::FloatingWindow::cursor_over`]). Not `async`, so it runs on the main thread.
#[tauri::command]
pub fn panel_cursor(window: WebviewWindow) -> Result<Option<(f64, f64)>, String> {
    window::platform().cursor_over(&window).map_err(|e| e.to_string())
}

// ---- History window ----

#[tauri::command]
pub fn open_history(app: AppHandle) -> Result<(), String> {
    open_window(&app, "history", "Battle Analysis: Session History", (860.0, 620.0))
}

#[tauri::command]
pub fn get_history(state: State<'_, Mutex<AppState>>) -> Result<History, String> {
    load_history(&history_dir(&state)?)
}

/// Deletes one saved session; returns what's left.
#[tauri::command]
pub fn delete_session(state: State<'_, Mutex<AppState>>, started_at: u64) -> Result<History, String> {
    let dir = history_dir(&state)?;
    history::delete(&dir, started_at)?;
    load_history(&dir)
}

/// Renames or re-levels one of `map`'s monsters (`to`), or with no `to` takes
/// it off the list. Returns the history with it applied.
#[tauri::command]
pub fn edit_monster(state: State<'_, Mutex<AppState>>, map: MapName, from: MonsterTag, to: Option<MonsterTag>) -> Result<History, String> {
    let dir = history_dir(&state)?;
    let to = to.map(|t| MonsterTag { name: t.name.split_whitespace().collect::<Vec<_>>().join(" "), ..t });
    if to.as_ref().is_some_and(|t| t.name.is_empty() || !(1..=200).contains(&t.level)) {
        return Err("a monster needs a name and a level from 1 to 200".into());
    }
    history::add_edit(&dir, MonsterEdit { map, from, to })?;
    load_history(&dir)
}

/// Undoes every hand correction to `map`'s monsters.
#[tauri::command]
pub fn undo_monster_edits(state: State<'_, Mutex<AppState>>, map: MapName) -> Result<History, String> {
    let dir = history_dir(&state)?;
    history::undo_edits(&dir, &map)?;
    load_history(&dir)
}

/// Corrects a saved session by hand: all its time on `map`, and in a party of
/// `party`, where given. Returns the history with it applied.
#[tauri::command]
pub fn edit_session(state: State<'_, Mutex<AppState>>, started_at: u64, map: Option<MapName>, party: Option<u32>, note: Option<String>) -> Result<History, String> {
    let dir = history_dir(&state)?;
    let map = map.map(tidy_map).transpose()?;
    if party.is_some_and(|n| !(1..=MAX_PARTY).contains(&n)) {
        return Err(format!("a party has 1 to {MAX_PARTY} people"));
    }
    if note.as_ref().is_some_and(|n| n.chars().count() > MAX_NOTE) {
        return Err(format!("a note is at most {MAX_NOTE} characters"));
    }
    history::edit_session(&dir, started_at, map.as_ref(), party, note.as_deref())?;
    load_history(&dir)
}

/// The longest note a session takes.
const MAX_NOTE: usize = 500;

/// Renames a map in every session. Returns the history with it applied.
#[tauri::command]
pub fn rename_map(state: State<'_, Mutex<AppState>>, from: MapName, to: MapName) -> Result<History, String> {
    let dir = history_dir(&state)?;
    history::rename_map_everywhere(&dir, &from, &tidy_map(to)?)?;
    load_history(&dir)
}

/// Single spaces; both lines needed.
fn tidy_map(m: MapName) -> Result<MapName, String> {
    let tidy = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let m = MapName { area: tidy(&m.area), name: tidy(&m.name) };
    if m.area.is_empty() || m.name.is_empty() {
        return Err("a map needs an area and a name".into());
    }
    Ok(m)
}

/// Cloned, so files are handled without holding the session lock.
fn history_dir(state: &Mutex<AppState>) -> Result<PathBuf, String> {
    state.lock().unwrap().history_dir.clone().ok_or_else(|| "history isn't ready yet".into())
}

fn load_history(dir: &Path) -> Result<History, String> {
    let sessions = history::load(dir)?;
    // Bad edits shouldn't hide the history.
    let edits = history::load_edits(dir).unwrap_or_else(|e| {
        eprintln!("[history] {e}");
        Vec::new()
    });
    Ok(summarize(sessions.into_iter().map(Entry::from).collect(), &edits))
}

/// Opens a normal window showing `label`'s page, or focuses it if it's open.
fn open_window(app: &AppHandle, label: &str, title: &str, (width, height): (f64, f64)) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(label) {
        return w.set_focus().map_err(|e| e.to_string());
    }
    WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html".into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(640.0, 480.0)
        .build()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

// ---- Calibration window ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupStatus {
    permission: Permission,
    windows: Vec<WindowInfo>,
    game: Option<WindowInfo>,
    /// Saved regions for the current game window, if calibrated.
    regions: Option<Regions>,
    missing: Option<Missing>,
}

#[tauri::command]
pub fn open_calibration(app: AppHandle) -> Result<(), String> {
    open_window(&app, "calibrate", "Battle Analysis: Calibration", (960.0, 720.0))
}

#[tauri::command]
pub fn setup_status(cap: State<'_, Mutex<Capturer>>) -> SetupStatus {
    let mut cap = cap.lock().unwrap();
    cap.scan(true);
    let windows = cap.list_windows().unwrap_or_default();
    let game = cap.game().cloned();
    let cal = cap.calibration().filter(|c| game.as_ref().is_some_and(|g| c.window.matches(g)));
    SetupStatus {
        permission: cap.status().permission,
        windows,
        regions: cal.map(|c| c.regions),
        missing: cal.map(|c| c.missing()),
        game,
    }
}

#[tauri::command]
pub fn request_permission() -> Permission {
    capture::request_permission()
}

/// Opens System Settings → Privacy & Security → Screen Recording.
#[tauri::command]
pub fn open_permission_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn choose_window(cap: State<'_, Mutex<Capturer>>, id: u64) -> Result<WindowInfo, String> {
    cap.lock().unwrap().choose(id).map_err(|e| e.to_string())
}

/// The game window at one pixel per point, as `[width u32 LE][height u32 LE][RGBA…]`.
/// Kept in memory only.
#[tauri::command]
pub fn window_preview(cap: State<'_, Mutex<Capturer>>) -> Result<Response, String> {
    let frame = cap.lock().unwrap().preview().map_err(|e| e.to_string())?;
    Ok(Response::new(encode(&frame)))
}

/// A region at full resolution, same encoding as [`window_preview`].
#[tauri::command]
pub fn region_preview(cap: State<'_, Mutex<Capturer>>, region: RectPt) -> Result<Response, String> {
    let frame = cap.lock().unwrap().capture(region).map_err(|e| e.to_string())?;
    Ok(Response::new(encode(&frame)))
}

#[tauri::command]
pub fn teach_sample(
    cap: State<'_, Mutex<Capturer>>,
    state: State<'_, Mutex<AppState>>,
    regions: Regions,
    sample: Sample,
) -> Result<Missing, String> {
    let session = state.lock().unwrap().session.state();
    if !matches!(session, SessionState::Idle | SessionState::Stopped) {
        return Err("stop the session before calibrating".into());
    }
    cap.lock().unwrap().teach(regions, sample)
}

#[tauri::command]
pub fn reset_calibration(cap: State<'_, Mutex<Capturer>>) -> Result<(), String> {
    cap.lock().unwrap().reset()
}

fn encode(f: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + (f.width * f.height * 4) as usize);
    out.extend_from_slice(&f.width.to_le_bytes());
    out.extend_from_slice(&f.height.to_le_bytes());
    for y in 0..f.height as usize {
        out.extend_from_slice(&f.rgba[y * f.stride..y * f.stride + f.width as usize * 4]);
    }
    out
}
