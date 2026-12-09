//! [r19-buildsearch] The Build window's search: every item of every section
//! and sub-section, matched by its name, the other names it goes by (a
//! clinic and a hospital are both Health), its section and sub-section and
//! a few words people look for it by ("power", "bus", "bike"). Word starts,
//! case-insensitive: "clin" finds the clinic, "ps" the passenger station
//! (initials), "busdep" the bus depot (the name run together). Nothing is
//! special-cased by item: whatever the sections list is searched, so new
//! placeables are found without changes here.

use nd_sim::{LandUse, Placeable, PortKind, ServiceKind, Tier};

use super::build::{groups, Cat, Item};

/// One search result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub cat: Cat,
    pub group: &'static str,
    pub item: Item,
    pub score: u32,
}

/// How strongly a field counts: the item's own name most, then the other
/// names it goes by, its keywords, then its section and sub-section.
const W_NAME: u32 = 10;
const W_ALIAS: u32 = 7;
const W_KEYWORD: u32 = 6;
const W_GROUP: u32 = 4;
const W_CAT: u32 = 4;

/// A few words people look an item up by, beyond its names and section.
/// By kind, not by item, so new items of a kind share them.
fn keywords(item: Item, group: &str) -> &'static str {
    let by_group = match group {
        "Sanitation" => "trash garbage rubbish waste refuse bins",
        "Safety" => "safety emergency crime",
        "Health and education" => "",
        "Parking" => "parking car park cars",
        "Marinas" | "Fishing" => "boat boats harbour harbor water",
        "Ports and ferries" => "boat boats ship harbour harbor water",
        "Air" => "air flight fly plane aircraft",
        "Tolls" => "toll charge road pricing",
        _ => "",
    };
    if !by_group.is_empty() {
        return match item {
            Item::Place(Placeable::Dock(PortKind::ShippingPort)) => "boat ship cargo container freight harbour harbor water",
            Item::Place(Placeable::Dock(PortKind::FerryTerminal | PortKind::FerryTerminalLarge)) => "boat ferry ship harbour harbor water transit",
            Item::Place(Placeable::Service(ServiceKind::Vertiport, _)) => "air drone flight fly helicopter",
            _ => by_group,
        };
    }
    match item {
        Item::Road("Path") => "footpath walk walking pedestrian bike bikes cycle cycling",
        Item::Road("Street") => "road lane avenue",
        Item::Road("On-ramp") => "road ramp slip highway motorway",
        Item::Road("Highway") => "road motorway freeway",
        Item::Road("Interchange") => "road junction highway motorway",
        Item::Road("Roundabout") => "road junction circle",
        Item::Road("Crosswalk") => "crossing zebra pedestrian walk footbridge button pelican",
        Item::Road(_) => "road",
        Item::Track => "railway train trains line",
        Item::Zone(LandUse::Park) => "green garden zone",
        Item::Zone(_) => "zone zoning",
        Item::Beach => "beach sand sea shore water park",
        Item::NationalPark => "national park protected wild canyon cliffs lookout cabins rangers visitor centre camping scenery",
        Item::NaturePark => "nature park hill hillside trail woods woodland forest wild natural viewpoint green",
        Item::District => "district neighbourhood neighborhood area",
        Item::BusLines => "bus buses stop stops route routes line",
        Item::MetroLines => "metro subway underground tube train line",
        Item::CableLines => "cable gondola ropeway aerial tram line",
        Item::RailPiece(_) => "railway train trains",
        Item::Place(p) => match p {
            Placeable::Plant(_) => "power electricity energy plant",
            Placeable::Battery(_) => "power electricity energy storage battery",
            Placeable::BusDepot => "bus buses garage transit",
            Placeable::MetroStation => "metro subway underground tube train transit",
            Placeable::CargoHub => "freight cargo lorry lorries truck trucks logistics",
            Placeable::Service(k, _) => match k {
                ServiceKind::Police => "crime cops",
                ServiceKind::Fire => "firefighters fire brigade",
                ServiceKind::Health => "doctor medical ambulance",
                ServiceKind::School => "school education students",
                ServiceKind::University => "school education students campus",
                ServiceKind::Dispatch => "911 emergency calls",
                ServiceKind::Jail => "prison crime",
                ServiceKind::ParkingEnforcement => "parking wardens tickets",
                k if k.is_attraction() => "attraction landmark tourism tourists",
                _ => "",
            },
            _ => "",
        },
    }
}

/// The other names an item goes by: a service's names at every tier, the
/// sim's own name for it.
fn aliases(item: Item) -> String {
    match item.placeable() {
        Some(Placeable::Service(k, _)) => [Tier::Low, Tier::Mid, Tier::High].map(|t| k.tier_label(t)).join(" "),
        Some(p) => p.label(),
        None => String::new(),
    }
}

/// Lower-case words of a text (letters and digits).
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// How well one query word matches a field's words: 0 none, 1 (for query
/// words of five letters or more) a word one wrong letter away
/// ([r19-feat3]: a letter swapped, missing, extra or two side by side
/// switched, "hosptal", "hopsital"), 2 a word starts with it, 3 a whole
/// word, or (for two letters or more) the initials of consecutive words, or
/// the words run together (2).
fn match_word(q: &str, ws: &[String]) -> u32 {
    let mut best = 0;
    for (i, w) in ws.iter().enumerate() {
        if w == q {
            return 3;
        }
        if w.starts_with(q) {
            best = 2;
            continue;
        }
        if best < 2 && q.chars().count() >= 2 && w.starts_with(q.chars().next().unwrap_or(' ')) {
            // Initials ("ps": passenger station) or the words run together
            // ("busdep": bus depot).
            let initials: String = ws[i..].iter().filter_map(|w| w.chars().next()).collect();
            let run: String = ws[i..].concat();
            if initials.starts_with(q) || run.starts_with(q) {
                best = 2;
            }
        }
    }
    if best == 0 && q.chars().count() >= TYPO_MIN && ws.iter().any(|w| one_typo(q, w)) {
        best = 1;
    }
    best
}

/// [r19-feat3] Query words this long or longer may have one wrong letter.
const TYPO_MIN: usize = 5;

/// [r19-feat3] `q` is one wrong letter from `w`, or from the start of `w`
/// (a word still being typed): one letter swapped, missing, extra, or two
/// side by side switched. Words shorter than `TYPO_MIN` letters never
/// match this way.
fn one_typo(q: &str, w: &str) -> bool {
    let q: Vec<char> = q.chars().collect();
    let w: Vec<char> = w.chars().collect();
    if w.len() < TYPO_MIN {
        return false;
    }
    // The whole word, or its start as long as the query, one either side.
    let lens = [q.len().saturating_sub(1), q.len(), q.len() + 1, w.len()];
    lens.iter().any(|&l| l >= TYPO_MIN - 1 && l <= w.len() && edits(&q, &w[..l]) <= 1)
}

/// Edits between two short words (optimal string alignment: swap, insert,
/// delete, or switch two side by side), capped at 2.
fn edits(a: &[char], b: &[char]) -> usize {
    if a.len().abs_diff(b.len()) > 1 {
        return 2;
    }
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    d[n][m].min(2)
}

/// An item's score for the query's words (0: not every word matches).
fn score(qs: &[String], item: Item, cat: Cat, group: &'static str) -> u32 {
    let name = words(&item.label());
    let alias = words(&aliases(item));
    let keys = words(keywords(item, group));
    let grp = words(group);
    let sec = words(cat.label());
    let mut total = 0;
    for q in qs {
        let fields: [(&[String], u32); 5] = [(&name, W_NAME), (&alias, W_ALIAS), (&keys, W_KEYWORD), (&grp, W_GROUP), (&sec, W_CAT)];
        let best = fields.iter().map(|(ws, w)| match match_word(q, ws) {
            0 => 0,
            // One wrong letter counts less than a right start.
            1 => *w - 3,
            2 => *w,
            _ => *w + 2,
        }).max().unwrap_or(0);
        if best == 0 {
            return 0;
        }
        total += best;
    }
    // The name itself starting with the query first.
    if name.first().zip(qs.first()).is_some_and(|(n, q)| n.starts_with(q.as_str())) {
        total += 3;
    }
    total
}

/// Every item of every section that matches `query`, best first (ties in
/// menu order). An empty query finds nothing.
pub fn search(query: &str) -> Vec<Hit> {
    let qs = words(query);
    if qs.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = Vec::new();
    for cat in Cat::ALL {
        for g in groups(cat) {
            for &item in &g.items {
                let s = score(&qs, item, cat, g.name);
                if s > 0 {
                    hits.push(Hit { cat, group: g.name, item, score: s });
                }
            }
        }
    }
    // Stable: equal scores keep the menu's order.
    hits.sort_by(|a, b| b.score.cmp(&a.score));
    hits
}

/// [r19-feat3] The highlighted hit after an arrow key: `delta` hits on
/// (down +1, up -1), skipping the ones `free` says can't be picked (a
/// landmark already built), stopping at the first and last. With no free
/// hit, `sel` as it was.
pub fn step_sel(hits: &[Hit], sel: usize, delta: i32, free: impl Fn(Item) -> bool) -> usize {
    let mut i = sel.min(hits.len().saturating_sub(1));
    let mut steps = delta.unsigned_abs();
    let mut at = i;
    while steps > 0 {
        let next = if delta > 0 { at + 1 } else { match at.checked_sub(1) { Some(n) => n, None => break } };
        if next >= hits.len() {
            break;
        }
        at = next;
        if free(hits[at].item) {
            i = at;
            steps -= 1;
        }
    }
    i
}

/// [r19-feat3] What Enter picks: the highlighted hit if it can be picked,
/// else the best one that can.
pub fn pick(hits: &[Hit], sel: usize, free: impl Fn(Item) -> bool) -> Option<Item> {
    hits.get(sel).filter(|h| free(h.item)).or_else(|| hits.iter().find(|h| free(h.item))).map(|h| h.item)
}

/// [r19-feat3] The hit highlighted when a search starts (or changes): the
/// best one that can be picked.
pub fn first_free(hits: &[Hit], free: impl Fn(Item) -> bool) -> usize {
    hits.iter().position(|h| free(h.item)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::ToolState;
    use nd_sim::power::{BatteryKind, PowerPlantKind};

    fn places(q: &str) -> Vec<Placeable> {
        search(q).into_iter().filter_map(|h| h.item.placeable()).map(|p| p.with_tier(Tier::Mid)).collect()
    }

    #[test]
    fn clin_finds_the_clinic_first() {
        let hits = search("clin");
        assert_eq!(hits.first().and_then(|h| h.item.placeable()), Some(Placeable::Service(ServiceKind::Health, Tier::Mid)), "{hits:?}");
        assert_eq!(hits[0].cat, Cat::Services);
        // Case does not matter.
        assert_eq!(search("CLINIC").first().map(|h| h.item), hits.first().map(|h| h.item));
    }

    #[test]
    fn power_finds_every_plant_and_battery() {
        let found = places("power");
        for k in PowerPlantKind::ALL {
            assert!(found.contains(&Placeable::Plant(k)), "{k:?} missing from {found:?}");
        }
        for k in BatteryKind::ALL {
            assert!(found.contains(&Placeable::Battery(k)), "{k:?} missing");
        }
        // And the plants come first.
        let n = PowerPlantKind::ALL.len() + BatteryKind::ALL.len();
        assert!(search("power").iter().take(n).all(|h| h.cat == Cat::Power));
    }

    #[test]
    fn nonsense_finds_nothing() {
        assert!(search("zzqxv").is_empty());
        assert!(search("").is_empty());
        assert!(search("  ").is_empty());
    }

    #[test]
    fn everyday_words_find_their_kinds() {
        let bus = search("bus");
        assert!(bus.iter().any(|h| h.item == Item::Place(Placeable::BusDepot)));
        assert!(bus.iter().any(|h| h.item == Item::BusLines), "bus stops are placed with the Bus lines tool");
        assert!(places("school").contains(&Placeable::Service(ServiceKind::School, Tier::Mid)));
        assert!(places("school").contains(&Placeable::Service(ServiceKind::University, Tier::Mid)));
        assert!(search("park").iter().any(|h| h.item == Item::Zone(LandUse::Park)));
        assert!(search("bike").iter().any(|h| h.item == Item::Road("Path")));
        let ferry = places("ferry");
        assert!(ferry.contains(&Placeable::Dock(PortKind::FerryTerminal)) && ferry.contains(&Placeable::Dock(PortKind::FerryTerminalLarge)));
        assert!(places("hospital").contains(&Placeable::Service(ServiceKind::Health, Tier::Mid)));
        assert!(places("trash").contains(&Placeable::Service(ServiceKind::Landfill, Tier::Mid)));
        // Initials and words run together.
        assert_eq!(search("busdep").first().map(|h| h.item), Some(Item::Place(Placeable::BusDepot)));
        assert!(places("central st").contains(&Placeable::Rail(nd_sim::RailFacility::Central)));
    }

    #[test]
    fn every_item_finds_itself_by_name() {
        for cat in Cat::ALL {
            for g in groups(cat) {
                for &item in &g.items {
                    let hits = search(&item.label());
                    assert!(hits.iter().any(|h| h.item == item), "{item:?} not found by its own name");
                }
            }
        }
    }

    #[test]
    fn picking_the_top_hit_selects_its_tool() {
        let mut t = ToolState::default();
        let top = search("clin")[0];
        super::super::build::activate(top.item, &mut t);
        assert_eq!(t.tool, crate::tools::Tool::Buildings);
        assert_eq!(t.build.with_tier(Tier::Mid), Placeable::Service(ServiceKind::Health, Tier::Mid));
        let top = search("bus lines")[0];
        super::super::build::activate(top.item, &mut t);
        assert_eq!(t.tool, crate::tools::Tool::Transit);
        assert_eq!(t.transit_mode, crate::tools::TransitMode::Route);
    }

    #[test]
    fn one_wrong_letter_in_a_long_word_still_finds_it() {
        // Swapped, missing, extra, switched.
        for q in ["hospitel", "hosptal", "hosspital", "hopsital", "schol", "unversity", "batery"] {
            assert!(!search(q).is_empty(), "{q} found nothing");
        }
        assert!(places("hosptal").contains(&Placeable::Service(ServiceKind::Health, Tier::Mid)));
        assert!(places("universty").contains(&Placeable::Service(ServiceKind::University, Tier::Mid)));
        // A word still being typed, with a slip.
        assert!(places("hosoit").contains(&Placeable::Service(ServiceKind::Health, Tier::Mid)));
        // Short words must be right: "bux" is not "bus".
        assert!(search("bux").is_empty());
        // Two wrong letters is too many.
        assert!(search("hoxpitxl").is_empty());
        // A right start still beats a slip: "power" finds the plants first.
        assert!(search("power").first().is_some_and(|h| h.cat == Cat::Power));
    }

    #[test]
    fn arrow_keys_walk_the_hits_and_enter_picks_the_highlighted_one() {
        let hits = search("power");
        assert!(hits.len() > 3);
        let all = |_: Item| true;
        let s0 = first_free(&hits, all);
        assert_eq!(s0, 0);
        let s1 = step_sel(&hits, s0, 1, all);
        assert_eq!(s1, 1);
        assert_eq!(step_sel(&hits, s1, -1, all), 0);
        // Stops at the ends.
        assert_eq!(step_sel(&hits, 0, -1, all), 0);
        assert_eq!(step_sel(&hits, hits.len() - 1, 1, all), hits.len() - 1);
        assert_eq!(pick(&hits, s1, all), Some(hits[1].item));
        // Taken ones are skipped, and Enter on one falls back to the best free.
        let second = hits[1].item;
        let free = |i: Item| i != second;
        assert_eq!(step_sel(&hits, 0, 1, free), 2);
        assert_eq!(pick(&hits, 1, free), Some(hits[0].item));
        // Picking selects that tool.
        let mut t = ToolState::default();
        super::super::build::activate(pick(&hits, 2, all).unwrap(), &mut t);
        let mid = |i: Option<Item>| i.and_then(|i| i.placeable()).map(|p| p.with_tier(Tier::Mid));
        assert_eq!(mid(super::super::build::current_item(&t)), mid(Some(hits[2].item)));
    }
}
