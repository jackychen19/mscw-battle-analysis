mod capture;
mod commands;
mod history;
mod live;
mod mock_feed;
mod window;

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use battle_core::capture::RectPx;
use battle_core::parse::{meso_line, pick_map_name};
use tauri::Manager;

use commands::AppState;
use live::Capturer;

/// EXP region capture rate (~2 fps).
const CAPTURE_EVERY: Duration = Duration::from_millis(500);
/// The text-reading thread's beat: the meso total, once found, is read on each.
const TEXT_TICK: Duration = Duration::from_millis(500);
/// The map's name is read every this many ticks while recording (3 s).
const MAP_EVERY: u32 = 6;
/// The whole window (monsters, party, the inventory's place) is read every
/// this many ticks (6 s): it takes about a second. Every 2 s while the item
/// inventory hasn't been found, and right at the start, so the total the
/// session starts with is read at once.
const SCENE_EVERY: u32 = 12;
const SCENE_EVERY_SEEKING: u32 = 4;
/// Reads of the meso total's place that find nothing before it's looked for
/// again: the inventory was closed or moved.
const MESO_MISSES: u32 = 4;
/// Reads in a row that must agree on a new meso total, against a misread
/// digit. (The session holds back sudden big changes itself.)
const MESO_AGREE: u32 = 2;
const MOCK_EVERY: Duration = Duration::from_millis(250);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(all(target_os = "macos", debug_assertions))]
    window::log_objc_exceptions();
    let mock = std::env::var_os("BATTLE_MOCK").is_some_and(|v| v == "1");
    tauri::Builder::default()
        // Managed before any window loads; the capturer needs the app's data dir, so it's added in setup.
        .manage(Mutex::new(AppState::new(mock)))
        .invoke_handler(tauri::generate_handler![
            commands::get_view,
            commands::session_command,
            commands::panel_cursor,
            commands::open_history,
            commands::get_history,
            commands::delete_session,
            commands::edit_monster,
            commands::undo_monster_edits,
            commands::edit_session,
            commands::rename_map,
            commands::open_calibration,
            commands::setup_status,
            commands::request_permission,
            commands::open_permission_settings,
            commands::choose_window,
            commands::window_preview,
            commands::region_preview,
            commands::teach_sample,
            commands::reset_calibration,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event
                && window.label() == "main"
                && let Err(e) = window::platform().before_close(window)
            {
                eprintln!("[window] couldn't prepare the panel to close: {e}");
            }
        })
        .setup(move |app| {
            // An accessory app (no Dock icon) can put its panel over another app's fullscreen Space.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            if let Some(main) = app.get_webview_window("main") {
                window::platform().make_floating(&main)?;
            }
            let data_dir = app.path().app_data_dir()?;
            app.state::<Mutex<AppState>>().lock().unwrap().set_history_dir(data_dir.clone());
            app.manage(Mutex::new(Capturer::new(data_dir)));

            let handle = app.handle().clone();
            thread::spawn(move || {
                let state = handle.state::<Mutex<AppState>>();
                let cap = handle.state::<Mutex<Capturer>>();
                loop {
                    if mock {
                        thread::sleep(MOCK_EVERY);
                        state.lock().unwrap().tick_mock();
                        continue;
                    }
                    thread::sleep(CAPTURE_EVERY);
                    let recording = state.lock().unwrap().recording();
                    // Capture without holding the session lock, so the panel stays responsive.
                    let (status, tick) = {
                        let mut cap = cap.lock().unwrap();
                        let tick = if recording { cap.tick() } else { cap.scan(false); None };
                        cap.learn();
                        (cap.status(), tick)
                    };
                    state.lock().unwrap().on_capture(status, tick);
                }
            });
            if !mock {
                let handle = app.handle().clone();
                thread::spawn(move || read_game_text(&handle));
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Reads the map's name, the monsters being fought, the party's size and the
/// meso total (with the item inventory open) while recording. On its own
/// thread and outside both locks, since the first read can take over a minute
/// (macOS prepares its text model) and must not hold up EXP.
fn read_game_text(app: &tauri::AppHandle) {
    let Some(mut reader) = capture::text_reader() else { return };
    let state = app.state::<Mutex<AppState>>();
    let cap = app.state::<Mutex<Capturer>>();
    let recording = || state.lock().unwrap().recording();
    let mut last = None;
    let mut last_party = None;
    let mut last_meso = None;
    // Where the meso total is while the inventory stays put (narrowed to its
    // line once read there), the reads there that found nothing since, and the
    // last read and how many reads in a row agree.
    let mut inventory: Option<(RectPx, bool)> = None;
    let mut misses = 0;
    let mut unconfirmed = None;
    let mut agreeing = 0;
    // Get that first read over with as soon as the game is open, before a session needs it.
    let mut warm = false;
    let mut was_recording = false;
    let mut tick = 0u32;
    loop {
        thread::sleep(TEXT_TICK);
        tick = tick.wrapping_add(1);
        let map_tick = tick.is_multiple_of(MAP_EVERY);
        let now_recording = recording();
        // Just started: look for the inventory at once.
        let started = now_recording && !was_recording;
        was_recording = now_recording;
        if !now_recording && (warm || !map_tick) {
            (inventory, unconfirmed) = (None, None);
            continue;
        }

        if map_tick {
            let Some(frame) = cap.lock().unwrap().map_name_frame() else { continue };
            let text = reader.read_text(&frame).unwrap_or_else(|e| {
                eprintln!("[map] {e}");
                Vec::new()
            });
            warm |= !text.is_empty();
            let map = pick_map_name(&text);
            if map != last {
                eprintln!("[map] {map:?}");
                last.clone_from(&map);
            }
            state.lock().unwrap().on_map(map);
            if !recording() {
                continue;
            }
        }

        let scene_every = if inventory.is_some() { SCENE_EVERY } else { SCENE_EVERY_SEEKING };
        if started || tick.is_multiple_of(scene_every) {
            let Some((frame, scale)) = cap.lock().unwrap().window_frame() else { continue };
            match capture::read_scene(reader.as_mut(), &frame, scale) {
                Ok(scene) => {
                    if Some(scene.party) != last_party {
                        eprintln!("[party] {}", scene.party);
                        last_party = Some(scene.party);
                    }
                    let mut state = state.lock().unwrap();
                    state.on_monsters(scene.monsters);
                    state.on_party(scene.party);
                    // Found anew, or moved off the line being read.
                    if let Some(region) = scene.inventory {
                        let inside = inventory.is_some_and(|(line, _)| within(line, region));
                        if !inside {
                            (inventory, misses, unconfirmed) = (Some((region, false)), 0, None);
                        }
                    }
                }
                Err(e) => eprintln!("[monsters] {e}"),
            }
        }

        // The total, from its place alone: a small read, fast enough for every tick.
        let Some((region, narrowed)) = inventory else { continue };
        let Some(crop) = cap.lock().unwrap().window_part(region) else { continue };
        match capture::read_meso(reader.as_mut(), &crop) {
            Ok(Some((total, found))) => {
                misses = 0;
                if !narrowed {
                    inventory = Some((meso_line(region, &found), true));
                }
                agreeing = if unconfirmed == Some(total) { agreeing + 1 } else { 1 };
                unconfirmed = Some(total);
                if agreeing >= MESO_AGREE {
                    if Some(total) != last_meso {
                        eprintln!("[meso] {total}");
                        last_meso = Some(total);
                    }
                    state.lock().unwrap().on_meso_total(total);
                }
            }
            Ok(None) => {
                misses += 1;
                unconfirmed = None;
                if misses >= MESO_MISSES {
                    eprintln!("[meso] inventory closed or moved");
                    inventory = None;
                }
            }
            Err(e) => eprintln!("[meso] {e}"),
        }
    }
}

/// `inner` lies within `outer`.
fn within(inner: RectPx, outer: RectPx) -> bool {
    inner.x >= outer.x && inner.y >= outer.y && inner.x + inner.w <= outer.x + outer.w && inner.y + inner.h <= outer.y + outer.h
}
