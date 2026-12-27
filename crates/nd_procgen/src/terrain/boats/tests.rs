//! What a boat must be whatever its look: within its kind's size, sound, with
//! a deck under everyone aboard, a way ashore on both sides, and told from the
//! other looks by its shape.

use super::*;
use crate::mesh::MeshData;
use crate::people::BENCH_SEAT;
use crate::surface::{Geometry, Lod, LAMP_RADIUS};
use glam::{Vec2, Vec3};
use std::collections::HashMap;
use std::sync::LazyLock;

struct Case {
    name: String,
    kind: ShipKind,
    boat: BoatModel,
}

/// Every boat with a crew there is.
static FLEET: LazyLock<Vec<Case>> = LazyLock::new(|| {
    let mut out = Vec::new();
    for l in Livery::ALL {
        out.push(Case { name: format!("{} ferry", l.key()), kind: ShipKind::Ferry, boat: ferry(l) });
        out.push(Case { name: format!("{} car ferry", l.key()), kind: ShipKind::CarFerry, boat: car_ferry(l) });
        out.extend((0..FISHING_PAINTS).map(|k| Case { name: format!("{} fishing boat {k}", l.key()), kind: ShipKind::FishingBoat, boat: fishing_boat(l, k) }));
    }
    out
});

/// Every boat people or the city keep, afloat or at its berth: its body, what
/// glows on it and what it carries at times.
fn kept() -> Vec<(String, [MeshData; 3])> {
    use nd_sim::boats::BoatKind;
    let pal = crate::palette::Palette::default();
    let mut out = Vec::new();
    for kind in [BoatKind::Runabout, BoatKind::Sailboat, BoatKind::JetSki, BoatKind::Yacht, BoatKind::FishingBoat, BoatKind::PoliceBoat, BoatKind::Fireboat, BoatKind::WaterAmbulance, BoatKind::WorksBarge] {
        out.extend((0..private_boat_variants(kind)).map(|v| {
            let (body, glow, extra) = private_boat_mesh(kind, v, &pal);
            (format!("{kind:?} {v}"), [body, glow, extra])
        }));
    }
    for look in [BoatLook::Sailboat, BoatLook::Speedboat, BoatLook::Yacht, BoatLook::Catamaran, BoatLook::Superyacht] {
        let (body, glow) = boat_look_mesh(look, &pal);
        out.push((format!("berthed {look:?}"), [body, glow, MeshData::default()]));
    }
    out
}

/// All that is drawn of it, near and far.
fn meshes(g: &Geometry) -> impl Iterator<Item = &MeshData> {
    g.iter().chain(Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l))).map(|(_, m)| m)
}

/// The boat itself, without what is over its side only at times.
fn body(b: &BoatModel) -> Vec<&MeshData> {
    let aboard = b.at_times.iter().filter(|(w, _)| !matches!(w, When::Alongside(_) | When::NetsOut)).map(|(_, g)| g);
    std::iter::once(&b.geo).chain([&b.afar]).chain(aboard).flat_map(meshes).chain([&b.glass, &b.lit]).collect()
}

fn triangles<'a>(ms: impl IntoIterator<Item = &'a MeshData>) -> Vec<[Vec3; 3]> {
    ms.into_iter().flat_map(|m| m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| Vec3::from(m.positions[i as usize])))).collect()
}

/// Triangles by the square meters of the deck plan they are over.
struct Plan {
    cells: HashMap<(i32, i32), Vec<[Vec3; 3]>>,
}

impl Plan {
    fn new(tris: Vec<[Vec3; 3]>) -> Plan {
        let mut cells: HashMap<(i32, i32), Vec<[Vec3; 3]>> = HashMap::new();
        for t in tris {
            let (lo, hi) = (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]));
            for x in lo.x.floor() as i32..=hi.x.floor() as i32 {
                for z in lo.z.floor() as i32..=hi.z.floor() as i32 {
                    cells.entry((x, z)).or_default().push(t);
                }
            }
        }
        Plan { cells }
    }

    /// Where the plumb line at (x, z) goes through something.
    fn plumb(&self, x: f32, z: f32) -> Vec<f32> {
        let p = Vec2::new(x, z);
        let near = self.cells.get(&(x.floor() as i32, z.floor() as i32));
        near.into_iter()
            .flatten()
            .filter_map(|t| {
                let [a, b, c] = t.map(|v| Vec2::new(v.x, v.z));
                let d = (b - a).perp_dot(c - a);
                if d.abs() < 1e-7 {
                    return None;
                }
                let (u, v) = ((p - a).perp_dot(c - a) / d, (b - a).perp_dot(p - a) / d);
                (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| t[0].y + u * (t[1].y - t[0].y) + v * (t[2].y - t[0].y))
            })
            .collect()
    }
}

impl Plan {
    /// How near something comes to whoever stands at `at`, between their knees
    /// and their chest.
    fn room_about(&self, at: Vec3) -> f32 {
        let p = Vec2::new(at.x, at.z);
        let mut near = f32::MAX;
        for (x, z) in (-1..=1).flat_map(|x| (-1..=1).map(move |z| (at.x.floor() as i32 + x, at.z.floor() as i32 + z))) {
            for t in self.cells.get(&(x, z)).into_iter().flatten() {
                for y in [0.45f32, 0.7, 0.95, 1.2].map(|up| at.y + up) {
                    // Where it goes through that height.
                    let cut = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])].into_iter().filter(|(a, b)| (a.y < y) != (b.y < y)).map(|(a, b)| a.lerp(b, (y - a.y) / (b.y - a.y)));
                    let ends: Vec<Vec2> = cut.map(|q| Vec2::new(q.x, q.z)).collect();
                    if let [a, b] = ends[..] {
                        let along = ((p - a).dot(b - a) / a.distance_squared(b).max(1e-9)).clamp(0.0, 1.0);
                        near = near.min(p.distance(a.lerp(b, along)));
                    }
                }
            }
        }
        near
    }
}

/// How far what is drawn reaches: along, across, up.
fn reach(ms: &[&MeshData]) -> Vec3 {
    ms.iter().flat_map(|m| &m.positions).fold(Vec3::splat(f32::MIN), |r, p| r.max(Vec3::new(p[0].abs(), p[2].abs(), p[1])))
}

/// A look changes a boat's shape, never the ship kind's size: a berth, a
/// bridge and a ferry's place at its pier are laid out for it. (A flag may
/// hang over the stern, a tire over the side.)
#[test]
fn every_look_keeps_to_the_size_of_its_kind() {
    for c in FLEET.iter() {
        let (len, beam) = boat_size(c.kind);
        let r = reach(&body(&c.boat));
        assert!(r.x <= len * 0.5 + 0.6 && r.y <= beam * 0.5 + 0.25, "the {} reaches {:.2} m by {:.2} m from its middle, {len} m by {beam} m long and wide", c.name, r.x, r.y);
        assert!(r.x >= len * 0.5 - 1.0, "the {} is only {:.1} m long", c.name, r.x * 2.0);
        assert!(r.z <= c.kind.air_draft(), "the {} is {:.2} m tall: a bridge counts on {}", c.name, r.z, c.kind.air_draft());
    }
}

#[test]
fn every_boat_is_sound() {
    let whole = |b: &BoatModel| -> Vec<MeshData> { std::iter::once(&b.geo).chain([&b.afar]).chain(b.at_times.iter().map(|(_, g)| g)).flat_map(meshes).chain([&b.glass, &b.lit]).cloned().collect() };
    let others = (0..3).map(|k| (format!("sampan {k}"), sampan(k))).chain([("landed boxes".to_string(), landed_boxes())]);
    let all = FLEET.iter().map(|c| (c.name.clone(), whole(&c.boat))).chain(others.map(|(n, b)| (n, whole(&b))));
    for (name, ms) in all {
        let (mut flat, mut count) = (0, 0);
        for m in &ms {
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()), "{name}");
            assert!(m.positions.iter().chain(&m.normals).flatten().all(|v| v.is_finite()), "{name}: not a number");
            assert!(m.colors.iter().flatten().all(|v| v.is_finite() && *v >= 0.0), "{name}: a color below nothing");
            assert!(m.normals.iter().all(|n| (Vec3::from(*n).length() - 1.0).abs() < 0.02), "{name}: a normal not of length one");
            for t in triangles([m]) {
                count += 1;
                flat += ((t[1] - t[0]).cross(t[2] - t[0]).length() < 1e-7) as usize;
            }
        }
        assert!(count > 100, "{name} is empty");
        assert!(flat * 50 <= count, "{name}: {flat} of {count} triangles have no area");
    }
}

/// No two faces of a boat lie in one plane, one over the other: which of them
/// shows would change as one goes around it.
#[test]
fn no_two_faces_lie_in_one_plane() {
    use crate::buildings::coplanar_tests::clashes_over;
    // (A spot two centimeters across.)
    const SEEN: f32 = 0.0005;
    let at_quay = |w: When| !matches!(w, When::Alongside(Side::Port) | When::Closed(Side::Starboard) | When::NetsOut | When::UnderWay);
    let out = |w: When| matches!(w, When::Closed(_) | When::NetsOut | When::UnderWay | When::Laden(_));
    let mut all: Vec<(String, Geometry)> = Vec::new();
    let mut whole = |name: &str, b: &BoatModel| {
        let with = |shows: &dyn Fn(When) -> bool| {
            let mut g = b.geo.clone();
            b.at_times.iter().filter(|(w, _)| shows(*w)).for_each(|(_, part)| g.append(part));
            g
        };
        // (From farther off the panes are dark, and part of the rest is gone.)
        let mut afar = Geometry::default();
        b.geo.iter().for_each(|(s, m)| afar.part(s).append(m));
        afar.append(&b.afar);
        all.extend([with(&at_quay), with(&out), afar].map(|g| (name.to_string(), g)));
    };
    // (The paints of a fishing boat are of one shape, but for a junk's sails.)
    FLEET.iter().filter(|c| !c.name.ends_with(['1', '3'])).for_each(|c| whole(&c.name, &c.boat));
    (0..3).for_each(|k| whole("sampan", &sampan(k)));
    whole("landed boxes", &landed_boxes());
    all.extend(kept().into_iter().map(|(name, parts)| {
        let mut g = Geometry::default();
        parts.iter().for_each(|m| g.part(Surface::Matte).append(m));
        (name, g)
    }));
    let mut bad: std::collections::BTreeMap<String, (usize, String)> = Default::default();
    for (name, g) in &all {
        for clash in clashes_over(g, SEEN) {
            let kinds = clash.what.split(" at ").next().unwrap_or("").to_string();
            bad.entry(format!("{name}: {kinds}")).or_insert((0, clash.what)).0 += 1;
        }
    }
    assert!(bad.is_empty(), "{} kinds of clash: {bad:#?}", bad.len());
}

/// Everyone aboard has a deck under them and room for their head, and nobody
/// else's place in theirs.
#[test]
fn people_aboard_stand_on_the_deck() {
    let mut wrong = Vec::new();
    let mut look = |name: &str, places: &[Place], ms: Vec<&MeshData>| {
        let plan = Plan::new(triangles(ms));
        for (k, p) in places.iter().enumerate() {
            let hits = plan.plumb(p.at.x, p.at.z);
            let deck = hits.iter().copied().filter(|y| (y - p.at.y).abs() < 0.2).fold(f32::MIN, f32::max);
            if (deck - p.at.y).abs() >= 0.07 {
                wrong.push(format!("{name}, {:?} at {:.2}: the deck is at {deck:.2}", p.post, p.at));
            }
            // Up from over the seat, or from the ankles.
            let sits = matches!(p.post, Post::Seat | Post::Mend);
            let room = plan.room_about(p.at);
            if !sits && room < 0.17 {
                wrong.push(format!("{name}, {:?} at {:.2}: only {room:.2} m to what is beside them", p.post, p.at));
            }
            let (from, room) = if sits { (BENCH_SEAT + 0.12, 1.30) } else { (0.25, 1.72) };
            let over = hits.iter().map(|y| y - p.at.y).filter(|y| *y > from).fold(f32::MAX, f32::min);
            if over <= room {
                wrong.push(format!("{name}, {:?} at {:.2}: something {over:.2} m over the deck", p.post, p.at));
            }
            for q in &places[..k] {
                if (q.at.y - p.at.y).abs() < 1.5 && Vec2::new(q.at.x - p.at.x, q.at.z - p.at.z).length() < 0.42 {
                    wrong.push(format!("{name}: {:?} at {:.2} in the place of {:?} at {:.2}", p.post, p.at, q.post, q.at));
                }
            }
        }
    };
    for c in FLEET.iter() {
        look(&c.name, &c.boat.places, std::iter::once(&c.boat.geo).flat_map(meshes).collect());
        assert!(c.boat.places_for(Post::Helm).count() >= 1, "nobody steers the {}", c.name);
    }
    for k in 0..3 {
        let b = sampan(k);
        look("sampan", &b.places, meshes(&b.geo).collect());
    }
    assert!(wrong.is_empty(), "{} are out of place: {:#?}", wrong.len(), wrong);
}

/// Whoever owns a boat has a place at its wheel, and stands on its deck.
#[test]
fn a_private_boat_has_a_deck_under_its_people() {
    use nd_sim::boats::BoatKind;
    let pal = crate::palette::Palette::default();
    for kind in [BoatKind::Runabout, BoatKind::Sailboat, BoatKind::Yacht, BoatKind::FishingBoat] {
        for variant in 0..private_boat_variants(kind) {
            let (m, _, _) = private_boat_mesh(kind, variant, &pal);
            let plan = Plan::new(triangles([&m]));
            let places = private_boat_places(kind, variant);
            assert!(places.iter().any(|p| p.post == Post::Helm) || kind == BoatKind::Sailboat, "nobody steers the {kind:?} {variant}");
            for p in places {
                let hits = plan.plumb(p.at.x, p.at.z);
                // Under the feet of whoever stands, under the seat of who sits.
                let want = p.at.y + if p.post == Post::Seat { BENCH_SEAT } else { 0.0 };
                let under = hits.iter().copied().filter(|y| (y - want).abs() < 0.3).fold(f32::MIN, f32::max);
                assert!((under - want).abs() < 0.12, "{kind:?} {variant}, {:?} at {:.2}: on {under:.2}, not {want:.2}", p.post, p.at);
            }
        }
    }
    assert!(private_boat_places(BoatKind::JetSki, 0).len() == 1);
}

/// A gangway on either side comes down on the pier's deck, short of its end,
/// a hand beside it.
#[test]
fn the_gangway_reaches_the_pier() {
    use nd_sim::PortKind;
    for c in FLEET.iter().filter(|c| c.kind.is_ferry()) {
        let (quay, dock) = if c.kind == ShipKind::Ferry { (QUAY, PortKind::FerryTerminal) } else { (CAR_QUAY, PortKind::FerryTerminalLarge) };
        // The pier's end off the middle of a boat beside it (`Port::ferry_quay`).
        let len = boat_size(c.kind).0;
        let tip = (dock.pier().0 * 0.8).min(len) - len * 0.5;
        for side in Side::BOTH {
            let Some((_, g)) = c.boat.at_times.iter().find(|(w, _)| *w == When::Alongside(side)) else { panic!("the {} has no gangway to {side:?}", c.name) };
            let foot = meshes(g).flat_map(|m| &m.positions).map(|p| Vec3::from(*p)).filter(|p| p.z * side.sign() > quay + 0.3).map(|p| p.y).fold(f32::MAX, f32::min);
            assert!((foot - PIER).abs() < 0.1, "the {}'s gangway to {side:?} ends at {foot:.2} m, the pier's deck is at {PIER}", c.name);
            // At its gates, which the pier keeps clear of posts and benches.
            let gates = if c.kind == ShipKind::Ferry { gates(Livery::ALL.into_iter().find(|l| c.name.starts_with(l.key())).unwrap()) } else { &[CAR_GATE] };
            let feet: Vec<f32> = meshes(g).flat_map(|m| &m.positions).filter(|p| p[2] * side.sign() > quay).map(|p| p[0]).collect();
            assert!(!feet.is_empty() && feet.iter().all(|x| gates.iter().any(|g| (x - g).abs() < GANGWAY + 0.05)), "the {}'s gangway to {side:?} is not at its gates", c.name);
            let x = meshes(g).flat_map(|m| &m.positions).map(|p| p[0]).fold(f32::MIN, f32::max);
            assert!(x < tip - 0.5, "the {}'s gangway is {x:.1} m out, the pier ends at {tip:.1}", c.name);
            assert!(c.boat.places_for(Post::Gangway(side)).count() >= 1, "nobody at the {}'s gangway to {side:?}", c.name);
        }
    }
}

/// Lines go ashore from both ends of either side, and the side lights are on
/// their sides: red to port, green to starboard.
#[test]
fn both_sides_have_their_cleats_and_their_light() {
    for c in FLEET.iter() {
        for side in Side::BOTH {
            let xs: Vec<f32> = c.boat.cleats.iter().filter(|p| p.z * side.sign() >= 0.0).map(|p| p.x).collect();
            assert!(xs.iter().any(|x| *x > 1.0) && xs.iter().any(|x| *x < -1.0), "the {} has cleats to {side:?} at {xs:?}", c.name);
            let hue = if side == Side::Port { 0 } else { 1 };
            let lit = c.boat.geo.iter().filter(|(s, _)| s.is_glow()).flat_map(|(_, m)| m.positions.iter().zip(&m.colors)).any(|(p, c)| p[2] * side.sign() > 0.5 && c[hue] > 1.0 && c[1 - hue] < c[hue] * 0.4 && c[2] < c[hue] * 0.4);
            assert!(lit, "the {} has no light of its own to {side:?}", c.name);
        }
    }
}

/// A lamp that becomes a real light lights the deck it is for: that is under
/// it, not the roof it hangs from, and nothing reaches into its ball.
#[test]
fn a_real_light_hangs_free_over_a_deck() {
    let mut wrong = Vec::new();
    let small = sampan(0);
    for (name, b) in FLEET.iter().map(|c| (c.name.as_str(), &c.boat)).chain([("sampan", &small)]) {
        let plan = Plan::new(triangles(meshes(&b.geo)));
        for l in b.lamps.iter().filter(|l| l.real) {
            let hits = plan.plumb(l.at.x, l.at.z);
            let over = hits.iter().map(|y| y - l.at.y).filter(|d| *d > 0.0).fold(f32::MAX, f32::min);
            let under = hits.iter().map(|y| l.at.y - y).filter(|d| *d >= 0.0).fold(f32::MAX, f32::min);
            // (Low under a sampan's cover, high over the cars.)
            if over < LAMP_RADIUS || !(0.7..4.0).contains(&under) {
                wrong.push(format!("{name}: {:.2} has {over:.2} m over it and {under:.2} m under it", l.at));
            }
        }
        assert!(b.lamps.iter().any(|l| l.real), "no real light aboard the {name}");
    }
    assert!(wrong.is_empty(), "{} lights: {:#?}", wrong.len(), wrong);
}

/// The light on a deck lies on the deck: it rises with it to the hull's ends
/// and stops where it does, and so on a ceiling. (Laid flat, it hung outside a
/// hull that narrows as a bright wedge, and lay hidden under a bow's deck.)
#[test]
fn the_lamps_light_lies_on_what_it_lights() {
    let mut wrong = Vec::new();
    for c in FLEET.iter() {
        let plan = Plan::new(triangles(meshes(&c.boat.geo)));
        let m = &c.boat.lit;
        let (mut off, mut on) = (Vec::new(), 0);
        for t in m.indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| i as usize)) {
            if t.iter().any(|&i| m.colors[i][..3].iter().sum::<f32>() <= 0.0) {
                continue;
            }
            let v = t.map(|i| Vec3::from(m.positions[i]));
            let up = m.normals[t[0]][1] > 0.0;
            on += up as usize;
            for p in [v[0], v[1], v[2], (v[0] + v[1] + v[2]) / 3.0] {
                let gap = |y: &f32| if up { p.y - y } else { y - p.y };
                // (Under an arch a piece of it hangs between two of its corners.)
                if !plan.plumb(p.x, p.z).iter().any(|y| (-0.01..if up { 0.05 } else { 0.12 }).contains(&gap(y))) {
                    off.push(p);
                }
            }
        }
        if on < 20 {
            wrong.push(format!("{}: only {on} triangles of light on its decks", c.name));
        }
        if !off.is_empty() {
            wrong.push(format!("{}: {} points off its decks, as {:.2}", c.name, off.len(), off[0]));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The side view of a boat over `from` as cells a quarter of a meter wide:
/// what shows of it at 100 m, whatever its colors.
fn outline(b: &BoatModel, kind: ShipKind, from: f32) -> Vec<bool> {
    const CELL: f32 = 0.25;
    let (len, _) = boat_size(kind);
    let (w, h) = ((len / CELL) as usize + 8, (kind.air_draft() / CELL) as usize + 2);
    let mut out = vec![false; w * h];
    for t in triangles(b.geo.iter().chain(b.afar.iter()).map(|(_, m)| m)) {
        let t = t.map(|v| Vec2::new((v.x + len * 0.5) / CELL + 4.0, v.y / CELL));
        let (lo, hi) = (t[0].min(t[1]).min(t[2]).max(Vec2::ZERO), t[0].max(t[1]).max(t[2]));
        let area = (t[1] - t[0]).perp_dot(t[2] - t[0]);
        if area.abs() < 1e-6 {
            continue;
        }
        for y in lo.y as usize..=(hi.y.max(0.0) as usize).min(h - 1) {
            for x in lo.x as usize..=(hi.x.max(0.0) as usize).min(w - 1) {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let inside = (0..3).all(|k| (t[(k + 1) % 3] - t[k]).perp_dot(p - t[k]) * area.signum() >= 0.0);
                out[y * w + x] |= inside && p.y * CELL > from;
            }
        }
    }
    out
}

/// Harvey: "in hongkong they have really specific looking ferries". No two
/// looks have the same outline: of what either covers at least a fifth is not
/// in the other. (Of a car ferry, over the cars: they need the same deck
/// everywhere.)
#[test]
fn a_look_is_told_by_its_shape() {
    let apart = |a: &[bool], b: &[bool]| {
        let (both, either) = a.iter().zip(b).fold((0, 0), |(n, u), (x, y)| (n + (*x && *y) as usize, u + (*x || *y) as usize));
        1.0 - both as f32 / either as f32
    };
    let mut close = Vec::new();
    for (kind, from) in [(ShipKind::Ferry, 0.0f32), (ShipKind::CarFerry, 6.55)] {
        let looks: Vec<(&str, Vec<bool>)> = FLEET.iter().filter(|c| c.kind == kind).map(|c| (c.name.as_str(), outline(&c.boat, kind, from))).collect();
        for (k, (a, x)) in looks.iter().enumerate() {
            for (b, y) in &looks[..k] {
                let d = apart(x, y);
                if d < 0.2 {
                    close.push(format!("{a} and {b}: {d:.3}"));
                }
            }
        }
    }
    // Of the fishing boats, the builds.
    let builds = [Livery::Kowloon, Livery::Harbor, Livery::Steam, Livery::Plain].map(|l| (fishing_build(l), outline(&fishing_boat(l, 0), ShipKind::FishingBoat, 0.0)));
    for (k, (a, x)) in builds.iter().enumerate() {
        for (b, y) in &builds[..k] {
            assert_ne!(a, b);
            let d = apart(x, y);
            if d < 0.2 {
                close.push(format!("{a:?} and {b:?}: {d:.3}"));
            }
        }
    }
    assert!(close.is_empty(), "too alike: {close:#?}");
}

/// Cars stand on the car deck, under it nothing, over it room for a truck.
#[test]
fn the_car_deck_is_flat_and_clear() {
    for c in FLEET.iter().filter(|c| c.kind == ShipKind::CarFerry) {
        let plan = Plan::new(triangles(meshes(&c.boat.geo)));
        assert!(c.boat.lanes.len() >= 3, "the {} has {} lanes", c.name, c.boat.lanes.len());
        for [head, tail] in &c.boat.lanes {
            assert!(head.x > tail.x + 20.0, "{}: a lane from {head} to {tail}", c.name);
            for k in 1..20 {
                let p = tail.lerp(*head, k as f32 / 20.0);
                for z in [-0.9f32, 0.0, 0.9] {
                    let hits = plan.plumb(p.x, p.z + z);
                    let deck = hits.iter().copied().filter(|y| (y - p.y).abs() < 0.3).fold(f32::MIN, f32::max);
                    let over = hits.iter().map(|y| y - p.y).filter(|y| *y > 0.3).fold(f32::MAX, f32::min);
                    assert!((deck - p.y).abs() < 0.05, "{} at {p:.1}: the deck is at {deck:.2}", c.name);
                    assert!(over > 3.6, "{} at {p:.1}: something {over:.2} m over the car deck", c.name);
                }
            }
        }
    }
}

/// A day's catch goes from the deck to the quay a quarter at a time, and the
/// nets are either aboard or over the side.
#[test]
fn a_fishing_boat_shows_its_catch_and_its_nets() {
    let count = |b: &BoatModel, w: When| b.at_times.iter().find(|(x, _)| *x == w).map_or(0, |(_, g)| g.triangle_count());
    for c in FLEET.iter().filter(|c| c.kind == ShipKind::FishingBoat) {
        assert!(count(&c.boat, When::NetsOut) > 60 && count(&c.boat, When::NetsIn) > 60, "the {} has no nets", c.name);
        assert!((1..=4).all(|k| count(&c.boat, When::Laden(k)) > 0), "the {} shows no catch", c.name);
    }
    assert!((1..=4).all(|k| count(&landed_boxes(), When::Laden(k)) > 0));
}

/// The square of how far `p` is from a triangle.
fn away(p: Vec3, [a, b, c]: [Vec3; 3]) -> f32 {
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    let inside = [(a, b), (b, c), (c, a)].iter().all(|(q, r)| (*r - *q).cross(p - *q).dot(n) >= 0.0);
    if inside && n.length_squared() > 1e-12 {
        return (p - a).dot(n).powi(2) / n.length_squared();
    }
    let edge = |q: Vec3, r: Vec3| p.distance_squared(q + (r - q) * ((p - q).dot(r - q) / (r - q).length_squared().max(1e-12)).clamp(0.0, 1.0));
    edge(a, b).min(edge(b, c)).min(edge(c, a))
}

/// What of a boat hangs in the air: the pieces (triangles that share corners)
/// that touch nothing the hull holds, to within [`TOUCH`].
fn loose(tris: &[[Vec3; 3]]) -> Vec<String> {
    const TOUCH: f32 = 0.025;
    const CELL: f32 = 0.25;
    fn root(up: &mut [usize], mut k: usize) -> usize {
        while up[k] != k {
            up[k] = up[up[k]];
            k = up[k];
        }
        k
    }
    let mut corners: HashMap<[i32; 3], usize> = HashMap::new();
    let mut at = Vec::new();
    let mut up: Vec<usize> = Vec::new();
    let ids: Vec<[usize; 3]> = tris.iter().map(|t| t.map(|p| *corners.entry((p * 1000.0).round().as_ivec3().to_array()).or_insert_with(|| { up.push(up.len()); at.push(p); at.len() - 1 }))).collect();
    for [a, b, c] in &ids {
        for q in [b, c] {
            let (x, y) = (root(&mut up, *a), root(&mut up, *q));
            up[x] = y;
        }
    }
    let cell = |p: Vec3| (p / CELL).floor().as_ivec3();
    let mut near: HashMap<glam::IVec3, Vec<usize>> = HashMap::new();
    for (k, t) in tris.iter().enumerate() {
        let (lo, hi) = (cell(t[0].min(t[1]).min(t[2]) - TOUCH), cell(t[0].max(t[1]).max(t[2]) + TOUCH));
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    near.entry(glam::IVec3::new(x, y, z)).or_default().push(k);
                }
            }
        }
    }
    let touch = |up: &mut [usize], p: Vec3, own: usize| {
        for &k in near.get(&cell(p)).into_iter().flatten() {
            let (x, y) = (root(up, own), root(up, ids[k][0]));
            if x != y && away(p, tris[k]) < TOUCH * TOUCH {
                up[x] = y;
            }
        }
    };
    for (own, p) in at.iter().enumerate() {
        touch(&mut up, *p, own);
    }
    // Of what no corner holds, all along its edges.
    let hull = |up: &mut [usize]| -> usize {
        let mut size: HashMap<usize, usize> = HashMap::new();
        ids.iter().for_each(|t| *size.entry(root(up, t[0])).or_default() += 1);
        size.into_iter().max_by_key(|(_, n)| *n).map_or(0, |(k, _)| k)
    };
    let main = hull(&mut up);
    for (t, id) in tris.iter().zip(&ids) {
        if root(&mut up, id[0]) == root(&mut up, main) {
            continue;
        }
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let n = (a.distance(b) / (TOUCH * 1.6)).ceil() as usize;
            (1..n).for_each(|k| touch(&mut up, a.lerp(b, k as f32 / n as f32), id[0]));
        }
    }
    let main = hull(&mut up);
    let mut parts: HashMap<usize, (Vec3, Vec3, usize)> = HashMap::new();
    for (t, id) in tris.iter().zip(&ids) {
        let e = parts.entry(root(&mut up, id[0])).or_insert((Vec3::MAX, Vec3::MIN, 0));
        t.iter().for_each(|p| (e.0, e.1) = (e.0.min(*p), e.1.max(*p)));
        e.2 += 1;
    }
    parts.remove(&main);
    parts.into_values().map(|(lo, hi, n)| format!("{n} triangles at {:.2}, {:.2} big", (lo + hi) * 0.5, hi - lo)).collect()
}

/// Every lamp has something it hangs from, every step a stair, every rope an
/// end made fast.
#[test]
fn nothing_aboard_hangs_in_the_air() {
    // (A leaf hangs where it likes; nets that are out swim.)
    fn stiff(g: &Geometry) -> impl Iterator<Item = &MeshData> {
        g.iter().chain(Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l))).filter(|(s, _)| !matches!(s, Surface::Foliage | Surface::Leaves)).map(|(_, m)| m)
    }
    let held = |b: &BoatModel| triangles(std::iter::once(&b.geo).chain(b.at_times.iter().filter(|(w, _)| *w != When::NetsOut).map(|(_, g)| g)).flat_map(stiff).chain([&b.glass]));
    let mut all: Vec<(String, Vec<[Vec3; 3]>)> = FLEET.iter().filter(|c| !c.name.ends_with(['2', '3'])).map(|c| (c.name.clone(), held(&c.boat))).collect();
    all.push(("sampan".into(), held(&sampan(0))));
    all.extend(kept().into_iter().map(|(name, parts)| (name, triangles(&parts))));
    let adrift: Vec<String> = all.iter().flat_map(|(name, t)| loose(t).into_iter().map(move |l| format!("{name}: {l}"))).collect();
    assert!(adrift.is_empty(), "{} pieces hang in the air: {adrift:#?}", adrift.len());
}
