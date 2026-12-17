//! Finds monsters' tags (`Lv. 20` and `Stirge`, in two dark boxes side by side)
//! in text read off the game. The game only draws them on monsters being
//! fought. Player and pet tags have no level, so they never match.

use crate::capture::{RectPx, TextBox};
use crate::stats::{Monster, without_stray_capital};

/// Share of the window's height searched, from the top: above the status bar.
const SEARCHED: f64 = 0.85;
/// Text this small only reads in pieces of about this size, in points…
const TILE: (f64, f64) = (450.0, 240.0);
/// …overlapping by more than a long tag, so each is whole in one of them.
const OVERLAP: (f64, f64) = (150.0, 30.0);
/// Two finds closer than this (points) are one tag, read in two tiles.
const SAME_TAG: f64 = 12.0;

/// The pieces of a `width`×`height` px window capture to read, at `scale`.
pub fn monster_tiles(width: u32, height: u32, scale: f64) -> Vec<RectPx> {
    let height = (f64::from(height) * SEARCHED) as u32;
    let columns = spans(width, TILE.0 * scale, OVERLAP.0 * scale);
    let rows = spans(height, TILE.1 * scale, OVERLAP.1 * scale);
    rows.iter().flat_map(|&(y, h)| columns.iter().map(move |&(x, w)| RectPx { x, y, w, h })).collect()
}

/// Equal overlapping `(start, length)` spans covering `total`.
fn spans(total: u32, size: f64, overlap: f64) -> Vec<(u32, u32)> {
    let total_f = f64::from(total);
    let n = ((total_f - overlap) / (size - overlap)).ceil().max(1.0);
    let len = ((total_f + overlap * (n - 1.0)) / n).ceil().min(total_f);
    (0..n as u32)
        .map(|i| {
            let start = (f64::from(i) * (len - overlap)).round().min(total_f - len) as u32;
            (start, (len as u32).min(total - start))
        })
        .collect()
}

/// The monsters in the text read from each tile, once per tag on screen.
pub fn find_monsters(tiles: &[(RectPx, Vec<TextBox>)], scale: f64) -> Vec<Monster> {
    let mut found: Vec<(f64, f64, Monster)> = Vec::new();
    for (tile, text) in tiles {
        for b in text {
            let Some((level, rest)) = level_tag(&b.text) else { continue };
            // The name follows in the same line of text, or in the next box.
            let (name, end) = match monster_name(rest) {
                Some(name) => (name, b),
                None => match text.iter().filter(|o| beside(b, o)).find_map(|o| Some((monster_name(&o.text)?, o))) {
                    Some(found) => found,
                    None => continue,
                },
            };
            // Cut off by the tile's edge: whole in the next tile.
            if end.x + end.w > tile.w as f32 - 3.0 {
                continue;
            }
            let at = (f64::from(tile.x) + f64::from(b.x), f64::from(tile.y) + f64::from(b.y));
            let near = SAME_TAG * scale;
            if !found.iter().any(|(x, y, _)| (x - at.0).abs() < near && (y - at.1).abs() < near) {
                found.push((at.0, at.1, Monster { name, level, seen: 1 }));
            }
        }
    }
    found.into_iter().map(|(_, _, m)| m).collect()
}

fn beside(tag: &TextBox, o: &TextBox) -> bool {
    let gap = o.x - (tag.x + tag.w);
    (o.y - tag.y).abs() < tag.h && gap > -tag.h * 0.5 && gap < tag.h
}

/// `Lv. 20 …` → `(20, "…")`. The tiny `v.` is often read as `,` `w,` or `v,`.
fn level_tag(text: &str) -> Option<(u32, &str)> {
    let rest = text.trim().strip_prefix(['L', 'l', 'I'])?;
    let digits_at = rest.find(|c: char| c.is_ascii_digit())?;
    let mark = &rest[..digits_at];
    if mark.is_empty() || mark.len() > 4 || !mark.chars().all(|c| "vVwWyY.,: ".contains(c)) {
        return None;
    }
    let rest = &rest[digits_at..];
    let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let digits = &rest[..end];
    // The edge between the boxes reads as a `1` after the level.
    let digits = if digits.len() == 3 { digits.strip_suffix('1').unwrap_or(digits) } else { digits };
    let level = digits.parse().ok().filter(|l| (1..=200).contains(l))?;
    Some((level, &rest[end..]))
}

/// A monster's name, if `text` can be one: `Stirge`, `Jr. Necki`.
fn monster_name(text: &str) -> Option<String> {
    let text = text.trim_matches(|c: char| !c.is_alphabetic());
    let ok = text.chars().all(|c| c.is_alphabetic() || " .'-".contains(c));
    let letters = text.chars().filter(|c| c.is_alphabetic()).count();
    let capital = text.chars().next().is_some_and(char::is_uppercase);
    (ok && capital && letters >= 3 && text.len() <= 30).then(|| text.split_whitespace().map(without_stray_capital).collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TILE: RectPx = RectPx { x: 1000, y: 800, w: 900, h: 480 };

    fn b(text: &str, x: f32, y: f32, w: f32, h: f32) -> TextBox {
        TextBox { text: text.into(), x, y, w, h }
    }

    fn read(boxes: Vec<TextBox>) -> Vec<(String, u32)> {
        find_monsters(&[(TILE, boxes)], 2.0).into_iter().map(|m| (m.name, m.level)).collect()
    }

    #[test]
    fn reads_tags_as_the_live_game_gave_them() {
        for text in ["L,20 Stirge", "Lv, 201 Stirge", "Lv,20 Stirge", "Lv, 201Stirge", "Lw,20 Stirge", "Lv. 20 Stirge"] {
            assert_eq!(read(vec![b(text, 400.0, 300.0, 123.0, 31.0)]), vec![("Stirge".into(), 20)], "{text}");
        }
        // The two boxes read separately.
        let split = vec![b("LV, 20", 420.0, 390.0, 52.0, 20.0), b("Stirge", 475.0, 392.0, 67.0, 22.0)];
        assert_eq!(read(split), vec![("Stirge".into(), 20)]);
        // The box's edge read as a capital in front.
        assert_eq!(read(vec![b("Lv. 27 TEvil Eye", 400.0, 300.0, 140.0, 31.0)]), vec![("Evil Eye".into(), 27)]);
    }

    #[test]
    fn other_text_is_not_a_monster() {
        for text in ["Exceed", "Snail", "LES4UHE", "LV.", "Lv. 36", "L36 thief LF party", "Lv. 30+ only @me", "Level 20 Stirge", "Lv. 20 st"] {
            assert!(read(vec![b(text, 400.0, 300.0, 123.0, 31.0)]).is_empty(), "{text}");
        }
        // A level tag whose neighbour is too far away.
        assert!(read(vec![b("Lv. 20", 100.0, 300.0, 52.0, 20.0), b("Exceed", 300.0, 300.0, 80.0, 22.0)]).is_empty());
    }

    #[test]
    fn a_tag_in_two_tiles_counts_once() {
        let next = RectPx { x: 1600, ..TILE };
        let tiles = [
            (TILE, vec![b("Lv. 20 Stirge", 650.0, 300.0, 123.0, 31.0), b("Lv. 20 Stirge", 100.0, 300.0, 123.0, 31.0)]),
            (next, vec![b("Lv. 20 Stirge", 51.0, 301.0, 123.0, 31.0)]),
        ];
        assert_eq!(find_monsters(&tiles, 2.0).len(), 2);
    }

    #[test]
    fn a_name_cut_by_the_tile_is_left_to_the_next_one() {
        assert!(read(vec![b("Lv. 20 Stir", 800.0, 300.0, 99.0, 31.0)]).is_empty());
    }

    #[test]
    fn tiles_cover_the_window_and_overlap_by_a_tag() {
        for (w, h, scale) in [(2732, 1592, 2.0), (3836, 2154, 2.0), (800, 600, 1.0), (300, 200, 1.0)] {
            let tiles = monster_tiles(w, h, scale);
            let (right, bottom) = tiles.iter().fold((0, 0), |(r, b), t| (r.max(t.x + t.w), b.max(t.y + t.h)));
            assert_eq!(right, w);
            assert!(bottom <= h && bottom + 2 >= (f64::from(h) * SEARCHED) as u32, "{bottom} of {h}");
            for pair in tiles.windows(2).filter(|p| p[0].y == p[1].y) {
                assert!(f64::from(pair[0].x + pair[0].w - pair[1].x) >= OVERLAP.0 * scale - 2.0);
            }
        }
    }
}
