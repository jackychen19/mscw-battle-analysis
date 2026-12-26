# Battle Analysis

A small floating panel for **MapleStory Classic World** that tracks how much EXP and how many mesos you earn per minute while grinding, in the spirit of the in-game *Battle Analysis* window.

> **Not affiliated with or endorsed by Nexon. Read-only screen capture; no game memory access or input automation. Use at your own risk.**

> **Status:** early development. EXP tracking from live macOS capture works, with automatic calibration and a floating panel that stays over the fullscreen game (Milestone 4); mesos are read from the item inventory. See [Roadmap](#roadmap).

## What it tracks

| Stat | How |
| --- | --- |
| Battle duration | Recording time, excluding pauses |
| EXP acquired, EXP / min | From the `EXP. 440,834 [38.43%]` line above the EXP bar, plus the level |
| Mesos acquired, mesos / min | From the meso total at the bottom of the item inventory, whenever it's open |
| Last-5-minute rates | Rolling window over active time |
| Time to next level | Remaining EXP ÷ current rate |

The results view shows your level range (e.g. Lv. 59 → 60) and how much paused time was excluded.

The panel floats above the game, fullscreen included, and never takes keyboard focus, so clicking Start or Pause doesn't interrupt your play. It has no Dock icon; close it with ×.

## How it works

Battle Analysis reads **only the pixels of the game window**, the same way a screen recorder does:

1. While you're recording, it captures two small regions of the game window: the EXP text (about 2×/s) and the notification area (about 5×/s).
2. The game draws its text in a small fixed pixel font, and Battle Analysis has that font built in. Instead of general OCR, each region is split into characters and each one is matched by its shape. A little blur, like a fullscreen game stretched to fit your display, doesn't get in the way.
3. A reading only counts when it's self-consistent (EXP agrees with percent) and two consecutive frames agree. Frames that can't be read, such as menus, tooltips, the Cash Shop or loading screens, are skipped rather than treated as zero.
4. Leveling up adds the rest of the old level plus the EXP into the new one. Dying (EXP going down) adds nothing. Have the item inventory open when you press Start: its meso total is what the session starts with, and Mesos Acquired is the total now minus that, so spending takes it down. Until it's read the panel says *Open inventory*. It's found within about 2 seconds, and while the inventory stays open the total is read twice a second.

**Privacy:** Frames are processed in memory and discarded. Nothing is saved to disk except your calibration, your session history (numbers, map names and monster names, see below), and small cropped text regions if you turn on the off-by-default debug mode. The app makes **no network connections**: fonts are bundled and everything stays on your machine.

**What it never does:** read or write game memory, inject into the game process, or send any keyboard/mouse input.

## Install

> Pre-built releases are not available yet. Build from source (see [Development](#development)).

### Screen Recording permission (macOS)

macOS requires permission before any app can capture another app's window:

1. Open the calibration window (the green ⚙ button) and click **Ask for permission**. macOS will prompt for Screen Recording access.
2. If it doesn't, click **Open System Settings** (Privacy & Security → Screen Recording) and enable **Battle Analysis**.
3. Quit and reopen the app.

Capture uses ScreenCaptureKit screenshots of just the text regions, which needs **macOS 14 (Sonoma) or later**.

## Calibration

There's nothing to set up: with the game open, Battle Analysis calibrates itself.

1. It finds the MapleStory window, then the EXP text and the level on the status bar at the bottom.
2. It reads the EXP digits with the game's font built in, so it's ready as soon as the EXP bar is found, windowed or fullscreen. The level's blocky digits are read by their shape the same way, so a level-up to digits it hasn't shown yet still reads.

If the EXP text ever doesn't match the built-in font, it falls back to learning the digits from your screen. The EXP line always has the same layout (`422,579[36.84%]`), so the brackets, `%`, `.` and `,` are known from where they sit, and the digits are the one assignment for which EXP ÷ percent comes out the same across readings. A few kills give it enough different readings; the panel shows *Learning the game's font* until it's done.

If it can't find the EXP bar, the calibration window (green ⚙ button) has a manual fallback: drag boxes around the EXP text and the level, type what they show, and click **Learn**.

**Start Analyzing** stays disabled until the game window is found and calibrated. If the window goes away mid-session, recording pauses automatically.

Calibration is saved locally in the app's data directory (`calibration.json`). It's redone automatically if you resize the game window or change display scaling.

## Session history

When you stop a session, its numbers are saved as one small JSON file in the app's data directory, under `sessions/` (on macOS, `~/Library/Application Support/com.jackychen.battleanalysis/sessions/`). Each file holds:

- start and stop time, active time and paused time
- EXP gained, and the level/EXP/percent at the start and end
- each level-up and when it happened
- EXP gained at the end of every active minute, so any stretch's rate can be worked out later
- whether a level-up's EXP was estimated
- the maps you were on, with the time and EXP on each, and the names and levels of monsters fought there
- how many were in your party (solo, 2 people, …), with the time and EXP in each party size

Rates aren't stored, since they follow from these. Mesos are left empty if the inventory was never open. Sessions shorter than 10 seconds of active time, and sessions from the mock feed, aren't saved.

To look back at them, click **Session history** on the panel while no session is running. It shows EXP per hour, overall, per map and per party size, counting only 5 minutes or more at a time. Until a map has that, its rate is projected from what there is and marked `~`. The `×` beside a session deletes it for good. Click a monster under a map to fix a misread name or level, or to remove it; **Undo changes** puts that map's list back as it was read. The fix also applies to sessions you record there later. **Rename** beside a map's title fixes its name in every session (renaming it to another map's name puts the two together). The ✎ beside a session moves it to another map, sets its party size, or adds a note (shown under it).

Party size comes from the party's HP bars (the small box of names and red bars shown while you're in a party) or from the party window's `PARTY LIST [2/6]`, whichever is on screen; with neither, you're solo. Each map's history shows EXP per hour for each party size. If **Display HP** is unticked in the party window and the window is closed, a party looks solo.

Maps are read from the minimap, so keep it open in the top-left corner. If it's closed, the session is saved as *Map not recorded*. The name is read on your Mac with macOS's own text recognition. The first time, macOS can take a minute or two to get that ready; EXP is tracked meanwhile.

## Roadmap

- [x] **M1**: Project scaffold, stats engine with tests, UI on mock data
- [x] **M2**: Bitmap-font parser for EXP and notification text, tested against real screenshots
- [x] **M3**: Live macOS capture (ScreenCaptureKit), permission flow, window picker, automatic calibration
- [x] **M4**: Floating panel that stays above the fullscreen game without stealing focus
- [ ] **M5**: Mesos end-to-end, debug-crop mode, local session history
- [ ] **Windows** support (Windows.Graphics.Capture). Capture and floating-window code already sit behind traits, and display scale (125% / 150%) is never hardcoded.
- [ ] Static level → EXP table for Classic World (currently each level's max EXP is derived from EXP ÷ percent; see below)

### Accuracy note: level-ups

Until a verified level table is bundled, the EXP needed for a level is estimated as `exp ÷ percent` from the highest-percent reading seen at that level. The percent has two decimals, so the estimate is off by roughly `0.005 / percent`: about ±0.01% when based on a 38% reading, but up to ±0.5% when based on a 1% reading. This only affects the "rest of the old level" part of a level-up.

## Development

Prerequisites: macOS with Xcode Command Line Tools, [Rust](https://rustup.rs) (stable), Node.js 20+.

```sh
npm install
npm run tauri dev        # run the app on live capture; BATTLE_MOCK=1 npm run tauri dev for the synthetic feed
npm run dev              # UI only, in a browser, with mock data; ?mock=idle|recording|paused|stopped|empty, ?game=none|learning, ?window=calibrate
npm run lint             # ESLint (fails on warnings)
npm run typecheck        # TypeScript
cargo test               # Rust tests (stats engine and core)
cargo clippy --workspace --all-targets -- -D warnings
```

### Layout

```
crates/battle-core/   Pure Rust, no OS or I/O: stats engine, parser, calibration types, FrameSource trait
src-tauri/            Tauri app: commands, OS-specific capture and floating-window implementations
src/                  React + TypeScript panel
docs/design/          Panel mockups (*.dc.html); their inline styles define the panel's look
fixtures/             Committed test screenshots + expected values (video/ and frames/ are gitignored)
```

## License

[MIT](LICENSE)
