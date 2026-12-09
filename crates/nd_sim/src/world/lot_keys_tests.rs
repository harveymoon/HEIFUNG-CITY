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
    ("buildings.rs Building.lot", Moves, "rebuild: carried onto the new lot (or the building is bought out)"),
    ("cable.rs CableWays.corridor", Rebuilt, "rebuilt with the lines"),
    ("citizens.rs Citizen.pending_footfall", Remapped, "remap_lot_keys: only to the same lot (kept or carried with its shop)"),
    ("corp.rs Campus.pending", Remapped, "remap_lot_keys: only to the same lot, reservations renewed"),
    ("estate.rs DensifyDeal.lots", Checked, "the deal's neighbours, looked up when it closes"),
    ("estate.rs EstateMarket.backlots", Remapped, "remap_lot_keys, only while still touching its holder"),
    ("estate.rs EstateMarket.reserved", Cleared, "cleared by the rebuild (campus plots renewed)"),
    ("estate.rs EstateMarket.rezoned", Moves, "re-cut with the zoning (plan/parcels.rs, plan/keep.rs)"),
    ("estate.rs Plot.extra_lots", Moves, "rebuild: the extras follow their building"),
    ("estate.rs Plot.pending_lots", Cleared, "plots still waiting are let go by the rebuild"),
    ("goods.rs GoodsBook.nuclear", Remapped, "remap_lot_keys, with its plant; pruned daily to the plants' lots"),
    ("homeless.rs Camp.lot", Remapped, "remap_lot_keys"),
    ("homeless.rs Spot.lot", Transient, "camp_spots"),
    ("landscape/built_ground.rs Ground.pads", Rebuilt, "rebuild_ground"),
    ("landscape/built_ground.rs Ground.steps", Rebuilt, "rebuild_ground"),
    ("landscape/built_ground.rs Retaining.lot", Rebuilt, "rebuild_ground"),
    ("park.rs ParkLayout.cluster", Rebuilt, "a park's lots are planned again with their layout"),
    ("parks.rs ParkState.lots", Rebuilt, "the parks pass groups the park lots afresh"),
    ("pillars.rs PillarPlan.buyouts", Transient, "a raised way's column plan, applied at once"),
    ("pillars.rs PillarPlan.lots", Transient, "a raised way's column plan, applied at once"),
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
    ("walk/grounds.rs Grounds.lot", Rebuilt, "the walk graph"),
    ("walk/grounds.rs GroundsJunction.lot", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkGraph.bench_lots", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkGraph.benches", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkGraph.closed", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkNode.lot", Rebuilt, "the walk graph"),
    ("walk/mod.rs WalkNode.near", Rebuilt, "the walk graph"),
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
    ("world/floors_grid.rs FloorsGrid.cells", Rebuilt, "built from the buildings when asked"),
    ("world/food_need.rs FoodSeller.lot", Transient, "the hunger map"),
    ("world/food_need.rs HungerHome.lot", Transient, "the hunger map"),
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
];

/// Every named field of a struct or enum variant in `src/` (tests left
/// out) whose type mentions `LotId`, as `"<file> <Type>.<field>"`.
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
    // `name: Type,` with an optional `pub` / `pub(...)`.
    let field = |s: &str| -> Option<(String, String)> {
        let s = s.strip_prefix("pub").map_or(s, |r| if let Some(r) = r.strip_prefix('(') { r.split_once(')').map_or(r, |x| x.1) } else { r }).trim_start();
        let (name, ty) = s.split_once(':')?;
        let name = name.trim();
        (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') && !ty.starts_with(':')).then(|| (name.to_string(), ty.to_string()))
    };
    let mut out = Vec::new();
    for p in files {
        let rel = p.strip_prefix(&src).expect("under src").to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&p).expect("readable");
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
                    if s.contains('{') {
                        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                        stack.push((is_enum, name, depth));
                        opened = true;
                    }
                }
            }
            if let (false, Some((is_enum, name, d))) = (opened, stack.last()) {
                if !is_enum && depth == d + 1 {
                    if let Some((f, _)) = field(s).filter(|(_, ty)| ty.contains("LotId")) {
                        out.push(format!("{rel} {name}.{f}"));
                    }
                } else if *is_enum && depth == d + 1 {
                    if let Some((v, rest)) = s.split_once('{') {
                        variant = v.trim().to_string();
                        for part in rest.trim_end_matches(['}', ',', ' ']).split(',') {
                            if let Some((f, _)) = field(part.trim()).filter(|(_, ty)| ty.contains("LotId")) {
                                out.push(format!("{rel} {name}::{variant}.{f}"));
                            }
                        }
                    }
                } else if *is_enum && depth == d + 2 {
                    if let Some((f, _)) = field(s).filter(|(_, ty)| ty.contains("LotId")) {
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
    out.sort();
    out.dedup();
    out
}

/// (#27) A field that holds a lot key has a row saying what becomes of it
/// when its lot goes; a row whose field is gone is taken out.
#[test]
fn every_lot_key_field_is_registered() {
    let found = lot_key_fields();
    assert!(found.len() > 40, "the scan finds the lot key fields ({})", found.len());
    let listed: Vec<&str> = LOT_KEY_FIELDS.iter().map(|r| r.0).collect();
    let missing: Vec<&String> = found.iter().filter(|f| !listed.contains(&f.as_str())).collect();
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
