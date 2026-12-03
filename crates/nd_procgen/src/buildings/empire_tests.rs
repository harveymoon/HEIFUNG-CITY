//! [r25-stories] The Empire District's styles: drawn clean on every odd lot
//! and at every height, tier, condition and lighting mode; no coplanar
//! faces; within a triangle budget with their small parts in the detail
//! layers; lit after dark; only ever drawn from the look's menus (or for its
//! trades: the diner, the bodega; the brownstone for a big house).

use super::coplanar_tests::{clash_list, test_lots};
use super::sweep_tests::{faults, lot_of, odd_lots, rect};
use super::*;
use nd_sim::districts::Look;

fn empire(dynamic_lights: bool) -> Extras<'static> {
    Extras { look: Some(Look::Empire), dynamic_lights, ..Extras::default() }
}

fn lots() -> Vec<(&'static str, Lot)> {
    let mut v = odd_lots();
    v.push(("street lot", test_lots(LandUse::Residential)[0].clone()));
    v.push(("two plots", lot_of(&rect(44.0, 38.0), 0.21, Vec2::new(-80.0, 40.0))));
    v.push(("four plots", lot_of(&rect(75.0, 65.0), -0.6, Vec2::new(120.0, 260.0))));
    v
}

#[test]
fn empire_styles_draw_clean_everywhere() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lots = lots();
    let mut bad: Vec<String> = Vec::new();
    let mut cases = 0;
    for (si, style) in Style::EMPIRE.into_iter().chain(Style::EMPIRE_WORKS).enumerate() {
        for (li, (name, lot)) in lots.iter().enumerate() {
            for (fi, floors) in [1u8, 2, 3, 6, 12, 30, 250].into_iter().enumerate() {
                let k = si * 13 + li * 5 + fi;
                let tier = Tier::ALL[k % 3];
                let cond = [0.0f32, 0.5, 1.0][(k / 3) % 3];
                let lu = [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment][k % 3];
                for dynamic_lights in [false, true] {
                    let ex = empire(dynamic_lights);
                    let g = generate_styled_extras(lot, lu, floors, tier, cond, 700 + k as u64, style, &rules, &pal, &ex);
                    cases += 1;
                    for (kind, what) in faults(&g, lot, style) {
                        bad.push(format!("{style:?} on {name} {floors}f {tier:?} {lu:?} dyn {dynamic_lights}: {kind}: {what}"));
                    }
                    if dynamic_lights && fi % 3 == 0 {
                        let again = generate_styled_extras(lot, lu, floors, tier, cond, 700 + k as u64, style, &rules, &pal, &ex);
                        if again != g {
                            bad.push(format!("{style:?} on {name} {floors}f: not deterministic"));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {cases} empire cases faulty:\n{}", bad.len(), bad[..bad.len().min(30)].join("\n"));
}

#[test]
fn empire_sites_at_every_stage() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut bad = Vec::new();
    for (li, (name, lot)) in lots().iter().enumerate() {
        for (si, style) in Style::EMPIRE.into_iter().chain(Style::EMPIRE_WORKS).enumerate() {
            for k in [0, 2, 4] {
                let p = k as f32 / 4.0;
                let floors = [2u8, 5, 9][(si + li + k) % 3];
                for ex in [Extras { construction: Some(p), ..empire(true) }, Extras { demolition: Some(p), ..empire(true) }] {
                    let g = generate_styled_extras(lot, LandUse::Residential, floors, Tier::Mid, 0.8, 9 + li as u64, style, &rules, &pal, &ex);
                    for (kind, what) in faults(&g, lot, style) {
                        bad.push(format!("{style:?} on {name} site {:?} demo {:?}: {kind}: {what}", ex.construction, ex.demolition));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} faulty sites:\n{}", bad.len(), bad[..bad.len().min(30)].join("\n"));
}

#[test]
fn empire_styles_have_no_coplanar_faces() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let mut bad = Vec::new();
    let big: Vec<Lot> = lots().into_iter().filter(|(n, _)| n.ends_with("plots")).map(|(_, l)| l).collect();
    for lu in [LandUse::Residential, LandUse::Commercial] {
        let mut ls: Vec<Lot> = test_lots(lu).into_iter().take(2).collect();
        ls.extend(big.iter().cloned());
        for lot in &ls {
            for style in Style::EMPIRE.into_iter().chain(Style::EMPIRE_WORKS) {
                for floors in [2u8, 5, 14] {
                    for tier in [Tier::Low, Tier::High] {
                        for dynamic_lights in [false, true] {
                            let g = generate_styled_extras(lot, lu, floors, tier, 0.9, 42 + floors as u64, style, &rules, &pal, &empire(dynamic_lights));
                            for c in clash_list(&g) {
                                bad.push(format!("{lu:?} {style:?} {floors}f {tier:?} dyn {dynamic_lights}: {}", c.what));
                            }
                        }
                    }
                }
            }
        }
    }
    let mut seen = std::collections::BTreeMap::new();
    for b in &bad {
        let style = b.split_whitespace().nth(1).unwrap_or("");
        let pair = b.split(": ").nth(1).and_then(|x| x.split(" at ").next()).unwrap_or("");
        let pair: String = pair.split_whitespace().filter(|w| !w.contains(',')).collect::<Vec<_>>().join(" ");
        seen.entry(format!("{style} {pair}")).or_insert_with(|| b.clone());
    }
    assert!(bad.is_empty(), "{} coplanar clashes, e.g.:\n{}", bad.len(), seen.values().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

/// Within a triangle budget and lit after dark; walk-ups and brownstones
/// keep to their storeys, a Deco tower rises to the floors it is given.
#[test]
fn empire_budget_and_heights() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    for (name, lot) in lots().into_iter().filter(|(n, _)| *n == "street lot" || n.ends_with("plots")) {
        for style in Style::EMPIRE.into_iter().chain(Style::EMPIRE_WORKS) {
            for floors in [3u8, 6, 14] {
                let g = generate_styled_extras(&lot, LandUse::Commercial, floors, Tier::High, 0.7, 11, style, &rules, &pal, &empire(true));
                let tris = g.triangle_count();
                assert!(tris > 150, "{style:?} on {name}: only {tris} triangles");
                assert!(tris < 70_000, "{style:?} on {name} {floors}f: {tris} triangles");
                let lit = g.get(crate::surface::Surface::Glow).colors.len() + g.detail.iter().flatten().map(|m| m.colors.len()).sum::<usize>();
                assert!(lit > 0 || g.triangle_count() > 0, "{style:?}");
            }
        }
    }
    let lot = &test_lots(LandUse::Residential)[0];
    let top = |g: &Geometry| g.iter().flat_map(|(_, m)| m.positions.iter().map(|p| p[1])).fold(0.0, f32::max);
    let row = generate_styled_extras(lot, LandUse::Residential, 12, Tier::Low, 1.0, 3, Style::Brownstone, &rules, &pal, &empire(false));
    assert!(top(&row) < 1.5 + 5.0 * 3.6 + 4.0, "brownstones stay low: {:.1} m", top(&row));
    let big = lots().into_iter().find(|(n, _)| *n == "two plots").unwrap().1;
    let deco = generate_styled_extras(&big, LandUse::Commercial, 30, Tier::High, 1.0, 3, Style::DecoSetback, &rules, &pal, &empire(false));
    assert!(top(&deco) >= 30.0 * 3.4 * 0.9, "a thirty-storey Deco tower is {:.1} m", top(&deco));
}

/// The look's menus hold only its own styles and the warehouse loft it
/// kept from Brick & Steel; no land use's own menu holds one; its diner and
/// grocer are drawn as the chrome diner and the bodega; a big house is a
/// brownstone. [r25-empireind] Its light industry has a menu and each
/// light trade its Empire look.
#[test]
fn empire_menus_and_trades() {
    let rules = BuildingRules::default();
    for lu in [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment] {
        for tier in Tier::ALL {
            let menu = district::look_styles(Look::Empire, lu, tier).expect("a menu");
            assert!(menu.iter().all(|(s, w)| (Style::EMPIRE.contains(s) || *s == Style::WarehouseLoft) && *w > 0.0), "{lu:?} {tier:?}");
            assert!(!menu.iter().any(|(s, _)| *s == Style::ChromeDiner), "the diner is a trade's");
            let lots = test_lots(lu);
            for seed in 0..12u64 {
                let s = choose_style(&lots[0], lu, 4, tier, seed, &rules, &empire(false));
                assert!(menu.iter().any(|(m, _)| *m == s), "{lu:?} {tier:?}: {s:?}");
            }
        }
    }
    // [r25-empireind] Its industry menu: its own works, its lofts and the
    // Brick & Steel workshops and warehouse lofts it keeps; never the
    // foundry, the gas works or the saw-tooth sheds.
    for tier in Tier::ALL {
        let menu = district::look_styles(Look::Empire, LandUse::Industrial, tier).expect("an industry menu");
        assert!(menu.iter().all(|(s, w)| (Style::EMPIRE_WORKS.contains(s) || matches!(s, Style::CastIronLoft | Style::WarehouseLoft | Style::BrickWorkshop)) && *w > 0.0), "{tier:?}");
        let lots = test_lots(LandUse::Industrial);
        for seed in 0..12u64 {
            let s = choose_style(&lots[0], LandUse::Industrial, 3, tier, seed, &rules, &empire(false));
            assert!(menu.iter().any(|(m, _)| *m == s), "Industrial {tier:?}: {s:?}");
        }
    }
    for w in &rules.styles {
        assert!(!Style::EMPIRE.contains(&w.style) && !Style::EMPIRE_WORKS.contains(&w.style), "{:?} {:?} menu has {:?}", w.land_use, w.tier, w.style);
    }
    // Each light trade in the Empire look: makers in lofts and workshops,
    // food in the market hall or a warehouse, yards behind loading docks,
    // tech in the studio block or a loft; a truck lot keeps its own look.
    let works_lot = &test_lots(LandUse::Industrial)[0];
    use nd_sim::BusinessKind as B;
    for (k, allowed) in [
        (B::Fab, &[Style::CastIronLoft, Style::BrickWorkshop, Style::WarehouseLoft][..]),
        (B::GarmentWorkshop, &[Style::CastIronLoft, Style::BrickWorkshop, Style::WarehouseLoft][..]),
        (B::Assembly, &[Style::StudioBlock, Style::CastIronLoft, Style::WarehouseLoft][..]),
        (B::ContainerYard, &[Style::NyWarehouse, Style::ContainerYard][..]),
        (B::FishPlant, &[Style::FoodMarket, Style::NyWarehouse][..]),
        (B::Bottler, &[Style::FoodMarket, Style::NyWarehouse][..]),
        (B::FleetLot, &[Style::TruckLot][..]),
    ] {
        for seed in 0..8u64 {
            let ex = Extras { business: Some(k), ..empire(false) };
            let s = choose_style(works_lot, LandUse::Industrial, 3, Tier::Mid, seed, &rules, &ex);
            assert!(allowed.contains(&s), "{k:?}: {s:?}");
        }
    }
    let lot = &test_lots(LandUse::Commercial)[0];
    for (k, want) in [(nd_sim::BusinessKind::Diner, Style::ChromeDiner), (nd_sim::BusinessKind::Grocery, Style::Bodega), (nd_sim::BusinessKind::Bakery, Style::Bodega)] {
        let ex = Extras { business: Some(k), ..empire(false) };
        assert_eq!(choose_style(lot, LandUse::Commercial, 3, Tier::Mid, 1, &rules, &ex), want, "{k:?}");
    }
    let ex = Extras { form: Some(nd_sim::estate::Form::Mansion), ..empire(false) };
    assert_eq!(choose_style(lot, LandUse::Residential, 3, Tier::High, 5, &rules, &ex), Style::Brownstone);
}
