//! [r46-estates] The blocks of an estate, drawn as the city draws them: from
//! a world with one in it, through the style book.

use super::super::coplanar_tests::clash_list;
use super::super::{construction, generate_building, style_extras, BuildingRules, StyleBook};
use super::*;
use crate::palette::Palette;
use crate::surface::Lod;
use nd_sim::districts::ResidentialSpec;
use nd_sim::housing::{HousingId, HousingState};
use nd_sim::zoning::point_in_polygon;
use nd_sim::world::{HousingOrder, PolicyChange, WorldConfig};
use nd_sim::{BuildingId, World};

const PLANS: [(ResidentialSpec, BlockPlan); 5] = [
    (ResidentialSpec::Kowloon, BlockPlan::Tower),
    (ResidentialSpec::Kowloon, BlockPlan::Slab),
    (ResidentialSpec::Lantern, BlockPlan::Walkup),
    (ResidentialSpec::SkylineLuxe, BlockPlan::Luxe),
    (ResidentialSpec::Suburban, BlockPlan::House),
];

fn block_of(x0: f32, y0: f32, w: f32, h: f32) -> Vec<Vec2> {
    vec![Vec2::new(x0, y0), Vec2::new(x0 + w, y0), Vec2::new(x0 + w, y0 + h), Vec2::new(x0, y0 + h)]
}

/// A flat town of three by three blocks of 120 by 80 m in a district of
/// `spec`, a street askew so nothing leans on the world's axes, with an
/// estate of `plan` laid out in it.
fn town(spec: ResidentialSpec, plan: BlockPlan, seed: u64) -> (World, HousingId) {
    let mut w = World::new(WorldConfig { landscape: nd_sim::LandscapeParams::flat(), emergencies: false, society: false, ..WorldConfig::default() });
    let turn = Vec2::from_angle(0.31);
    let at = |x: f32, y: f32| turn.rotate(Vec2::new(x, y)) + Vec2::new(40.0, -25.0);
    let (bw, bh, n) = (134.0, 94.0, 3);
    let (x0, y0) = (-bw * 1.5, -bh * 1.5);
    for i in 0..=n {
        let k = i as f32;
        w.add_road(&[at(x0 + k * bw, y0), at(x0 + k * bw, y0 + 3.0 * bh)], 1, 1);
        w.add_road(&[at(x0, y0 + k * bh), at(x0 + 3.0 * bw, y0 + k * bh)], 1, 1);
    }
    for i in 0..n {
        for j in 0..n {
            let z = block_of(x0 + i as f32 * bw + 7.0, y0 + j as f32 * bh + 7.0, bw - 14.0, bh - 14.0);
            w.add_zone(z.iter().map(|p| at(p.x, p.y)).collect(), LandUse::Residential);
        }
    }
    let d = w.create_district(Some("Jade Bay".into())).unwrap();
    w.paint_district_polygon(&block_of(x0, y0, 3.0 * bw, 3.0 * bh).iter().map(|p| at(p.x, p.y)).collect::<Vec<_>>(), d).unwrap();
    w.set_district_policy(d, PolicyChange { residential: Some(Some(spec)), ..Default::default() }).unwrap();
    w.skyline.always = true;
    w.land_value.fill(0.45);
    let id = w.force_housing(&HousingOrder { plan: Some(plan), seed, ..Default::default() }).unwrap_or_else(|e| panic!("{plan:?}: {e}"));
    (w, id)
}

fn blocks(w: &World, id: HousingId) -> Vec<BuildingId> {
    w.estate.housing[id].blocks.iter().filter_map(|b| b.building).collect()
}

/// A building as the city's renderer asks for it.
fn drawn(w: &World, styles: &StyleBook, id: BuildingId) -> Geometry {
    drawn_on(w, styles, id, None)
}

/// The ground estate `id` would share on a hillside: along the rows it climbs
/// 2 in 100, and the street behind lies some two meters over the one in front.
fn hill(w: &World, id: HousingId) -> (Arc<Grade>, impl Fn(BuildingId) -> f32) {
    use nd_sim::landscape::{Footing, GradedPlot, Skin};
    let e = &w.estate.housing[id];
    let f = Frame::along_street(e.blocks[0].facing);
    let z = move |p: Vec2| 10.0 + f.to_local(p).dot(Vec2::new(0.02, 0.03));
    let lots: Vec<(&Lot, &Block)> = e.blocks.iter().map(|b| (&w.lots[w.buildings[b.building.unwrap()].lot], b)).collect();
    let plots = lots.iter().map(|(l, b)| GradedPlot { outline: &l.polygon, footing: Some(Footing { lot: nd_sim::LotId::default(), at: b.at, facing: b.facing, half: e.design.half }), level: z(l.entrance()) }).collect();
    let streets = lots.iter().flat_map(|(l, _)| nd_sim::zoning::street_edges(&l.polygon, &w.roads)).map(|e| e.map(|p| (p, z(p)))).collect();
    let doors: std::collections::BTreeMap<BuildingId, f32> = lots.iter().map(|(l, b)| (b.building.unwrap(), z(l.entrance()))).collect();
    (Grade::of(&Skin { plots, ways: &e.ways(), streets, ..Skin::default() }, None), move |b| doors[&b])
}

/// [`drawn`], on a ground the estate's plots share.
fn drawn_on(w: &World, styles: &StyleBook, id: BuildingId, ground: Option<(&Arc<Grade>, f32)>) -> Geometry {
    drawn_with(w, styles, id, ground, false)
}

/// [`drawn_on`], its plants kept as instances.
fn drawn_live(w: &World, styles: &StyleBook, id: BuildingId, ground: Option<(&Arc<Grade>, f32)>) -> Geometry {
    drawn_with(w, styles, id, ground, true)
}

fn drawn_with(w: &World, styles: &StyleBook, id: BuildingId, ground: Option<(&Arc<Grade>, f32)>, live_trees: bool) -> Geometry {
    let b = &w.buildings[id];
    let lot = w.footprint(id).unwrap();
    let edges = nd_sim::zoning::street_edges(&lot.polygon, &w.roads);
    let extras = Extras { construction: b.construction.as_ref().map(|c| c.progress), dynamic_lights: true, live_trees, coat: styles.coat(id), street_edges: &edges, ..style_extras(w, id, styles.neighbours(id)) };
    let extras = Extras { housing: extras.housing.map(|h| BlockLook { ground, ..h }), ..extras };
    let (floors, extras) = match &b.demolition {
        Some(d) => (d.floors, Extras { demolition: Some(d.progress), construction: d.was_site.then_some(1.0), housing: extras.housing.map(|h| BlockLook { floors: d.floors, ..h }), ..extras }),
        None => (b.floors, extras),
    };
    generate_building(&lot, b.land_use, floors, b.tier, b.condition, b.seed, &BuildingRules::default(), &Palette::default(), &extras)
}

/// Every mesh of a building, base and detail, in a fixed order.
fn meshes(g: &Geometry) -> Vec<(usize, Surface, &crate::mesh::MeshData)> {
    let base = g.iter().map(|(s, m)| (0, s, m));
    base.chain(Lod::DETAIL.into_iter().enumerate().flat_map(|(k, l)| g.detail_iter(l).map(move |(s, m)| (k + 1, s, m)))).collect()
}

/// One vertex with everything drawn from it, moved back to its block's own
/// middle: place, normal, color. A window's light is its block's own.
fn vertex(m: &crate::mesh::MeshData, i: usize, s: Surface, block: &Block) -> [f32; 11] {
    let f = Frame::along_street(block.facing);
    let p = f.to_local(Vec2::new(m.positions[i][0], m.positions[i][2]) - block.at);
    let n = f.to_local(Vec2::new(m.normals[i][0], m.normals[i][2]));
    let c = m.colors[i];
    let light = if s == Glow && c[3] >= WINDOW_LIGHT_MARK { 0.0 } else { c[3] };
    [p.x, m.positions[i][1], p.y, n.x, m.normals[i][1], n.y, c[0], c[1], c[2], light, m.uvs[i][0]]
}

/// How many vertices `meshes` of two blocks begin with that are the same,
/// each moved back to its own middle.
fn alike(a: (&crate::mesh::MeshData, &Block), b: (&crate::mesh::MeshData, &Block), s: Surface) -> usize {
    let n = a.0.positions.len().min(b.0.positions.len());
    (0..n).find(|&i| vertex(a.0, i, s, a.1).iter().zip(vertex(b.0, i, s, b.1)).any(|(x, y)| (x - y).abs() > 4e-3)).unwrap_or(n)
}

/// "The same exact looking building a bunch of times": the mesh of every
/// block, moved back to its own middle, is one and the same mesh: place,
/// normals, colors. Of what stands within its walls hardly anything is its
/// own: the backs of its shops, the signs at its doors, and over the shops'
/// roofs nothing but its number. (The trees of its garden grow each its own
/// way, and a crown may reach over a house.) After a save and a load, and
/// with a new book of styles, still.
#[test]
fn every_block_of_an_estate_is_the_same_building() {
    for (spec, plan) in PLANS {
        let (mut w, id) = (0..40).map(|seed| town(spec, plan, seed)).find(|(w, id)| w.estate.housing[*id].design.same).expect("one of forty is all alike");
        w.finish_housing(id, u8::MAX);
        let e = w.estate.housing[id].clone();
        assert_eq!(e.state, HousingState::Finished);
        let mut styles = StyleBook::default();
        styles.refresh(&w, &BuildingRules::default());
        let ids = blocks(&w, id);
        assert!(ids.iter().all(|b| styles.style(*b) == Some(style_of(plan)) && styles.coat(*b) == styles.coat(ids[0]) && styles.coat(*b).is_some()), "{plan:?}: one style, one coat");
        let all: Vec<Geometry> = ids.iter().map(|b| drawn(&w, &styles, *b)).collect();
        let first = meshes(&all[0]);
        let none = crate::mesh::MeshData::default();
        for (k, g) in all.iter().enumerate().skip(1) {
            let mine = meshes(g);
            let mut parts: Vec<(usize, Surface)> = first.iter().chain(&mine).map(|x| (x.0, x.1)).collect();
            parts.sort_by_key(|x| (x.0, x.1 as usize));
            parts.dedup();
            let (mut within, mut own) = (0, 0);
            for (lod, s) in parts.into_iter().filter(|(_, s)| !matches!(s, Leaves | Bark)) {
                let of = |all: &[(usize, Surface, &'_ crate::mesh::MeshData)]| all.iter().position(|x| x.0 == lod && x.1 == s);
                let pair = [(of(&first).map_or(&none, |i| first[i].2), &e.blocks[0]), (of(&mine).map_or(&none, |i| mine[i].2), &e.blocks[k])];
                let common = alike(pair[0], pair[1], s);
                for (m, block) in pair {
                    for (i, v) in (0..m.positions.len()).map(|i| (i, vertex(m, i, s, block))).filter(|(_, v)| v[0].abs() < e.design.half.x + 0.4 && v[2].abs() < e.design.half.y + 0.4) {
                        within += 1;
                        own += usize::from(i >= common);
                        assert!(i < common || plan.is_house() || v[1] < 9.0 || s == Matte, "{plan:?} block {}: {s:?} of its own up on the building at {v:?}", k + 1);
                    }
                }
            }
            assert!(within > 1000 && own * 30 < within, "{plan:?} block {}: {own} of {within} corners within its walls are its own", k + 1);
        }
        // Drawn again, loaded, styled by a new book: the very same.
        let mut back = World::from_ron(&w.to_ron().unwrap()).unwrap();
        // A house next door is gone and another stands there.
        back.land_value.fill(0.6);
        let mut again = StyleBook::default();
        again.refresh(&back, &BuildingRules::default());
        for (k, b) in ids.iter().enumerate() {
            assert_eq!(again.coat(*b), styles.coat(*b));
            assert_eq!(drawn(&back, &again, *b).fingerprint(), all[k].fingerprint(), "{plan:?} block {} after a load", k + 1);
        }
    }
}

/// On a hillside the garden follows the ground: every lawn, path and drive
/// lies on it, over it by its own few centimeters wherever it runs, the plots
/// of an estate meet at one height, and the buildings stand as they do on
/// level ground.
#[test]
fn a_garden_lies_on_the_ground_its_plots_share() {
    for (spec, plan) in PLANS.into_iter().filter(|p| !p.1.is_house()) {
        let (mut w, id) = town(spec, plan, 3);
        w.finish_housing(id, u8::MAX);
        let mut styles = StyleBook::default();
        styles.refresh(&w, &BuildingRules::default());
        let (grade, level) = hill(&w, id);
        assert!(grade.steepest() > 0.03 && grade.steepest() < 0.45, "{plan:?}: steepest {}", grade.steepest());
        let e = w.estate.housing[id].clone();
        for b in blocks(&w, id) {
            let pad = level(b);
            let (flat, g) = (drawn(&w, &styles, b), drawn_on(&w, &styles, b, Some((&grade, pad))));
            let block = &e.blocks[w.buildings[b].plot.housing.unwrap().no as usize - 1];
            let f = Frame::along_street(block.facing);
            let mut laid = 0;
            for (_, s, m) in meshes(&g).into_iter().filter(|x| matches!(x.1, Lawn | Pavers | Asphalt)) {
                for t in m.indices.chunks_exact(3) {
                    let p = [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize]));
                    let up = (p[1] - p[0]).cross(p[2] - p[0]);
                    let c = (p[0] + p[1] + p[2]) / 3.0;
                    let q = Vec2::new(c.x, c.z);
                    let from = f.to_local(q - block.at + f.center).abs();
                    let by = c.y - (grade.at(q) - pad);
                    // (Not the roofs, nor the paving on the shops' roofs.)
                    if up.y < up.length() * 0.9 || by > 1.0 || (from.x < e.design.half.x && from.y < e.design.half.y) {
                        continue;
                    }
                    // (A doorstep is a part of its building.)
                    let step = s == Pavers && (c.y - 0.09).abs() < 1e-3 && from.x < e.design.half.x + 1.3 && from.y < e.design.half.y + 1.3;
                    let (lo, hi) = if step { (-0.05, 0.3) } else { (0.02, 0.12) };
                    assert!(by > lo && by < hi, "{plan:?}: {s:?} at {q} lies {by:.3} m over the ground");
                    laid += 1;
                }
            }
            assert!(laid > 100, "{plan:?}: {laid} pieces laid");
            // The building stands at its own level, up to its roof.
            let top = |g: &Geometry| construction::mass_top(g);
            assert!((top(&flat) - top(&g)).abs() < 1e-3, "{plan:?}: {} and {}", top(&flat), top(&g));
        }
    }
}

/// As the city draws it, an estate's plants are instances: no leaf is in its
/// meshes, and each plant stands on the ground the plots share, where it
/// stood on level ground.
#[test]
fn an_estates_plants_stand_on_its_ground() {
    for (spec, plan) in PLANS {
        let (mut w, id) = town(spec, plan, 3);
        w.finish_housing(id, u8::MAX);
        let mut styles = StyleBook::default();
        styles.refresh(&w, &BuildingRules::default());
        let hill = (!plan.is_house()).then(|| hill(&w, id));
        let mut planted = 0;
        for b in blocks(&w, id) {
            let ground = hill.as_ref().map(|(grade, level)| (grade, level(b)));
            let (level, g) = (drawn_live(&w, &styles, b, None), drawn_live(&w, &styles, b, ground));
            assert!(meshes(&g).iter().all(|m| m.1 != Leaves), "{plan:?}: leaves in the mesh of a live drawing");
            assert_eq!(level.trees.len(), g.trees.len());
            for (was, t) in level.trees.iter().zip(&g.trees) {
                assert_eq!((was.key, was.at.x, was.at.z), (t.key, t.at.x, t.at.z));
                // (What grows in a tub goes with its building, which is level.)
                let up = ground.filter(|_| was.at.y < 0.01).map_or(0.0, |(grade, pad)| grade.at(Vec2::new(t.at.x, t.at.z)) - pad);
                assert!((t.at.y - was.at.y - up).abs() < 1e-3, "{plan:?}: a {:?} at {} stands {:.2} m off its ground", t.key.species, t.at, t.at.y - was.at.y - up);
            }
            planted += g.trees.len();
        }
        assert!(planted > 2 * blocks(&w, id).len(), "{plan:?}: {planted} plants");
    }
}

/// The garden is one lawn: no long grass and no flowers along the lot lines
/// that cross it, nothing on its path, flowers in its beds.
#[test]
fn a_garden_is_one_lawn() {
    use crate::ground_detail::{collect, generate, Ground, Look, Owner, Sites};
    for (spec, plan) in PLANS.into_iter().filter(|p| !p.1.is_house()) {
        let (mut w, id) = town(spec, plan, 3);
        w.finish_housing(id, u8::MAX);
        let mut styles = StyleBook::default();
        styles.refresh(&w, &BuildingRules::default());
        let (grade, level) = hill(&w, id);
        let e = &w.estate.housing[id];
        let (from, len) = (e.walk[0], e.walk[0].distance(e.walk[1]));
        let along = (e.walk[1] - from) / len;
        // (A leaf falls up to half a meter from where its clump lies.)
        let on_path = |p: &[f32; 3]| {
            let q = Vec2::new(p[0], p[2]) - from;
            q.dot(along) > 0.5 && q.dot(along) < len - 0.5 && q.perp_dot(along).abs() < nd_sim::housing::layout::WALK - 0.5
        };
        let (mut beds, mut plants) = (0, 0);
        for b in blocks(&w, id) {
            let g = drawn_on(&w, &styles, b, Some((&grade, level(b))));
            let mut sites = Sites::default();
            collect(&g, Owner { land_use: Some(LandUse::Residential), wear: 0.2, seed: 5 }, &mut sites);
            let lot = &w.lots[w.buildings[b].lot].polygon;
            let mid = |b: &(Vec3, Vec3, u16)| Vec2::new((b.0.x + b.1.x) * 0.5, (b.0.z + b.1.z) * 0.5);
            let astray: Vec<Vec2> = sites.borders.iter().map(mid).filter(|m| distance_to_boundary(*m, lot) > 0.1).collect();
            assert!(astray.is_empty(), "{plan:?}: {} edges of the lawn inside it: {astray:?}", astray.len());
            one_lawn(&mut sites, e);
            assert!(sites.borders.iter().map(mid).all(|m| distance_to_boundary(m, &e.site) < 0.8), "{plan:?}: an edge along a lot line inside the estate");
            let out = generate(&sites, Look { climate: nd_sim::Climate::Temperate, density: 1.0 });
            let on: Vec<&[f32; 3]> = out.positions.iter().zip(&out.aux).filter(|(p, x)| x[0] == 0.0 && on_path(p)).map(|x| x.0).collect();
            assert!(on.is_empty(), "{plan:?}: {} roots on the path, one at {:?}", on.len(), on[0]);
            beds += sites.sites.iter().filter(|s| s.ground == Ground::Bed).count();
            plants += out.indices.len() / 3;
        }
        assert!(beds > 0 && plants > 2000, "{plan:?}: {beds} pieces of bed, {plants} triangles of plants");
    }
}

/// What was pulled down before an estate was built leaves no mark on its
/// walls; what goes afterward does.
#[test]
fn new_walls_carry_no_ghosts() {
    use nd_sim::lot_memory::{Trace, TraceKind};
    let (mut w, id) = town(ResidentialSpec::Kowloon, BlockPlan::Tower, 3);
    w.clock.tick = 4000;
    w.finish_housing(id, u8::MAX);
    let b = blocks(&w, id)[0];
    let lot = w.footprint(b).unwrap().into_owned();
    // A house on the ground beside its plot.
    let (edge, out) = (lot.polygon[0], (lot.polygon[0] - lot.center).normalize());
    let at = edge + out * 6.0;
    let house = |tick: u64| Trace {
        id: 0,
        kind: TraceKind::Demolished,
        tick,
        built: 0,
        at,
        outline: block_of(at.x - 5.0, at.y - 5.0, 10.0, 10.0),
        floors: 3,
        land_use: LandUse::Residential,
        business: None,
        name: "Rust Row".into(),
        seed: 4,
        reason: nd_sim::buildings::DemolitionReason::Bulldozed,
        unit: None,
        now: None,
        building: BuildingId::default(),
    };
    w.lot_memory.record(house(3000), None);
    assert_eq!(crate::lot_memory::ghost_traces(&w, b).len(), 0, "gone before it was built");
    w.lot_memory.record(house(5000), None);
    assert_eq!(crate::lot_memory::ghost_traces(&w, b).len(), 1, "gone since");
}

/// A suburb's houses are one plan with small changes: some built the other
/// way around, their own color, their own porch.
#[test]
fn a_suburbs_houses_are_one_plan_with_small_changes() {
    let (mut w, id) = (0..40).map(|seed| town(ResidentialSpec::Suburban, BlockPlan::House, seed)).find(|(w, id)| !w.estate.housing[*id].design.same).expect("most are");
    w.finish_housing(id, u8::MAX);
    let mut styles = StyleBook::default();
    styles.refresh(&w, &BuildingRules::default());
    let ids = blocks(&w, id);
    let around = ids.iter().filter(|b| mirrored(&BlockLook::of(&w, **b).unwrap())).count();
    assert!(around > 0 && around < ids.len(), "{around} of {} the other way around", ids.len());
    let coats: std::collections::BTreeSet<String> = ids.iter().map(|b| format!("{:?}", styles.coat(*b))).collect();
    assert!(coats.len() > 1, "each picks its own color");
    // One plan: as tall, as wide.
    let size = |b: &BuildingId| {
        let g = drawn(&w, &styles, *b);
        g.get(Shingles).positions.iter().chain(g.get(ClayTile).positions.iter()).map(|p| p[1]).fold(0.0f32, f32::max)
    };
    let tops: Vec<f32> = ids.iter().map(size).collect();
    assert!(tops.iter().all(|t| (t - tops[0]).abs() < 0.02 && *t > 4.0), "{tops:?}");
}

/// The corners of everything a block draws from `lo` to `hi` m over the
/// ground, but leaves.
fn corners_between(g: &Geometry, lo: f32, hi: f32) -> Vec<Vec2> {
    let meshes = meshes(g);
    meshes.iter().filter(|m| m.1 != Leaves).flat_map(|m| &m.2.positions).filter(|p| p[1] > lo && p[1] < hi).map(|p| Vec2::new(p[0], p[2])).collect()
}

/// The gate goes up with the first phase and stays, whatever goes up beside
/// it: one block draws it, and no fence of a building site, no board and no
/// wall is drawn across its opening. So too with the last phase's site on
/// one side of it or on the other.
#[test]
fn the_gate_stands_open_from_the_first_phase_on() {
    let mut beside_a_site = 0;
    for ((spec, plan), late) in PLANS.into_iter().filter(|p| !p.1.is_house()).flat_map(|p| [None, Some(false), Some(true)].map(|l| (p, l))) {
        let (mut w, id) = town(spec, plan, 3);
        let e = &mut w.estate.housing[id];
        let keeper = e.gatekeeper().unwrap();
        // The block on the other side of the drive.
        let off = |b: &Block| (e.gate[0] - b.at).dot(b.facing.perp());
        let across = (0..e.blocks.len()).filter(|&i| e.in_front(&e.blocks[i]) && off(&e.blocks[i]) < 0.0).max_by(|&i, &k| off(&e.blocks[i]).total_cmp(&off(&e.blocks[k]))).unwrap();
        if let Some(own) = late {
            let last = e.phases() - 1;
            e.blocks[if own { keeper } else { across }].phase = last;
        }
        let e = e.clone();
        let (at, out) = (e.gate[0], e.blocks[0].facing);
        let ids = blocks(&w, id);
        let mut look = |w: &World, what: &str, stands: bool| {
            let mut styles = StyleBook::default();
            styles.refresh(w, &BuildingRules::default());
            let mut gates = 0;
            for b in &ids {
                let g = drawn(w, &styles, *b);
                // In the frame of the gate: along the street, out into it,
                // between its piers.
                let near = |lo, hi| corners_between(&g, lo, hi).into_iter().map(|p| Vec2::new((p - at).dot(out.perp()), (p - at).dot(out))).filter(|q| q.x.abs() < 2.4).collect::<Vec<_>>();
                gates += near(4.0, 6.0).iter().any(|q| q.y.abs() < 2.0) as usize;
                if stands {
                    let shut: Vec<Vec2> = near(0.3, 2.2).into_iter().filter(|q| q.y > -0.7 && q.y < 0.3).collect();
                    assert!(shut.is_empty(), "{plan:?} {what}: {} corners in the gate's opening, one at {}", shut.len(), shut[0]);
                }
            }
            assert_eq!(gates, stands as usize, "{plan:?} {what}: gates over the opening");
            beside_a_site += (stands && [keeper, across].iter().any(|i| w.buildings[ids[*i]].construction.is_some())) as usize;
        };
        if late.is_none() {
            look(&w, "waiting", false);
            w.raise_housing(id, 0.5);
            look(&w, "the first phase going up", false);
        }
        w.finish_housing(id, 0);
        assert_eq!(w.estate.housing[id].phase, 1);
        look(&w, "the first phase built", true);
        w.raise_housing(id, 0.5);
        look(&w, "the second going up", true);
        if late.is_none() {
            w.break_housing(id);
            look(&w, "given up", true);
            w.finish_housing(id, u8::MAX);
            look(&w, "finished", true);
        }
    }
    assert!(beside_a_site >= 16, "{beside_a_site} times a site was beside it");
}

/// A street laid through the garden takes its strip of it and no block.
/// Nothing of the garden is drawn in the street, and its paths come out on
/// it through the wall.
#[test]
fn a_garden_gives_way_to_a_street() {
    let mut cut = 0;
    for (spec, plan) in PLANS.into_iter().filter(|p| !p.1.is_house()) {
        let (mut w, id) = town(spec, plan, 3);
        w.finish_housing(id, u8::MAX);
        let e = w.estate.housing[id].clone();
        let ids = blocks(&w, id);
        let dir = (e.walk[1] - e.walk[0]).normalize();
        let half = nd_sim::roads::WaySpec::new(nd_sim::roads::RoadKind::Street, 1, 1, None).widths().corridor;
        let room = e.blocks.iter().map(|b| (b.at - e.walk[0]).perp_dot(dir).abs() - e.design.half.y).fold(f32::MAX, f32::min);
        if room < half + 1.0 {
            continue;
        }
        cut += 1;
        // Along the walk, from the street at one end of the block to the one
        // at the other.
        let mid = e.walk[0] + dir * (nd_sim::zoning::polygon_centroid(&e.site) - e.walk[0]).dot(dir);
        let to = if dir.dot(Vec2::from_angle(0.31)).abs() > 0.7 { 67.0 } else { 47.0 };
        w.add_road(&[mid - dir * to, mid + dir * to], 1, 1);
        assert!(ids.iter().all(|b| w.buildings.get(*b).is_some_and(|b| b.operating())), "{plan:?}: every block stays");
        let mut styles = StyleBook::default();
        styles.refresh(&w, &BuildingRules::default());
        for (b, block) in ids.iter().zip(&e.blocks) {
            let g = drawn(&w, &styles, *b);
            let off = |p: &Vec2| (*p - mid).perp_dot(dir).abs();
            let over: Vec<Vec2> = corners_between(&g, -1.0, 3.0).into_iter().filter(|p| off(p) < half - 0.25).collect();
            assert!(over.is_empty(), "{plan:?} block {}: {} corners in the street, one at {}", w.buildings[*b].name, over.len(), over[0]);
            // Its door's path, where it meets the new street.
            let side = (block.at - mid).perp_dot(dir).signum();
            let door = block.at + dir.perp() * side * ((block.at - mid).perp_dot(dir).abs() - half);
            let shut = corners_between(&g, 0.3, 1.8).into_iter().filter(|p| p.distance(door) < 1.2).count();
            assert_eq!(shut, 0, "{plan:?}: a wall across the path at {door}");
        }
    }
    assert!(cut >= 1, "a garden wide enough for a street");
}

/// A block given up half way comes down as the bare frame it was: as many
/// floors as it had, no window in it, nothing of the garden around it, and the
/// wreckers' scaffold goes up along its own walls. A finished one comes down
/// as itself.
#[test]
fn a_block_given_up_comes_down_as_its_frame() {
    for (spec, plan) in PLANS {
        let (mut w, id) = town(spec, plan, 3);
        w.raise_housing(id, 0.5);
        w.break_housing(id);
        let k = w.estate.housing[id].blocks.iter().position(|b| b.phase == 0).unwrap();
        let (b, block, half) = (blocks(&w, id)[k], w.estate.housing[id].blocks[k].clone(), w.estate.housing[id].design.half);
        let look = |w: &mut World, progress: f32| {
            w.buildings[b].demolition.as_mut().expect("coming down").progress = progress;
            let mut styles = StyleBook::default();
            styles.refresh(w, &BuildingRules::default());
            drawn(w, &styles, b)
        };
        // How far off its walls a point is, and how far anything that stands
        // over the site's floodlights reaches.
        let f = Frame::along_street(block.facing);
        let off = |p: Vec2| (f.to_local(p - block.at).abs() - half).max_element();
        let past = |g: &Geometry| corners_between(g, 8.0, 1e3).into_iter().map(off).fold(0.0f32, f32::max);
        let panes = |g: &Geometry| g.parts[Glass.index()].positions.iter().filter(|p| p[1] > 3.0).count();
        let green = |g: &Geometry| g.parts[Leaves.index()].positions.len() + g.parts[Lawn.index()].positions.len();
        w.economy.treasury = 1e8;
        w.pull_down_housing(id).unwrap_or_else(|e| panic!("{plan:?}: {e}"));
        let floors = w.buildings[b].demolition.as_ref().unwrap().floors;
        assert!(floors < w.buildings[b].floors, "{plan:?}: {floors} floors of a site half built");
        let g = look(&mut w, 0.0);
        let top = meshes(&g).iter().flat_map(|m| &m.2.positions).filter(|p| off(Vec2::new(p[0], p[2])) < 0.0).fold(0.0f32, |t, p| t.max(p[1]));
        let up = floors as f32 * BuildingRules::default().for_land_use(LandUse::Residential).floor_height;
        assert!(top > up && top < up + 2.0, "{plan:?}: {top:.1} m high with {floors} floors");
        assert_eq!((panes(&g), green(&g)), (0, 0), "{plan:?}: windows and plants on a site");
        assert!(past(&g) < 0.6, "{plan:?}: {:.1} m past its walls", past(&g));
        // (Before the machines come, whose arm reaches over it.)
        let g = look(&mut w, 0.035);
        assert!(past(&g) < 3.0, "{plan:?}: the scaffold stands {:.1} m off the walls", past(&g));
        // The same block, had it been finished.
        let (mut w, id) = town(spec, plan, 3);
        w.finish_housing(id, u8::MAX);
        let b = blocks(&w, id)[k];
        let one = &mut w.buildings[b];
        (one.demolition, one.construction) = (Some(nd_sim::buildings::Demolition::of(one, true)), Some(nd_sim::buildings::Construction::new(1.0)));
        let mut styles = StyleBook::default();
        styles.refresh(&w, &BuildingRules::default());
        let g = drawn(&w, &styles, b);
        assert!(panes(&g) > 0 && green(&g) > 0, "{plan:?}: a finished block has its windows and its garden");
    }
}

/// Whatever stage it is in, a block's plot draws on its own ground (what
/// lies on two of them, the gate or the ball court, one draws for both),
/// within the budget every building keeps, twice that for a site, and a
/// finished one has no two faces fighting for one plane.
#[test]
fn every_stage_of_a_block_stays_on_its_plot() {
    let mut wrong: Vec<String> = Vec::new();
    for (spec, plan) in PLANS {
        let (mut w, id) = town(spec, plan, 3);
        let ids = blocks(&w, id);
        let mut check_on = |w: &World, what: &str, hilly: bool| {
            let mut styles = StyleBook::default();
            styles.refresh(w, &BuildingRules::default());
            let (grade, level) = hill(w, id);
            for b in &ids {
                let ground = hilly.then(|| (&grade, level(*b)));
                let what = if hilly { format!("{what} on a hill") } else { what.to_string() };
                let g = drawn_on(w, &styles, *b, ground);
                let lot = &w.lots[w.buildings[*b].lot];
                let no = w.buildings[*b].plot.housing.unwrap().no;
                let mut worst = (0.0f32, String::new());
                let mut low = 0.0f32;
                for (_, s, m) in meshes(&g) {
                    for p in &m.positions {
                        let q = Vec2::new(p[0], p[2]);
                        low = low.min(p[1] - ground.map_or(0.0, |(g, pad)| g.at(q) - pad));
                        if !p.iter().all(|v| v.is_finite()) {
                            wrong.push(format!("{plan:?} {no} {what}: {s:?} is not finite"));
                        }
                        let over = if point_in_polygon(q, &lot.polygon) { 0.0 } else { distance_to_boundary(q, &lot.polygon) } - if s == Leaves { 0.6 } else { 0.0 };
                        if over > worst.0 {
                            worst = (over, format!("{s:?} at {:?} y {:.1}", w.estate.housing[id].blocks[no as usize - 1].at - q, p[1]));
                        }
                    }
                }
                let done = what.starts_with("finished");
                let e = &w.estate.housing[id];
                let gate = e.gateway().is_some() && e.gatekeeper() == Some(no as usize - 1);
                if worst.0 > if done || gate { 5.0 } else { 1.0 } || low < -(FOOTING + 0.5) {
                    wrong.push(format!("{plan:?} {no} {what}: {:.1} m past its plot, lowest {low:.2}: {}", worst.0, worst.1));
                }
                // (Ground that is not level is laid in more pieces.)
                let budget = 4000 + 300 * w.buildings[*b].floors as usize + if hilly { 3 } else { 2 } * lot.area() as usize;
                let (base, most) = (g.base_triangle_count(), if done { budget } else { budget * 2 });
                if base > most || (g.triangle_count() - base) * 2 > budget * 5 {
                    wrong.push(format!("{plan:?} {no} {what}: {base} triangles and {} of detail, {most} and {} at most", g.triangle_count() - base, budget * 5 / 2));
                }
                // (The wheels of a truck on a site lie flush with its sides.)
                let clashes = clash_list(&g);
                let area: f32 = clashes.iter().map(|c| c.area).sum();
                if area > if done { 0.0 } else { 0.5 } {
                    wrong.push(format!("{plan:?} {no} {what}: {} faces fight over {area:.2} m2, {}", clashes.len(), clashes[0].what));
                }
            }
        };
        let mut check = |w: &World, what: &str| {
            check_on(w, what, false);
            if !plan.is_house() {
                check_on(w, what, true);
            }
        };
        check(&w, "waiting");
        for b in &ids {
            if let Some(c) = w.buildings[*b].construction.as_mut() {
                c.progress = 0.55;
            }
        }
        check(&w, "half built");
        w.break_housing(id);
        assert_eq!(w.estate.housing[id].state, HousingState::Stopped);
        check(&w, "given up");
        w.finish_housing(id, u8::MAX);
        check(&w, "finished");
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}
