//! Picks the map's name out of the text found in the top-left of the window.

use crate::capture::{RectPt, TextBox, WindowInfo};
use crate::stats::MapName;

/// Where the minimap's header is looked for: a share of the window, since a
/// fullscreen game scales its UI up. Wide enough for long names.
pub fn map_name_region(window: &WindowInfo) -> RectPt {
    RectPt { x: 0.0, y: 0.0, w: window.bounds.w * 0.4, h: window.bounds.h * 0.2 }
}

/// The two lines right below the minimap's title bar (`MINI MAP … WORLD`).
/// `None` unless the title bar and both lines are there, so a closed or
/// covered minimap never gives a wrong name.
pub fn pick_map_name(boxes: &[TextBox]) -> Option<MapName> {
    let header = boxes.iter().filter(|b| is_title(&b.text)).min_by(|a, b| a.y.total_cmp(&b.y))?;
    let mut below: Vec<&TextBox> = boxes.iter().filter(|b| b.y >= header.y + header.h * 0.8 && !is_title(&b.text)).collect();
    below.sort_by(|a, b| a.y.total_cmp(&b.y));
    let (i, area) = below.iter().enumerate().find(|(_, b)| has_name(&b.text))?;
    // Directly under the title bar, not somewhere else on screen.
    if area.y - (header.y + header.h) > area.h * 2.0 {
        return None;
    }
    // The second line starts at the same x, right under the first.
    let name = below[i + 1..].iter().find(|b| (b.x - area.x).abs() <= area.h * 0.5 && has_name(&b.text))?;
    if name.y - (area.y + area.h) > area.h * 0.5 {
        return None;
    }
    Some(MapName { area: clean(&area.text), name: clean(&name.text) })
}

/// `MINI MAP` or `WORLD`, allowing for a letter or two misread: they're drawn
/// in a tiny blocky font.
fn is_title(text: &str) -> bool {
    let letters: String = text.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    ["minimap", "world"].iter().any(|title| {
        letters.len() == title.len() && letters.bytes().zip(title.bytes()).filter(|(a, b)| a != b).count() <= 1
    })
}

fn has_name(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphanumeric()).count() >= 2
}

fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(text: &str, x: f32, y: f32, w: f32, h: f32) -> TextBox {
        TextBox { text: text.into(), x, y, w, h }
    }

    /// What macOS reads on native-04 (Kerning City Subway).
    fn subway() -> Vec<TextBox> {
        vec![
            b("MIn MAF", 2.0, 14.0, 86.0, 12.0),
            b("WORLO", 260.0, 10.0, 68.0, 19.0),
            b("Kerning City Subway", 92.0, 49.0, 243.0, 31.0),
            b("Transfer Area", 92.0, 82.0, 160.0, 22.0),
        ]
    }

    fn name(area: &str, name: &str) -> Option<MapName> {
        Some(MapName { area: area.into(), name: name.into() })
    }

    #[test]
    fn reads_the_two_lines_under_the_title() {
        assert_eq!(pick_map_name(&subway()), name("Kerning City Subway", "Transfer Area"));
    }

    #[test]
    fn other_text_on_screen_is_ignored() {
        let mut boxes = subway();
        boxes.insert(0, b("MapleStory", 600.0, 0.0, 90.0, 10.0));
        boxes.push(b("Exceed", 592.0, 84.0, 112.0, 20.0));
        boxes.push(b("Stirge", 92.0, 212.0, 60.0, 20.0));
        assert_eq!(pick_map_name(&boxes), name("Kerning City Subway", "Transfer Area"));
    }

    #[test]
    fn no_title_bar_means_no_map() {
        assert_eq!(pick_map_name(&subway()[2..]), None);
        assert_eq!(pick_map_name(&[]), None);
    }

    #[test]
    fn one_line_is_not_enough() {
        assert_eq!(pick_map_name(&subway()[..3]), None);
        // A collapsed minimap with unrelated text far below.
        let boxes = [b("MINI MAP", 2.0, 14.0, 86.0, 12.0), b("Some", 92.0, 150.0, 60.0, 20.0), b("Name", 92.0, 172.0, 60.0, 20.0)];
        assert_eq!(pick_map_name(&boxes), None);
    }
}
