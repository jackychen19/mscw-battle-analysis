use serde::{Deserialize, Serialize};

/// A map's name as the minimap shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapName {
    /// The first line, e.g. `Kerning City Subway`.
    pub area: String,
    /// The second line, e.g. `Transfer Area`.
    pub name: String,
}

impl MapName {
    /// Whether `other` is this map, give or take a misread letter
    /// (`Transter Area`). Only longer words may differ, and never digits:
    /// `Area 1` and `Area 2` are different maps.
    pub fn same_place(&self, other: &MapName) -> bool {
        same_text(&self.area, &other.area) && same_text(&self.name, &other.name)
    }
}

fn same_text(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split_whitespace().collect(), b.split_whitespace().collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || one_letter_apart(a, b) || misread_numeral(a, b))
}

/// A Roman numeral's `I`s read as `!` or `|` (`!!`, `I!` or `!` for `II`): such
/// a word may be any numeral of I's about as long. Clean ones are compared as
/// they are, so `Dungeon I` and `Dungeon II` stay apart.
fn misread_numeral(a: &str, b: &str) -> bool {
    let unsure = |w: &str| w.chars().all(|c| "I!|l".contains(c)) && w.contains(['!', '|']);
    let numeral = |w: &str| !w.is_empty() && w.chars().all(|c| c == 'I');
    (unsure(a) && (numeral(b) || unsure(b)) || unsure(b) && numeral(a)) && a.len().abs_diff(b.len()) <= 1
}

/// Whether a name has a mark no map's name has, `!` or `|`: a misread.
fn misread(map: &MapName) -> bool {
    [&map.area, &map.name].iter().any(|t| t.contains(['!', '|']))
}

/// Two words of at least 4 letters with one letter changed, added or missing.
fn one_letter_apart(a: &str, b: &str) -> bool {
    letter_apart(a, b, 4)
}

/// [`one_letter_apart`] for words of at least `shortest` letters.
fn letter_apart(a: &str, b: &str, shortest: usize) -> bool {
    let (mut a, mut b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len() > b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    if a.len() < shortest || b.len() - a.len() > 1 || a.iter().chain(&b).any(char::is_ascii_digit) {
        return false;
    }
    let same_start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let rest_of_a = same_start + usize::from(a.len() == b.len());
    a.get(rest_of_a..).unwrap_or_default() == &b[(same_start + 1).min(b.len())..]
}

/// For each name in `seen` (with a weight), the heaviest spelling of that map,
/// one without misread marks if there is one.
pub(crate) fn best_spelling<'a>(map: &'a MapName, seen: &'a [(MapName, u64)]) -> &'a MapName {
    seen.iter().filter(|(m, _)| m.same_place(map)).max_by_key(|(m, weight)| (!misread(m), *weight)).map_or(map, |(m, _)| m)
}

/// Adds `weight` to `map`'s entry.
pub(crate) fn add_spelling(seen: &mut Vec<(MapName, u64)>, map: &MapName, weight: u64) {
    match seen.iter_mut().find(|(m, _)| m == map) {
        Some((_, w)) => *w += weight,
        None => seen.push((map.clone(), weight)),
    }
}

/// A session's active time and EXP on one map, all visits together.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapStay {
    /// `None` for time when the map wasn't known.
    pub map: Option<MapName>,
    pub active_ms: u64,
    pub exp_gained: u64,
    /// Monsters fought there, most seen first. Missing from older sessions.
    #[serde(default)]
    pub monsters: Vec<Monster>,
    /// How many were in the party, 1 for solo. A session has a stay per map and
    /// party size. `None` in older sessions, and when it couldn't be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<u32>,
}

/// A monster seen with its tag up, which the game only shows while it's being
/// fought (by anyone).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monster {
    pub name: String,
    pub level: u32,
    /// How many tags were read. Not kills: one monster can be seen many times.
    pub seen: u32,
}

impl Monster {
    /// The same name, give or take a misread letter or a dot.
    fn same_name(&self, other: &Monster) -> bool {
        same_text(&self.name.replace('.', ""), &other.name.replace('.', ""))
    }

    /// The same name with its start or end lost (`Wraith` for `Jr. Wraith`,
    /// `Evil` for `Evil Eye`), a stray capital in front (`TEvil`), a tiny word
    /// misread, or a letter of a short word beside a matching one (`Evil Eve`).
    /// Only at the same level: there are real Wraiths too.
    fn same_but_shortened(&self, other: &Monster) -> bool {
        let words = |m: &Monster| m.name.replace('.', "").split_whitespace().map(without_stray_capital).collect::<Vec<_>>();
        let (a, b) = (words(self), words(other));
        let tiny = |w: &String| w.chars().count() <= 2;
        self.level == other.level
            && (a.ends_with(&b)
                || b.ends_with(&a)
                || a.starts_with(&b)
                || b.starts_with(&a)
                || a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| a == b || tiny(a) && tiny(b))
                || a.len() == b.len()
                    && a.len() >= 2
                    && a.iter().zip(&b).filter(|(a, b)| a != b).count() == 1
                    && a.iter().zip(&b).all(|(a, b)| a == b || letter_apart(a, b, 3)))
    }
}

/// `TEvil` → `Evil`: the edge of a tag's box read as a capital. No monster's
/// name has a word starting with two capitals and going on in lower case.
pub(crate) fn without_stray_capital(word: &str) -> String {
    let c: Vec<char> = word.chars().collect();
    if c.len() >= 4 && c[0].is_uppercase() && c[1].is_uppercase() && c[2..].iter().all(|c| c.is_lowercase()) {
        return c[1..].iter().collect();
    }
    word.into()
}

/// Adds up sightings so each monster is listed once, misread names and levels
/// included: the most seen spelling and level win. Most seen first.
pub fn tally<'a>(sightings: impl IntoIterator<Item = &'a Monster>) -> Vec<Monster> {
    // Every reading once, the surest first, so the odd ones join those.
    let mut readings: Vec<Monster> = Vec::new();
    for s in sightings {
        match readings.iter_mut().find(|m| m.name == s.name && m.level == s.level) {
            Some(m) => m.seen += s.seen,
            None => readings.push(s.clone()),
        }
    }
    readings.sort_by_key(|m| std::cmp::Reverse(m.seen));
    let mut kinds: Vec<Vec<Monster>> = Vec::new();
    for s in readings {
        let at = |is: &dyn Fn(&Monster) -> bool| kinds.iter().position(|k| k.iter().any(is));
        // One at the same level first, so a misread Jr. Wraith doesn't go to the Wraiths.
        let found = at(&|m| m.level == s.level && m.same_name(&s))
            .or_else(|| at(&|m| m.same_but_shortened(&s)))
            .or_else(|| at(&|m| m.same_name(&s)));
        match found {
            Some(i) => kinds[i].push(s),
            None => kinds.push(vec![s]),
        }
    }
    let mut out: Vec<Monster> = kinds
        .into_iter()
        .map(|kind| {
            let seen_with = |is: &dyn Fn(&Monster) -> bool| kind.iter().filter(|m| is(m)).map(|m| m.seen).sum::<u32>();
            let name = &kind.iter().max_by_key(|m| (seen_with(&|o| o.name == m.name), m.name.len())).unwrap().name;
            let level = kind.iter().max_by_key(|m| seen_with(&|o| o.level == m.level)).unwrap().level;
            Monster { name: name.clone(), level, seen: seen_with(&|_| true) }
        })
        .collect();
    out.sort_by_key(|m| std::cmp::Reverse(m.seen));
    out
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
    /// Every spelling read, and how often.
    spellings: Vec<(MapName, u64)>,
    /// Monsters seen since then, credited along with the time.
    sightings: Vec<Monster>,
    /// The party's size, and a new size read once (it must be read twice).
    party: Option<u32>,
    pending_party: Option<u32>,
}

impl MapTracker {
    /// `active_ms` and `exp` are the session's totals so far.
    pub fn feed(&mut self, seen: Option<MapName>, active_ms: u64, exp: u64) {
        let Some(map) = seen else {
            self.pending = None;
            return;
        };
        add_spelling(&mut self.spellings, &map, 1);
        let is = |known: &Option<MapName>| known.as_ref().is_some_and(|m| m.same_place(&map));
        if !is(&self.current) {
            if !is(&self.pending) {
                self.pending = Some(map);
                return;
            }
            let short = active_ms.saturating_sub(self.credited_ms) <= MAX_GAP_MS;
            self.credit(short.then(|| map.clone()), active_ms, exp);
            self.current = Some(map);
        } else {
            self.credit(self.current.clone(), active_ms, exp);
        }
        self.pending = None;
    }

    /// Monsters being fought right now.
    pub fn see(&mut self, monsters: Vec<Monster>) {
        self.sightings.extend(monsters);
    }

    /// The party's size right now, 1 for solo. Time and EXP so far go to the
    /// size before a change.
    pub fn party(&mut self, size: u32, active_ms: u64, exp: u64) {
        if self.party == Some(size) {
            self.pending_party = None;
            return;
        }
        // The first reading is taken as it is: nothing to go wrong against.
        if self.party.is_some() && self.pending_party != Some(size) {
            self.pending_party = Some(size);
            return;
        }
        if self.party.is_some() {
            self.credit_current(active_ms, exp);
        }
        self.party = Some(size);
        self.pending_party = None;
    }

    fn credit_current(&mut self, active_ms: u64, exp: u64) {
        let short = active_ms.saturating_sub(self.credited_ms) <= MAX_GAP_MS;
        self.credit(self.current.clone().filter(|_| short), active_ms, exp);
    }

    /// The split as of the session's end; adds up to its totals.
    pub fn finish(&self, active_ms: u64, exp: u64) -> Vec<MapStay> {
        let mut done = self.clone();
        done.credit_current(active_ms, exp);
        done.place_unknown_party();
        for stay in &mut done.stays {
            if let Some(map) = &mut stay.map {
                *map = best_spelling(map, &done.spellings).clone();
            }
            stay.monsters = tally(&stay.monsters);
        }
        done.stays
    }

    fn credit(&mut self, map: Option<MapName>, active_ms: u64, exp: u64) {
        let ms = active_ms.saturating_sub(self.credited_ms);
        let gained = exp.saturating_sub(self.credited_exp);
        (self.credited_ms, self.credited_exp) = (active_ms, exp);
        if ms == 0 && gained == 0 {
            return;
        }
        let monsters = std::mem::take(&mut self.sightings);
        let party = self.party;
        match self.stays.iter_mut().find(|s| same_map(&s.map, &map) && s.party == party) {
            Some(s) => {
                s.active_ms += ms;
                s.exp_gained += gained;
                s.monsters.extend(monsters);
            }
            None => self.stays.push(MapStay { map, active_ms: ms, exp_gained: gained, monsters, party }),
        }
    }

    /// The seconds before the party was first read go to the map's first
    /// stay with a known party, which they came just before.
    fn place_unknown_party(&mut self) {
        let (unknown, mut known): (Vec<MapStay>, Vec<MapStay>) = std::mem::take(&mut self.stays).into_iter().partition(|s| s.party.is_none());
        for u in unknown {
            match known.iter_mut().find(|k| same_map(&k.map, &u.map)) {
                Some(k) => {
                    k.active_ms += u.active_ms;
                    k.exp_gained += u.exp_gained;
                    k.monsters.extend(u.monsters);
                }
                None => known.push(u),
            }
        }
        self.stays = known;
    }
}

fn same_map(a: &Option<MapName>, b: &Option<MapName>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.same_place(b),
        (a, b) => a == b,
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
    fn a_misspelled_map_is_still_that_map() {
        let mut t = MapTracker::default();
        for (i, name) in ["Transter Area", "Transter Area", "Transfer Area", "Transfer Area", "Transfer Area"].iter().enumerate() {
            t.feed(map(name), (i as u64 + 1) * 3 * SEC, 10 * i as u64);
        }
        assert_eq!(split(t.finish(18 * SEC, 60)), vec![named("Transfer Area", 18, 60)]);
    }

    #[test]
    fn a_numeral_read_as_marks_is_still_that_map() {
        // As read on Deep Ant Tunnel II.
        let mut t = MapTracker::default();
        let reads = ["Deep Ant Tunnel II", "Deep Ant Tunnel II", "Deep Ant Tunnel !!", "Deep Ant Tunnel !!", "Deep Ant Tunne! I!", "Deep Ant Tunnel !"];
        for (i, name) in reads.iter().enumerate() {
            t.feed(map(name), (i as u64 + 1) * 3 * SEC, 10 * i as u64);
        }
        assert_eq!(split(t.finish(21 * SEC, 60)), vec![named("Deep Ant Tunnel II", 21, 60)]);
        // Even when the misreads are the most common.
        let seen = [(map("Tunnel !!").unwrap(), 9), (map("Tunnel II").unwrap(), 1)];
        assert_eq!(best_spelling(&seen[0].0, &seen).name, "Tunnel II");
        let same = |a: &str, b: &str| map(a).unwrap().same_place(&map(b).unwrap());
        assert!(!same("Dungeon I", "Dungeon II"));
        assert!(!same("Tunnel !!", "Tunnel IV"));
    }

    #[test]
    fn same_place_allows_one_wrong_letter_per_long_word() {
        let same = |a: &str, b: &str| map(a).unwrap().same_place(&map(b).unwrap());
        assert!(same("Transfer Area", "Transter Area"));
        assert!(same("Transfer Area", "Transfe Area"));
        assert!(same("Transfer Area", "ransfer Area"));
        assert!(same("Transfer Area", "Transferr Area"));
        assert!(!same("Area 1", "Area 2"));
        assert!(!same("Line1", "Line2"));
        assert!(!same("Dungeon I", "Dungeon II"));
        assert!(!same("West Field", "East Field"));
        assert!(!same("Transfer Area", "Transfer"));
    }

    fn seen(name: &str, level: u32, seen: u32) -> Monster {
        Monster { name: name.into(), level, seen }
    }

    #[test]
    fn monsters_go_to_the_map_they_were_seen_on() {
        let mut t = MapTracker::default();
        t.feed(map("subway"), 3 * SEC, 0);
        t.see(vec![seen("Stirge", 20, 1), seen("Stirge", 20, 1)]);
        t.feed(map("subway"), 6 * SEC, 0);
        t.see(vec![seen("Stirge", 20, 1)]);
        t.feed(map("subway"), 9 * SEC, 0);
        t.feed(map("swamp"), 12 * SEC, 0);
        t.see(vec![seen("Jr. Necki", 21, 1)]);
        t.feed(map("swamp"), 15 * SEC, 0);
        t.see(vec![seen("Jr. Necki", 21, 1)]);
        let stays = t.finish(18 * SEC, 0);
        assert_eq!(stays[0].monsters, vec![seen("Stirge", 20, 3)]);
        assert_eq!(stays[1].monsters, vec![seen("Jr. Necki", 21, 2)]);
    }

    #[test]
    fn tally_outvotes_misreads() {
        let sightings =
            [seen("Stirge", 20, 5), seen("Stirqe", 20, 1), seen("Stirge", 26, 2), seen("Jr. Wraith", 35, 9), seen("Wraith", 48, 1)];
        assert_eq!(tally(&sightings), vec![seen("Jr. Wraith", 35, 9), seen("Stirge", 20, 8), seen("Wraith", 48, 1)]);
    }

    #[test]
    fn each_monster_is_listed_once() {
        // From a real session on Line 1 <Area 2>.
        let real = [seen("Jr. Wraith", 34, 6), seen("Jr Wraith", 34, 1), seen("Wraith", 34, 1)];
        assert_eq!(tally(&real), vec![seen("Jr. Wraith", 34, 8)]);
        let reversed: Vec<_> = real.iter().rev().cloned().collect();
        assert_eq!(tally(&reversed), vec![seen("Jr. Wraith", 34, 8)]);
        // Real Wraiths beside them stay their own.
        let both = [seen("Wraith", 48, 5), seen("Wraith", 34, 1), seen("Jr. Wraith", 34, 6), seen("Jt. Wraith", 34, 1)];
        assert_eq!(tally(&both)[0], seen("Jr. Wraith", 34, 8));
        assert_eq!(tally(&both)[1], seen("Wraith", 48, 5));
        assert_eq!(tally(&both).len(), 2);
        // Deep Ant Tunnel II: a stray capital in front, and the end lost.
        let evil = [seen("Evil Eye", 27, 4), seen("TEvil", 27, 1), seen("Zombie Mushroom", 24, 2)];
        assert_eq!(tally(&evil), vec![seen("Evil Eye", 27, 5), seen("Zombie Mushroom", 24, 2)]);
        // A short word's letter, with the rest of the name the same.
        assert_eq!(tally(&[seen("Evil Eye", 27, 5), seen("Evil Eve", 27, 2)]), vec![seen("Evil Eye", 27, 7)]);
        assert_eq!(tally(&[seen("Evil Eye", 27, 5), seen("Cold Eye", 27, 2)]).len(), 2);
    }

    fn by_party(stays: Vec<MapStay>) -> Vec<(Option<String>, Option<u32>, u64, u64)> {
        stays.into_iter().map(|s| (s.map.map(|m| m.name), s.party, s.active_ms / SEC, s.exp_gained)).collect()
    }

    #[test]
    fn splits_a_map_by_party_size() {
        let mut t = MapTracker::default();
        t.feed(map("a"), 3 * SEC, 0);
        t.feed(map("a"), 6 * SEC, 10);
        t.party(1, 7 * SEC, 10); // the first read: taken at once, and the start goes with it
        t.feed(map("a"), 9 * SEC, 30);
        t.party(2, 13 * SEC, 50); // read once: not yet
        t.feed(map("a"), 15 * SEC, 60);
        t.party(2, 19 * SEC, 90); // twice: from here on
        t.feed(map("a"), 21 * SEC, 100);
        t.party(1, 25 * SEC, 120); // a party bar hidden once
        t.party(2, 31 * SEC, 150);
        t.feed(map("a"), 33 * SEC, 160);
        assert_eq!(
            by_party(t.finish(40 * SEC, 200)),
            vec![(Some("a".into()), Some(1), 19, 90), (Some("a".into()), Some(2), 21, 110)]
        );
    }

    #[test]
    fn a_party_never_read_is_unknown() {
        let mut t = MapTracker::default();
        t.feed(map("a"), 3 * SEC, 0);
        t.feed(map("a"), 6 * SEC, 10);
        assert_eq!(by_party(t.finish(9 * SEC, 20)), vec![(Some("a".into()), None, 9, 20)]);
    }

    #[test]
    fn never_read_is_one_unknown_stay() {
        assert_eq!(split(MapTracker::default().finish(90 * SEC, 5)), vec![(None, 90, 5)]);
    }
}
