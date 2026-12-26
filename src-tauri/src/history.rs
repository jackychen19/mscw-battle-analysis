//! Session history: one small JSON file per finished session in the app's
//! data dir (`sessions/<startedAt>.json`), shown in the history window, and
//! the monsters corrected by hand (`monster-edits.json`).

use std::path::{Path, PathBuf};

use battle_core::history::{correct_session, main_map, main_party, pct_gained, rename_map, Entry, MonsterEdit};
use battle_core::stats::MapName;
use battle_core::stats::{ExpReading, MapStay, SessionRecord};
use serde::{Deserialize, Serialize};

/// Sessions shorter than this (active time) aren't saved: accidental starts.
const MIN_ACTIVE_MS: u64 = 10_000;

/// Whether a finished session is long enough to keep.
pub fn worth_saving(r: &SessionRecord) -> bool {
    r.active_ms >= MIN_ACTIVE_MS
}

/// A [`SessionRecord`] with its clock times turned into wall-clock dates
/// (Unix milliseconds, UTC; shown in local time when displayed).
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSession {
    pub version: u32,
    pub started_at: u64,
    pub stopped_at: u64,
    pub active_ms: u64,
    pub paused_ms: u64,
    pub exp_gained: u64,
    pub start: ExpReading,
    pub end: ExpReading,
    pub level_ups: Vec<SavedLevelUp>,
    pub exp_by_minute: Vec<u64>,
    pub exp_approximate: bool,
    /// Missing from sessions saved before maps were read.
    #[serde(default)]
    pub maps: Vec<MapStay>,
    /// The meso total at the end less at the start; below zero if more was spent.
    pub meso_gained: Option<i64>,
    /// Written by hand in the history window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedLevelUp {
    pub at: u64,
    pub active_ms: u64,
    pub to_level: u32,
}

impl SavedSession {
    /// `wall_ms(t)`: the Unix time of session clock time `t`.
    pub fn new(r: SessionRecord, wall_ms: impl Fn(u64) -> u64) -> Self {
        Self {
            version: r.version,
            started_at: wall_ms(r.started_ms),
            stopped_at: wall_ms(r.stopped_ms),
            active_ms: r.active_ms,
            paused_ms: r.paused_ms,
            exp_gained: r.exp_gained,
            start: r.start,
            end: r.end,
            level_ups: r
                .level_ups
                .iter()
                .map(|u| SavedLevelUp { at: wall_ms(u.at_ms), active_ms: u.active_ms, to_level: u.to_level })
                .collect(),
            exp_by_minute: r.exp_by_minute,
            exp_approximate: r.exp_approximate,
            maps: r.maps,
            // `None` when the inventory was never open: not measured, rather than zero.
            meso_gained: r.meso_gained,
            note: None,
        }
    }
}

fn path_of(dir: &Path, started_at: u64) -> PathBuf {
    dir.join("sessions").join(format!("{started_at}.json"))
}

/// Deletes the session that started at `started_at`, for good.
pub fn delete(dir: &Path, started_at: u64) -> Result<(), String> {
    match std::fs::remove_file(path_of(dir, started_at)) {
        // Already gone: what was asked for.
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn edits_path(dir: &Path) -> PathBuf {
    dir.join("monster-edits.json")
}

/// The monsters corrected by hand, oldest first. None yet: empty.
pub fn load_edits(dir: &Path) -> Result<Vec<MonsterEdit>, String> {
    match std::fs::read(edits_path(dir)) {
        Ok(json) => serde_json::from_slice(&json).map_err(|e| format!("monster-edits.json: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn save_edits(dir: &Path, edits: &[MonsterEdit]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec_pretty(edits).map_err(|e| e.to_string())?;
    std::fs::write(edits_path(dir), json).map_err(|e| e.to_string())
}

/// Adds a correction after the others.
pub fn add_edit(dir: &Path, edit: MonsterEdit) -> Result<(), String> {
    let mut edits = load_edits(dir)?;
    edits.push(edit);
    save_edits(dir, &edits)
}

/// Drops every correction to `map`'s monsters.
pub fn undo_edits(dir: &Path, map: &MapName) -> Result<(), String> {
    let mut edits = load_edits(dir)?;
    edits.retain(|e| !e.map.same_place(map));
    save_edits(dir, &edits)
}

/// Corrects the session that started at `started_at` by hand: all its time
/// on `map`, and in a party of `party`, where given.
/// `note`, where given, replaces the note; empty removes it.
pub fn edit_session(dir: &Path, started_at: u64, map: Option<&MapName>, party: Option<u32>, note: Option<&str>) -> Result<(), String> {
    let path = path_of(dir, started_at);
    let json = std::fs::read(&path).map_err(|e| e.to_string())?;
    let mut session: SavedSession = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
    correct_session(&mut session.maps, session.active_ms, session.exp_gained, map, party);
    if let Some(note) = note {
        session.note = Some(note.trim().to_owned()).filter(|n| !n.is_empty());
    }
    save(dir, &session).map(|_| ())
}

/// Renames the map at `from` (any spelling) to `to` in every session, and
/// moves its monster corrections with it.
pub fn rename_map_everywhere(dir: &Path, from: &MapName, to: &MapName) -> Result<(), String> {
    for mut session in load(dir)? {
        if rename_map(&mut session.maps, from, to) {
            save(dir, &session)?;
        }
    }
    let mut edits = load_edits(dir)?;
    if edits.iter().any(|e| e.map.same_place(from)) {
        for e in edits.iter_mut().filter(|e| e.map.same_place(from)) {
            e.map.clone_from(to);
        }
        save_edits(dir, &edits)?;
    }
    Ok(())
}

/// Writes `session` to `<dir>/sessions/<startedAt>.json`.
pub fn save(dir: &Path, session: &SavedSession) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir.join("sessions")).map_err(|e| e.to_string())?;
    let path = path_of(dir, session.started_at);
    let json = serde_json::to_vec_pretty(session).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Every saved session, in no particular order. Files that can't be read are
/// logged and skipped, so one bad file doesn't hide the rest.
pub fn load(dir: &Path) -> Result<Vec<SavedSession>, String> {
    let files = match std::fs::read_dir(dir.join("sessions")) {
        Ok(files) => files,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut sessions = Vec::new();
    for path in files.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
        let parsed = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|json| serde_json::from_slice(&json).map_err(|e| e.to_string()));
        match parsed {
            Ok(session) => sessions.push(session),
            Err(e) => eprintln!("[history] skipped {}: {e}", path.display()),
        }
    }
    Ok(sessions)
}

impl From<SavedSession> for Entry {
    fn from(s: SavedSession) -> Self {
        Entry {
            started_at: s.started_at,
            active_ms: s.active_ms,
            exp_gained: s.exp_gained,
            level: s.end.level,
            pct_gained: pct_gained(s.start, s.end, s.exp_gained),
            approximate: s.exp_approximate,
            map: main_map(&s.maps),
            party: main_party(&s.maps),
            note: s.note,
            stays: s.maps,
        }
    }
}

#[cfg(test)]
mod tests {
    use battle_core::stats::{LevelUp, RECORD_VERSION};

    use super::*;

    #[test]
    fn dates_the_record_and_names_fields_for_the_frontend() {
        let r = SessionRecord {
            version: RECORD_VERSION,
            started_ms: 1_000,
            stopped_ms: 61_000,
            active_ms: 60_000,
            paused_ms: 0,
            exp_gained: 650,
            start: ExpReading::new(10, 1_000, 5_000),
            end: ExpReading::new(11, 50, 25),
            level_ups: vec![LevelUp { at_ms: 31_000, active_ms: 30_000, to_level: 11 }],
            exp_by_minute: vec![650],
            exp_approximate: false,
            maps: Vec::new(),
            meso_gained: Some(2_594),
        };
        let saved = SavedSession::new(r, |t| 1_760_000_000_000 + t);
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["startedAt"], 1_760_000_001_000u64);
        assert_eq!(json["stoppedAt"], 1_760_000_061_000u64);
        assert_eq!(json["levelUps"][0]["at"], 1_760_000_031_000u64);
        assert_eq!(json["levelUps"][0]["toLevel"], 11);
        assert_eq!(json["end"]["pctHundredths"], 25);
        assert_eq!(json["expByMinute"][0], 650);
        assert_eq!(json["mesoGained"], 2_594);
    }

    #[test]
    fn short_sessions_are_not_worth_saving() {
        let r = |active_ms| SessionRecord {
            version: RECORD_VERSION,
            started_ms: 0,
            stopped_ms: active_ms + 60_000,
            active_ms,
            paused_ms: 60_000,
            exp_gained: 0,
            start: ExpReading::new(10, 1_000, 5_000),
            end: ExpReading::new(10, 1_000, 5_000),
            level_ups: Vec::new(),
            exp_by_minute: Vec::new(),
            exp_approximate: false,
            maps: Vec::new(),
            meso_gained: None,
        };
        // A minute paused doesn't count toward the 10 s.
        assert!(!worth_saving(&r(9_999)));
        assert!(worth_saving(&r(10_000)));
    }

    #[test]
    fn keeps_monster_edits_until_undone() {
        use battle_core::history::MonsterTag;
        let dir = std::env::temp_dir().join(format!("battle-analysis-edits-{}", std::process::id()));
        assert!(load_edits(&dir).unwrap().is_empty());
        let map = |name: &str| MapName { area: "Dungeon".into(), name: name.into() };
        let tag = |name: &str| MonsterTag { name: name.into(), level: 27 };
        add_edit(&dir, MonsterEdit { map: map("Deep Ant Tunnel II"), from: tag("Evil Eve"), to: Some(tag("Evil Eye")) }).unwrap();
        add_edit(&dir, MonsterEdit { map: map("Other"), from: tag("Stray"), to: None }).unwrap();
        assert_eq!(load_edits(&dir).unwrap().len(), 2);
        // Under any spelling of the map.
        undo_edits(&dir, &map("Deep Ant Tunnel !!")).unwrap();
        assert_eq!(load_edits(&dir).unwrap()[0].map, map("Other"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn loads_what_it_saved_and_skips_bad_files() {
        let dir = std::env::temp_dir().join(format!("battle-analysis-history-{}", std::process::id()));
        assert!(load(&dir).unwrap().is_empty(), "no sessions folder yet");
        let saved = SavedSession {
            version: RECORD_VERSION,
            started_at: 1_760_000_000_000,
            stopped_at: 1_760_000_600_000,
            active_ms: 600_000,
            paused_ms: 0,
            exp_gained: 5_000,
            start: ExpReading::new(30, 50_000, 5_000),
            end: ExpReading::new(30, 55_000, 5_500),
            level_ups: Vec::new(),
            exp_by_minute: vec![500; 10],
            exp_approximate: false,
            maps: Vec::new(),
            meso_gained: None,
            note: None,
        };
        save(&dir, &saved).unwrap();
        std::fs::write(dir.join("sessions/broken.json"), "{").unwrap();
        // Saved before maps were recorded: no `maps` field.
        let mut old = serde_json::to_value(&saved).unwrap();
        old.as_object_mut().unwrap().remove("maps");
        old["startedAt"] = 1.into();
        std::fs::write(dir.join("sessions/1.json"), old.to_string()).unwrap();
        let loaded = load(&dir);
        delete(&dir, 1).unwrap();
        delete(&dir, 1).unwrap(); // already gone
        let left: Vec<u64> = load(&dir).unwrap().iter().map(|s| s.started_at).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        let mut entries: Vec<Entry> = loaded.unwrap().into_iter().map(Entry::from).collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e.started_at));
        assert_eq!(left, vec![saved.started_at], "only the deleted one is gone");
        assert_eq!(entries.len(), 2);
        assert_eq!((entries[0].started_at, entries[0].exp_gained, entries[0].level), (1_760_000_000_000, 5_000, 30));
        assert!((entries[0].pct_gained.unwrap() - 5.0).abs() < 1e-9);
    }

    #[test]
    fn hand_corrections_are_saved_in_the_sessions() {
        use battle_core::history::MonsterTag;
        let dir = std::env::temp_dir().join(format!("battle-analysis-corrections-{}", std::process::id()));
        let map = |name: &str| MapName { area: "Dungeon".into(), name: name.into() };
        let session = |started_at, maps| SavedSession {
            version: RECORD_VERSION,
            started_at,
            stopped_at: started_at + 600_000,
            active_ms: 600_000,
            paused_ms: 0,
            exp_gained: 5_000,
            start: ExpReading::new(30, 50_000, 5_000),
            end: ExpReading::new(30, 55_000, 5_500),
            level_ups: Vec::new(),
            exp_by_minute: vec![500; 10],
            exp_approximate: false,
            maps,
            meso_gained: Some(10),
            note: None,
        };
        let stay = |name: &str| MapStay { map: Some(map(name)), active_ms: 600_000, exp_gained: 5_000, monsters: Vec::new(), party: Some(1) };
        save(&dir, &session(1, vec![stay("Deep Ant Tunnel !!")])).unwrap();
        save(&dir, &session(2, vec![stay("Other")])).unwrap();
        save(&dir, &session(3, Vec::new())).unwrap();
        let tag = MonsterTag { name: "Evil Eye".into(), level: 27 };
        add_edit(&dir, MonsterEdit { map: map("Deep Ant Tunnel II"), from: tag.clone(), to: None }).unwrap();

        rename_map_everywhere(&dir, &map("Deep Ant Tunnel II"), &map("Deep Ant Tunnel 2")).unwrap();
        edit_session(&dir, 2, None, Some(3), Some("  with the guild ")).unwrap();
        edit_session(&dir, 3, Some(&map("Other")), None, None).unwrap();

        let mut all = load(&dir).unwrap();
        all.sort_by_key(|s| s.started_at);
        let edits = load_edits(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(all[0].maps[0].map, Some(map("Deep Ant Tunnel 2")));
        assert_eq!(edits[0].map, map("Deep Ant Tunnel 2"), "monster corrections follow the map");
        assert_eq!((all[1].maps[0].map.clone(), all[1].maps[0].party), (Some(map("Other")), Some(3)));
        assert_eq!(all[2].maps[0].map, Some(map("Other")));
        assert_eq!(all[2].maps[0].active_ms, 600_000);
        assert_eq!(all[2].meso_gained, Some(10), "the rest kept");
        assert_eq!(all[1].note.as_deref(), Some("with the guild"));
        assert_eq!(all[2].note, None);
    }
}
