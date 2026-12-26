//! Summaries of saved sessions for the history window: EXP per hour overall
//! and per map. Pure; the app loads the files.

use serde::{Deserialize, Serialize};

use crate::stats::{ExpReading, MapName, MapStay, Monster, add_spelling, best_spelling, tally};

/// Sessions with less active time than this only give a rough rate (a few lucky
/// or idle minutes say little about an hour), so they count toward a map's
/// rate only while it has no longer session.
pub const MIN_RATED_MS: u64 = 5 * 60_000;

/// Time on a map below this is passing through: not listed under that map.
pub const MIN_STAY_MS: u64 = 60_000;

/// A monster with a smaller share of the sightings isn't what was hunted there:
/// a stray, or a misread.
const MIN_SHARE: f64 = 0.1;

const HOUR_MS: f64 = 3_600_000.0;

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
    /// Where most of the time went; `None` when that wasn't recorded.
    pub map: Option<MapName>,
    /// The party size most of the time was spent in, 1 for solo; `None` when
    /// that wasn't recorded.
    pub party: Option<u32>,
    /// Written by hand in the history window.
    pub note: Option<String>,
    /// The time and EXP per map. Empty for sessions from before maps were read.
    #[serde(skip)]
    pub stays: Vec<MapStay>,
}

impl Entry {
    fn rated(&self) -> bool {
        self.active_ms >= MIN_RATED_MS
    }

    /// The percent gained with `exp` of the session's EXP: in proportion.
    fn pct_of(&self, exp: u64) -> Option<f64> {
        let share = if self.exp_gained == 0 { 0.0 } else { exp as f64 / self.exp_gained as f64 };
        self.pct_gained.map(|p| p * share)
    }

    /// The session as each of its maps saw it: that map's time and EXP (in
    /// every party size), and the percent in proportion to the EXP.
    fn per_map(&self) -> Vec<Entry> {
        if self.stays.is_empty() {
            return vec![self.clone()];
        }
        let mut maps: Vec<Vec<MapStay>> = Vec::new();
        for s in &self.stays {
            match maps.iter_mut().find(|m| m[0].map == s.map) {
                Some(m) => m.push(s.clone()),
                None => maps.push(vec![s.clone()]),
            }
        }
        maps.into_iter()
            .map(|stays| {
                let exp_gained = stays.iter().map(|s| s.exp_gained).sum();
                Entry {
                    active_ms: stays.iter().map(|s| s.active_ms).sum(),
                    exp_gained,
                    pct_gained: self.pct_of(exp_gained),
                    map: stays[0].map.clone(),
                    party: main_party(&stays),
                    note: self.note.clone(),
                    stays,
                    ..*self
                }
            })
            .filter(|e| e.active_ms >= MIN_STAY_MS)
            .collect()
    }

    /// The time, EXP and percent gained in each party size, smallest first.
    fn per_party(&self) -> Vec<(Option<u32>, Piece)> {
        if self.stays.is_empty() {
            return vec![(self.party, Piece::of(self))];
        }
        let mut sizes: Vec<(Option<u32>, Piece)> = Vec::new();
        for s in &self.stays {
            let piece = Piece { active_ms: s.active_ms, exp: s.exp_gained, pct: self.pct_of(s.exp_gained) };
            match sizes.iter_mut().find(|(size, _)| *size == s.party) {
                Some((_, p)) => p.add(&piece),
                None => sizes.push((s.party, piece)),
            }
        }
        sizes.retain(|(_, p)| p.active_ms >= MIN_STAY_MS);
        sizes
    }
}

/// Some active time, the EXP gained in it and the percent, when known.
#[derive(Clone, Copy, Debug)]
struct Piece {
    active_ms: u64,
    exp: u64,
    pct: Option<f64>,
}

impl Piece {
    fn of(e: &Entry) -> Self {
        Self { active_ms: e.active_ms, exp: e.exp_gained, pct: e.pct_gained }
    }

    fn add(&mut self, other: &Piece) {
        self.active_ms += other.active_ms;
        self.exp += other.exp;
        self.pct = self.pct.zip(other.pct).map(|(a, b)| a + b);
    }

    fn rated(&self) -> bool {
        self.active_ms >= MIN_RATED_MS
    }
}

/// The party size most of the time went to.
pub fn main_party(stays: &[MapStay]) -> Option<u32> {
    let mut sizes: Vec<(Option<u32>, u64)> = Vec::new();
    for s in stays {
        match sizes.iter_mut().find(|(size, _)| *size == s.party) {
            Some((_, ms)) => *ms += s.active_ms,
            None => sizes.push((s.party, s.active_ms)),
        }
    }
    sizes.into_iter().max_by_key(|(size, ms)| (*ms, size.is_some()))?.0
}

/// The map a session spent the most time on.
pub fn main_map(stays: &[MapStay]) -> Option<MapName> {
    stays.iter().max_by_key(|s| s.active_ms)?.map.clone()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    #[serde(flatten)]
    pub entry: Entry,
    pub exp_per_hour: Option<f64>,
    /// Under [`MIN_RATED_MS`]: the rate is a projection from little time.
    pub short: bool,
}

/// A combined rate: total EXP over total time, so long sessions weigh more.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rates {
    /// How many sessions the rates are based on, and their active time.
    pub rated_count: usize,
    /// There are only short sessions, so the rates are projected from those.
    pub projected: bool,
    pub rated_ms: u64,
    pub exp_per_hour: Option<f64>,
    pub pct_per_hour: Option<f64>,
}

impl Rates {
    /// Sessions under [`MIN_RATED_MS`] count only when there's nothing longer.
    fn of(pieces: &[Piece]) -> Self {
        let projected = !pieces.is_empty() && !pieces.iter().any(Piece::rated);
        let rated = || pieces.iter().filter(|p| projected || p.rated());
        let rated_ms = rated().map(|p| p.active_ms).sum();
        let exp: u64 = rated().map(|p| p.exp).sum();
        let (pct, pct_ms) = rated().filter_map(|p| Some((p.pct?, p.active_ms))).fold((0.0, 0), |(pct, ms), (p, m)| (pct + p, ms + m));
        Rates {
            rated_count: rated().count(),
            projected,
            rated_ms,
            exp_per_hour: per_hour(exp as f64, rated_ms),
            pct_per_hour: per_hour(pct, pct_ms),
        }
    }
}

/// The rates in one party size.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartyRates {
    /// 1 for solo; `None` for time when it wasn't recorded.
    pub party: Option<u32>,
    #[serde(flatten)]
    pub rates: Rates,
}

/// Some sessions and their combined rate.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub map: Option<MapName>,
    /// What was hunted here, most seen first. Only for maps.
    pub monsters: Vec<Monster>,
    /// The monsters were corrected by hand.
    pub monsters_edited: bool,
    /// Newest first, short ones included.
    pub sessions: Vec<Row>,
    #[serde(flatten)]
    pub rates: Rates,
    /// The rates per party size, smallest first, unrecorded last.
    pub parties: Vec<PartyRates>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct History {
    pub all: Group,
    /// Best EXP per hour first, then projected ones; sessions without a map last.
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

/// A monster as the history lists it: a name at a level.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonsterTag {
    pub name: String,
    pub level: u32,
}

/// A correction to a map's monsters, made by hand: `from` is renamed or
/// re-leveled to `to`, or with no `to` taken off the list. Applied every time
/// the history is shown, so sessions recorded later get it too, and undone by
/// dropping it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonsterEdit {
    pub map: MapName,
    pub from: MonsterTag,
    pub to: Option<MonsterTag>,
}

pub fn summarize(mut entries: Vec<Entry>, edits: &[MonsterEdit]) -> History {
    merge_spellings(&mut entries);
    let mut maps: Vec<(Option<MapName>, Vec<Entry>)> = Vec::new();
    for e in entries.iter().flat_map(Entry::per_map) {
        match maps.iter_mut().find(|(map, _)| *map == e.map) {
            Some((_, list)) => list.push(e),
            None => maps.push((e.map.clone(), vec![e])),
        }
    }
    let mut maps: Vec<Group> = maps
        .into_iter()
        .map(|(map, list)| {
            let edits: Vec<&MonsterEdit> = edits.iter().filter(|e| map.as_ref().is_some_and(|m| m.same_place(&e.map))).collect();
            let mut g = group(map, list);
            g.monsters_edited = !edits.is_empty();
            g.monsters = edited(std::mem::take(&mut g.monsters), &edits);
            g
        })
        .collect();
    maps.sort_by(|a, b| {
        let rate = |g: &Group| g.rates.exp_per_hour.unwrap_or(-1.0);
        (a.map.is_none(), a.rates.projected).cmp(&(b.map.is_none(), b.rates.projected)).then(rate(b).total_cmp(&rate(a)))
    });
    History { all: group(None, entries), maps }
}

/// Renames the map at `from` (under any spelling of it) to `to` in a
/// session's stays. Whether any was.
pub fn rename_map(stays: &mut [MapStay], from: &MapName, to: &MapName) -> bool {
    let mut renamed = false;
    for m in stays.iter_mut().filter_map(|s| s.map.as_mut()).filter(|m| m.same_place(from)) {
        m.clone_from(to);
        renamed = true;
    }
    renamed
}

/// Corrects a whole session by hand: all its time on `map`, and in a party of
/// `party`, where given. A session from before maps were read (no stays, its
/// `active_ms` and `exp_gained` in none) gets one stay for all of it first.
pub fn correct_session(stays: &mut Vec<MapStay>, active_ms: u64, exp_gained: u64, map: Option<&MapName>, party: Option<u32>) {
    if stays.is_empty() {
        stays.push(MapStay { map: None, active_ms, exp_gained, monsters: Vec::new(), party: None });
    }
    for s in stays.iter_mut() {
        if let Some(map) = map {
            s.map = Some(map.clone());
        }
        if party.is_some() {
            s.party = party;
        }
    }
}

/// Gives each map one spelling everywhere (the one with the most time), and
/// each session one stay per map.
fn merge_spellings(entries: &mut [Entry]) {
    let mut seen = Vec::new();
    for s in entries.iter().flat_map(|e| &e.stays) {
        if let Some(map) = &s.map {
            add_spelling(&mut seen, map, s.active_ms);
        }
    }
    for e in entries.iter_mut().filter(|e| !e.stays.is_empty()) {
        let mut stays: Vec<MapStay> = Vec::new();
        for s in &e.stays {
            let map = s.map.as_ref().map(|m| best_spelling(m, &seen).clone());
            match stays.iter_mut().find(|known| known.map == map && known.party == s.party) {
                Some(known) => {
                    known.active_ms += s.active_ms;
                    known.exp_gained += s.exp_gained;
                    known.monsters = tally(known.monsters.iter().chain(&s.monsters));
                }
                None => stays.push(MapStay { map, ..s.clone() }),
            }
        }
        e.map = main_map(&stays);
        e.party = main_party(&stays);
        e.stays = stays;
    }
}

/// Every monster seen, tallied; [`edited`] then leaves out the strays.
fn hunted(entries: &[Entry]) -> Vec<Monster> {
    tally(entries.iter().flat_map(|e| &e.stays).flat_map(|s| &s.monsters))
}

/// The corrections in order (each may build on the last), then without the
/// strays: what was hunted.
fn edited(mut all: Vec<Monster>, edits: &[&MonsterEdit]) -> Vec<Monster> {
    for edit in edits {
        let is_from = |m: &Monster| m.name == edit.from.name && m.level == edit.from.level;
        match &edit.to {
            Some(to) => {
                for m in all.iter_mut().filter(|m| is_from(m)) {
                    (m.name, m.level) = (to.name.clone(), to.level);
                }
                // Now the same as one already listed: one entry. Exactly the same
                // only, so the edit isn't undone by a near match.
                let mut merged: Vec<Monster> = Vec::new();
                for m in all {
                    match merged.iter_mut().find(|o| o.name == m.name && o.level == m.level) {
                        Some(o) => o.seen += m.seen,
                        None => merged.push(m),
                    }
                }
                all = merged;
            }
            None => all.retain(|m| !is_from(m)),
        }
    }
    all.sort_by_key(|m| std::cmp::Reverse(m.seen));
    let total: u32 = all.iter().map(|m| m.seen).sum();
    all.retain(|m| f64::from(m.seen) >= f64::from(total) * MIN_SHARE);
    all
}

fn group(map: Option<MapName>, mut entries: Vec<Entry>) -> Group {
    entries.sort_by_key(|e| std::cmp::Reverse(e.started_at));
    let mut parties: Vec<(Option<u32>, Vec<Piece>)> = Vec::new();
    for (size, piece) in entries.iter().flat_map(Entry::per_party) {
        match parties.iter_mut().find(|(s, _)| *s == size) {
            Some((_, pieces)) => pieces.push(piece),
            None => parties.push((size, vec![piece])),
        }
    }
    parties.sort_by_key(|(size, _)| (size.is_none(), *size));
    Group {
        monsters: if map.is_some() { hunted(&entries) } else { Vec::new() },
        monsters_edited: false,
        map,
        rates: Rates::of(&entries.iter().map(Piece::of).collect::<Vec<_>>()),
        parties: parties.into_iter().map(|(party, pieces)| PartyRates { party, rates: Rates::of(&pieces) }).collect(),
        sessions: entries
            .into_iter()
            .map(|entry| Row {
                exp_per_hour: per_hour(entry.exp_gained as f64, entry.active_ms),
                short: !entry.rated(),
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
            party: None,
            note: None,
            stays: Vec::new(),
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
        ], &[]);
        assert_eq!((h.all.rates.rated_count, h.all.rates.rated_ms), (2, 40 * MIN));
        close(h.all.rates.exp_per_hour, 90_000.0);
        close(h.all.rates.pct_per_hour, 90.0);
        assert!(!h.all.rates.projected);
        // Still listed, newest first, with a rough rate of its own.
        let listed: Vec<_> = h.all.sessions.iter().map(|r| (r.entry.started_at, r.short)).collect();
        assert_eq!(listed, vec![(3, true), (2, false), (1, false)]);
        close(h.all.sessions[0].exp_per_hour, 13_500_000.0);
    }

    #[test]
    fn exactly_five_minutes_counts() {
        close(summarize(vec![entry(1, 5, 1_000, None)], &[]).all.rates.exp_per_hour, 12_000.0);
    }

    #[test]
    fn only_short_sessions_give_a_projected_rate() {
        let h = summarize(vec![entry(1, 2, 1_000, None), entry(2, 4, 5_000, None)], &[]);
        assert!(h.all.rates.projected);
        assert_eq!((h.all.rates.rated_count, h.all.rates.rated_ms), (2, 6 * MIN));
        close(h.all.rates.exp_per_hour, 60_000.0);
        close(h.all.rates.pct_per_hour, 60.0);
    }

    #[test]
    fn unknown_percents_stay_out_of_the_percent_rate() {
        let mut unknown = entry(2, 30, 10_000, None);
        unknown.pct_gained = None;
        close(summarize(vec![entry(1, 10, 2_000, None), unknown], &[]).all.rates.pct_per_hour, 12.0);
    }

    #[test]
    fn maps_are_sorted_by_rate_with_unrecorded_last() {
        let h = summarize(vec![
            entry(1, 10, 90_000, None),
            entry(2, 10, 1_000, Some("slow")),
            entry(3, 1, 50_000, Some("short")),
            entry(4, 10, 5_000, Some("fast")),
            entry(5, 10, 1_000, Some("slow")),
        ], &[]);
        let names: Vec<_> = h.maps.iter().map(|g| g.map.as_ref().map(|m| m.name.as_str())).collect();
        assert_eq!(names, vec![Some("fast"), Some("slow"), Some("short"), None]);
        assert_eq!(h.maps[1].sessions.len(), 2);
        assert_eq!(h.all.sessions.len(), 5);
    }

    #[test]
    fn a_session_is_split_between_its_maps() {
        let stay = |name: &str, minutes: u64, exp_gained| MapStay {
            map: Some(MapName { area: "Area".into(), name: name.into() }),
            active_ms: minutes * MIN,
            exp_gained,
            monsters: Vec::new(),
            party: None,
        };
        let mut e = entry(1, 16, 10_000, None);
        e.stays = vec![stay("hunt", 10, 9_000), stay("town", 5, 1_000), stay("passed", 0, 0)];
        e.map = main_map(&e.stays);
        let h = summarize(vec![e], &[]);
        assert_eq!(h.maps.len(), 2, "passing through isn't listed");
        close(h.maps[0].rates.exp_per_hour, 54_000.0);
        close(h.maps[0].rates.pct_per_hour, 54.0);
        close(h.maps[1].rates.exp_per_hour, 12_000.0);
        // The whole session stays one row overall, under its main map.
        assert_eq!((h.all.sessions.len(), h.all.rates.rated_ms), (1, 16 * MIN));
        assert_eq!(h.all.sessions[0].entry.map.as_ref().unwrap().name, "hunt");
    }

    #[test]
    fn misspelled_maps_are_merged() {
        let stay = |name: &str, minutes: u64, exp_gained| MapStay {
            map: Some(MapName { area: "Kerning City Subway".into(), name: name.into() }),
            active_ms: minutes * MIN,
            exp_gained,
            monsters: Vec::new(),
            party: None,
        };
        let (mut a, mut b) = (entry(1, 10, 5_000, None), entry(2, 2, 900, None));
        a.stays = vec![stay("Transfer Area", 9, 4_000), stay("Transter Area", 1, 1_000)];
        b.stays = vec![stay("Transter Area", 2, 900)];
        let h = summarize(vec![a, b], &[]);
        assert_eq!(h.maps.len(), 1);
        assert_eq!(h.maps[0].map.as_ref().unwrap().name, "Transfer Area");
        assert_eq!(h.maps[0].sessions.len(), 2);
        close(h.maps[0].rates.exp_per_hour, 30_000.0);
    }

    #[test]
    fn rates_per_party_size() {
        let stay = |party, minutes: u64, exp_gained| MapStay {
            map: Some(MapName { area: "Area".into(), name: "subway".into() }),
            active_ms: minutes * MIN,
            exp_gained,
            monsters: Vec::new(),
            party,
        };
        // Solo for 20 minutes, then 10 in a party of two.
        let mut a = entry(1, 30, 30_000, None);
        a.stays = vec![stay(Some(1), 20, 24_000), stay(Some(2), 10, 6_000)];
        // Two of three in a party of two; an older one from before parties were read.
        let mut b = entry(2, 10, 6_000, None);
        b.stays = vec![stay(Some(2), 10, 6_000)];
        let mut c = entry(3, 6, 3_000, None);
        c.stays = vec![stay(None, 6, 3_000)];
        let h = summarize(vec![a, b, c], &[]);
        let rates: Vec<_> = h.maps[0].parties.iter().map(|p| (p.party, p.rates.exp_per_hour.unwrap().round(), p.rates.rated_count)).collect();
        assert_eq!(rates, vec![(Some(1), 72_000.0, 1), (Some(2), 36_000.0, 2), (None, 30_000.0, 1)]);
        // Each session is still one row, under the size it spent the most time in.
        let parties: Vec<_> = h.maps[0].sessions.iter().map(|r| r.entry.party).collect();
        assert_eq!(parties, vec![None, Some(2), Some(1)]);
        assert_eq!(h.all.parties.len(), 3);
    }

    #[test]
    fn a_map_lists_what_was_hunted_there() {
        let seen = |name: &str, level, seen| Monster { name: name.into(), level, seen };
        let session = |started_at, monsters| {
            let mut e = entry(started_at, 10, 1_000, Some("subway"));
            e.stays = vec![MapStay { map: e.map.clone(), active_ms: e.active_ms, exp_gained: e.exp_gained, monsters, party: None }];
            e
        };
        let h = summarize(vec![
            session(1, vec![seen("Stirge", 20, 30), seen("Bubbling", 15, 8)]),
            session(2, vec![seen("Bubbling", 15, 4), seen("Stray", 9, 1)]),
        ], &[]);
        assert_eq!(h.maps[0].monsters, vec![seen("Stirge", 20, 30), seen("Bubbling", 15, 12)]);
    }

    #[test]
    fn hand_edits_rename_relevel_and_remove_monsters() {
        let seen = |name: &str, level, seen| Monster { name: name.into(), level, seen };
        let tag = |name: &str, level| MonsterTag { name: name.into(), level };
        let at = |map: &str, monsters| {
            let mut e = entry(1, 10, 1_000, Some(map));
            e.stays = vec![MapStay { map: e.map.clone(), active_ms: e.active_ms, exp_gained: e.exp_gained, monsters, party: None }];
            e
        };
        let monsters = || vec![seen("Evil Eye", 27, 10), seen("Horny Mushroom", 22, 4), seen("Jr. Boogie", 35, 3), seen("Stirge", 20, 2)];
        let tunnel = || MapName { area: "Area".into(), name: "tunnel".into() };
        let edits = [
            // A misread into a real one: listed once.
            MonsterEdit { map: tunnel(), from: tag("Horny Mushroom", 22), to: Some(tag("Evil Eye", 27)) },
            MonsterEdit { map: tunnel(), from: tag("Jr. Boogie", 35), to: None },
            MonsterEdit { map: tunnel(), from: tag("Stirge", 20), to: Some(tag("Stirge", 21)) },
        ];
        let h = summarize(vec![at("tunnel", monsters()), at("elsewhere", monsters())], &edits);
        let tunnel_group = h.maps.iter().find(|g| g.map.as_ref().unwrap().name == "tunnel").unwrap();
        assert_eq!(tunnel_group.monsters, vec![seen("Evil Eye", 27, 14), seen("Stirge", 21, 2)]);
        assert!(tunnel_group.monsters_edited);
        // Only on that map.
        let other = h.maps.iter().find(|g| g.map.as_ref().unwrap().name == "elsewhere").unwrap();
        assert_eq!(other.monsters.len(), 4);
        assert!(!other.monsters_edited);
    }

    #[test]
    fn no_sessions() {
        let h = summarize(Vec::new(), &[]);
        assert!(h.maps.is_empty() && h.all.sessions.is_empty() && !h.all.rates.projected);
        assert_eq!(h.all.rates.exp_per_hour, None);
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

    #[test]
    fn corrects_maps_and_party_sizes_by_hand() {
        let map = |name: &str| MapName { area: "Dungeon".into(), name: name.into() };
        let stay = |m: Option<MapName>, party| MapStay { map: m, active_ms: 60_000, exp_gained: 100, monsters: Vec::new(), party };
        let mut stays = vec![stay(Some(map("Deep Ant Tunnel !!")), Some(1)), stay(Some(map("Ant Tunnel I")), None), stay(None, Some(2))];
        // Any spelling of the map, and only that map.
        assert!(rename_map(&mut stays, &map("Deep Ant Tunnel II"), &map("Deep Ant Tunnel 2")));
        assert_eq!(stays[0].map, Some(map("Deep Ant Tunnel 2")));
        assert_eq!(stays[1].map, Some(map("Ant Tunnel I")));
        assert!(!rename_map(&mut stays, &map("Somewhere Else"), &map("X")));

        correct_session(&mut stays, 180_000, 300, None, Some(3));
        assert!(stays.iter().all(|s| s.party == Some(3)));
        assert_eq!(stays[2].map, None, "map left alone");
        correct_session(&mut stays, 180_000, 300, Some(&map("Ant Tunnel I")), None);
        assert!(stays.iter().all(|s| s.map == Some(map("Ant Tunnel I")) && s.party == Some(3)));

        // Saved before maps were read: one stay for the whole session.
        let mut old = Vec::new();
        correct_session(&mut old, 600_000, 5_000, None, Some(2));
        assert_eq!(old, vec![MapStay { map: None, active_ms: 600_000, exp_gained: 5_000, monsters: Vec::new(), party: Some(2) }]);
    }
}
