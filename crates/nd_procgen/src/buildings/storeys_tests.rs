//! [r30-junctions] (PT31-32) Storeys as drawn: every style's mesh, counted
//! by its lit window rows, against what it says it draws.

use super::*;
use crate::buildings::sweep_tests::{lot_of, rect};

/// The land use a style is drawn for: the first land use whose menu (or a
/// district look's menu) offers it; Residential when none does.
pub(crate) fn home_use(style: Style) -> LandUse {
    let rules = BuildingRules::default();
    for lu in LandUse::ALL {
        for tier in Tier::ALL {
            if rules.options(lu, tier).iter().any(|o| o.style == style) {
                return lu;
            }
            for look in nd_sim::districts::Look::ALL {
                if district::look_styles(look, lu, tier).is_some_and(|m| m.iter().any(|(s, _)| *s == style)) {
                    return lu;
                }
            }
        }
    }
    LandUse::Residential
}

/// The storeys a mesh shows: the highest storey with a lit window in it
/// (each marked window light's middle over the floor height), 0 for none.
pub(crate) fn storeys_shown(g: &Geometry, fh: f32) -> u8 {
    let glow = g.get(crate::surface::Surface::Glow);
    let mut top = 0u8;
    for tri in glow.indices.chunks(3) {
        let v = |k: usize| tri[k] as usize;
        if (0..3).any(|k| !(WINDOW_LIGHT_MARK..WINDOW_LIGHT_MARK + 1.0).contains(&glow.colors[v(k)][3])) {
            continue;
        }
        let ys = [glow.positions[v(0)][1], glow.positions[v(1)][1], glow.positions[v(2)][1]];
        let mid = (ys.iter().copied().fold(f32::MAX, f32::min) + ys.iter().copied().fold(f32::MIN, f32::max)) * 0.5;
        top = top.max((mid / fh).floor().max(0.0) as u8 + 1);
    }
    top
}

/// The floors each style is drawn at in the checks.
const SAMPLES: [u8; 9] = [1, 2, 3, 4, 5, 6, 8, 10, 14];

/// Every style draws the storeys its card shows (`drawn_storeys`), to a
/// storey (a tall shop floor or a lit crown moves the count of window rows
/// by one); a style with nothing to count draws no lit windows. A style
/// drawing fewer storeys than its row says (the garden house's "5 floors"
/// over three storeys, PT31-32) fails here.
#[test]
fn every_style_draws_the_storeys_its_card_shows() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(22.0, 30.0), 0.0, Vec2::new(100.0, 100.0));
    let mut wrong = Vec::new();
    for style in Style::ALL {
        let lu = home_use(style);
        let fh = rules.for_land_use(lu).floor_height;
        for f in SAMPLES {
            let extras = Extras { dynamic_lights: true, ..Extras::default() };
            let g = generate_styled_extras(&lot, lu, f, Tier::Mid, 0.2, 7, style, &rules, &pal, &extras);
            let shown = storeys_shown(&g, fh);
            match drawn_storeys(style, f) {
                Some(d) if shown.abs_diff(d) > 1 => wrong.push(format!("{style:?} at {f} floors: card {d}, drawn {shown}")),
                None if super::storeys::UNCOUNTED.contains(&style) && shown > 0 => wrong.push(format!("{style:?} at {f} floors: {shown} storeys drawn, none counted")),
                _ => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{} styles draw other storeys than their cards show:
{}", wrong.len(), wrong.join("
"));
    // Harvey's Lotus Block: a garden house the sim counts five floors on.
    assert_eq!(drawn_storeys(Style::GardenHouse, 5), Some(3));
}

/// Re-measures every style (`--ignored --nocapture`), for `storeys.rs`.
#[test]
#[ignore]
fn explore_storeys_by_style() {
    let rules = BuildingRules::default();
    let pal = Palette::default();
    let lot = lot_of(&rect(22.0, 30.0), 0.0, Vec2::new(100.0, 100.0));
    for style in Style::ALL {
        let lu = home_use(style);
        let fh = rules.for_land_use(lu).floor_height;
        let row: Vec<String> = [1u8, 2, 3, 4, 5, 6, 8, 10, 14]
            .into_iter()
            .map(|f| {
                let extras = Extras { dynamic_lights: true, ..Extras::default() };
                let g = generate_styled_extras(&lot, lu, f, Tier::Mid, 0.2, 7, style, &rules, &pal, &extras);
                format!("{f}:{}", storeys_shown(&g, fh))
            })
            .collect();
        eprintln!("{style:?} ({lu:?}) {}", row.join(" "));
    }
}
