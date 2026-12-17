//! How many are in the player's party, from what's on screen: the party's HP
//! bars (a small box with a name and a red bar per member, shown while in a
//! party) or the party window (`PARTY LIST [2/6]`). Neither on screen: solo.

use crate::capture::{Frame, RectPx, TextBox};

/// The most a party can hold.
pub const MAX_PARTY: u32 = 6;

/// Party members, counted from the party's HP bars: `None` without at least two
/// bars stacked as the game stacks them.
///
/// Each bar is a white-bordered box, about seven times as wide as it's tall,
/// red from the left as far as the member's HP goes and dark after it. Found by
/// shape, not size, so fullscreen's stretched and smoothed UI is found too.
pub fn count_party_bars(frame: &Frame) -> Option<u32> {
    let bars = find_bars(frame);
    let mut best = 0;
    for (i, first) in bars.iter().enumerate() {
        let mut chain = vec![first];
        for b in &bars[i + 1..] {
            let last = chain[chain.len() - 1];
            let in_line = b.x0.abs_diff(first.x0) <= 3 && b.x1.abs_diff(first.x1) <= 3 && b.h.abs_diff(first.h) <= 2;
            let pitch = b.y - last.y;
            let even = chain.len() < 2 || pitch.abs_diff(chain[1].y - chain[0].y) <= 3;
            if in_line && even && pitch * 10 >= first.h * 13 && pitch <= first.h * 3 {
                chain.push(b);
            }
        }
        best = best.max(chain.len() as u32);
    }
    (best >= 2).then_some(best.min(MAX_PARTY))
}

#[derive(Clone, Copy, Debug)]
struct Bar {
    /// The top white border's row and ends, and the height to the bottom one.
    y: u32,
    x0: u32,
    x1: u32,
    h: u32,
}

fn white(p: [u8; 4]) -> bool {
    p[0].min(p[1]).min(p[2]) >= 200
}

/// Top to bottom.
fn find_bars(frame: &Frame) -> Vec<Bar> {
    let runs = white_runs(frame);
    let mut bars: Vec<Bar> = Vec::new();
    for (i, &(y, x0, x1)) in runs.iter().enumerate() {
        let w = x1 - x0;
        // Thick borders: one bar per border, from its top row.
        if bars.iter().any(|b| b.x0.abs_diff(x0) <= 3 && y >= b.y && y <= b.y + b.h + 3) {
            continue;
        }
        let bottom = runs[i + 1..].iter().take_while(|r| r.0 <= y + w / 4).find(|&&(by, bx0, bx1)| {
            let h = by - y;
            h * 11 >= w && h * 5 <= w && bx0.abs_diff(x0) <= 3 && bx1.abs_diff(x1) <= 3
        });
        if let Some(&(by, ..)) = bottom
            && is_hp_fill(frame, y, by, x0, x1)
        {
            bars.push(Bar { y, x0, x1, h: by - y });
        }
    }
    bars
}

/// Rows' runs of white at least this long, `(y, start, end)`, top to bottom.
const MIN_RUN: u32 = 30;

fn white_runs(frame: &Frame) -> Vec<(u32, u32, u32)> {
    let mut runs = Vec::new();
    for y in 0..frame.height {
        let mut start = None;
        for x in 0..=frame.width {
            let on = x < frame.width && white(frame.pixel(x, y));
            match (on, start) {
                (true, None) => start = Some(x),
                (false, Some(s)) => {
                    if x - s >= MIN_RUN {
                        runs.push((y, s, x));
                    }
                    start = None;
                }
                _ => {}
            }
        }
    }
    runs
}

/// Halfway between the borders: red from the left, then dark.
fn is_hp_fill(frame: &Frame, top: u32, bottom: u32, x0: u32, x1: u32) -> bool {
    let y = (top + bottom) / 2;
    let margin = ((bottom - top) / 6).max(2);
    let (from, to) = (x0 + margin, x1.saturating_sub(margin));
    if to <= from + 10 {
        return false;
    }
    let kinds: Vec<Option<bool>> = (from..to)
        .map(|x| {
            let [r, g, b, _] = frame.pixel(x, y).map(u16::from);
            if r >= 110 && g * 2 < r && b * 2 < r {
                Some(true)
            } else if r.max(g).max(b) < 100 && r.abs_diff(b) < 30 && r.abs_diff(g) < 30 {
                Some(false)
            } else {
                None
            }
        })
        .collect();
    let n = kinds.len();
    let known = kinds.iter().flatten().count();
    let reds = kinds.iter().rposition(|k| *k == Some(true)).map_or(0, |i| i + 1);
    // Red, then dark: hardly any dark among the red, or red among the dark.
    let dark_in_red = kinds[..reds].iter().filter(|k| **k == Some(false)).count();
    let red_after = kinds[reds..].iter().filter(|k| **k == Some(true)).count();
    known * 100 >= n * 85 && dark_in_red * 10 <= reds.max(1) && red_after == 0
}

/// The party's size from the party window's title, `PARTY LIST [2/6]`, if it's
/// open. Text from tiles read off the window, as for monsters.
pub fn party_list_size(tiles: &[(RectPx, Vec<TextBox>)]) -> Option<u32> {
    tiles.iter().find_map(|(_, text)| {
        text.iter().find_map(|b| {
            // The title and the count may be read as one box or two in a line.
            let titled = |o: &TextBox| o.text.to_uppercase().contains("PARTY") && (o.y - b.y).abs() < b.h.max(o.h);
            let count = member_count(&b.text)?;
            text.iter().any(titled).then_some(count)
        })
    })
}

/// `[2/6]` (brackets often misread) → 2.
fn member_count(text: &str) -> Option<u32> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let at = compact.find("/6")?;
    let before = compact[..at].chars().last()?;
    let open = compact[..at].chars().rev().nth(1);
    let after = compact[at + 2..].chars().next();
    let bracket = |c: Option<char>| c.is_some_and(|c| "[]()|{}lI1".contains(c));
    let n = before.to_digit(10)?;
    (bracket(open) && bracket(after) && (1..=MAX_PARTY).contains(&n)).then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: RectPx = RectPx { x: 0, y: 0, w: 900, h: 480 };

    fn b(text: &str, x: f32, y: f32) -> TextBox {
        TextBox { text: text.into(), x, y, w: 10.0 * text.len() as f32, h: 22.0 }
    }

    #[test]
    fn reads_the_party_window_title() {
        for (boxes, n) in [
            (vec![b("PARTY LIST [2/6]", 100.0, 50.0)], Some(2)),
            (vec![b("PARTY LIST", 100.0, 50.0), b("[2/6]", 520.0, 52.0)], Some(2)),
            (vec![b("PARTY LIST", 100.0, 50.0), b("(4/6)", 520.0, 48.0)], Some(4)),
            (vec![b("PARTY LIST", 100.0, 50.0), b("[1/6]", 520.0, 52.0)], Some(1)),
            // Not the party window's.
            (vec![b("Quest Helper (0/5)", 100.0, 50.0)], None),
            (vec![b("[2/6]", 520.0, 52.0)], None),
            (vec![b("PARTY LIST", 100.0, 50.0), b("[2/6]", 520.0, 300.0)], None),
            (vec![b("LF party 3/6 need 1", 100.0, 50.0)], None),
        ] {
            assert_eq!(party_list_size(&[(TILE, boxes.clone())]), n, "{boxes:?}");
        }
    }

    /// A drawn party HP bar: black outline, 2px white border, `hp` of 100 red.
    fn draw_bar(f: &mut Frame, x: u32, y: u32, hp: u32) {
        let (w, h) = (130, 18);
        let mut set = |x: u32, y: u32, c: [u8; 3]| {
            let i = y as usize * f.stride + x as usize * 4;
            f.rgba[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        };
        for dy in 0..h + 4 {
            for dx in 0..w + 4 {
                let (px, py) = (x + dx, y + dy);
                let edge = dx < 2 || dy < 2 || dx >= w + 2 || dy >= h + 2;
                let border = dx < 4 || dy < 4 || dx >= w || dy >= h;
                let filled = dx.saturating_sub(4) < (w - 8) * hp / 100;
                set(px, py, if edge { [0; 3] } else if border { [255; 3] } else if filled { [0xc7, 0x2a, 0x16] } else { [0x40, 0x35, 0x3f] });
            }
        }
    }

    fn blank(w: u32, h: u32) -> Frame {
        Frame { width: w, height: h, stride: w as usize * 4, rgba: [0x81, 0x77, 0x77, 255].repeat((w * h) as usize) }
    }

    #[test]
    fn counts_stacked_bars_whatever_their_hp() {
        let mut f = blank(400, 400);
        for (i, hp) in [100, 55, 0, 7].into_iter().enumerate() {
            draw_bar(&mut f, 200, 40 + 34 * i as u32, hp);
        }
        assert_eq!(count_party_bars(&f), Some(4));
    }

    #[test]
    fn one_bar_or_bars_out_of_line_are_no_party() {
        let mut f = blank(500, 400);
        draw_bar(&mut f, 200, 40, 80);
        assert_eq!(count_party_bars(&f), None);
        draw_bar(&mut f, 60, 74, 80);
        draw_bar(&mut f, 200, 300, 80);
        assert_eq!(count_party_bars(&f), None);
    }
}
