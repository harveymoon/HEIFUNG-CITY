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
        for s in [Surface::Wood, Surface::Siding, Surface::Stucco, Surface::Brick, Surface::Plaster, Surface::WornPlaster, Surface::WornBrick] {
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
/// two-storey houses (the kit's and the garden's storeys and plinths, the
/// walls as `wall_height` gives them for the porch wanted), gabled, hipped
/// and gable-fronted, steep and shallow, every point over a hood, gabled
/// porch, veranda or portico is under the soffit, fascia, gutter and barge
/// boards of the roof `house_roof` drew (its returned [`kit::HostRoof`]).
/// And the fitting keeps verandas on one-storey houses up to a pitch of
/// 0.85.
#[test]
fn porches_fit_under_the_eaves() {
    use kit::{HouseRoof, PorchKind, RoofLook, RoofSpan};
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(60.0, 60.0), 0.0, Vec2::ZERO);
    let finish = Finish { rules: rules.for_land_use(LandUse::Residential), style: rules.style(Tier::Mid), palette: &pal };
    let c = Ctx::new(&lot, Style::Suburb, LandUse::Residential, 1, Tier::Mid, 1.0, 7, finish, &Extras::default());
    let look = kit::PorchLook { cover: (Surface::Panel, [0.3; 3]), trim: [0.9; 3], floor: (Surface::Concrete, [0.6; 3]) };
    let roof_look = RoofLook::new((Surface::Panel, [0.3; 3]), (Surface::Plaster, [0.8; 3]), [0.9; 3]);
    let r = kit::R::new(-6.0, 6.0, -4.5, 4.5);
    let front = c.front_face(&r.poly());
    kit::porch_check::take();
    let (mut bad, mut verandas, mut missed, mut n) = (Vec::new(), 0, Vec::new(), 0);
    for (y0, storey) in [(kit::HOUSE_PLINTH, kit::HOUSE_STOREY), (0.45, 2.8)] {
        for storeys in [1u8, 2] {
            for (kind, front_gable) in [(HouseRoof::Gable, false), (HouseRoof::Hip, false), (HouseRoof::Gable, true), (HouseRoof::Hip, true)] {
                for pitch in [0.42f32, 0.55, 0.7, 0.85, 1.0] {
                    for want in [PorchKind::Hood, PorchKind::Gabled, PorchKind::Veranda, PorchKind::Portico] {
                        let top = y0 + kit::wall_height(storeys, storey, Some(want));
                        let span = RoofSpan::of(&r, !front_gable);
                        let rise = (span.s * pitch).clamp(1.0, 5.5);
                        // The roof as drawn is the porch's host.
                        let host = kit::house_roof(&mut Geometry::default(), &c, &span, top, rise, kind, &roof_look);
                        for door_t in [0.0f32, 1.6] {
                            let mut g = Geometry::default();
                            let built = kit::front_porch(&mut g, &c, &front, door_t, y0, Some(want), &[host], &look);
                            let seen = kit::porch_check::take();
                            n += 1;
                            let what = format!("{storeys} storey (floor {y0}, eaves {top:.2}) {kind:?} front_gable {front_gable} pitch {pitch} {want:?} at {door_t} -> {:?}", built.map(|b| b.kind));
                            if seen.iter().any(|s| s.over > 0.002) {
                                bad.push(format!("{what}: {:.3} m into the eaves", seen.iter().map(|s| s.over).fold(f32::MIN, f32::max)));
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
    assert!(n == 640, "{n} porches tried");
    assert!(bad.is_empty(), "{} porches into the eaves, e.g.:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    // 2 floors x 2 roofs x 4 pitches x 2 door places.
    assert!(verandas == 32, "only {verandas} of 32 one-storey verandas fitted; not:\n{}", missed.join("\n"));
}

/// [r36-houses fix 2] Every style that builds a porch from the kit (suburb,
/// McMansion, mansion, the garden suburb's houses, bungalows, cul-de-sacs,
/// manor and corner cafe, the cattle farm's farmhouse), at one, two and
/// three storeys and every tier: each porch is under the roofs its style
/// fitted it to (`kit::porch_check`, points over every triangle), and some
/// of each kind are built.
#[test]
fn porches_stay_under_the_eaves_in_every_style() {
    use kit::PorchKind;
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let styles = [Style::Suburb, Style::McMansion, Style::Mansion, Style::GardenHouse, Style::Bungalow, Style::CulDeSac, Style::GardenManor, Style::CornerCafe, Style::CowFarm];
    let mut lots_all: Vec<Lot> = test_lots(LandUse::Residential).into_iter().take(3).collect();
    lots_all.push(lot_of(&rect(52.0, 34.0), 0.3, Vec2::new(40.0, -60.0)));
    lots_all.push(lot_of(&rect(90.0, 70.0), 0.0, Vec2::ZERO));
    kit::porch_check::take();
    let (mut bad, mut kinds, mut n) = (Vec::new(), BTreeSet::new(), 0);
    for style in styles {
        let lu = if style == Style::CowFarm { LandUse::Industrial } else { LandUse::Residential };
        for (li, lot) in lots_all.iter().enumerate() {
            for tier in Tier::ALL {
                for floors in [1u8, 2, 3] {
                    for seed in [3u64, 11, 29] {
                        let _ = generate_styled_extras(lot, lu, floors, tier, 0.9, seed + li as u64 * 7, style, &rules, &pal, &Extras::default());
                        for s in kit::porch_check::take() {
                            n += 1;
                            if let Some(k) = s.kind {
                                kinds.insert(format!("{k:?}"));
                            }
                            if s.over > 0.002 {
                                bad.push(format!("{style:?} lot {li} {tier:?} {floors}f seed {seed}: a {:?} {:.3} m into the eaves", s.kind, s.over));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(n > 500, "only {n} porches");
    assert!(bad.is_empty(), "{} of {n} porches into the eaves, e.g.:\n{}", bad.len(), bad.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
    for k in [PorchKind::Hood, PorchKind::Gabled, PorchKind::Veranda, PorchKind::Portico] {
        assert!(kinds.contains(&format!("{k:?}")), "no {k:?} built in any style ({kinds:?})");
    }
}

/// [r36-houses fix 2] `HostRoof::underside` is the roof `house_roof` drew:
/// no point of its covering, soffit, fascia, gutters, barge boards or tiles
/// is below it (so what fits under it fits under the roof), and it is
/// never more than a fascia's depth under the lowest of them (so porches
/// are not pushed down for nothing). Gabled and hipped, both ways round,
/// steep and shallow, with and without overhangs.
#[test]
fn host_roof_is_the_roof_drawn() {
    use kit::{HouseRoof, RoofLook, RoofSpan};
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(60.0, 60.0), 0.0, Vec2::ZERO);
    let finish = Finish { rules: rules.for_land_use(LandUse::Residential), style: rules.style(Tier::Mid), palette: &pal };
    let c = Ctx::new(&lot, Style::Suburb, LandUse::Residential, 1, Tier::Mid, 1.0, 7, finish, &Extras::default());
    let mut checked = 0;
    for (w, d) in [(12.0f32, 9.0f32), (7.0, 11.0)] {
        let r = kit::R::new(-w * 0.5, w * 0.5, -d * 0.5, d * 0.5);
        for kind in [HouseRoof::Gable, HouseRoof::Hip] {
            for along_u in [true, false] {
                for pitch in [0.42f32, 0.7, 1.0] {
                    for (eave, verge) in [(0.45f32, 0.3f32), (0.25, 0.15)] {
                        // The gable ends in the walls' own surface, left out
                        // (they are wall, under the roof).
                        let look = RoofLook { eave, verge, ..RoofLook::new((Surface::Panel, [0.3; 3]), (Surface::Stone, [0.8; 3]), [0.9; 3]) };
                        let span = RoofSpan::of(&r, along_u);
                        let mut g = Geometry::default();
                        let host = kit::house_roof(&mut g, &c, &span, 3.4, (span.s * pitch).clamp(1.0, 5.5), kind, &look);
                        let what = format!("{w}x{d} {kind:?} along_u {along_u} pitch {pitch} eave {eave}");
                        for (s, m) in g.iter().chain([Lod::Mid, Lod::Near].into_iter().flat_map(|l| g.detail_iter(l))) {
                            if s == Surface::Stone {
                                continue;
                            }
                            for t in m.indices.chunks_exact(3) {
                                let [a, b, e] = [0, 1, 2].map(|k| Vec3::from(m.positions[t[k] as usize]));
                                // The soffits and the fascias' undersides (level
                                // or sloped), outside the walls.
                                let soffit = (b - a).cross(e - a).normalize_or_zero().y.abs() > 0.3 && s == kit::TRIM_S;
                                for i in 0..=8 {
                                    for j in 0..=(8 - i) {
                                        let p = a + (b - a) * (i as f32 / 8.0) + (e - a) * (j as f32 / 8.0);
                                        let q = c.frame.to_local(Vec2::new(p.x, p.z));
                                        let u = host.underside(q);
                                        checked += 1;
                                        assert!(p.y >= u - 0.003, "{what}: the roof drawn at {:.3} is under its underside {u:.3} at {q:?}", p.y);
                                        let outside = q.x.abs() > w * 0.5 + 0.02 || q.y.abs() > d * 0.5 + 0.02;
                                        if soffit && outside {
                                            assert!(u >= p.y - 0.36, "{what}: the underside {u:.3} at {q:?} is far under the soffit drawn ({:.3})", p.y);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 100_000, "only {checked} points");
}

/// [r36-houses fix 2] A crew can still paint a kit house's front: the
/// plinth, porch, steps and windows leave the mural a wall (it used to
/// fall back to a free-standing wall in the front garden).
#[test]
fn a_kit_house_front_takes_a_mural() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let (mut painted, mut tried, mut missed) = (0, 0, Vec::new());
    for style in [Style::Suburb, Style::GardenHouse, Style::Bungalow, Style::McMansion] {
        let lot = if style == Style::McMansion { lot_of(&rect(64.0, 44.0), 0.0, Vec2::ZERO) } else { lot_of(&rect(30.0, 25.0), 0.0, Vec2::ZERO) };
        for tier in Tier::ALL {
            for seed in 1..6u64 {
                let g = generate_styled_extras(&lot, LandUse::Residential, 2, tier, 0.9, seed, style, &rules, &pal, &Extras::default());
                let front = (lot.front_edge[0] + lot.front_edge[1]) * 0.5;
                tried += 1;
                match crate::social::facade_spot(&g, front, lot.front_dir) {
                    Some(_) => painted += 1,
                    None => missed.push(format!("{style:?} {tier:?} seed {seed}")),
                }
            }
        }
    }
    assert!(painted * 10 >= tried * 9, "only {painted} of {tried} kit house fronts take a mural; not: {}", missed.join(", "));
}

/// [r41-homes] Every kind of home: (style, floors) it is surveyed at.
pub(super) const HOME_KINDS: [(Style, u8); 30] = [
    (Style::Suburb, 2),
    (Style::GardenHouse, 2),
    (Style::Bungalow, 1),
    (Style::CulDeSac, 2),
    (Style::McMansion, 2),
    (Style::Mansion, 3),
    (Style::GardenManor, 2),
    (Style::Villas, 3),
    (Style::Tenement, 5),
    (Style::Courtyard, 6),
    (Style::Brutalist, 12),
    (Style::BalconySlab, 12),
    (Style::GardenTower, 24),
    (Style::Crystal, 30),
    (Style::Stacks, 5),
    (Style::FusedBlock, 6),
    (Style::Shacks, 1),
    (Style::TrailerPark, 1),
    (Style::Huts, 1),
    (Style::DomeHouse, 2),
    (Style::CapsuleTower, 14),
    (Style::StiltTower, 16),
    (Style::SaucerHouse, 2),
    (Style::PopsicleDome, 8),
    (Style::TwinDomes, 2),
    (Style::DomePods, 2),
    (Style::SaucerStack, 12),
    (Style::CowFarm, 1),
    (Style::MegaBlock, 40),
    (Style::Campground, 1),
];

/// Not a check: [r41-homes] triangles per home kind and band (base, mid,
/// near, close), averaged over two lots and three seeds at the mid tier
/// (`cargo test -p nd_procgen home_triangles -- --ignored --nocapture`).
#[test]
#[ignore]
fn home_triangles() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = [lot_of(&rect(22.0, 32.0), 0.3, Vec2::new(10.0, 20.0)), lot_of(&rect(46.0, 40.0), 0.0, Vec2::ZERO)];
    for (style, floors) in HOME_KINDS {
        let lu = match style {
            Style::Campground => LandUse::Park,
            Style::CowFarm => LandUse::Industrial,
            _ => LandUse::Residential,
        };
        let mut s = [0usize; 4];
        let mut n = 0;
        for lot in &lots {
            for seed in [3u64, 11, 29] {
                let g = generate_styled_extras(lot, lu, floors, Tier::Mid, 0.5, seed, style, &rules, &pal, &Extras { dynamic_lights: true, ..Extras::default() });
                s[0] += g.base_triangle_count();
                s[1] += g.detail_triangle_count(Lod::Mid);
                s[2] += g.detail_triangle_count(Lod::Near);
                s[3] += g.detail_triangle_count(Lod::Close);
                n += 1;
            }
        }
        println!("TRIS {style:?} {floors}f: base {} mid {} near {} close {} total {}", s[0] / n, s[1] / n, s[2] / n, s[3] / n, s.iter().sum::<usize>() / n);
    }
}
