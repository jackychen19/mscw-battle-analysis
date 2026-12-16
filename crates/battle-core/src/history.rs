//! Summaries of saved sessions for the history window: EXP per hour overall
//! and per map. Pure; the app loads the files.

use serde::Serialize;

use crate::stats::ExpReading;

/// Sessions with less active time than this are listed but don't count toward
/// any rate: a few lucky or idle minutes say little about an hour.
pub const MIN_RATED_MS: u64 = 5 * 60_000;

const HOUR_MS: f64 = 3_600_000.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MapName {
    /// The minimap's first line, e.g. `Kerning City Subway`.
    pub area: String,
    /// Its second line, e.g. `Transfer Area`.
    pub name: String,
}

/// One session in the list.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Unix milliseconds.
    pub started_at: u64,
    pub active_ms: u64,
    pub exp_gained: u64,
    /// Level at the end of the session.
    pub level: u32,
    /// Percent of a level gained; `None` if the readings can't tell.
    pub pct_gained: Option<f64>,
    pub approximate: bool,
    /// `None` when the map wasn't recorded.
    pub map: Option<MapName>,
}

impl Entry {
    fn rated(&self) -> bool {
        self.active_ms >= MIN_RATED_MS
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    #[serde(flatten)]
    pub entry: Entry,
    /// `None` for sessions under [`MIN_RATED_MS`].
    pub exp_per_hour: Option<f64>,
}

/// Some sessions and their combined rate (total EXP over total time, so long
/// sessions weigh more).
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub map: Option<MapName>,
    /// Newest first, short ones included.
    pub sessions: Vec<Row>,
    /// How many sessions the rates are based on, and their active time.
    pub rated_count: usize,
    pub rated_ms: u64,
    pub exp_per_hour: Option<f64>,
    pub pct_per_hour: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct History {
    pub all: Group,
    /// Best EXP per hour first, then unrated maps; sessions without a map last.
    pub maps: Vec<Group>,
}

/// Percent of a level gained between a session's first and last readings.
///
/// Within one level it's the EXP gained over the level's max, so deaths and
/// pauses don't distort it. Across levels the max changes, so the percents
/// themselves are added up.
pub fn pct_gained(start: ExpReading, end: ExpReading, exp_gained: u64) -> Option<f64> {
    if end.level > start.level {
        let whole_levels = f64::from(end.level - start.level) * 100.0;
        return Some(whole_levels - f64::from(start.pct_hundredths) / 100.0 + f64::from(end.pct_hundredths) / 100.0);
    }
    // The reading with the higher percent gives the better estimate of the max.
    let best = if end.pct_hundredths >= start.pct_hundredths { end } else { start };
    if best.exp == 0 || best.pct_hundredths == 0 {
        return None;
    }
    Some(exp_gained as f64 * f64::from(best.pct_hundredths) / 100.0 / best.exp as f64)
}

pub fn summarize(entries: Vec<Entry>) -> History {
    let mut maps: Vec<(Option<MapName>, Vec<Entry>)> = Vec::new();
    for e in &entries {
        match maps.iter_mut().find(|(map, _)| *map == e.map) {
            Some((_, list)) => list.push(e.clone()),
            None => maps.push((e.map.clone(), vec![e.clone()])),
        }
    }
    let mut maps: Vec<Group> = maps.into_iter().map(|(map, list)| group(map, list)).collect();
    maps.sort_by(|a, b| {
        let rate = |g: &Group| g.exp_per_hour.unwrap_or(-1.0);
        a.map.is_none().cmp(&b.map.is_none()).then(rate(b).total_cmp(&rate(a)))
    });
    History { all: group(None, entries), maps }
}

fn group(map: Option<MapName>, mut entries: Vec<Entry>) -> Group {
    entries.sort_by_key(|e| std::cmp::Reverse(e.started_at));
    let rated = || entries.iter().filter(|e| e.rated());
    let rated_ms = rated().map(|e| e.active_ms).sum();
    let exp: u64 = rated().map(|e| e.exp_gained).sum();
    let (pct, pct_ms) = rated()
        .filter_map(|e| Some((e.pct_gained?, e.active_ms)))
        .fold((0.0, 0), |(pct, ms), (p, m)| (pct + p, ms + m));
    Group {
        map,
        rated_count: rated().count(),
        rated_ms,
        exp_per_hour: per_hour(exp as f64, rated_ms),
        pct_per_hour: per_hour(pct, pct_ms),
        sessions: entries
            .into_iter()
            .map(|entry| Row {
                exp_per_hour: entry.rated().then(|| per_hour(entry.exp_gained as f64, entry.active_ms)).flatten(),
                entry,
            })
            .collect(),
    }
}

fn per_hour(amount: f64, ms: u64) -> Option<f64> {
    (ms > 0).then(|| amount / ms as f64 * HOUR_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;

    fn entry(started_at: u64, minutes: u64, exp_gained: u64, map: Option<&str>) -> Entry {
        Entry {
            started_at,
            active_ms: minutes * MIN,
            exp_gained,
            level: 35,
            pct_gained: Some(exp_gained as f64 / 1_000.0),
            approximate: false,
            map: map.map(|name| MapName { area: "Area".into(), name: name.into() }),
        }
    }

    fn close(a: Option<f64>, b: f64) {
        assert!((a.unwrap() - b).abs() < 1e-9, "{a:?} != {b}");
    }

    #[test]
    fn rates_weigh_sessions_by_time_and_skip_short_ones() {
        let h = summarize(vec![
            entry(1, 10, 10_000, None),
            entry(2, 30, 50_000, None),
            entry(3, 4, 900_000, None), // too short to count
        ]);
        assert_eq!((h.all.rated_count, h.all.rated_ms), (2, 40 * MIN));
        close(h.all.exp_per_hour, 90_000.0);
        close(h.all.pct_per_hour, 90.0);
        // Still listed, newest first, with no rate of its own.
        let listed: Vec<_> = h.all.sessions.iter().map(|r| (r.entry.started_at, r.exp_per_hour.is_some())).collect();
        assert_eq!(listed, vec![(3, false), (2, true), (1, true)]);
    }

    #[test]
    fn exactly_five_minutes_counts() {
        close(summarize(vec![entry(1, 5, 1_000, None)]).all.exp_per_hour, 12_000.0);
    }

    #[test]
    fn only_short_sessions_have_no_rate() {
        let h = summarize(vec![entry(1, 2, 1_000, None)]);
        assert_eq!((h.all.exp_per_hour, h.all.pct_per_hour, h.all.rated_count), (None, None, 0));
    }

    #[test]
    fn unknown_percents_stay_out_of_the_percent_rate() {
        let mut unknown = entry(2, 30, 10_000, None);
        unknown.pct_gained = None;
        close(summarize(vec![entry(1, 10, 2_000, None), unknown]).all.pct_per_hour, 12.0);
    }

    #[test]
    fn maps_are_sorted_by_rate_with_unrecorded_last() {
        let h = summarize(vec![
            entry(1, 10, 90_000, None),
            entry(2, 10, 1_000, Some("slow")),
            entry(3, 1, 50_000, Some("short")),
            entry(4, 10, 5_000, Some("fast")),
            entry(5, 10, 1_000, Some("slow")),
        ]);
        let names: Vec<_> = h.maps.iter().map(|g| g.map.as_ref().map(|m| m.name.as_str())).collect();
        assert_eq!(names, vec![Some("fast"), Some("slow"), Some("short"), None]);
        assert_eq!(h.maps[1].sessions.len(), 2);
        assert_eq!(h.all.sessions.len(), 5);
    }

    #[test]
    fn no_sessions() {
        let h = summarize(Vec::new());
        assert!(h.maps.is_empty() && h.all.sessions.is_empty());
        assert_eq!(h.all.exp_per_hour, None);
    }

    #[test]
    fn percent_gained_within_a_level_uses_exp_gained() {
        // Died: the percent fell, but 5,000 of 100,000 was still gained.
        let (start, end) = (ExpReading::new(30, 50_000, 5_000), ExpReading::new(30, 45_000, 4_500));
        close(pct_gained(start, end, 5_000), 5.0);
    }

    #[test]
    fn percent_gained_across_levels_adds_the_percents() {
        let (start, end) = (ExpReading::new(30, 90_000, 9_000), ExpReading::new(32, 5_000, 250));
        close(pct_gained(start, end, 0), 10.0 + 100.0 + 2.5);
    }

    #[test]
    fn percent_gained_is_unknown_at_zero_percent() {
        let zero = ExpReading::new(30, 3, 0);
        assert_eq!(pct_gained(zero, zero, 3), None);
    }
}
