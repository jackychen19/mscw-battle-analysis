//! Per-OS [`FrameSource`] implementations. Only macOS for now; other
//! platforms get a stub that finds no windows.

use battle_core::capture::{Frame, FrameSource, TextReader};
use battle_core::capture::RectPx;
use battle_core::parse::{count_party_bars, find_monsters, inventory_title, meso_region, monster_tiles, party_list_size, pick_meso};
use battle_core::stats::Monster;
use serde::Serialize;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod macos_text;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Granted,
    Denied,
}

#[cfg(target_os = "macos")]
pub use macos::{permission, request_permission};

#[cfg(target_os = "macos")]
pub fn frame_source() -> Box<dyn FrameSource + Send> {
    Box::new(macos::MacFrameSource::default())
}

/// What's read off a capture of the whole window.
pub struct Scene {
    /// Monsters being fought.
    pub monsters: Vec<Monster>,
    /// How many are in the party, 1 for solo.
    pub party: u32,
    /// The meso total, if the item inventory is open, and where it was read.
    pub meso: Option<(u64, RectPx)>,
}

/// Reads the monsters being fought and the party's size off a capture of the
/// whole window. Takes about a second.
pub fn read_scene(reader: &mut dyn TextReader, frame: &Frame, scale: f64) -> Result<Scene, String> {
    let tiles: Vec<_> = monster_tiles(frame.width, frame.height, scale)
        .into_iter()
        .map(|tile| Ok((tile, reader.read_text(&frame.crop(tile))?)))
        .collect::<Result<_, String>>()?;
    // The party window says it outright; else the party's HP bars; neither is solo.
    let party = party_list_size(&tiles).or_else(|| count_party_bars(frame)).unwrap_or(1);
    let meso = match inventory_title(&tiles) {
        Some(title) => {
            let region = meso_region(title, frame.width, frame.height, scale);
            read_meso(reader, frame, region)?.map(|n| (n, region))
        }
        None => None,
    };
    Ok(Scene { monsters: find_monsters(&tiles, scale), party, meso })
}

/// The meso total in `region` of a capture of the whole window (see
/// [`meso_region`]), if it's there.
pub fn read_meso(reader: &mut dyn TextReader, frame: &Frame, region: RectPx) -> Result<Option<u64>, String> {
    let crop = frame.crop(region);
    Ok(pick_meso(&reader.read_text(&crop)?, &crop))
}

/// The OS's text recognition, if this platform has it.
pub fn text_reader() -> Option<Box<dyn TextReader>> {
    #[cfg(target_os = "macos")]
    return Some(Box::new(macos_text::VisionReader));
    #[cfg(not(target_os = "macos"))]
    None
}

#[cfg(not(target_os = "macos"))]
pub fn permission() -> Permission {
    Permission::Granted
}

#[cfg(not(target_os = "macos"))]
pub fn request_permission() -> Permission {
    Permission::Granted
}

#[cfg(not(target_os = "macos"))]
pub fn frame_source() -> Box<dyn FrameSource + Send> {
    Box::new(Unsupported)
}

#[cfg(not(target_os = "macos"))]
struct Unsupported;

#[cfg(not(target_os = "macos"))]
impl FrameSource for Unsupported {
    fn list_windows(&mut self) -> Result<Vec<battle_core::capture::WindowInfo>, battle_core::capture::CaptureError> {
        Ok(Vec::new())
    }

    fn select_window(&mut self, _: u64) -> Result<battle_core::capture::WindowInfo, battle_core::capture::CaptureError> {
        Err(battle_core::capture::CaptureError::WindowNotFound)
    }

    fn capture_region(&mut self, _: battle_core::capture::RectPt) -> Result<battle_core::capture::Frame, battle_core::capture::CaptureError> {
        Err(battle_core::capture::CaptureError::WindowNotFound)
    }
}
