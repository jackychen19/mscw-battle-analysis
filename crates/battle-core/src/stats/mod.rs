//! Session statistics: pure logic, no I/O, no clocks. Callers pass explicit
//! millisecond timestamps so every scenario is reproducible in tests.

mod engine;
mod filter;
mod level;
mod map_track;
mod meso_track;
mod reading;
mod record;
mod rolling;
mod snapshot;

#[cfg(test)]
mod tests;

pub use engine::{Command, Observation, Session, SessionConfig, SessionState, TransitionError};
pub use filter::ReadingFilter;
pub use level::{LevelTable, MaxEstimator, MaxExp};
pub(crate) use map_track::{add_spelling, best_spelling, without_stray_capital};
pub use map_track::{MapName, MapStay, MapTracker, Monster, tally};
pub use meso_track::{DEFAULT_FRESHNESS_TOLERANCE, MesoTracker, Update};
pub use reading::{ExpReading, Line, LineKind};
pub use record::{LevelUp, RECORD_VERSION, SessionRecord};
pub use rolling::{DEFAULT_ROLLING_WINDOW_MS, Rolling};
pub use snapshot::Snapshot;
