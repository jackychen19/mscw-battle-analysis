use std::fmt;

use serde::{Deserialize, Serialize};

use super::filter::ReadingFilter;
use super::level::{LevelTable, MaxEstimator};
use super::map_track::{MapName, MapTracker, Monster};
use super::meso_track::{DEFAULT_FRESHNESS_TOLERANCE, MesoTracker};
use super::reading::{ExpReading, Line};
use super::record::{LevelUp, RECORD_VERSION, SessionRecord};
use super::rolling::{DEFAULT_ROLLING_WINDOW_MS, Rolling, per_min, per_min_signed};
use super::snapshot::Snapshot;


/// A change in the meso total of more than half of it, and more than this, is
/// likely a misread (part of the number hidden a moment): held until read
/// [`MESO_HOLD_READS`] times in a row (see [`Observation::MesoTotal`]).
const MESO_JUMP: u64 = 10_000;
const MESO_HOLD_READS: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Idle,
    Recording,
    Paused,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Start,
    Pause,
    Resume,
    Stop,
    /// "Start New Session": back to Idle with everything cleared.
    Reset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Observation {
    Exp(ExpReading),
    /// Notification stack, top → bottom.
    Stack(Vec<Line>),
    /// The map the minimap shows, if it can be read. Read less often than the
    /// rest.
    Map(Option<MapName>),
    /// Monsters with their tags up right now. Read less often, too.
    Monsters(Vec<Monster>),
    /// How many are in the party, 1 for solo. Read with the monsters.
    Party(u32),
    /// The meso total the item inventory shows, while it's open.
    MesoTotal(u64),
    /// Menu, tooltip, loading screen… Skipped, never treated as zero.
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransitionError {
    pub from: SessionState,
    pub command: Command,
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot {:?} while {:?}", self.command, self.from)
    }
}

impl std::error::Error for TransitionError {}

#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub level_table: Option<LevelTable>,
    pub rolling_window_ms: u64,
    pub freshness_tolerance: u8,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            level_table: None,
            rolling_window_ms: DEFAULT_ROLLING_WINDOW_MS,
            freshness_tolerance: DEFAULT_FRESHNESS_TOLERANCE,
        }
    }
}

/// One recording session: `Idle → Recording ⇄ Paused → Stopped → (Reset) Idle`.
#[derive(Clone, Debug)]
pub struct Session {
    freshness_tolerance: u8,
    state: SessionState,
    /// Survives resets: level maxes learned in one session stay valid.
    estimator: MaxEstimator,
    exp_filter: ReadingFilter,
    meso_tracker: MesoTracker,
    map_tracker: MapTracker,

    start_reading: Option<ExpReading>,
    last_reading: Option<ExpReading>,
    /// Set on Start/Resume: the next accepted reading/stack is a baseline,
    /// so gains while paused (or lines already on screen) aren't counted.
    exp_needs_baseline: bool,

    exp_gained: u64,
    /// Mesos from the notification stack (mock feed), or the inventory's total
    /// now less [`Self::meso_start`]: spending takes it down, even below zero.
    meso_gained: i64,
    exp_approximate: bool,
    meso_possible_undercount: bool,
    /// The last meso total read off the inventory. Kept over pauses: there's
    /// no telling when between two readings mesos came in.
    meso_total: Option<u64>,
    /// The first meso total read: what the session started with. Moved up by
    /// a sudden rise that held, which is a misread start rather than income.
    meso_start: Option<u64>,
    /// A sudden change not taken yet, and how many reads in a row gave it.
    meso_held: Option<(u64, u32)>,

    active_before_ms: u64,
    segment_start_ms: Option<u64>,
    paused_before_ms: u64,
    pause_start_ms: Option<u64>,
    rolling: Rolling,

    started_ms: Option<u64>,
    stopped_ms: Option<u64>,
    level_ups: Vec<LevelUp>,
    exp_by_minute: Vec<u64>,
    /// EXP gained as of the previous observation (for minute boundaries).
    minute_total: u64,
}

impl Session {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            freshness_tolerance: config.freshness_tolerance,
            state: SessionState::Idle,
            estimator: MaxEstimator::new(config.level_table),
            exp_filter: ReadingFilter::default(),
            meso_tracker: MesoTracker::new(config.freshness_tolerance),
            map_tracker: MapTracker::default(),
            start_reading: None,
            last_reading: None,
            exp_needs_baseline: true,
            exp_gained: 0,
            meso_gained: 0,
            exp_approximate: false,
            meso_possible_undercount: false,
            meso_total: None,
            meso_start: None,
            meso_held: None,
            active_before_ms: 0,
            segment_start_ms: None,
            paused_before_ms: 0,
            pause_start_ms: None,
            rolling: Rolling::new(config.rolling_window_ms),
            started_ms: None,
            stopped_ms: None,
            level_ups: Vec::new(),
            exp_by_minute: Vec::new(),
            minute_total: 0,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn apply(&mut self, t_ms: u64, command: Command) -> Result<(), TransitionError> {
        use SessionState::*;
        match (self.state, command) {
            (Idle, Command::Start) => {
                self.started_ms = Some(t_ms);
                self.segment_start_ms = Some(t_ms);
                self.rolling.record(0, 0, 0);
                self.begin_segment();
                self.state = Recording;
            }
            (Recording, Command::Pause) => {
                self.track_minutes(t_ms);
                self.close_segment(t_ms);
                self.pause_start_ms = Some(t_ms);
                self.state = Paused;
            }
            (Paused, Command::Resume) => {
                self.close_pause(t_ms);
                self.segment_start_ms = Some(t_ms);
                self.begin_segment();
                self.state = Recording;
            }
            (Recording | Paused, Command::Stop) => {
                self.track_minutes(t_ms);
                self.stopped_ms = Some(t_ms);
                self.close_segment(t_ms);
                self.close_pause(t_ms);
                self.state = Stopped;
            }
            (_, Command::Reset) => {
                let estimator = std::mem::take(&mut self.estimator);
                *self = Self::new(SessionConfig {
                    level_table: None,
                    rolling_window_ms: self.rolling.window_ms(),
                    freshness_tolerance: self.freshness_tolerance,
                });
                self.estimator = estimator;
            }
            (from, command) => return Err(TransitionError { from, command }),
        }
        Ok(())
    }

    /// Feeds one parsed frame. Ignored unless recording.
    pub fn observe(&mut self, t_ms: u64, observation: Observation) {
        if self.state != SessionState::Recording {
            return;
        }
        match observation {
            Observation::Exp(raw) => {
                if let Some(reading) = self.exp_filter.feed(raw, &self.estimator) {
                    self.accept_reading(t_ms, reading);
                }
            }
            Observation::Stack(lines) => {
                let update = self.meso_tracker.feed(&lines);
                self.meso_gained += update.meso as i64;
                self.meso_possible_undercount |= update.possible_overflow;
            }
            Observation::Map(map) => self.map_tracker.feed(map, self.active_ms(t_ms), self.exp_gained),
            Observation::Monsters(monsters) => self.map_tracker.see(monsters),
            Observation::Party(size) => self.map_tracker.party(size, self.active_ms(t_ms), self.exp_gained),
            Observation::MesoTotal(total) => self.meso_total_read(total),
            Observation::Unreadable => {}
        }
        self.rolling.record(self.active_ms(t_ms), self.exp_gained, self.meso_gained);
        self.track_minutes(t_ms);
    }

    /// Mesos gained are the total now less the total at the start. A sudden
    /// change (over half the total, and over [`MESO_JUMP`]) is held until it
    /// reads the same [`MESO_HOLD_READS`] times, so a misread moment never
    /// shows. Once it holds, a fall is spending; a rise is the start having
    /// been misread, since a few seconds' kills never double the total, so the
    /// start moves up with it.
    fn meso_total_read(&mut self, total: u64) {
        let (Some(last), Some(start)) = (self.meso_total, self.meso_start) else {
            (self.meso_start, self.meso_total) = (Some(total), Some(total));
            return;
        };
        let change = total.abs_diff(last);
        if change > MESO_JUMP && change * 2 > last {
            let reads = match self.meso_held {
                Some((held, n)) if held == total => n + 1,
                _ => 1,
            };
            if reads < MESO_HOLD_READS {
                self.meso_held = Some((total, reads));
                return;
            }
            if total > last {
                self.meso_start = Some(start + (total - last));
            }
        }
        self.meso_held = None;
        self.meso_total = Some(total);
        self.meso_gained = total as i64 - self.meso_start.unwrap_or(total) as i64;
    }

    /// The finished session for history; `None` until it's stopped, or if no
    /// EXP reading was ever accepted.
    pub fn record(&self) -> Option<SessionRecord> {
        Some(SessionRecord {
            version: RECORD_VERSION,
            started_ms: self.started_ms?,
            stopped_ms: self.stopped_ms?,
            active_ms: self.active_before_ms,
            paused_ms: self.paused_before_ms,
            exp_gained: self.exp_gained,
            start: self.start_reading?,
            end: self.last_reading?,
            level_ups: self.level_ups.clone(),
            exp_by_minute: self.exp_by_minute.clone(),
            exp_approximate: self.exp_approximate,
            maps: self.map_tracker.finish(self.active_before_ms, self.exp_gained),
            meso_gained: self.meso_total.map(|_| self.meso_gained),
        })
    }

    /// Notes EXP gained at each whole minute of active time passed so far.
    /// Gains are only ever added at accepted readings, so a minute that
    /// ended between two observations gets the total from before them.
    fn track_minutes(&mut self, t_ms: u64) {
        let minutes = (self.active_ms(t_ms) / 60_000) as usize;
        while self.exp_by_minute.len() < minutes {
            self.exp_by_minute.push(self.minute_total);
        }
        self.minute_total = self.exp_gained;
    }

    pub fn snapshot(&self, t_ms: u64) -> Snapshot {
        let duration_ms = self.active_ms(t_ms);
        let (exp_recent, meso_recent) =
            self.rolling.rates_per_min(duration_ms, self.exp_gained, self.meso_gained);
        let exp_per_min = per_min(self.exp_gained, duration_ms);
        let current = self.last_reading;
        let current_max = current.and_then(|r| self.estimator.max_for(r.level));
        let pct_per_min = current_max
            .filter(|max| max.value > 0)
            .map(|max| exp_per_min / max.value as f64 * 100.0);
        let next_level_ms = current.zip(current_max).and_then(|(r, max)| {
            let rate = if duration_ms >= self.rolling.window_ms() { exp_recent } else { exp_per_min };
            (rate > 0.0).then(|| (max.value.saturating_sub(r.exp) as f64 / rate * 60_000.0) as u64)
        });
        Snapshot {
            state: self.state,
            start_level: self.start_reading.map(|r| r.level),
            level: current.map(|r| r.level),
            exp: current.map(|r| r.exp),
            pct_hundredths: current.map(|r| r.pct_hundredths),
            duration_ms,
            paused_ms: self.paused_before_ms
                + self.pause_start_ms.map_or(0, |p| t_ms.saturating_sub(p)),
            exp_gained: self.exp_gained,
            exp_per_min,
            exp_per_min_recent: exp_recent,
            pct_per_min,
            meso_gained: self.meso_gained,
            meso_per_min: per_min_signed(self.meso_gained, duration_ms),
            meso_per_min_recent: meso_recent,
            next_level_ms,
            exp_approximate: self.exp_approximate,
            meso_possible_undercount: self.meso_possible_undercount,
            meso_total: self.meso_total,
        }
    }

    fn active_ms(&self, t_ms: u64) -> u64 {
        self.active_before_ms + self.segment_start_ms.map_or(0, |s| t_ms.saturating_sub(s))
    }

    fn begin_segment(&mut self) {
        self.exp_filter.reset();
        self.meso_tracker.reset();
        self.exp_needs_baseline = true;
    }

    fn close_segment(&mut self, t_ms: u64) {
        if let Some(start) = self.segment_start_ms.take() {
            self.active_before_ms += t_ms.saturating_sub(start);
        }
    }

    fn close_pause(&mut self, t_ms: u64) {
        if let Some(start) = self.pause_start_ms.take() {
            self.paused_before_ms += t_ms.saturating_sub(start);
        }
    }

    fn accept_reading(&mut self, t_ms: u64, r: ExpReading) {
        match self.last_reading {
            Some(prev) if !self.exp_needs_baseline => {
                if r.level < prev.level {
                    return; // Levels never go down: a misread.
                }
                if r.level == prev.level {
                    // EXP down at the same level is a death: add nothing, re-baseline.
                    self.exp_gained += r.exp.saturating_sub(prev.exp);
                } else {
                    self.exp_gained += self.level_up_gain(prev, r);
                    self.level_ups.push(LevelUp { at_ms: t_ms, active_ms: self.active_ms(t_ms), to_level: r.level });
                }
            }
            _ => {
                self.start_reading.get_or_insert(r);
                self.exp_needs_baseline = false;
            }
        }
        self.estimator.observe(r);
        self.last_reading = Some(r);
    }

    /// Rest of the old level + any skipped whole levels + EXP into the new one.
    fn level_up_gain(&mut self, prev: ExpReading, r: ExpReading) -> u64 {
        let mut gain = r.exp;
        match self.estimator.max_for(prev.level) {
            Some(max) => gain += max.value.saturating_sub(prev.exp),
            None => self.exp_approximate = true,
        }
        for level in prev.level + 1..r.level {
            match self.estimator.max_for(level) {
                Some(max) => gain += max.value,
                None => self.exp_approximate = true,
            }
        }
        gain
    }
}
