//! Reading the EXP text by shape, with nothing learned, on real captures.

mod common;

use battle_core::calibration::find_regions;
use battle_core::capture::{Frame, RectPt};
use battle_core::parse::{ExpInk, ExpReader};

/// Status bars cut from screenshots: the ink the bar search should settle on,
/// the EXP text and the level they show.
const BARS: [(&str, ExpInk, (u64, u32), u32); 5] = [
    // Windowed: sharp, each game pixel exactly 2x2.
    ("native-01", ExpInk::Otsu, (117_832, 8498), 33),
    ("native-02", ExpInk::Otsu, (27_066, 1740), 34),
    // Just leveled up: the first capture with a 6 in the level.
    ("native-03", ExpInk::Otsu, (1_333, 68), 36),
    // Fullscreen, stretched 1.998x to the display and smoothed.
    ("fullscreen-01", ExpInk::Soft, (50_182, 3226), 34),
    // Fullscreen at exactly 2x, the game's own UI still scaled up smoothly.
    ("fullscreen-02", ExpInk::Soft, (69_035, 4438), 34),
];

#[test]
fn reads_the_exp_text_by_shape_on_every_capture() {
    for (name, ink, exp, level) in BARS {
        let bar = common::load_png(&common::fixtures_dir().join(name).join("bar.png"));
        let area = RectPt { x: 0.0, y: 0.0, w: f64::from(bar.width), h: f64::from(bar.height) };
        let regions = find_regions(&bar, area, 1.0).unwrap_or_else(|| panic!("{name}: EXP text and level"));
        assert_eq!(regions.ink, ink, "{name}");
        // Nothing taught: both are read by shape.
        let reader = ExpReader { ink: regions.ink, ..ExpReader::default() };
        assert_eq!(reader.read_exp(&bar.crop(regions.exp_text.to_px(1.0))), Some(exp), "{name}");
        assert_eq!(reader.read_level(&bar.crop(regions.level.to_px(1.0))), Some(level), "{name}");
    }
}

/// A sharp 2x capture as a fullscreen game would draw it: back to game pixels,
/// then scaled up again with linear smoothing.
fn smoothed(sharp: &Frame) -> Frame {
    let (w, h) = (sharp.width as usize / 2, sharp.height as usize / 2);
    let game = |x: usize, y: usize, c: usize| f32::from(sharp.rgba[y * 2 * sharp.stride + x * 2 * 4 + c]);
    let mut rgba = Vec::with_capacity(w * h * 16);
    for y in 0..h * 2 {
        for x in 0..w * 2 {
            let at = |v: usize, n: usize| {
                let v = ((v as f32 + 0.5) / 2.0 - 0.5).clamp(0.0, (n - 1) as f32);
                (v as usize, (v as usize + 1).min(n - 1), v.fract())
            };
            let ((x0, x1, fx), (y0, y1, fy)) = (at(x, w), at(y, h));
            for c in 0..4 {
                let row = |y| game(x0, y, c) * (1.0 - fx) + game(x1, y, c) * fx;
                rgba.push((row(y0) * (1.0 - fy) + row(y1) * fy).round() as u8);
            }
        }
    }
    Frame { width: w as u32 * 2, height: h as u32 * 2, stride: w * 8, rgba }
}

#[test]
fn reads_the_level_when_smoothed() {
    for name in ["native-01", "native-02", "native-03"] {
        let level = BARS.iter().find(|b| b.0 == name).unwrap().3;
        let bar = smoothed(&common::load_png(&common::fixtures_dir().join(name).join("bar.png")));
        let area = RectPt { x: 0.0, y: 0.0, w: f64::from(bar.width), h: f64::from(bar.height) };
        let regions = find_regions(&bar, area, 1.0).unwrap_or_else(|| panic!("{name}: EXP text and level"));
        assert_eq!(ExpReader::default().read_level(&bar.crop(regions.level.to_px(1.0))), Some(level), "{name}");
    }
}
