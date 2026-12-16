# Fixtures

Real game footage used by the parser tests. Tests run with no game running.

## Committed: `<recording>/NNNN.*`

One set per recording, named after the frame number at 5 fps (frame N is at (N−1)/5 s):

- `NNNN.exp.png`, `NNNN.level.png`, `NNNN.notif.png`: crops of the EXP text, level digits and notification area.
- `NNNN.json`: expected values, confirmed by a person.

```json
{
  "source": "grinding-01",
  "frame": 465,
  "timeS": 92.8,
  "exp": { "level": 59, "exp": 422579, "pctHundredths": 3684 },
  "notifications": [
    { "kind": "meso", "amount": 15, "faded": true },
    { "kind": "exp", "amount": 8 },
    { "kind": "partyBonus", "amount": 2 },
    { "kind": "other", "text": "Jr. Necki Skin x1 earned. (Etc)" },
    { "kind": "unreadable", "note": "faded and covered by a monster" }
  ]
}
```

Notification lines are listed top to bottom.

`bar-0465.png` is the bottom status bar of frame 465 (video pixels 1260,1820 to 3400,1990), for finding the EXP text and level with no calibration. Its readings are the ones confirmed for `0465.json`. The streamer's overlay on the right shows a second LV/EXP readout, which the finder must ignore.

### grinding-01

A screen recording of a YouTube video of PixelParakeet's stream (Lv59 Assassin, Sleepy Dungeon), so the text is scaled by a non-integer factor and video-compressed: a harder case than a native capture. Only 0–122 s is used; after that the browser window moves.

### native-01

`bar.png`: the status bar cut from a macOS screenshot of the game window (Lv 33, EXP 117,832 [84.98%]). Unlike grinding-01 it's sharp, as a direct window capture is: each character is drawn identically.

### native-02

`bar.png`: the same, at Lv 34, EXP 27,066 [17.40%]. Its `4` (closed, slanted top) was once read as `8`.

### native-03

`bar.png`: the same, just after reaching Lv 36 (EXP 1,333 [0.68%]), with the character's name painted over. The first capture with a `6` in the level: its top bar curls down on the right, and without that it was too close to an `8` to read, so recording stalled at the level-up.

### native-04

`minimap.png`: the top-left corner of the same screenshot as native-03, with the minimap open (Kerning City Subway / Transfer Area).

### fullscreen-01

`bar.png`: the status bar cut from a macOS screenshot of the game in fullscreen (Lv 34, EXP 50,182 [32.26%]). The game draws 1920x1080 and macOS stretches it 1.998x to a 3836x2154 display with smoothing, so the text is soft: Otsu's split cuts its glyphs apart.

### fullscreen-02

`bar.png`: the same, after turning the macOS stretch off in the game's settings (Lv 34, EXP 69,035 [44.38%]). Each game pixel is now exactly 2x2, but the game still scales its UI up smoothly in fullscreen, so the text stays soft: two `4`s side by side match each other less than an `8` matches a `9`. It's also the first capture with a `5`.

## Never committed (gitignored)

- `video/`: gameplay recordings.
- `frames/`: crops extracted from them by `scripts/extract-crops.sh`. Tests that need these skip when they're missing.
