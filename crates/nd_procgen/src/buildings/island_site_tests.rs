//! [r23-islands] Harvey's flag 2 of 2026-11-30: island building sites
//! (loads by works barge, no road) show site life: a crawler crane over
//! the low-rise job, the crew while one is hired; drawn clean.

use super::sweep_tests::{faults, odd_lots};
use super::*;

fn top(g: &Geometry) -> f32 {
    g.parts.iter().chain(g.detail.iter().flatten()).flat_map(|p| p.positions.iter()).map(|p| p[1]).fold(0.0f32, f32::max)
}

#[test]
fn an_island_site_has_a_crane_and_draws_clean() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let style = Style::BRICK_STEEL[0];
    let mut bad = Vec::new();
    let mut taller = 0;
    let mut cases = 0;
    for (li, (name, lot)) in odd_lots().iter().enumerate() {
        for floors in [1u8, 2, 4] {
            for p in [0.1f32, 0.5, 0.85] {
                let road = Extras { construction: Some(p), site_crew: 4, ..Extras::default() };
                let water = Extras { site_by_water: true, construction: Some(p), site_crew: 4, ..Extras::default() };
                let g0 = generate_styled_extras(lot, LandUse::Residential, floors, Tier::Mid, 0.8, 31 + li as u64, style, &rules, &pal, &road);
                let g1 = generate_styled_extras(lot, LandUse::Residential, floors, Tier::Mid, 0.8, 31 + li as u64, style, &rules, &pal, &water);
                for (kind, what) in faults(&g1, lot, style) {
                    bad.push(format!("{name} {floors}f at {p}: {kind}: {what}"));
                }
                cases += 1;
                if top(&g1) >= top(&g0) + 3.0 {
                    taller += 1;
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} faulty island sites:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
    // The crawler crane's boom stands over the low-rise work on most
    // island sites (not a lot too narrow for it); a road site of this height has none.
    assert!(taller * 2 >= cases, "a crane over {taller} of {cases} island sites");
}
