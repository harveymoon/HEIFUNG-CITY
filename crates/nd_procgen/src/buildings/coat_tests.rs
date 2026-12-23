use super::*;
use crate::buildings::{generate_styled_extras, BuildingRules, Extras};
use crate::palette::Palette;
use nd_sim::Tier;

fn drawn(style: Style, seed: u64, lu: LandUse, tier: Tier, floors: u8, coat: Option<Coat>, age_days: f32) -> Geometry {
    let lot = crate::buildings::sweep_tests::odd_lots()[0].1.clone();
    let (rules, pal) = (BuildingRules::default(), Palette::default());
    generate_styled_extras(&lot, lu, floors, tier, 0.8, seed, style, &rules, &pal, &Extras { coat, age_days, ..Extras::default() })
}

/// Forty buildings of one style on a grid of lots, painted in build order.
fn street(style: Style, look: Option<Look>, lu: LandUse) -> Vec<(glam::Vec2, Coat)> {
    let mut out: Vec<(glam::Vec2, Coat)> = Vec::new();
    for k in 0..40u64 {
        let at = glam::Vec2::new((k % 8) as f32 * 26.0, (k / 8) as f32 * 30.0);
        let near: Vec<Beside> = out.iter().map(|(p, c)| Beside { coat: *c, akin: true, distance: p.distance(at) }).collect();
        out.push((at, pick(style, look, lu, Tier::Mid, k * 77 + 5, &near).expect("a coat")));
    }
    out
}

/// (B22) Same-looking buildings never stand side by side, whatever the
/// style and the look, and few of a street's forty are copies at all.
#[test]
fn buildings_of_one_style_side_by_side_look_different() {
    for (style, look, lu) in [
        (Style::BalconySlab, None, LandUse::Residential),
        (Style::Tenement, Some(Look::Kowloon), LandUse::Residential),
        (Style::SlabTower, None, LandUse::Commercial),
        (Style::LuxeTower, Some(Look::SkylineLuxe), LandUse::Residential),
        (Style::NeonTower, Some(Look::NeonStrip), LandUse::Entertainment),
        (Style::StoneHouse, Some(Look::Historic), LandUse::Residential),
        (Style::Factory, None, LandUse::Industrial),
    ] {
        let s = street(style, look, lu);
        for (i, (p, a)) in s.iter().enumerate() {
            for (q, b) in &s[..i] {
                if p.distance(*q) < 32.0 {
                    // A glass tower by its glass too.
                    let d = difference(a.color, b.color).max(if glassy(style) { difference(a.glass, b.glass) } else { 0.0 });
                    assert!(d > LOOKS_SAME * 0.8, "{style:?} {look:?}: {p} and {q} look alike ({d:.1})");
                }
            }
        }
    }
}

/// Five league towers going up within 200 m wear five nettings.
#[test]
fn towers_going_up_on_one_street_have_their_own_netting() {
    let s = street(Style::Supertall, None, LandUse::Commercial);
    let nets: std::collections::HashSet<u8> = s[..5].iter().map(|c| c.1.paint.net).collect();
    assert_eq!(nets.len(), 5);
}

/// The finished mesh wears the coat: its main wall is the coat's color (it
/// is the generator's without one), nothing is added or lost, and every
/// vertex keeps all it carries.
#[test]
fn the_mesh_wears_its_coat() {
    for (style, lu, tier, floors) in [(Style::BalconySlab, LandUse::Residential, Tier::Mid, 12), (Style::SlabTower, LandUse::Commercial, Tier::High, 20), (Style::Tenement, LandUse::Residential, Tier::Low, 5), (Style::Factory, LandUse::Industrial, Tier::Mid, 2)] {
        let coats: Vec<Coat> = street(style, None, lu).into_iter().map(|c| c.1).take(2).collect();
        let bare = drawn(style, 9, lu, tier, floors, None, 0.0);
        for c in &coats {
            let g = drawn(style, 9, lu, tier, floors, Some(*c), 0.0);
            let (wall, _) = main_wall(&g).expect("walls");
            assert!(difference(wall, c.color) < 14.0, "{style:?}: {wall:?} for {:?}", c.color);
            assert_eq!(g.triangle_count(), bare.triangle_count(), "{style:?}");
            for (_, m) in g.iter() {
                let n = m.positions.len();
                assert!(m.normals.len() == n && m.colors.len() == n && m.uvs.len() == n && m.tangents.len() == n);
                assert!(m.indices.iter().all(|i| (*i as usize) < n));
            }
        }
        let [a, b] = [0, 1].map(|k| main_wall(&drawn(style, 9, lu, tier, floors, Some(coats[k]), 0.0)).unwrap().0);
        assert!(difference(a, b) > LOOKS_SAME * 0.7, "{style:?} in two coats: {a:?} {b:?}");
    }
}

/// Years and neglect dirty a building as a whole.
#[test]
fn an_old_building_is_dirtier_than_a_new_one() {
    // (The palest of a street: dirt shows on white.)
    let c = street(Style::BalconySlab, None, LandUse::Residential).into_iter().map(|c| c.1).max_by(|a, b| lab(a.color)[0].total_cmp(&lab(b.color)[0])).unwrap();
    let l = |days| lab(main_wall(&drawn(Style::BalconySlab, 9, LandUse::Residential, Tier::Mid, 12, Some(c), days)).unwrap().0)[0];
    assert!(l(0.0) > l(200.0) + 2.0, "{} {}", l(0.0), l(200.0));
    assert!(soil(0.8, 1.5) > 2.0 * soil(0.8, 0.55));
}

/// A look with materials of its own keeps to them, and what the city or one
/// architect built keeps its colors.
#[test]
fn looks_keep_their_materials_and_landmarks_their_colors() {
    assert!(menu(Style::StoneHouse, Some(Look::Historic), LandUse::Residential).iter().all(|f| matches!(f.wall, Stone | Brick | Plaster)));
    assert!(menu(Style::PopsicleDome, Some(Look::Capsule), LandUse::Residential).iter().all(|f| lab(linear(f.color))[0] > 80.0));
    for s in [Style::Cathedral, Style::School, Style::PowerCoal, Style::Observatory] {
        assert!(pick(s, None, LandUse::Civic, Tier::Mid, 3, &[]).is_none(), "{s:?}");
    }
}

/// A coat comes back whole from what the city keeps of it, on every menu (no
/// two finishes of one share a color); a kind of building that has no such
/// finish is painted anew.
#[test]
fn a_coat_comes_back_from_its_paint() {
    let looks = std::iter::once(None).chain([Look::Historic, Look::BrickSteel, Look::HarbourPastel, Look::Lantern, Look::Garden, Look::GlassCampus, Look::NeonStrip, Look::Capsule].map(Some));
    for look in looks {
        for (style, lu) in [(Style::BalconySlab, LandUse::Residential), (Style::SlabTower, LandUse::Commercial), (Style::Factory, LandUse::Industrial)] {
            let colors: std::collections::HashSet<u32> = menu(style, look, lu).iter().map(|f| f.color).collect();
            assert_eq!(colors.len(), menu(style, look, lu).len(), "{style:?} {look:?}");
            for (k, (_, c)) in street(style, look, lu).into_iter().enumerate() {
                assert_eq!(painted(style, look, lu, k as u64 * 77 + 5, c.paint), Some(c), "{style:?} {look:?}");
            }
        }
    }
    let c = street(Style::BalconySlab, None, LandUse::Residential)[0].1;
    assert_eq!(painted(Style::StoneHouse, Some(Look::Historic), LandUse::Residential, 5, c.paint), None);
    assert_eq!(painted(Style::BalconySlab, None, LandUse::Residential, 5, Paint { tone: 9, ..c.paint }), None, "a damaged save");
}
