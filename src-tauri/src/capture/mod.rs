//! Per-OS [`FrameSource`] implementations. Only macOS for now; other
//! platforms get a stub that finds no windows.

use battle_core::capture::{Frame, FrameSource, TextReader};
use battle_core::parse::{find_monsters, monster_tiles};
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

/// Monsters being fought, read off a capture of the whole window. Takes about
/// a second.
pub fn read_monsters(reader: &mut dyn TextReader, frame: &Frame, scale: f64) -> Result<Vec<Monster>, String> {
    let tiles: Vec<_> = monster_tiles(frame.width, frame.height, scale)
        .into_iter()
        .map(|tile| Ok((tile, reader.read_text(&frame.crop(tile))?)))
        .collect::<Result<_, String>>()?;
    Ok(find_monsters(&tiles, scale))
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
