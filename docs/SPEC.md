# Battle Analysis: Spec

A lightweight desktop app that floats beside MapleStory Classic World and tracks EXP and mesos gained per minute during a recording session, like the in-game "Battle Analysis" window. It works **only** by reading pixels from the game window.

Sections are self-contained; read only the one a task needs. Decisions made after the original brief are marked **Decided**.

## 1. Hard constraints (never violate)

- Read-only screen capture of the game window. No game memory reading, no process injection, no input automation of any kind.
- Never save frames to disk, except an optional, off-by-default debug mode that saves only the small cropped regions (never full frames) to a local `debug-captures/` folder.
- No network calls. All data stays local. (Fonts are bundled, not loaded from Google Fonts.)

## 2. Stack and platform

- Tauri v2, Rust backend, React + TypeScript + Vite frontend.
- macOS first (native Nexon Launcher client). Windows later, so design for it now:
  - All OS-specific code goes behind Rust traits: `trait FrameSource` (find the game window, get the latest frame or a sub-rectangle of it) and the floating-window behavior (`trait FloatingWindow`).
  - Implement only the macOS versions now. Capture uses ScreenCaptureKit via the `screencapturekit` crate. **Decided:** chosen over `scap` because it exposes per-window filters and `sourceRect` sub-rectangle capture.
    **Decided (M3):** pinned to `screencapturekit = 2.1.0`; 5.0+ pull in `apple-metal`, whose Swift bridge needs the macOS 26 SDK. Each capture is a one-shot `SCScreenshotManager` screenshot of the region (window filter + `sourceRect`), so macOS 14+ is required. Region coordinates are points from the window's top-left as ScreenCaptureKit captures it. ScreenCaptureKit smooths a `sourceRect` that isn't on whole points (a half-point offset blurs 2x text past reading), so the enclosing whole-point rect is captured and the exact pixels cropped from it. Windows are listed at any window level, on screen or not: MapleStory Classic World's window sits at level 26, and a fullscreen game is off screen from other Spaces.
  - Never hardcode Retina/2x. Display scale factor is a variable everywhere (Windows uses 125%/150%).
- The floating panel must stay visible over the game in a native macOS fullscreen Space: floating level, joins fullscreen Spaces, doesn't steal focus. **Decided (M4, replaces `tauri-nspanel`):** our own NSPanel through `objc2` + `objc2-app-kit` (already in the tree via Tauri) instead of the git-only plugin. The window's class is swapped to an NSPanel subclass that is non-activating and never becomes key (clicks reach the page via `acceptFirstMouse`; keystrokes stay with the game), at `NSPopUpMenuWindowLevel` (101, above the game's 26), on every Space including fullscreen ones, stationary and out of window cycling. The app is an accessory (no Dock icon or menu bar) so the panel can join another app's fullscreen Space; it's closed with ×. WebKit adds key-value observers to the window before the swap, so the original class is put back when the panel is asked to close; otherwise AppKit can't remove them and the app aborts.

**Decided (layout):** a Cargo workspace. Pure logic (`capture` trait and types, `parse`, `stats`, `calibration`) lives in `crates/battle-core` with no OS or I/O dependencies. OS implementations and the app shell live in `src-tauri/`, and the UI lives in `src/`.

## 3. Data sources

1. **EXP (source of truth): the text above the EXP bar**, e.g. `EXP. 440,834 [38.43%]`, all one white color on a solid dark background. Crop only that text line, not the bar. Ignore the `EXP.` label. Also read the level number (bottom-left, `LV. 59`).
2. **Mesos (on hold, see §9): the system notification stack in the bottom-right corner.** Lines read `You have gained mesos (+15)`. The newest line appears at the bottom; older lines move up and fade. This text sits directly over map art, so the background varies by map. Lines like `You received EXP (+78)` and `Bonus EXP for PARTY (+23)` also appear there. **Decided:** only meso lines are counted; EXP comes from the EXP bar text alone. Other lines are recognised by their opening words (amount not read) so they can anchor stack alignment.

## 4. Reading text: template matching, not general OCR

The game uses a fixed bitmap font. For each region: crop → binarize by brightness → segment characters by column gaps → match against learned templates.

- Calibration teaches the font: the user drags a box around the EXP text, then types what it currently shows (e.g. `440834 38.43`). Slice the glyphs and save them as templates at the user's actual scale. Same for punctuation (`,` `.` `[` `]` `%` `(` `+` `)`).
- For notifications, match the fixed prefix `You have gained mesos (+` as one whole-image template, then read only the digits. Binarization must handle varied map backgrounds and fading lines.
- The parser should also report each notification line's brightness ("freshness"). The stats engine uses it to tell a repeated amount apart from the same line seen again (see §6).
- Store calibration (window id/title, region rects relative to the game window, templates) as small local files in the app data dir.
- **Decided (M3, replaces the typed calibration above):** calibration is automatic. The game window is the largest one mentioning MapleStory that isn't a launcher (the Nexon launcher has several, one screen-sized and hidden), preferring visible windows. The EXP line is found anywhere in the window by its layout (a `[` mirroring the final `]`, a tiny `.` fifth from the end; the taller `EXP.` label is excluded), and the level as the orange tiles on the same row, just left of it. EXP digits are learned with nothing typed: glyphs that look alike are grouped, the layout `N,NNN[PP.PP%]` read from the right identifies the punctuation, and the digits are the one assignment for which EXP ÷ percent gives the same level max across ≥4 distinct readings. This needs a sharp capture (a direct window capture draws each glyph identically); it fails on the blurry grinding-01 video. Level digits are read by their blocky seven-segment shape, so unseen digits after a level-up still read. Untaught EXP digits keep being learned in the background. Saved as `calibration.json` in the app data dir; redone when the window's title/owner, scale or size changes. The manual flow (drag boxes, type the values) stays in the calibration window as a fallback.
- **Decided (M4, replaces learning as the default):** the EXP font is built in and read by shape. It's a 5×7 pixel font with 1-pixel strokes (read off windowed captures; `5` off fullscreen-02). Each digit is shrunk onto the 5×7 grid, area-averaged, and matched by correlation; `1`, the brackets, `%`, `,` and `.` are told apart by size, and a bracket's side by position. Fullscreen is why: macOS can stretch the game by a non-whole factor (1920×1080 on 3836×2154 is 1.998×) and the game scales its UI up smoothly, so no two copies of a digit are pixel-identical (in fullscreen-02 two `4`s match less than an `8` and a `9`) and learning can't group them. Soft text binarizes at Otsu's split but with lower glyph cores (`ExpInk::Soft`); the bar search tries Otsu's first and keeps whichever box reads by shape. Calibration is done as soon as the EXP box reads; learning from kills only runs if it doesn't.

## 5. Capture loop

- Capture only while recording: the EXP region at ~2 fps, the notification region at ~5 fps. Capture just the sub-rectangles when the API allows it.
- Reject a reading unless it's self-consistent and two consecutive reads agree. Skip unreadable frames (menus, tooltips, Cash Shop, loading) rather than treating them as zero.
- No game window → Start disabled, with "MapleStory not detected" shown. Window lost mid-session → auto-pause.

## 6. Stats engine

Pure Rust, no I/O, no clock (timestamps are passed in), heavily unit tested. Lives in `crates/battle-core/src/stats/`.

- **Start:** take a baseline reading (level, exp, percent).
- **EXP up, same level:** add the delta.
- **Level up:** add (old level max − old exp) + new exp. Prefer a static level→EXP table for Classic/pre-Big Bang if one can be sourced reliably; otherwise derive max as exp ÷ percent and note the rounding error (worst at low percent). **Decided:** derived for now, using the highest-percent reading seen at each level. A table can be plugged in once it's validated against real readings. A jump of several levels between reads adds the full max of each skipped level when known; otherwise it's flagged approximate.
- **EXP down, same level (death):** add nothing, re-baseline.
- **Level down:** treat as a misread and ignore.
- **Mesos:** count each new notification line exactly once. Each frame, read the stack as an ordered list of lines and align it with the previous frame's list (find the upward shift). Only lines new at the bottom are counted. Two identical consecutive lines (`+15`, `+15`) must count twice. **Decided:** a line can only fade, never brighten, so a brighter match means a different line. Lines already on screen when recording starts or resumes are not counted. **Decided (from grinding-01):** reads are too noisy to require two identical whole stacks (one kill adds 2–4 lines at once, the top line over map art is often lost). The stack is anchored at the bottom, each line is tracked across frames, and a meso line counts once two consecutive reads agree on its amount.
- **Pause:** **Decided:** EXP and mesos gained while paused are not counted; resuming re-baselines.
- **Outputs:** battle duration (excluding paused time), EXP acquired, EXP/min, percent of the current level per minute (EXP/min ÷ the current level's max EXP), mesos acquired, mesos/min, time to next level (remaining EXP ÷ current rate), and a rolling last-5-minute rate. **Decided:** time to next level uses the rolling rate once 5 minutes have passed, the session rate before that.
- **States:** Idle → Recording ⇄ Paused → Stopped (results frozen) → Start New resets. **Decided:** "Start New Session" resets and starts recording in one click. Idle shows the previous session's results.

## 7. UI

One compact panel, ~300px wide. **The mockups in `docs/design/*.dc.html` are the source of truth for the look; their inline styles win over this section.** Use original artwork only, no Nexon assets.

- **Panel:** dark slate `#2b3139`, 2px `#8c939c` border, 12px radius, subtle drop shadow. Font: Nunito (bold/black weights), bundled locally.
- **Hover:** every button has a hover effect. The floating panel never has focus, so WebKit sends it no hover events; `src/hover.ts` asks the backend where the cursor is and sets `data-hover`, which the styles treat like `:hover`.
- **Header:** `BATTLE ANALYSIS` in white, heavy weight. Small square buttons: `?` (gray), settings/calibration gear (green `#6fa52e`, Idle only per the mockups), close `×` (orange `#e07a24`).
- **Stats box:** darker inset `#1c2127`. The top line shows level and percent with a thin green progress bar. Rows: Duration, EXP Acquired (with "per min", "per hour" (the rate so far × 60) and "% per min" sub-rows), Mesos Acquired (with a "per min" sub-row), Next Level. Labels white, main values yellow `#ffd23f`, sub-rows muted gray.

| State | Mockup | Specifics |
| --- | --- | --- |
| **Idle** | `Main.dc.html` | Shows the last session. Big green pill button "Start Analyzing" (`#79b534`). |
| **Recording** | `Recording.dc.html` | Red `REC` pill in the header. Round gray Pause button + big orange-red "Stop" button (`#e0662a`). |
| **Stopped** | `Stopped.dc.html` | Green `RESULTS` pill. Shows the level range (e.g. Lv. 59 → 60) and the paused time excluded. Green "Start New Session" button. |

**Decided:** Paused reuses the Recording layout, with a gray `PAUSED` pill and a Resume button. A `MOCK DATA` badge shows whenever the numbers come from the synthetic feed rather than the game.

## 8. Testing

- `fixtures/` holds real game screenshots (committed PNG crops) plus expected values for each, as JSON. See `fixtures/README.md` for the format.
- Parser tests run against fixtures with no game running.
- Stats engine tests use synthetic reading sequences: steady kills, level-up, death, pause, unreadable frames, duplicate meso lines, and bursts of 4+ meso lines between frames.

### Test footage

There's a gameplay recording at `fixtures/video/grinding-01.mov`. ffmpeg is installed. `fixtures/video/` and `fixtures/frames/` are gitignored and must never be committed. Not used in Milestone 1. From Milestone 2:

- Extract frames at 5 fps into `fixtures/frames/grinding-01/`.
- Pick ~10 representative frames, show the user each one's EXP text crop and notification crop, and ask them to confirm the values before saving them as committed PNG fixtures with expected-values JSON.
- Use the full frame sequence to test meso line alignment: the total counted mesos must match the pickups in the video, including duplicate amounts in a row. **On hold:** the reader and tracker work, but the clip's true pickup list was never confirmed (the tracker counts 2,498 mesos over 0–122 s).

## 9. Milestones

Stop after each and summarize for review.

1. **Scaffold + core logic** ✅: Tauri v2 project, `.gitignore`, Rust module layout (`capture`, `parse`, `stats`, `calibration`), the full stats engine with unit tests, and the UI rendering all three states from mock data. No capture yet.
2. **Parser** ✅ (EXP): binarize/segment/template-match for the EXP text and notification lines, tested against fixtures and the test footage. EXP reads every frame of grinding-01. Meso notification reading is done but on hold (see 5).
3. **Live capture + calibration** ✅: macOS `FrameSource`, Screen Recording permission flow, window picker, automatic calibration (manual fallback). Confirmed working on the user's machine.
4. **Floating panel** ✅: always visible over the fullscreen game without stealing focus. Fullscreen also needed the EXP font built in (see §4). Confirmed working on the user's machine.
5. **Mesos end-to-end + polish:** stack alignment wired to live capture, debug-crop mode, sessions saved to local history (JSON).
   **Decided:** history was done early (after M3): on Stop, `sessions/<startedAt>.json` in the app data dir holds start/stop dates (Unix ms), active and paused time, EXP gained, start and end readings, level-ups with dates, cumulative EXP at each active minute, the approximate flag, and `mesoGained` (null while on hold). Rates aren't stored. It feeds the session history window.
   **Decided (history window):** "Session history" on the panel (idle and stopped) opens a normal window: maps on the left, best EXP/hour first, and the selected map's rates and sessions on the right. Sessions with at least 5 minutes of active time count toward a rate; shorter ones are hidden behind a checkbox and show their own projected rate (`~`). A map with only shorter ones gets a rate projected from those, also marked `~`, and sorts after the others. Rates are total EXP over total time. The summary is computed in `battle_core::history`. `×` on a session deletes its file for good, after a confirmation.
   **Decided (map names):** every 3 s while recording, the window's top-left corner (40% x 20%) is read with macOS's built-in text recognition (Vision: offline, behind the `TextReader` trait), and the two lines under the minimap's title bar are the area and the map. It runs on its own thread, as the first read can take over a minute. A new map counts after two matching reads. Spellings one letter apart (`Transter Area`) are the same map, under the most common one; names differing in a digit aren't. A session's time and EXP are split between its maps (`maps` in the session file): time the minimap can't be read goes to the same map if that's what comes back, to the next map if it lasted up to a minute, else to "not recorded". Under a minute on a map isn't listed under it. The minimap has to be open and in its usual corner.
   **Decided (monsters):** every 6 s while recording, the whole window (in memory only) is read in overlapping tiles, since the tags are too small to read otherwise, and `Lv. N` tags with the name beside them are kept; everything else read is dropped. The game shows these tags only on monsters being fought, and player and pet tags have no level. Sightings are tallied per map (`monsters` in each map's entry): the most seen spelling and level win. The history window lists a map's monsters with at least 10% of its sightings. These are sightings, not kills, and other players' monsters count too. No pictures are saved.
   **Decided (monster edits):** clicking a monster in a map's list lets the user rename it, change its level, or remove it. Session files are left as they were: each correction (`map`, `from` name and level, `to` or none) is added to `monster-edits.json` in the app data dir and applied, in order, to that map's tallied list whenever the history is shown, so later sessions on the map get it too. A rename onto a monster already listed merges the two. "Undo changes" drops all of a map's corrections. The 10% cut is made after the corrections.

   **Decided (map and party edits):** unlike monster edits, these rewrite the session files, since they fix what a session was rather than a list. **Rename** beside a map's title renames it (area and name) in every session's stays under any spelling of it (`same_place`), and moves its monster corrections with it; a name of another map merges the two. A session's ✎ sets all its time to one known map and/or one party size (1–6); a session from before maps were read gets one stay for all of it first. There's no undo: edit again. The same form sets a session's `note` (up to 500 characters, shown under its row; empty removes it).

   **Decided (discarding):** a trash button beside Stop (recording or paused) and beside Start New Session (stopped) asks first, then throws the session away: one still going is never saved, and a stopped one is deleted from history (the app remembers which file it just saved). Either way the panel goes back to idle showing the session before it.
   **Decided (party size):** read from the same capture as the monsters. The party window's `PARTY LIST [n/6]`, if open, gives the size outright. Otherwise the party's HP bars are counted: white-bordered boxes about seven times as wide as they are tall, red from the left then dark, at least two stacked evenly (found by shape, not size, so fullscreen works). Neither on screen means solo. The first reading is taken at once, and a change counts after two in a row. Each map's time and EXP are split by party size (`party` in each map's entry, absent in older sessions), and the seconds before the first reading go with it. The history window rates each party size separately (EXP per hour only: a percent depends on the level, so the window shows none) and lists each session under the size it spent the most time in; time from before party sizes were read is "Not recorded".

**Mesos from the inventory (decided):** the notification stack is too noisy over map art (one kill adds 2–4 lines, top lines get lost) to trust, so it's no longer read live (the mock feed still uses it). The inventory should be open when a session starts, so the total it starts with is read. A whole-window scan runs right at Start, then every 2 s while the inventory hasn't been found (else with each monster scan, every 6 s), looking for an `ITEM INVENTORY` title (or part of it: `INVEN`, `VENTOR`). The area below the title (260 × 340 pt) is then read; once the total is found there, only its line (a line's height to spare above and below, about 30 ms to read) is captured and read every 0.5 s, until four reads in a row find nothing (closed or moved) or a scan finds the inventory elsewhere. The total is the lowest number drawn dark on a plain lighter ground: the box is white, or grey when the game fades the window, while item counts are white on the slots. Pieces read apart (`542` `·406`) are joined, and separators must fall every three digits. Two reads in a row must agree. **Mesos gained = the total now − the total at the start**, so spending takes it down, even below zero; per minute is that over active time. A change of more than half the total (and over 10,000) is held until read six times in a row, so a misread moment (part of the number hidden, read as `300`) never shows; once it holds, a fall is spending, and a rise means the start was misread, so the start moves up with it. The start is kept over pauses. Until the first total, the panel shows *Open inventory*, and the session saves `mesoGained: null`.

## 10. README

The README covers: what it tracks; how it works (read-only capture, nothing saved or sent); install and the Screen Recording permission; calibration; the disclaimer *"Not affiliated with or endorsed by Nexon. Read-only screen capture; no game memory access or input automation. Use at your own risk."*; the roadmap (Windows); and dev setup. License: MIT.
