//! [r20-arch] Base courses, corner beads and quoins (`footing.rs`).

use super::coplanar_tests::{clash_list, test_lots};
use super::*;
use crate::surface::{Lod, Surface};

fn draw(lot: &Lot, lu: LandUse, style: Style, floors: u8, tier: Tier, seed: u64, footing: bool) -> Geometry {
    footing::OFF.with(|o| o.set(!footing));
    let extras = Extras { dynamic_lights: true, ..Extras::default() };
    let g = generate_styled_extras(lot, lu, floors, tier, 0.5, seed, style, &BuildingRules::default(), &Palette::default(), &extras);
    footing::OFF.with(|o| o.set(false));
    g
}

/// Mid-detail tops of a base course: upward faces at the course's height.
fn course_tops(g: &Geometry) -> usize {
    let mut n = 0;
    for (s, m) in g.detail_iter(Lod::Mid) {
        if !matches!(s, Surface::Concrete | Surface::WornConcrete) {
            continue;
        }
        for t in m.indices.chunks_exact(3) {
            let ys = [t[0], t[1], t[2]].map(|i| m.positions[i as usize][1]);
            let nrm = m.normals[t[0] as usize];
            if nrm[1] > 0.9 && ys.iter().all(|y| (y - footing::COURSE).abs() < 0.002 || (y - 0.453).abs() < 0.002) {
                n += 1;
            }
        }
    }
    n
}

/// The styles PD13 named stand on a base course (on at least one of a few
/// lots and seeds: some draw a glazed or open ground floor on some lots).
#[test]
fn walled_styles_stand_on_a_base_course() {
    let res = test_lots(LandUse::Residential);
    let com = test_lots(LandUse::Commercial);
    let styles = [
        (Style::Tenement, LandUse::Residential),
        (Style::Brutalist, LandUse::Residential),
        (Style::BalconySlab, LandUse::Residential),
        (Style::PastelTerrace, LandUse::Residential),
        (Style::BrickRow, LandUse::Residential),
        (Style::GabledRow, LandUse::Residential),
        (Style::GardenHouse, LandUse::Residential),
        (Style::TimberTerrace, LandUse::Residential),
        (Style::PatchStack, LandUse::Residential),
        (Style::AlleyWalkups, LandUse::Residential),
        (Style::PencilTower, LandUse::Residential),
        (Style::TwinSlab, LandUse::Residential),
        (Style::WalledCity, LandUse::Residential),
        (Style::Shophouse, LandUse::Commercial),
        (Style::RetailBlock, LandUse::Commercial),
        (Style::NeonTower, LandUse::Commercial),
    ];
    let mut missing = Vec::new();
    for (style, lu) in styles {
        let lots = if lu == LandUse::Commercial { &com } else { &res };
        let found = lots.iter().take(4).enumerate().any(|(i, lot)| course_tops(&draw(lot, lu, style, 5, Tier::Mid, 3 + i as u64, true)) > 0);
        if !found {
            missing.push(format!("{style:?}"));
        }
    }
    assert!(missing.is_empty(), "no base course on: {}", missing.join(", "));
}

/// The footing adds no face that z-fights with the building's own (its
/// base mesh changes only by the blank-wall dressing, in the walls' own
/// surfaces).
#[test]
fn footing_is_detail_only_and_adds_no_coplanar_faces() {
    let res = test_lots(LandUse::Residential);
    for style in [Style::Tenement, Style::Brutalist, Style::BalconySlab, Style::PastelTerrace, Style::BrickRow, Style::GabledRow, Style::GardenHouse, Style::TimberTerrace, Style::PatchStack, Style::AlleyWalkups, Style::PencilTower, Style::WalledCity, Style::Courtyard, Style::Villas] {
        for (i, lot) in res.iter().take(3).enumerate() {
            for floors in [3u8, 8] {
                let seed = 21 + i as u64 + floors as u64;
                let (on, off) = (draw(lot, LandUse::Residential, style, floors, Tier::Mid, seed, true), draw(lot, LandUse::Residential, style, floors, Tier::Mid, seed, false));
                for s in [Surface::Glow, Surface::Glass, Surface::Matte] {
                    assert!(on.get(s) == off.get(s), "{style:?}: the footing changed the base {s:?}");
                }
                let (a, b) = (clash_list(&on), clash_list(&off));
                assert!(a.len() <= b.len(), "{style:?} lot {i} {floors}: {} new clashes, e.g. {}", a.len() - b.len(), a.iter().find(|c| !b.iter().any(|x| x.what == c.what)).map_or(String::new(), |c| c.what.clone()));
            }
        }
    }
}

/// Render and concrete masses have corner beads (tall mid-detail Matte
/// strips), stone masses quoins (more mid-detail Concrete), drawn the same
/// twice.
#[test]
fn corners_wear_beads_and_quoins() {
    let res = test_lots(LandUse::Residential);
    let tall = |g: &Geometry| {
        g.detail_iter(Lod::Mid).filter(|(s, _)| matches!(s, Surface::Matte)).map(|(_, m)| m.indices.chunks_exact(3).filter(|t| {
            let ys = [t[0], t[1], t[2]].map(|i| m.positions[i as usize][1]);
            let (lo, hi) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
            m.normals[t[0] as usize][1].abs() < 0.05 && hi - lo > 2.0
        }).count()).sum::<usize>()
    };
    let beads = res.iter().take(4).enumerate().map(|(i, lot)| tall(&draw(lot, LandUse::Residential, Style::Brutalist, 6, Tier::Mid, 5 + i as u64, true))).sum::<usize>();
    assert!(beads > 0, "brutalist blocks have no corner beads");
    let quoins = res.iter().take(4).enumerate().map(|(i, lot)| draw(lot, LandUse::Residential, Style::GabledRow, 3, Tier::Mid, 5 + i as u64, true).detail_iter(Lod::Mid).filter(|(s, _)| matches!(s, Surface::Concrete | Surface::WornConcrete)).map(|(_, m)| m.indices.len() / 3).sum::<usize>()).sum::<usize>();
    let plain = res.iter().take(4).enumerate().map(|(i, lot)| draw(lot, LandUse::Residential, Style::GabledRow, 3, Tier::Mid, 5 + i as u64, false).detail_iter(Lod::Mid).filter(|(s, _)| matches!(s, Surface::Concrete | Surface::WornConcrete)).map(|(_, m)| m.indices.len() / 3).sum::<usize>()).sum::<usize>();
    assert!(quoins > plain, "old stone rows have no quoins ({quoins} vs {plain})");
    let a = draw(&res[0], LandUse::Residential, Style::Brutalist, 6, Tier::Mid, 9, true);
    assert!(a == draw(&res[0], LandUse::Residential, Style::Brutalist, 6, Tier::Mid, 9, true), "not the same twice");
}

/// Probe: triangles by layer with and without the footing for a case
/// (`ND_FOOT_CASE="<style> <land use> <lot> <floors>"`).
#[test]
#[ignore]
fn footing_cost_probe() {
    let case = std::env::var("ND_FOOT_CASE").unwrap_or_else(|_| "Courtyard Civic 8 9".into());
    let w: Vec<&str> = case.split(' ').collect();
    let style = Style::ALL.into_iter().find(|s| format!("{s:?}") == w[0]).expect("style");
    let lu = LandUse::ALL.into_iter().find(|l| format!("{l:?}") == w[1]).expect("land use");
    let li: usize = w[2].parse().unwrap();
    let floors: u8 = w[3].parse().unwrap();
    let lots = super::tests::many_lots(lu);
    let tier = match floors { 2 => Tier::Low, 9 => Tier::Mid, _ => Tier::High };
    let seed = match floors { 2 => 1u64, 9 => 7, _ => 13 } + li as u64;
    for on in [false, true] {
        footing::OFF.with(|o| o.set(!on));
        let g = generate_styled(&lots[li], lu, floors, tier, 0.6, seed, style, &BuildingRules::default(), &Palette::default());
        footing::OFF.with(|o| o.set(false));
        eprintln!("footing {on}: base {} mid {} near {} close {}", g.base_triangle_count(), g.detail_triangle_count(Lod::Mid), g.detail_triangle_count(Lod::Near), g.detail_triangle_count(Lod::Close));
        for l in Lod::DETAIL {
            for (s, m) in g.detail_iter(l) {
                eprintln!("  {l:?} {s:?} {}", m.indices.len() / 3);
            }
        }
    }
}

/// Probe: base course tops per lot for one style (`ND_FOOT_STYLE`).
#[test]
#[ignore]
fn footing_style_probe() {
    let name = std::env::var("ND_FOOT_STYLE").unwrap_or_else(|_| "PastelTerrace".into());
    let style = Style::ALL.into_iter().find(|s| format!("{s:?}") == name).expect("style");
    let lots = super::tests::many_lots(LandUse::Residential);
    for (i, lot) in lots.iter().enumerate().take(12) {
        let g = draw(lot, LandUse::Residential, style, 3, Tier::Mid, 3 + i as u64, true);
        let walls = footing::walls_for_test(&g);
        let ground = walls.iter().filter(|w| w.y.abs() < 0.03).count();
        let ymin = walls.iter().map(|w| w.y).fold(f32::MAX, f32::min);
        eprintln!("lot {i}: walls {} ground {ground} ymin {ymin:.2} tops {}", walls.len(), course_tops(&g));
    }
}

/// [r21-detail] Downpipes (PD9's Left): the pitched-roof terraces' gutters
/// get pipes down the wall under them to the ground, and every pipe stands
/// on a wall's foot (never in the air).
#[test]
fn gutters_get_downpipes_to_the_ground() {
    let res = test_lots(LandUse::Residential);
    let mut missing = Vec::new();
    for style in [Style::PastelTerrace, Style::BrickRow, Style::GardenHouse, Style::GabledRow] {
        let mut grounded = 0;
        for (i, lot) in res.iter().take(4).enumerate() {
            let g = draw(lot, LandUse::Residential, style, 3, Tier::Mid, 5 + i as u64, false);
            let walls = footing::walls_for_test(&g);
            let pipes = downpipes::plan(&g.gutters, &walls, 5 + i as u64);
            for p in &pipes {
                assert!(p.top - p.foot >= 2.0, "{style:?}: a pipe {:.2} m long", p.top - p.foot);
                assert!(walls.iter().any(|w| (w.y - p.foot).abs() < 0.01), "{style:?}: a pipe's foot {} on no wall's foot", p.foot);
            }
            grounded += pipes.iter().filter(|p| p.foot.abs() < 0.05).count();
        }
        if grounded == 0 && style != Style::GabledRow {
            missing.push(format!("{style:?}"));
        }
    }
    assert!(missing.is_empty(), "no downpipe to the ground on: {}", missing.join(", "));
}


/// [r21-detail] The faded painted sign on a blank wall carries words (PD3's
/// Left): somewhere among a few seeds a big blank brick wall gets the sign,
/// and its lettering adds many small triangles in the wall's own surface,
/// all on the wall's face inside the wall. `ND_DUMP_SIGN=<path>` writes the
/// wall's mesh (x along the wall, y, colour) for a look.
#[test]
fn blank_wall_signs_have_lettering() {
    use super::footing::Wall;
    let w = Wall { a: glam::Vec2::new(0.0, 0.0), b: glam::Vec2::new(12.0, 0.0), out: glam::Vec2::new(0.0, -1.0), y: 0.0, top: 16.0, col: [0.55, 0.3, 0.24], surface: Surface::Brick, rect: true };
    let flank = flank::Flank { w, y1: 16.0 };
    let mut best = (0usize, 0u64);
    for seed in 0..64u64 {
        let mut g = Geometry::default();
        flank::dress(&mut g, &[flank], seed);
        let m = g.get(Surface::Brick);
        for p in &m.positions {
            assert!(p[0] > -0.01 && p[0] < 12.01 && p[1] > -0.01 && p[1] < 16.01 && p[2] < 0.0 && p[2] > -0.05, "dressing off the wall: {p:?}");
        }
        let n = m.indices.len() / 3;
        if n > best.0 {
            best = (n, seed);
        }
    }
    let mut g = Geometry::default();
    flank::dress(&mut g, &[flank], best.1);
    assert!(best.0 > 150, "no lettered sign on a blank wall in 64 seeds (most {} triangles)", best.0);
    if let Ok(path) = std::env::var("ND_DUMP_SIGN") {
        let m = g.get(Surface::Brick);
        let tris: Vec<String> = m.indices.chunks_exact(3).map(|t| {
            let p = |i: u32| m.positions[i as usize];
            let c = m.colors[t[0] as usize];
            format!("[{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.4}]", p(t[0])[0], p(t[0])[1], p(t[1])[0], p(t[1])[1], p(t[2])[0], p(t[2])[1], c[0], c[1], c[2], -p(t[0])[2])
        }).collect();
        std::fs::write(path, format!("[{}]", tris.join(","))).unwrap();
    }
}
