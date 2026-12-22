//! The meso total at the bottom of the item inventory (`542,406` beside a
//! coin), read whenever the inventory is open. Text read by the OS; which
//! number is the total is told by where it is and what it's drawn on.

use crate::capture::{Frame, RectPx, TextBox};

/// The window's title as read: `ITEM INVENTORY`, `ITEM INVENTORT`, or in
/// part when the window is faded.
fn is_title(text: &str) -> bool {
    let t = text.to_uppercase();
    t.contains("INVEN") || t.contains("VENTOR")
}

/// Where the inventory window's title is, in the whole window's pixels, if
/// it's in the text read from these tiles.
pub fn inventory_title(tiles: &[(RectPx, Vec<TextBox>)]) -> Option<RectPx> {
    tiles.iter().find_map(|(tile, text)| {
        let b = text.iter().find(|b| is_title(&b.text))?;
        Some(RectPx { x: tile.x + b.x.max(0.0) as u32, y: tile.y + b.y.max(0.0) as u32, w: b.w as u32, h: b.h as u32 })
    })
}

/// The part of a `width`×`height` window below the inventory's title that
/// holds the meso total, at `scale`. The window is about 175 points wide and
/// the total about 275 points below the title; the margins allow for a bigger
/// inventory and a title read in part.
pub fn meso_region(title: RectPx, width: u32, height: u32, scale: f64) -> RectPx {
    let pt = |v: f64| (v * scale) as u32;
    let x = title.x.saturating_sub(pt(30.0));
    let y = title.y;
    RectPx { x, y, w: pt(260.0).min(width.saturating_sub(x)), h: pt(340.0).min(height.saturating_sub(y)) }
}

/// The meso total in the text read from `crop` (a [`meso_region`]): the lowest
/// number drawn dark on a plain lighter ground, the box being white, or grey
/// when the window is faded. Item counts are white on the slots, so they
/// never are.
/// Also where in `crop` it was read, for [`meso_line`].
pub fn pick_meso(text: &[TextBox], crop: &Frame) -> Option<(u64, TextBox)> {
    numbers(text)
        .into_iter()
        .filter_map(|b| Some((meso_amount(&b.text)?, b)))
        .filter(|(_, b)| dark_on_plain(crop, b))
        .max_by(|(_, a), (_, b)| a.y.total_cmp(&b.y))
}

/// Just the line of `region` (a [`meso_region`]) the total was read on, at
/// `found` within it, a line's height above and below to spare: a small read,
/// quick enough to repeat often while the inventory stays put.
pub fn meso_line(region: RectPx, found: &TextBox) -> RectPx {
    let h = found.h.max(1.0);
    let top = (found.y - h).max(0.0) as u32;
    let y = region.y + top.min(region.h);
    RectPx { x: region.x, y, w: region.w, h: ((h * 3.0) as u32).min(region.y + region.h - y) }
}

/// Marks read between groups of digits: `542·406`.
const SEPARATORS: &str = ",.·'`";

/// The numbers in `text`, pieces side by side on a line joined: a total is
/// often read as `542` and `·406`. Pieces split without a mark were split
/// at one.
fn numbers(text: &[TextBox]) -> Vec<TextBox> {
    let mut pieces: Vec<TextBox> = text
        .iter()
        .filter(|b| !b.text.trim().is_empty() && b.text.trim().chars().all(|c| c.is_ascii_digit() || SEPARATORS.contains(c)))
        .cloned()
        .collect();
    pieces.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut joined: Vec<TextBox> = Vec::new();
    for p in pieces {
        let next_to = joined.iter_mut().find(|j| {
            let gap = p.x - (j.x + j.w);
            (p.y - j.y).abs() < j.h.min(p.h) / 2.0 && gap > -j.h && gap < j.h
        });
        match next_to {
            Some(j) => {
                let mark = !SEPARATORS.contains(j.text.trim().chars().last().unwrap_or(','))
                    && !SEPARATORS.contains(p.text.trim().chars().next().unwrap_or(','));
                j.text = format!("{}{}{}", j.text.trim(), if mark { "," } else { "" }, p.text.trim());
                let right = (j.x + j.w).max(p.x + p.w);
                (j.y, j.h) = (j.y.min(p.y), j.h.max(p.h));
                j.w = right - j.x;
            }
            None => joined.push(p),
        }
    }
    joined
}

/// `542,406` → 542406. Separators must fall every three digits, so a misread
/// that drops or adds a digit isn't taken.
fn meso_amount(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit() || SEPARATORS.contains(c)) {
        return None;
    }
    let groups: Vec<&str> = t.split(|c| SEPARATORS.contains(c)).collect();
    let ok = groups[0].len() <= 3 && !groups[0].is_empty() && groups[1..].iter().all(|g| g.len() == 3);
    let ok = ok || groups.len() == 1 && t.len() <= 3;
    if !ok {
        return None;
    }
    groups.concat().parse().ok().filter(|n| *n <= 10_000_000_000)
}

/// The digits in box `b` are dark on a plain ground lighter than them: most
/// of the box is the ground, the digits well below it and nothing well above.
/// Holds however faded the window is; white item counts on a grey slot have
/// their white above the ground, and white on a dark slot has it below.
fn dark_on_plain(frame: &Frame, b: &TextBox) -> bool {
    let (x0, y0) = (b.x.max(0.0) as u32, b.y.max(0.0) as u32);
    let (x1, y1) = (((b.x + b.w) as u32).min(frame.width), ((b.y + b.h) as u32).min(frame.height));
    if x1 <= x0 || y1 <= y0 {
        return false;
    }
    let mut luma: Vec<u8> = (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| {
            let p = frame.pixel(x, y);
            ((u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10) as u8
        })
        .collect();
    luma.sort_unstable();
    let at = |q: usize| i32::from(luma[(luma.len() - 1) * q / 100]);
    let (ink, ground, top) = (at(5), at(50), at(98));
    ground >= 110 && ground - ink >= 50 && top - ground <= 30
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_amounts_only_with_separators_in_place() {
        assert_eq!(meso_amount("542,406"), Some(542_406));
        assert_eq!(meso_amount("1.234.567"), Some(1_234_567));
        assert_eq!(meso_amount("800"), Some(800));
        assert_eq!(meso_amount("0"), Some(0));
        assert_eq!(meso_amount("542·406"), Some(542_406));
        for bad in ["54,2406", "5424,06", "542406", "", "1,23", "LV. 36", ",406"] {
            assert_eq!(meso_amount(bad), None, "{bad}");
        }
    }

    #[test]
    fn joins_a_total_read_in_pieces() {
        let b = |text: &str, x: f32| TextBox { text: text.into(), x, y: 578.0, w: 40.0, h: 20.0 };
        for (pieces, total) in [(vec![b("542", 294.0), b("·406", 334.0)], "542·406"), (vec![b("406", 340.0), b("542", 294.0)], "542,406")] {
            let joined = numbers(&pieces);
            assert_eq!(joined.len(), 1);
            assert_eq!(joined[0].text, total);
        }
        // Item counts in slots side by side stay apart.
        assert_eq!(numbers(&[b("800", 200.0), b("800", 344.0)]).len(), 2);
    }

    #[test]
    fn finds_the_title_in_window_pixels() {
        let tile = RectPx { x: 100, y: 50, w: 900, h: 480 };
        let b = TextBox { text: "ITEM INVENTORY".into(), x: 12.0, y: 8.0, w: 150.0, h: 18.0 };
        assert_eq!(inventory_title(&[(tile, vec![b])]), Some(RectPx { x: 112, y: 58, w: 150, h: 18 }));
        assert_eq!(meso_region(RectPx { x: 40, y: 10, w: 150, h: 18 }, 300, 2000, 2.0), RectPx { x: 0, y: 10, w: 300, h: 680 });
    }

    /// A 40×20 box: `ground` everywhere, with `digit` strokes on every 4th
    /// column, outlined in `outline` if given.
    fn box_of(ground: u8, digit: u8, outline: Option<u8>) -> Frame {
        let (w, h) = (40u32, 20u32);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let stroke = (4..16).contains(&y) && x % 4 == 1;
                let edge = (4..16).contains(&y) && (x % 4 == 0 || x % 4 == 2);
                let v = match (stroke, edge, outline) {
                    (true, _, _) => digit,
                    (_, true, Some(o)) => o,
                    _ => ground,
                };
                rgba.extend_from_slice(&[v, v, v, 255]);
            }
        }
        Frame { width: w, height: h, stride: w as usize * 4, rgba }
    }

    #[test]
    fn tells_the_total_box_from_item_counts_even_faded() {
        let b = TextBox { text: "542,406".into(), x: 0.0, y: 0.0, w: 40.0, h: 20.0 };
        // The total: black on white, and on the grey of a faded window.
        assert!(dark_on_plain(&box_of(255, 20, None), &b));
        assert!(dark_on_plain(&box_of(165, 80, None), &b));
        // Item counts: white outlined in black on a light slot, white on a dark one.
        assert!(!dark_on_plain(&box_of(205, 255, Some(10)), &b));
        assert!(!dark_on_plain(&box_of(40, 255, None), &b));
        // Nothing drawn.
        assert!(!dark_on_plain(&box_of(255, 255, None), &b));
    }

    #[test]
    fn narrows_to_the_line_of_the_total() {
        let region = RectPx { x: 100, y: 50, w: 520, h: 680 };
        let found = TextBox { text: "511,300".into(), x: 300.0, y: 600.0, w: 120.0, h: 24.0 };
        assert_eq!(meso_line(region, &found), RectPx { x: 100, y: 626, w: 520, h: 72 });
        // Near the bottom: cut at the region's edge.
        let low = TextBox { y: 670.0, ..found };
        assert_eq!(meso_line(region, &low), RectPx { x: 100, y: 696, w: 520, h: 34 });
    }
}
