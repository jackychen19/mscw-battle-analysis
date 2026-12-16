use serde::{Deserialize, Serialize};

/// A map's name as the minimap shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapName {
    /// The first line, e.g. `Kerning City Subway`.
    pub area: String,
    /// The second line, e.g. `Transfer Area`.
    pub name: String,
}

/// A session's active time and EXP on one map, all visits together.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapStay {
    /// `None` for time when the map wasn't known.
    pub map: Option<MapName>,
    pub active_ms: u64,
    pub exp_gained: u64,
}

/// Longest time without a reading that's still put down to the next map read
/// (or, at the end, the last one).
const MAX_GAP_MS: u64 = 60_000;

/// Splits a session between maps. Time and EXP since the last reading are
/// credited when the next one arrives: all of it if the map is the same
/// however long that took (the minimap was covered or closed), else to the
/// new map if the gap was short, else to no map.
#[derive(Clone, Debug, Default)]
pub struct MapTracker {
    stays: Vec<MapStay>,
    current: Option<MapName>,
    /// A new map must be read twice in a row.
    pending: Option<MapName>,
    /// Totals credited so far.
    credited_ms: u64,
    credited_exp: u64,
}

impl MapTracker {
    /// `active_ms` and `exp` are the session's totals so far.
    pub fn feed(&mut self, seen: Option<MapName>, active_ms: u64, exp: u64) {
        let Some(map) = seen else {
            self.pending = None;
            return;
        };
        if self.current.as_ref() != Some(&map) {
            if self.pending.as_ref() != Some(&map) {
                self.pending = Some(map);
                return;
            }
            let short = active_ms.saturating_sub(self.credited_ms) <= MAX_GAP_MS;
            self.credit(short.then(|| map.clone()), active_ms, exp);
            self.current = Some(map);
        } else {
            self.credit(Some(map), active_ms, exp);
        }
        self.pending = None;
    }

    /// The split as of the session's end; adds up to its totals.
    pub fn finish(&self, active_ms: u64, exp: u64) -> Vec<MapStay> {
        let mut done = self.clone();
        let short = active_ms.saturating_sub(done.credited_ms) <= MAX_GAP_MS;
        done.credit(done.current.clone().filter(|_| short), active_ms, exp);
        done.stays
    }

    fn credit(&mut self, map: Option<MapName>, active_ms: u64, exp: u64) {
        let ms = active_ms.saturating_sub(self.credited_ms);
        let gained = exp.saturating_sub(self.credited_exp);
        (self.credited_ms, self.credited_exp) = (active_ms, exp);
        if ms == 0 && gained == 0 {
            return;
        }
        match self.stays.iter_mut().find(|s| s.map == map) {
            Some(s) => {
                s.active_ms += ms;
                s.exp_gained += gained;
            }
            None => self.stays.push(MapStay { map, active_ms: ms, exp_gained: gained }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEC: u64 = 1_000;

    fn map(name: &str) -> Option<MapName> {
        Some(MapName { area: "Area".into(), name: name.into() })
    }

    /// `(map, seconds, exp)` per stay.
    fn split(stays: Vec<MapStay>) -> Vec<(Option<String>, u64, u64)> {
        stays.into_iter().map(|s| (s.map.map(|m| m.name), s.active_ms / SEC, s.exp_gained)).collect()
    }

    fn named(name: &str, s: u64, exp: u64) -> (Option<String>, u64, u64) {
        (Some(name.into()), s, exp)
    }

    #[test]
    fn splits_time_and_exp_and_merges_return_visits() {
        let mut t = MapTracker::default();
        t.feed(map("hunt"), 3 * SEC, 0);
        t.feed(map("hunt"), 6 * SEC, 100);
        t.feed(map("hunt"), 100 * SEC, 5_000);
        t.feed(map("town"), 103 * SEC, 5_000);
        t.feed(map("town"), 106 * SEC, 5_000);
        t.feed(map("town"), 130 * SEC, 5_000);
        t.feed(map("hunt"), 133 * SEC, 5_000);
        t.feed(map("hunt"), 136 * SEC, 5_050);
        assert_eq!(split(t.finish(200 * SEC - 10 * SEC, 8_000)), vec![named("hunt", 160, 8_000), named("town", 30, 0)]);
    }

    #[test]
    fn one_odd_read_is_ignored() {
        let mut t = MapTracker::default();
        t.feed(map("a"), 3 * SEC, 0);
        t.feed(map("a"), 6 * SEC, 0);
        t.feed(map("b"), 9 * SEC, 10);
        t.feed(map("a"), 12 * SEC, 20);
        assert_eq!(split(t.finish(15 * SEC, 30)), vec![named("a", 15, 30)]);
    }

    #[test]
    fn a_covered_minimap_keeps_the_same_map() {
        let mut t = MapTracker::default();
        t.feed(map("a"), 3 * SEC, 0);
        t.feed(map("a"), 6 * SEC, 0);
        t.feed(None, 9 * SEC, 10);
        t.feed(map("a"), 600 * SEC, 900); // ten minutes later, still here
        assert_eq!(split(t.finish(603 * SEC, 1_000)), vec![named("a", 603, 1_000)]);
    }

    #[test]
    fn a_long_gap_before_another_map_belongs_to_neither() {
        let mut t = MapTracker::default();
        t.feed(map("a"), 3 * SEC, 0);
        t.feed(map("a"), 6 * SEC, 0);
        t.feed(map("b"), 300 * SEC, 500);
        t.feed(map("b"), 303 * SEC, 500);
        assert_eq!(split(t.finish(310 * SEC, 600)), vec![named("a", 6, 0), (None, 297, 500), named("b", 7, 100)]);
    }

    #[test]
    fn a_minimap_closed_to_the_end_leaves_the_rest_unknown() {
        let mut t = MapTracker::default();
        t.feed(map("a"), 3 * SEC, 0);
        t.feed(map("a"), 6 * SEC, 0);
        assert_eq!(split(t.finish(600 * SEC, 700)), vec![named("a", 6, 0), (None, 594, 700)]);
    }

    #[test]
    fn never_read_is_one_unknown_stay() {
        assert_eq!(split(MapTracker::default().finish(90 * SEC, 5)), vec![(None, 90, 5)]);
    }
}
