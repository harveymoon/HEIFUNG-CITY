//! [r32-ids] (refactor Step 6.4, #27) Stable lot keys.
//!
//! A lot key (`LotId`) is a generational slotmap key: the lots live in one
//! map for the whole game (a rebuild keeps the lots the works do not touch
//! and removes and inserts the rest in the same map), so a removed lot's key
//! is retired for good: its slot is handed out again only with a newer
//! generation, and a save keeps every slot's generation. An old key never
//! names another lot; looked up, it finds nothing.
//!
//! What a field holding a lot key does when its lot goes is listed below,
//! one row per field. A new field holding a `LotId` fails
//! `every_lot_key_field_is_registered` until it has a row: say there what
//! becomes of it (and handle it, if it should follow its lot).

use super::*;
use crate::world::test_util::TestCity;

/// What becomes of a field's lot key when its lot is removed or re-cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnRemoval {
    /// Moved by the rebuild with what stands on the lot (the building's own
    /// lot, its extras, the parcels and zoning re-cut with it).
    Moves,
    /// Followed to its new key by `World::remap_lot_keys` (the lot its
    /// building moved onto, else the lot under it now), or dropped.
    Remapped,
    /// Cleared by every rebuild and asked for again.
    Cleared,
    /// Derived from the lots and built again whenever they change.
    Rebuilt,
    /// Worked out for one question and dropped (a result, a scratch list).
    Transient,
    /// Kept across rebuilds and read through `lots.get` (or pruned to lots
    /// that are there): a retired key finds nothing.
    Checked,
}
use OnRemoval::*;

/// Every field holding a lot key: `"<file under src/> <Type>.<field>"`
/// (`<Enum>::<Variant>.<field>` for an enum's variant), what becomes of it,
/// and where.
const LOT_KEY_FIELDS: &[(&str, OnRemoval, &str)] = &[
    ("airport.rs Airport.lot", Moves, "facility footprints are lots of their own, made again by the rebuild"),
    ("military.rs Base.lot", Moves, "[r34-offroad] the base's footprint is a lot of its own, made again by every rebuild (`World::base_lot`)"),
    ("buildings.rs Building.lot", Moves, "rebuild: carried onto the new lot (or the building is bought out)"),
    ("cable.rs CableWays.corridor", Rebuilt, "rebuilt with the lines"),
    ("citizens.rs Citizen.pending_footfall", Remapped, "remap_lot_keys: only to the same lot (kept or carried with its shop)"),
    ("corp.rs Campus.pending", Remapped, "remap_lot_keys: only to the same lot, reservations renewed"),
    ("estate.rs DensifyDeal.lots", Remapped, "remap_lot_keys: only to the same lot (kept or carried with its building)"),
    ("estate.rs EstateMarket.backlots", Remapped, "remap_lot_keys, only while still touching its holder"),
    ("estate.rs EstateMarket.reserved", Cleared, "cleared by the rebuild (campus plots renewed)"),
    ("estate.rs EstateMarket.rezoned", Moves, "re-cut with the zoning (plan/parcels.rs, plan/keep.rs)"),
    ("estate.rs EstateMarket.tower_waits", Remapped, "remap_lot_keys; pruned daily to empty plots (`World::forget_tower_waits`)"),
    ("estate.rs Plot.extra_lots", Moves, "rebuild: the extras follow their building"),
    ("estate.rs Plot.pending_lots", Cleared, "plots still waiting are let go by the rebuild"),
    ("events.rs SimEvent::BuildingRemoved.1", Transient, "an event: drained and read the same frame"),
    ("events.rs SimEvent::BurnedDown.1", Transient, "an event: drained and read the same frame"),
    ("events.rs SimEvent::Expropriated.1", Transient, "an event: drained and read the same frame"),
    ("goods.rs GoodsBook.nuclear", Remapped, "remap_lot_keys, with its plant; pruned daily to the plants' lots"),
    ("homeless.rs Camp.lot", Remapped, "remap_lot_keys"),
    ("homeless.rs Spot.lot", Transient, "camp_spots"),
    ("landscape/built_ground.rs Ground.pads", Rebuilt, "rebuild_ground"),
    ("landscape/built_ground.rs Ground.steps", Rebuilt, "rebuild_ground"),
    ("landscape/built_ground.rs Ground.graded", Rebuilt, "rebuild_ground"),
    ("landscape/grade.rs Footing.lot", Transient, "a building of an estate, gathered for each rebuild_ground"),
    ("landscape/grade.rs Garden.park", Transient, "the lots of a park, gathered for each rebuild_ground"),
    ("landscape/grade.rs LotsNear.lots", Transient, "every lot by place, for one rebuild_ground"),
    ("landscape/built_ground.rs Retaining.lot", Rebuilt, "rebuild_ground"),
    ("landscape/built_ground.rs Terrace.lot", Rebuilt, "rebuild_ground"),
    ("park.rs ParkLayout.cluster", Rebuilt, "a park's lots are planned again with their layout"),
    ("parks.rs ParkState.lots", Rebuilt, "the parks pass groups the park lots afresh"),
    ("wild.rs NationalPark.lots", Rebuilt, "[r34-wild] the hourly National Park pass takes its lots from the parks afresh and lays the park out again"),
    ("pillars.rs PillarPlan.buyouts", Transient, "a raised way's column plan, applied at once"),
    ("pillars.rs PillarPlan.lots", Transient, "a raised way's column plan, applied at once"),
    ("pillars.rs Site::Buyout.0", Transient, "a raised way's column plan, applied at once"),
    ("pillars.rs Site::EmptyLot.0", Transient, "a raised way's column plan, applied at once"),
    ("ports.rs Port.lot", Moves, "facility footprints are lots of their own, made again by the rebuild"),
    ("rail/facility.rs Facility.lot", Moves, "facility footprints are lots of their own, made again by the rebuild"),
    ("services/mod.rs Services.coverage", Rebuilt, "the coverage pass after every rebuild"),
    ("services/mod.rs Services.rubble", Remapped, "remap_lot_keys, by where it lies"),
    ("shore.rs BeachState.lots", Rebuilt, "the beach's lots, gathered again"),
    ("shore.rs ShoreState.stair_lots", Checked, "pruned to the lots there (mark_shore_lots)"),
    ("social/groups.rs Garden.lot", Remapped, "remap_lot_keys, by where it grows"),
    ("social/groups.rs Mural.lot", Remapped, "remap_lot_keys, by its wall's building"),
    ("social/groups.rs Work::Garden.lot", Remapped, "remap_lot_keys (null key when gone)"),
    ("social/groups.rs Work::Mural.lot", Remapped, "remap_lot_keys (null key when gone)"),
    ("street_events.rs Spot.lot", Remapped, "remap_lot_keys, a race's meet and finish"),
    ("walk/build.rs LoopInfo.lot", Transient, "walk graph building"),
    ("walk/build.rs Stop::Lot.0", Transient, "walk graph building"),
    ("walk/floors.rs GroundSteps.all", Rebuilt, "the walk graph's floors (`lay_walk_floors`)"),
    ("walk/grounds.rs Grounds.lot", Rebuilt, "the walk graph"),
    ("walk/grounds.rs GroundsJunction.lot", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkGraph.bench_lots", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkGraph.benches", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkGraph.closed", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkNode.lot", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkNode.near", Rebuilt, "the walk graph"),
    ("walk/route.rs RouteIndex.lot_node", Rebuilt, "the walk graph's packed index"),
    ("world/standing.rs Places.lots", Rebuilt, "found again for another walk graph or other lots (`Places::key`)"),
    ("world/cable.rs CityLand.lots", Transient, "a station site search"),
    ("world/cable.rs CityLand.own", Transient, "a station site search"),
    ("world/cable.rs StationSite.lot", Transient, "a station site search"),
    ("world/connectivity.rs Connectivity.across_water", Rebuilt, "connectivity, marked dirty by the rebuild"),
    ("world/connectivity.rs Connectivity.island_lots", Rebuilt, "connectivity, marked dirty by the rebuild"),
    ("world/connectivity.rs Connectivity.road_cut", Rebuilt, "connectivity, marked dirty by the rebuild"),
    ("world/connectivity.rs Connectivity.walk_cut", Rebuilt, "connectivity, marked dirty by the rebuild"),
    ("world/connectivity.rs Island.lots", Rebuilt, "connectivity"),
    ("world/connectivity.rs ParkAccessRow.lot", Transient, "park_access report"),
    ("world/connectivity.rs StrandedArea.lots", Rebuilt, "connectivity"),
    ("world/corp.rs Buy::Land.0", Transient, "a corp's shopping list, bought from at once"),
    ("world/floors_grid.rs FloorsGrid.cells", Rebuilt, "built from the buildings when asked"),
    ("world/food_need.rs FoodSeller.lot", Transient, "the hunger map"),
    ("world/food_need.rs HungerHome.lot", Transient, "the hunger map"),
    ("world/housing/ground.rs HousingSite.lots", Transient, "an estate's site search, built on at once"),
    ("world/housing/ground.rs Quarter.lots", Transient, "an estate's site search"),
    ("world/housing/ground.rs SitePlot.lot", Transient, "an estate's site search"),
    ("world/industry.rs IndustryArea::Lot.0", Transient, "the player's pick, turned into its polygon at once"),
    ("world/parking_market.rs AlleyWay::NextDoor.0", Transient, "an alley's route, cut at once"),
    ("world/placement.rs PlacementSite.joined", Transient, "a placement preview"),
    ("world/placement.rs PlacementSite.lot", Transient, "a placement preview"),
    ("world/plan/rebuild.rs HeldLots.lots", Transient, "one rebuild's held lots"),
    ("world/plan/rebuild.rs HeldLots.near", Transient, "one rebuild's held lots"),
    ("world/plan/rebuild.rs HeldLots.trimmed", Transient, "one rebuild's held lots"),
    ("world/plant_groups.rs PlantGroup.lots", Transient, "plant_groups"),
    ("world/power.rs PlantRow.lots", Transient, "the power section's rows"),
    ("world/power_map.rs PowerSpot.lot", Transient, "the power map"),
    ("world/survey.rs SiteContext.livestock", Transient, "one survey"),
    ("world/survey.rs SiteContext.mines", Transient, "one survey"),
    ("world/survey.rs SiteContext.others", Transient, "one survey"),
    ("world/survey.rs SiteContext.slaughterhouses", Transient, "one survey"),
    ("world/survey.rs SiteContext.smelters", Transient, "one survey"),
    ("world/towers.rs TowerSite.lot", Transient, "a tower site search"),
    ("zoning/parcels.rs Parcel.lot", Moves, "re-cut with the lots (build_lots_from_parcels)"),
    ("world/water/heights.rs GroundJob.locked", Transient, "rebuild_road_heights: the lots levelled last, for one grading"),
    ("world/water/heights.rs GroundJob.pad_at", Transient, "rebuild_road_heights: pads set outright, for one grading"),
    ("vegetation.rs WildCacheInner.lots", Checked, "[r34-trees] a cache of wild densities by lot (not saved, dropped when the land changes), each checked against its lot's centre when read: a retired key is never asked again"),
];

/// Every field of a struct or enum variant in `src/` (tests left out)
/// whose type mentions `LotId`, as `"<file> <Type>.<field>"`; a tuple
/// field by its index (`<Type>.0`, `<Enum>::<Variant>.0`).
fn lot_key_fields() -> Vec<String> {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    let mut dirs = vec![src.clone()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).expect("src is there").flatten() {
            let p = e.path();
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if p.is_dir() {
                if name != "tests" {
                    dirs.push(p);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
                files.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for p in files {
        let rel = p.strip_prefix(&src).expect("under src").to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&p).expect("readable");
        scan_lot_keys(&rel, &text, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// `name: Type` with an optional `pub` / `pub(...)`.
fn named_field(s: &str) -> Option<(String, String)> {
    let s = s.strip_prefix("pub").map_or(s, |r| if let Some(r) = r.strip_prefix('(') { r.split_once(')').map_or(r, |x| x.1) } else { r }).trim_start();
    let (name, ty) = s.split_once(':')?;
    let name = name.trim();
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !ty.starts_with(':')).then(|| (name.to_string(), ty.to_string()))
}

/// [r33-fixes] The fields of a tuple, `(A, Vec<(B, C)>, D)` -> their
/// indices whose type mentions `LotId` (commas inside brackets are not
/// field breaks).
fn tuple_lot_fields(s: &str) -> Vec<usize> {
    let Some(open) = s.find('(') else { return Vec::new() };
    let mut depth = 0i32;
    let (mut parts, mut cur) = (Vec::new(), String::new());
    for ch in s[open..].chars() {
        match ch {
            '(' | '<' | '[' => {
                depth += 1;
                if depth == 1 {
                    continue;
                }
            }
            ')' | '>' | ']' => {
                depth -= 1;
                if depth == 0 {
                    parts.push(std::mem::take(&mut cur));
                    break;
                }
            }
            ',' if depth == 1 => {
                parts.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    parts.iter().enumerate().filter(|(_, t)| t.contains("LotId")).map(|(i, _)| i).collect()
}

/// The lot key fields of one file's text (see `lot_key_fields`).
fn scan_lot_keys(rel: &str, text: &str, out: &mut Vec<String>) {
    // (kind, name, depth it opened at), the variant being read.
    let mut stack: Vec<(bool, String, i32)> = Vec::new();
    let mut depth = 0i32;
    let mut variant = String::new();
    for line in text.lines() {
        let s = line.trim();
        if s.starts_with("#[cfg(test)]") {
            break;
        }
        if s.starts_with("//") {
            continue;
        }
        let decl = s.strip_prefix("pub").map(|r| if let Some(r) = r.strip_prefix('(') { r.split_once(')').map_or(r, |x| x.1) } else { r }).unwrap_or(s).trim_start();
        let mut opened = false;
        for (kw, is_enum) in [("struct ", false), ("enum ", true)] {
            if let Some(rest) = decl.strip_prefix(kw) {
                let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if s.contains('{') {
                    stack.push((is_enum, name, depth));
                    opened = true;
                } else if !is_enum && rest[name.len()..].trim_start().starts_with('(') {
                    // [r33-fixes] a tuple struct, `struct Key(pub LotId);`
                    for i in tuple_lot_fields(&rest[name.len()..]) {
                        out.push(format!("{rel} {name}.{i}"));
                    }
                }
            }
        }
        if let (false, Some((is_enum, name, d))) = (opened, stack.last()) {
            if !is_enum && depth == d + 1 {
                if let Some((f, _)) = named_field(s).filter(|(_, ty)| ty.contains("LotId")) {
                    out.push(format!("{rel} {name}.{f}"));
                }
            } else if *is_enum && depth == d + 1 {
                let head: String = s.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if let Some((v, rest)) = s.split_once('{').filter(|(v, _)| !v.contains('(')) {
                    variant = v.trim().to_string();
                    for part in rest.trim_end_matches(['}', ',', ' ']).split(',') {
                        if let Some((f, _)) = named_field(part.trim()).filter(|(_, ty)| ty.contains("LotId")) {
                            out.push(format!("{rel} {name}::{variant}.{f}"));
                        }
                    }
                } else if !head.is_empty() && s[head.len()..].starts_with('(') {
                    // [r33-fixes] a tuple variant, `Lot(LotId),`
                    for i in tuple_lot_fields(&s[head.len()..]) {
                        out.push(format!("{rel} {name}::{head}.{i}"));
                    }
                }
            } else if *is_enum && depth == d + 2 {
                if let Some((f, _)) = named_field(s).filter(|(_, ty)| ty.contains("LotId")) {
                    out.push(format!("{rel} {name}::{variant}.{f}"));
                }
            }
        }
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
        while stack.last().is_some_and(|(_, _, d)| depth <= *d) {
            stack.pop();
        }
    }
}

/// The scanned fields with no row in `LOT_KEY_FIELDS`.
fn unregistered(found: &[String]) -> Vec<String> {
    found.iter().filter(|f| !LOT_KEY_FIELDS.iter().any(|r| r.0 == f.as_str())).cloned().collect()
}

/// [r33-fixes] (r32 review (g)) The guard itself: a new lot key field of
/// every shape (a named field, a struct variant's field, a tuple variant,
/// a tuple struct, a key inside a container) is found and fails as
/// unregistered; fields that are not lot keys are not.
#[test]
fn the_lot_key_guard_fails_on_an_unhandled_field() {
    let text = "\
pub struct Probe {
    pub lot: LotId,
    others: Vec<(u32, LotId)>,
    count: u32,
}
pub enum ProbeEvent {
    Cut(LotId),
    Pair(u32, HashMap<u8, Vec<LotId>>, LotId),
    Moved { from: LotId, to: Option<LotId> },
    Plain,
    Building(BuildingId),
    Long {
        at: LotId,
    },
}
pub(crate) struct ProbeKey(pub LotId);
struct NotAKey(u64);
";
    let mut found = Vec::new();
    scan_lot_keys("probe.rs", text, &mut found);
    found.sort();
    let want = [
        "probe.rs Probe.lot",
        "probe.rs Probe.others",
        "probe.rs ProbeEvent::Cut.0",
        "probe.rs ProbeEvent::Long.at",
        "probe.rs ProbeEvent::Moved.from",
        "probe.rs ProbeEvent::Moved.to",
        "probe.rs ProbeEvent::Pair.1",
        "probe.rs ProbeEvent::Pair.2",
        "probe.rs ProbeKey.0",
    ];
    assert_eq!(found, want);
    assert_eq!(unregistered(&found), found, "none has a row: the guard would fail on each");
}

/// (#27) A field that holds a lot key has a row saying what becomes of it
/// when its lot goes; a row whose field is gone is taken out.
#[test]
fn every_lot_key_field_is_registered() {
    let found = lot_key_fields();
    assert!(found.len() > 40, "the scan finds the lot key fields ({})", found.len());
    let listed: Vec<&str> = LOT_KEY_FIELDS.iter().map(|r| r.0).collect();
    let missing = unregistered(&found);
    assert!(missing.is_empty(), "lot key fields with no row in LOT_KEY_FIELDS (world/lot_keys_tests.rs): say what becomes of each when its lot goes, and handle it: {missing:#?}");
    let stale: Vec<&str> = listed.iter().copied().filter(|l| !found.iter().any(|f| f == l)).collect();
    assert!(stale.is_empty(), "rows for fields that are gone: {stale:?}");
    // Every remapped field is named in `remap_lot_keys`.
    let rebuild = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/world/plan/rebuild.rs")).expect("rebuild.rs");
    let body = rebuild.split("fn remap_lot_keys").nth(1).expect("remap_lot_keys is there");
    for (f, how, _) in LOT_KEY_FIELDS {
        if *how == Remapped {
            let field = f.rsplit('.').next().expect("a field");
            let owner = f.split(' ').nth(1).and_then(|t| t.split(['.', ':']).next()).expect("a type");
            assert!(body.contains(field) || body.contains(&owner.to_lowercase()), "{f} is said to be remapped, but remap_lot_keys does not name it");
        }
    }
}

/// A town of four blocks zoned and grown, for the rebuild tests.
fn town() -> World {
    let mut w = TestCity::flat().quiet().build();
    for y in [-120.0, 0.0, 120.0] {
        w.add_road(&[Vec2::new(-240.0, y), Vec2::new(240.0, y)], 1, 1);
    }
    for x in [-240.0, 0.0, 240.0] {
        w.add_road(&[Vec2::new(x, -120.0), Vec2::new(x, 120.0)], 1, 1);
    }
    let block = |cx: f32, cy: f32| vec![Vec2::new(cx - 110.0, cy - 50.0), Vec2::new(cx + 110.0, cy - 50.0), Vec2::new(cx + 110.0, cy + 50.0), Vec2::new(cx - 110.0, cy + 50.0)];
    w.add_zone(block(-120.0, -60.0), LandUse::Residential);
    w.add_zone(block(120.0, -60.0), LandUse::Commercial);
    w.add_zone(block(-120.0, 60.0), LandUse::Residential);
    w.add_zone(block(120.0, 60.0), LandUse::Residential);
    w
}

/// (Step 6.4) Lot keys are never handed out twice in a game: a rebuild that
/// re-cuts lots retires the old keys (they find nothing) and gives the new
/// lots keys no lot ever had; a save keeps the retired keys retired.
#[test]
fn lot_keys_are_never_recycled() {
    let mut w = town();
    let mut ever: std::collections::BTreeSet<LotId> = w.lots.keys().collect();
    assert!(ever.len() > 8, "the town has lots ({})", ever.len());
    let mut retired: Vec<LotId> = Vec::new();
    // Streets through the blocks: their lots are re-cut, twice.
    for x in [-120.0, 120.0] {
        let before: Vec<LotId> = w.lots.keys().collect();
        w.add_road(&[Vec2::new(x, -120.0), Vec2::new(x, 120.0)], 1, 1);
        let now: std::collections::BTreeSet<LotId> = w.lots.keys().collect();
        let gone: Vec<LotId> = before.iter().copied().filter(|k| !now.contains(k)).collect();
        assert!(!gone.is_empty(), "the street re-cut lots");
        for k in now.iter().filter(|k| !before.contains(k)) {
            assert!(!ever.contains(k), "{k:?} was handed out before");
        }
        retired.extend(gone);
        ever.extend(now);
    }
    for k in &retired {
        assert!(w.lots.get(*k).is_none(), "a retired key finds nothing");
    }
    // Through a save, and a lot inserted after it.
    let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
    for k in &retired {
        assert!(back.lots.get(*k).is_none(), "still retired after a load");
    }
    back.add_road(&[Vec2::new(-240.0, 60.0), Vec2::new(240.0, 60.0)], 1, 1);
    for k in back.lots.keys() {
        assert!(!retired.contains(&k), "{k:?} handed out again after a load");
    }
}

/// [r33-fixes] (r32 review (h)) Behaviour change 776827ea: keys bound to
/// one plot (a shop's owed footfall, a campus's pending annex plot, a
/// nuclear plant's fuel) follow only the same lot, kept or carried with its
/// building, and are dropped when their lot is cut away, never handed to
/// the neighbour's lot that now lies where it was. Keys on lots the works
/// do not touch stay.
#[test]
fn plot_bound_keys_follow_only_their_own_lot() {
    use crate::world::test_util::built;
    let mut w = town();
    // Every other lot of the west blocks built on; the rest stay empty.
    let mut west: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable() && l.center.x < -10.0).map(|(id, _)| id).collect();
    west.sort_by(|a, b| w.lots[*a].center.x.total_cmp(&w.lots[*b].center.x).then(w.lots[*a].center.y.total_cmp(&w.lots[*b].center.y)));
    let mut standing = Vec::new();
    for l in west.iter().step_by(2) {
        if let Some(b) = built(&mut w, *l) {
            standing.push(b);
        }
    }
    assert!(!standing.is_empty(), "buildings on the west blocks");
    // An empty west lot near the new street's line (it is cut away), and
    // an empty east lot the works do not touch.
    let cut = *west.iter().filter(|l| w.lots[**l].building.is_none()).min_by(|a, b| (w.lots[**a].center.x + 120.0).abs().total_cmp(&(w.lots[**b].center.x + 120.0).abs())).expect("an empty west lot");
    let cut_at = w.lots[cut].center;
    let kept = w.lots.iter().find(|(_, l)| l.usable() && l.center.x > 10.0 && l.building.is_none()).map(|(id, _)| id).expect("an empty east lot");
    let plant = standing[0];
    let plant_lot = w.buildings[plant].lot;
    let fuel = |loads| crate::goods::NuclearFuel { until: 0, convoy: None, loads };
    w.goods.nuclear.insert(plant_lot, fuel(3));
    w.goods.nuclear.insert(cut, fuel(5));
    let shopper = w.citizens.insert(Citizen::newcomer("Shopper".into(), 4242, 35, None, None, Vec2::ZERO, 0));
    w.citizens[shopper].pending_footfall = vec![cut, kept];
    w.corps.campuses.push(crate::corp::Campus {
        building: plant,
        owner: Default::default(),
        brand: Default::default(),
        founded_day: 0,
        annexes: Vec::new(),
        pending: vec![(cut, crate::corp::Annex::Theatre), (kept, crate::corp::Annex::Sports)],
        students: Vec::new(),
        funds: 0.0,
        expansions_total: 0,
    });
    w.add_road(&[Vec2::new(-120.0, -120.0), Vec2::new(-120.0, 120.0)], 1, 1);
    assert!(w.lots.get(cut).is_none(), "the empty lot was cut away");
    let under = w.lots.iter().find(|(_, l)| l.contains(cut_at)).map(|(id, _)| id);
    // Where a lot now lies under the old one's centre, the old rule would
    // have handed the keys to it.
    if let Some(n) = under {
        assert!(!w.citizens[shopper].pending_footfall.contains(&n), "owed footfall is not handed to the lot now under it");
        assert!(!w.corps.campuses[0].pending.iter().any(|(l, _)| *l == n), "nor a campus plot");
    }
    assert_eq!(w.citizens[shopper].pending_footfall, vec![kept], "the untouched lot's footfall stays");
    assert_eq!(w.corps.campuses[0].pending, vec![(kept, crate::corp::Annex::Sports)]);
    // The plant's fuel follows its building's lot (kept or carried).
    let now_lot = w.buildings.get(plant).map(|b| b.lot).expect("the plant stands");
    assert_eq!(w.goods.nuclear.get(&now_lot).map(|f| f.loads), Some(3), "the fuel follows its plant");
    assert_eq!(w.goods.nuclear.len(), 1, "the cut-away lot's fuel is dropped");
}

/// [r33-fixes] (r32 review (i)) A densifying deal's neighbour plots follow
/// their buildings through a re-cut (`EstateMarket::remap_deal_lots`, run by
/// `remap_lot_keys`): a neighbour carried onto a new lot key stays in the
/// deal, a plot cut away drops out. (With stable parcels a re-cut that keeps
/// a lot's outline keeps its key, so a carry onto a new key is rare and the
/// test town's works never make one: the rule is tested on its own.) The
/// deal's withdrawal then reaches the carried neighbour's notice.
#[test]
fn a_densify_deal_keeps_a_carried_neighbour() {
    use crate::world::test_util::built;
    let mut w = town();
    let lots: Vec<LotId> = w.lots.iter().filter(|(_, l)| l.usable()).map(|(id, _)| id).take(4).collect();
    let on: Vec<BuildingId> = lots.iter().filter_map(|l| built(&mut w, *l)).collect();
    let (anchor, kept, carried, cut) = (on[0], lots[1], lots[2], lots[3]);
    let new_key = LotId::default();
    w.estate.deals.insert(anchor, crate::estate::DensifyDeal { day: 0, lots: vec![kept, carried, cut] });
    let same = |l: LotId| if l == kept { Some(kept) } else if l == carried { Some(new_key) } else { None };
    w.estate.remap_deal_lots(same);
    assert_eq!(w.estate.deals[&anchor].lots, vec![kept, new_key], "kept, carried to its new key; the cut plot dropped");
    let _ = on;
}
