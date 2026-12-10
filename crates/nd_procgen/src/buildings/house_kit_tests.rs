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

/// [r36-houses fix] No porch reaches into its house's eaves: on one- and
/// two-storey houses (the kit's and the garden's storeys and plinths),
/// gabled, hipped and gable-fronted, steep and shallow, every vertex of a
/// hood, gabled porch, veranda or portico is under the house roof's
/// soffit, fascia, gutter and barge boards wherever that roof reaches. And
/// the fitting keeps verandas on one-storey houses up to a pitch of 0.85.
#[test]
fn porches_fit_under_the_eaves() {
    use kit::{HouseRoof, PorchKind, RoofLook, RoofSpan};
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(60.0, 60.0), 0.0, Vec2::ZERO);
    let finish = Finish { rules: rules.for_land_use(LandUse::Residential), style: rules.style(Tier::Mid), palette: &pal };
    let c = Ctx::new(&lot, Style::Suburb, LandUse::Residential, 1, Tier::Mid, 1.0, 7, finish, &Extras::default());
    let look = kit::PorchLook { cover: (Surface::Panel, [0.3; 3]), trim: [0.9; 3], floor: (Surface::Concrete, [0.6; 3]) };
    let r = kit::R::new(-6.0, 6.0, -4.5, 4.5);
    let front = c.front_face(&r.poly());
    let (mut bad, mut checked, mut verandas, mut missed) = (Vec::new(), 0, 0, Vec::new());
    for (y0, storey) in [(kit::HOUSE_PLINTH, kit::HOUSE_STOREY), (0.45, 2.8)] {
        for storeys in [1u8, 2] {
            let top = y0 + kit::wall_height(storeys, storey);
            for (kind, front_gable) in [(HouseRoof::Gable, false), (HouseRoof::Hip, false), (HouseRoof::Gable, true), (HouseRoof::Hip, true)] {
                for pitch in [0.42f32, 0.55, 0.7, 0.85, 1.0] {
                    let span = RoofSpan::of(&r, !front_gable);
                    let rise = (span.s * pitch).clamp(1.0, 5.5);
                    let host = kit::HostRoof::new(&span, top, rise, kind, &RoofLook::new((Surface::Panel, [0.3; 3]), (Surface::Plaster, [0.8; 3]), [0.9; 3]));
                    for want in [PorchKind::Hood, PorchKind::Gabled, PorchKind::Veranda, PorchKind::Portico] {
                        for door_t in [0.0f32, 1.6] {
                            let mut g = Geometry::default();
                            let built = kit::front_porch(&mut g, &c, &front, door_t, y0, Some(want), &[host], &look);
                            let what = format!("{storeys} storey (floor {y0}) {kind:?} front_gable {front_gable} pitch {pitch} {want:?} at {door_t} -> {:?}", built.map(|b| b.kind));
                            // Points over every triangle (not just its corners: a
                            // slope can pass through the fascia between them).
                            'mesh: for m in g.parts.iter().chain(g.detail.iter().flatten()) {
                                for t in m.indices.chunks_exact(3) {
                                    let [a, b, d] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                                    for i in 0..=6 {
                                        for j in 0..=(6 - i) {
                                            let p = a + (b - a) * (i as f32 / 6.0) + (d - a) * (j as f32 / 6.0);
                                            let u = host.underside(c.frame.to_local(Vec2::new(p.x, p.z)));
                                            checked += 1;
                                            if p.y > u + 0.002 {
                                                bad.push(format!("{what}: a point at {:.2} over the roof's underside at {u:.2}", p.y));
                                                break 'mesh;
                                            }
                                        }
                                    }
                                }
                            }
                            if storeys == 1 && want == PorchKind::Veranda && pitch <= 0.85 && !front_gable {
                                if built.is_some_and(|b| b.kind == PorchKind::Veranda) {
                                    verandas += 1;
                                } else {
                                    missed.push(what);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 10_000, "only {checked} vertices checked");
    assert!(bad.is_empty(), "{} porches into the eaves, e.g.:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    // 2 floors x 2 roofs x 4 pitches x 2 door places.
    assert!(verandas == 32, "only {verandas} of 32 one-storey verandas fitted; not:
{}", missed.join("
"));
}
