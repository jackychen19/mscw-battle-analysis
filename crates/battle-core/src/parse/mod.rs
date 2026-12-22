//! Bitmap-font text reading: crop → binarize by brightness → segment glyphs
//! by column gaps → match against templates learned during calibration.
//!
//! Parsers produce [`crate::stats::ExpReading`] for the EXP line and a list of
//! [`crate::stats::Line`] (top → bottom) for the notification stack.

mod bitmap;
mod blocky;
mod exp;
mod exp_shape;
mod glyph;
mod gray;
mod inventory;
mod line;
mod map_name;
mod monster_tag;
mod notice;
mod party;
mod segment;
#[cfg(test)]
pub(crate) mod test_font;

pub use bitmap::Bitmap;
pub use blocky::read_blocky_digits;
pub use exp_shape::read_exp_by_shape;
pub use monster_tag::{find_monsters, monster_tiles};
pub use inventory::{inventory_title, meso_line, meso_region, pick_meso};
pub use party::{MAX_PARTY, count_party_bars, party_list_size};
pub use map_name::{map_name_region, pick_map_name};
pub use exp::{ExpInk, ExpReader, exp_line, exp_line_with, format_exp_text, level_line, parse_exp_text, parse_level_text};
pub use glyph::{DEFAULT_MIN_SCORE, GlyphSet, GlyphTemplate, LineRead, TeachError, similarity};
pub use gray::{Channel, Gray};
pub use line::{TextLine, words};
pub use notice::{NoticeReader, PREFIX_MIN_SCORE, PrefixTemplate, StackLayout};
pub use segment::{column_runs, row_runs};
