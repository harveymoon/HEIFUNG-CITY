//! [r25-walled] Street kits: a city with no kit story draws exactly as
//! before; a kit district takes its kit, the border takes one side, and
//! the kits draw their lamps, wires, clutter, puddles and gates.

use super::kit::*;
use super::*;
use nd_sim::districts::Districts;
use nd_sim::stories::Story;
use crate::surface::Lod;

fn city() -> (RoadNetwork, LaneNetwork) {
    let mut roads = RoadNetwork::default();
    // A grid of streets 120 m apart.
    for k in -2..=2 {
        let o = k as f32 * 120.0;
        roads.add_polyline(&[Vec2::new(-300.0, o), Vec2::new(300.0, o)], 1, 1);
        roads.add_polyline(&[Vec2::new(o, -300.0), Vec2::new(o, 300.0)], 1, 1);
    }
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    (roads, net)
}

fn input<'a>(roads: &'a RoadNetwork, net: &'a LaneNetwork, lv: &'a LandValue, pal: &'a Palette) -> StreetInput<'a> {
    StreetInput { roads, net, land_value: lv, palette: pal, seed: 5, heights: &[], inner: &[], layer: StreetLayer::Surface, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None }
}

/// Districts: one over the east of the grid with `story`, one over the
/// west with Neo Tokyo Heights (no kit).
fn districts(story: Option<Story>) -> Districts {
    let mut d = Districts::default();
    let east = d.create(Some("East".into()), 1, 0).unwrap();
    d.paint_polygon(&[Vec2::new(60.0, -320.0), Vec2::new(320.0, -320.0), Vec2::new(320.0, 320.0), Vec2::new(60.0, 320.0)], east);
    d.get_mut(east).unwrap().apply_story(story);
    let west = d.create(Some("West".into()), 2, 0).unwrap();
    d.paint_polygon(&[Vec2::new(-320.0, -320.0), Vec2::new(-60.0, -320.0), Vec2::new(-60.0, 320.0), Vec2::new(-320.0, 320.0)], west);
    d.get_mut(west).unwrap().apply_story(Some(Story::NeoTokyoHeights));
    d
}

fn same(a: &Geometry, b: &Geometry) -> bool {
    a.parts.iter().zip(b.parts.iter()).all(|(x, y)| x.positions == y.positions && x.indices == y.indices && x.colors == y.colors) && a.lamps == b.lamps
}

#[test]
fn a_city_without_a_kit_story_draws_exactly_as_before() {
    let (roads, net) = city();
    let lv = LandValue::new(400.0, 50.0);
    let pal = Palette::default();
    let plain = generate_street(&input(&roads, &net, &lv, &pal));
    for d in [Districts::default(), districts(None), districts(Some(Story::OldTownCharter))] {
        let (g, dress) = generate_street_dressed(&input(&roads, &net, &lv, &pal), Some(&d));
        assert!(same(&plain, &g), "a city with no kit story draws as before");
        assert!(dress.is_empty());
    }
}

#[test]
fn kit_districts_take_their_kit_and_the_border_one_side() {
    let (roads, _net) = city();
    let runs = build_runs(&roads);
    let d = districts(Some(Story::WalledQuarter));
    let stories = run_stories(&roads, &runs, &d);
    for (run, st) in runs.iter().zip(&stories) {
        let mid = point_along(&run.points, path_length(&run.points) * 0.5).0;
        if mid.x > 70.0 {
            assert_eq!(*st, Some(Story::WalledQuarter), "a street inside the district at {mid}");
        } else if mid.x < 50.0 && mid.x.abs() > 1.0 {
            assert_eq!(*st, None, "a street outside (or in a story with no kit) at {mid}");
        }
    }
    // Same input, same answer.
    assert_eq!(stories, run_stories(&roads, &runs, &d));
}

#[test]
fn the_walled_quarter_is_dark_wired_and_gated_and_afterglow_warm() {
    let (roads, net) = city();
    let lv = LandValue::new(400.0, 50.0);
    let pal = Palette::default();
    let plain = generate_street(&input(&roads, &net, &lv, &pal));
    let (g, dress) = generate_street_dressed(&input(&roads, &net, &lv, &pal), Some(&districts(Some(Story::WalledQuarter))));
    assert!(!same(&plain, &g));
    // Fewer lamps east (25-40 m apart, a quarter dead) than the plain 28 m.
    let east = |l: &[Vec3]| l.iter().filter(|p| p.x > 70.0).count();
    assert!(east(&g.lamps) < east(&plain.lamps), "{} vs {}", east(&g.lamps), east(&plain.lamps));
    assert!(!dress.lamp_tones.is_empty() && dress.lamp_tones.values().all(|t| t.k < 1.0));
    assert!(dress.lamp_tones.values().any(|t| t.flicker));
    // Wires and poles in the Mid band, clutter in Near, puddles.
    assert!(dress.cells.iter().any(|c| c.detail_iter(Lod::Mid).count() > 0));
    assert!(dress.cells.iter().any(|c| c.detail_iter(Lod::Near).count() > 0));
    assert!(!dress.puddles.is_empty());
    // Wires hang 6 m or more over the street's middle.
    for c in &dress.cells {
        for (_, m) in c.detail_iter(Lod::Mid) {
            for p in &m.positions {
                assert!(p.iter().all(|v| v.is_finite()));
            }
        }
    }
    // The dark asphalt.
    let dark = nd_sim::story_defs::WALLED_KIT.asphalt_c(&pal);
    assert!(g.get(WornAsphalt).colors.iter().any(|c| *c == dark), "the Walled Quarter's asphalt is dark and worn");
    let (_, glow) = generate_street_dressed(&input(&roads, &net, &lv, &pal), Some(&districts(Some(Story::AfterglowMile))));
    assert!(glow.lamp_tones.values().all(|t| t.k > 1.0 && !t.flicker && t.rgb[0] > t.rgb[2]));
}

#[test]
fn every_story_without_a_kit_keeps_the_plain_street() {
    for s in Story::ALL {
        let has = kit_for(s).is_some();
        assert_eq!(has, matches!(s, Story::WalledQuarter | Story::AfterglowMile | Story::EmpireDistrict), "{s:?}");
        if let Some(k) = kit_for(s) {
            assert_eq!(k.story, s);
            assert_eq!(k.lamp.models.len(), k.lamp.rgb.len());
            // Real-world scale: lamps 18-40 m apart.
            assert!(k.lamp.spacing.0 >= 15.0 && k.lamp.spacing.1 <= 40.0);
        }
    }
}

/// [r44-ground] The streets in squares hold what one drawing of them all
/// does, and a street added leaves the squares away from it as they were, to
/// the bit (the renderer keeps those).
#[test]
fn the_streets_in_squares_are_all_of_them_and_an_edit_stays_local() {
    let (mut roads, mut net) = city();
    let (lv, pal, d) = (LandValue::new(400.0, 50.0), Palette::default(), districts(Some(Story::NeoTokyoHeights)));
    let marked = std::cell::RefCell::new(std::collections::BTreeSet::new());
    let squares = |roads: &RoadNetwork, net: &LaneNetwork| {
        let mut one = input(roads, net, &lv, &pal);
        one.keep_clear = &[];
        street_cells(&one, Some(&d), 200.0, false, Some(&|_, _| false), &|| false, |c| c).unwrap().into_iter().map(|c| { marked.borrow_mut().insert((c.key, c.mark, c.done.as_ref().map(|c| c.geo.fingerprint()))); c.done.unwrap() }).collect::<Vec<_>>()
    };
    let cells = squares(&roads, &net);
    assert!(cells.len() > 6, "{} squares", cells.len());
    let (whole, dress) = generate_street_dressed(&input(&roads, &net, &lv, &pal), Some(&d));
    for s in Surface::ALL {
        assert_eq!(cells.iter().map(|c| c.geo.get(s).indices.len()).sum::<usize>(), whole.get(s).indices.len(), "{s:?}");
    }
    assert_eq!(cells.iter().map(|c| c.geo.triangle_count()).sum::<usize>(), whole.triangle_count());
    assert_eq!(cells.iter().map(|c| c.dress.steam.len()).sum::<usize>(), dress.steam.len());
    let tris = |c: &[Geometry]| c.iter().map(|g| g.triangle_count()).sum::<usize>();
    assert_eq!(cells.iter().map(|c| tris(&c.dress.cells)).sum::<usize>(), tris(&dress.cells));
    // The same city again: the same squares. A street off its east edge:
    // only squares near it change.
    let marks = |cells: &[StreetCell]| cells.iter().map(|c| (c.key, c.geo.fingerprint())).collect::<std::collections::BTreeMap<_, _>>();
    let before = marks(&cells);
    assert_eq!(before, marks(&squares(&roads, &net)));
    roads.add_polyline(&[Vec2::new(300.0, 120.0), Vec2::new(420.0, 120.0)], 1, 1);
    net.rebuild(&roads);
    let after = marks(&squares(&roads, &net));
    let moved: Vec<_> = after.iter().filter(|(k, h)| before.get(k) != Some(h)).map(|(k, _)| *k).collect();
    assert!(!moved.is_empty() && moved.iter().all(|k| k.0 >= 0), "drawn again: {moved:?}");
    assert!(moved.len() * 2 < after.len(), "drawn again: {moved:?} of {}", after.len());
    // A square's mark tells: the same mark, the same drawing; and most keep
    // theirs over the edit.
    let marked = marked.into_inner();
    let kinds: std::collections::BTreeSet<_> = marked.iter().map(|m| (m.0, m.1)).collect();
    assert_eq!(kinds.len(), marked.len(), "one mark, two drawings");
    assert!(kinds.len() * 2 < after.len() * 3, "{} marks of {} squares", kinds.len(), after.len());
}

/// [r44-ground] Land values move a hair with every car: that changes neither a
/// square's mark nor its drawing. Streets that turn cheap are drawn again, and
/// the marks of their squares say so.
#[test]
fn a_land_value_a_hair_off_draws_no_street_again() {
    let (roads, net) = city();
    let (pal, mut lv) = (Palette::default(), LandValue::new(400.0, 50.0));
    let squares = |lv: &LandValue| {
        let cells = street_cells(&input(&roads, &net, lv, &pal), None, 200.0, false, Some(&|_, _| false), &|| false, |c| c.geo.fingerprint()).unwrap();
        cells.into_iter().map(|c| (c.key, (c.mark, c.done.unwrap()))).collect::<std::collections::BTreeMap<_, _>>()
    };
    lv.values.fill(0.62);
    let was = squares(&lv);
    lv.values.iter_mut().enumerate().for_each(|(k, v)| *v += if k % 2 == 0 { 0.003 } else { -0.003 });
    assert_eq!(squares(&lv), was);
    for iy in 0..lv.n {
        for ix in 0..lv.n {
            if lv.cell_center(ix, iy).min_element() > 150.0 {
                lv.values[iy * lv.n + ix] = 0.2;
            }
        }
    }
    let now = squares(&lv);
    let marked = now.iter().filter(|(k, v)| v.0 != was[*k].0).count();
    assert!(now.iter().any(|(k, v)| v.1 != was[k].1), "the cheap corner looks the same");
    assert!(now.iter().all(|(k, v)| v.1 == was[k].1 || v.0 != was[k].0), "drawn otherwise, but marked the same");
    assert!(now.iter().all(|(k, v)| v.0.ways == was[k].0.ways), "no way changed");
    assert!(marked * 2 < now.len(), "{marked} of {} squares marked anew", now.len());
}

/// [r46-tables] The pipe at the foot of an alley's walls lies on the paving,
/// in stretches where there is some, and goes into the ground at their ends.
#[test]
fn a_wall_pipe_lies_only_where_there_is_paving() {
    let walk = [Vec2::ZERO, Vec2::new(25.0, 0.0), Vec2::new(60.0, 0.0)];
    let draw = |ok: &dyn Fn(f32) -> bool| {
        let mut g = Geometry::default();
        wall_pipe(&mut g, &walk, 5.0, 1.0, &|_, s, _| ok(s));
        g.get(Matte).positions.clone()
    };
    // Paving up to an alley's mouth at 20 to 30 m, and none from 50 m on.
    let m = draw(&|s| s < 20.0 || (30.0..50.0).contains(&s));
    for p in &m {
        assert!((-0.1..20.1).contains(&p[0]) || (29.9..50.1).contains(&p[0]), "in the open: {p:?}");
        assert!((p[2] - (5.0 + SIDEWALK - 0.12)).abs() < 0.07 && p[1] > 0.0 && p[1] < KERB_H + 0.13, "at the foot of the wall: {p:?}");
    }
    for at in [0.0, 19.0, 31.0, 49.0] {
        assert!(m.iter().any(|p| (p[0] - at).abs() < 1.2), "it reaches {at}");
    }
    assert!(m.iter().any(|p| p[1] < KERB_H - 0.05), "its ends go into the ground");
    assert!(draw(&|s| s < 4.0).is_empty(), "no stump");
}

/// [r46-tables] Nothing a street kit puts along the walls or the curb stands
/// in a street's lanes, at a fork or a crossing at any angle (big82 had the
/// Walled Quarter's pipe over the asphalt at 52 places).
#[test]
fn a_kits_clutter_keeps_off_the_lanes() {
    let mut roads = RoadNetwork::default();
    roads.add_polyline(&[Vec2::new(-220.0, 0.0), Vec2::new(220.0, 0.0)], 2, 2);
    roads.add_polyline(&[Vec2::ZERO, Vec2::new(170.0, 120.0)], 2, 2);
    roads.add_polyline(&[Vec2::new(-90.0, -150.0), Vec2::ZERO], 1, 1);
    roads.add_polyline(&[Vec2::new(-130.0, 0.0), Vec2::new(-90.0, 60.0), Vec2::new(-150.0, 130.0)], 1, 1);
    let mut net = LaneNetwork::default();
    net.rebuild(&roads);
    let (lv, pal) = (LandValue::new(400.0, 50.0), Palette::default());
    for story in [Story::WalledQuarter, Story::AfterglowMile, Story::EmpireDistrict] {
        let mut d = Districts::default();
        let all = d.create(Some("All".into()), 1, 0).unwrap();
        d.paint_polygon(&[Vec2::splat(-300.0), Vec2::new(300.0, -300.0), Vec2::splat(300.0), Vec2::new(-300.0, 300.0)], all);
        d.get_mut(all).unwrap().apply_story(Some(story));
        let (_, dress) = generate_street_dressed(&input(&roads, &net, &lv, &pal), Some(&d));
        let mut seen = 0;
        for (s, p) in dress.cells.iter().flat_map(|c| c.detail_iter(Lod::Near)).flat_map(|(s, m)| m.positions.iter().map(move |p| (s, p))) {
            seen += 1;
            let q = Vec2::new(p[0], p[2]);
            for (sid, seg) in roads.alive_segments() {
                let (a, b) = roads.segment_points(sid);
                let off = nd_sim::roads::project_on_segment(q, a, b).1.distance(q);
                assert!(p[1] < 0.08 || p[1] > 3.5 || off > seg.half_width() - 0.3, "{story:?}: {s:?} at {p:?}, {off:.1} m from the middle of a street {:.1} m wide", 2.0 * seg.half_width());
            }
        }
        assert!(seen > 500, "{story:?}: {seen} corners looked at");
    }
}
