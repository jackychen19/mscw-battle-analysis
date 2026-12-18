mod capture;
mod commands;
mod history;
mod live;
mod mock_feed;
mod window;

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use battle_core::parse::pick_map_name;
use tauri::Manager;

use commands::AppState;
use live::Capturer;

/// EXP region capture rate (~2 fps).
const CAPTURE_EVERY: Duration = Duration::from_millis(500);
/// How often the map's name is read while recording.
const MAP_EVERY: Duration = Duration::from_secs(3);
/// Monsters are looked for on every Nth map read: it takes about a second.
const MONSTERS_EVERY: u32 = 2;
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
    let mut last = None;
    let mut last_party = None;
    let mut last_meso = None;
    // Get that first read over with as soon as the game is open, before a session needs it.
    let mut warm = false;
    let mut reads = 0u32;
    loop {
        thread::sleep(MAP_EVERY);
        if warm && !state.lock().unwrap().recording() {
            continue;
        }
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

        reads = reads.wrapping_add(1);
        if !reads.is_multiple_of(MONSTERS_EVERY) || !state.lock().unwrap().recording() {
            continue;
        }
        let Some((frame, scale)) = cap.lock().unwrap().window_frame() else { continue };
        match capture::read_scene(reader.as_mut(), &frame, scale) {
            Ok(scene) => {
                if Some(scene.party) != last_party {
                    eprintln!("[party] {}", scene.party);
                    last_party = Some(scene.party);
                }
                {
                    let mut state = state.lock().unwrap();
                    state.on_monsters(scene.monsters);
                    state.on_party(scene.party);
                }
                // A misread digit would count as income: taken only when a fresh
                // capture reads the same.
                if let Some((total, region)) = scene.meso {
                    let frame = cap.lock().unwrap().window_frame();
                    let again = frame.map(|(frame, _)| capture::read_meso(reader.as_mut(), &frame, region));
                    match again {
                        Some(Ok(Some(n))) if n == total => {
                            if Some(total) != last_meso {
                                eprintln!("[meso] {total}");
                                last_meso = Some(total);
                            }
                            state.lock().unwrap().on_meso_total(total);
                        }
                        Some(Err(e)) => eprintln!("[meso] {e}"),
                        _ => {}
                    }
                }
            }
            Err(e) => eprintln!("[monsters] {e}"),
        }
    }
}
