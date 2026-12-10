//! [r36-houses] The house kit (`kit::house`) on the styles that use it:
//! their fine parts in the detail bands and the silhouette in the base
//! mesh, within a triangle budget; no two differently coloured faces in
//! one plane; and a suburb street varied house by house.

use super::coplanar_tests::{clash_list, test_lots};
use super::sweep_tests::{lot_of, rect};
use super::*;
use crate::surface::Lod;
use std::collections::BTreeSet;

/// The styles built from the kit, each on its land use.
/// (The cattle farm's farmhouse is the kit's too, but its herd stands cow
/// in cow, back to back: left to the farm.)
const KIT_STYLES: [(Style, LandUse); 6] = [
    (Style::Suburb, LandUse::Residential),
    (Style::McMansion, LandUse::Residential),
    (Style::Mansion, LandUse::Residential),
    (Style::BrickRow, LandUse::Residential),
    (Style::PastelTerrace, LandUse::Residential),
    (Style::PastelVilla, LandUse::Residential),
];

fn lots(lu: LandUse) -> Vec<Lot> {
    let mut v: Vec<Lot> = test_lots(lu).into_iter().take(2).collect();
    v.push(lot_of(&rect(52.0, 34.0), 0.3, Vec2::new(40.0, -60.0)));
    v
}

/// Every kit style at every tier: no coplanar clashes (the kit keeps its
/// boxes' backs off the walls and its steps under the floors).
#[test]
fn house_kit_styles_have_no_coplanar_faces() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut bad = Vec::new();
    for (style, lu) in KIT_STYLES {
        for (li, lot) in lots(lu).iter().enumerate() {
            for tier in Tier::ALL {
                for floors in [1u8, 2, 3] {
                    let ex = Extras { dynamic_lights: true, ..Extras::default() };
                    let g = generate_styled_extras(lot, lu, floors, tier, 0.9, 7 + li as u64 * 13 + floors as u64, style, &rules, &pal, &ex);
                    // (A hedge's end against a garden wall is the
                    // grounds', not the kit's.)
                    for c in clash_list(&g).into_iter().filter(|c| !c.surfaces.contains(&Surface::Foliage)) {
                        bad.push(format!("{style:?} lot {li} {tier:?} {floors}f: {}", c.what));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} coplanar clashes, e.g.:\n{}", bad.len(), bad.iter().step_by((bad.len() / 12).max(1)).take(12).cloned().collect::<Vec<_>>().join("\n"));
}

/// The kit's fine parts are detail: a suburb or McMansion has mid detail
/// (gutters, sills, rails, ridge tiles) and near detail (glazing bars,
/// reveals, balusters), and keeps under half its triangles in the base
/// mesh; a house costs a few thousand triangles, not tens.
#[test]
fn house_kit_detail_is_banded_and_within_budget() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(52.0, 34.0), 0.0, Vec2::ZERO);
    let mut report = Vec::new();
    for style in [Style::Suburb, Style::McMansion, Style::Mansion] {
        for tier in Tier::ALL {
            let g = generate_styled_extras(&lot, LandUse::Residential, 2, tier, 0.9, 21, style, &rules, &pal, &Extras::default());
            let (all, base, mid, near) = (g.triangle_count(), g.base_triangle_count(), g.detail_triangle_count(Lod::Mid), g.detail_triangle_count(Lod::Near));
            report.push(format!("{style:?} {tier:?}: {all} tris ({base} base, {mid} mid, {near} near)"));
            assert!(mid > 200 && near > 200, "{style:?} {tier:?}: {mid} mid, {near} near triangles");
            assert!(base * 2 < all, "{style:?} {tier:?}: {base} of {all} triangles in the base mesh");
            assert!(all < 60_000, "{style:?} {tier:?}: {all} triangles");
        }
    }
    eprintln!("{}", report.join("\n"));
}

/// A suburb street is varied: over a few blocks the houses wear several
/// wall colours and both clapboard and masonry.
#[test]
fn a_suburb_street_is_varied() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(52.0, 34.0), 0.0, Vec2::ZERO);
    let mut colours = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for seed in 1..7u64 {
        let g = generate_styled_extras(&lot, LandUse::Residential, 2, Tier::Mid, 0.9, seed, Style::Suburb, &rules, &pal, &Extras::default());
        for s in [Surface::Wood, Surface::Brick, Surface::Plaster, Surface::WornPlaster, Surface::WornBrick] {
            let m = g.get(s);
            for t in m.indices.chunks_exact(3) {
                let (a, b, c) = (m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]);
                // Big vertical faces: walls.
                let h = a[1].max(b[1]).max(c[1]) - a[1].min(b[1]).min(c[1]);
                if h > 2.5 {
                    let col = m.colors[t[0] as usize];
                    colours.insert([(col[0] * 20.0) as i32, (col[1] * 20.0) as i32, (col[2] * 20.0) as i32]);
                    kinds.insert(s.base() as u8);
                }
            }
        }
    }
    assert!(colours.len() >= 5, "only {} wall colours on six suburb lots", colours.len());
    assert!(kinds.len() >= 2, "one wall material on six suburb lots");
}
