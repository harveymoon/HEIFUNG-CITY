//! [r45-polish] The street's light on people and cars after dark.
//!
//! At night the walls of a street are lit up to a few floors by all that
//! shines in it, lamps, shop fronts and headlights
//! (`weathering::street_light`); real lights are only the few dozen lamps
//! nearest the eye. Whoever walked by those walls took none of it and was
//! black before them. Now everything that stands free in the street takes its
//! share by one function ([`LIT_SRC`]): people near and far, those behind the
//! windows of cars, and the cars' own paint. It is strong beside a road or
//! before a wall and weak in the middle of a park, it comes from the side the
//! street is on, and from the other side comes the color of the lit signs on
//! the walls.
//!
//! How much there is, and from where, stands in a small map of the ground
//! around the eye ([`SIDE`]² tiles in two layers, [`paint`]), which is painted
//! with the one the cars mirror (`street_mirror`) and says as well how much of
//! a neon street it is ([`SIGN_FULL`]).

use super::car_paint::CarPaintMaterial;
use super::far_lod::Sign;
use super::far_walk::FarPeopleMaterial;
use super::people_rig::RigMaterial;
use super::street_mirror::{StreetMirror, Way};
use super::*;

pub(super) use super::street_lit_src::{StreetLit, LIT_SRC};

/// Tiles per side of the map.
pub(super) const SIDE: usize = 64;
/// This far past the curb (m) a street gives half its light; where nobody is
/// nearer to one than the next number, there is none of it.
const ROAD_HALF: f32 = 9.0;
const ROAD_REACH: f32 = 60.0;
/// A wall takes the street's light wherever it stands
/// (`weathering::street_on_wall`), and what falls on it falls on whoever stands
/// before it: how far off (m) half of that is left, and how much more of it
/// comes from the open than from the wall and its windows (1: all of it).
const WALL_HALF: f32 = 8.0;
const WALL_AHEAD: f32 = 0.25;
/// What is left of the light in the open.
const OPEN: f32 = 0.08;
/// How far down a street a lit sign shows in the road, how high over it one
/// still does (m), and how many square meters of them that near make it a
/// street of neon.
const SIGN_REACH: f32 = 48.0;
const SIGN_UP: f32 = 24.0;
const SIGN_FULL: f32 = 9.0;
/// How far from somebody a sign colors them (m), how many square meters of
/// signs right beside them do so in full, and how strongly.
const NEON_REACH: f32 = 16.0;
const NEON_FULL: f32 = 6.0;
const NEON: f32 = 0.30;

/// What the map is painted from: its corner and how wide it is, the streets,
/// the signs, the way from a place to the nearest house (if there is one), and
/// the ground's height.
pub(super) struct Around<'a, H: Fn(Vec2) -> Option<Vec2>, G: Fn(Vec2) -> f32> {
    pub corner: Vec2,
    pub wide: f32,
    pub ways: &'a [Way],
    pub signs: Vec<Sign>,
    pub house: H,
    pub ground: G,
}

/// The two layers of the map, row by row (z), 0 to 1: how much of the street's
/// light there is, the way it comes from and how much of a neon street it is;
/// then the light of the signs.
pub(super) fn paint<H: Fn(Vec2) -> Option<Vec2>, G: Fn(Vec2) -> f32>(a: &Around<H, G>) -> Vec<[f32; 4]> {
    let tile = a.wide / SIDE as f32;
    let at = |i: usize, j: usize| Vec2::new(i as f32 + 0.5, j as f32 + 0.5) * tile;
    // The tiles within `reach` of a box (from the map's corner).
    let around = |lo: Vec2, hi: Vec2, reach: f32| {
        let span = move |lo: f32, hi: f32| (((lo - reach) / tile).max(0.0) as usize, (((hi + reach) / tile + 1.0).max(0.0) as usize).min(SIDE));
        let ((i0, i1), (j0, j1)) = (span(lo.x, hi.x), span(lo.y, hi.y));
        (j0..j1).flat_map(move |j| (i0..i1).map(move |i| (i, j)))
    };
    // ── the streets: the brightest each tile has, and where that is ──
    let mut road = vec![(0.0f32, Vec2::ZERO); SIDE * SIDE];
    for w in a.ways {
        let [p, q] = [w.a, w.b].map(|v| Vec2::new(v.x, v.z) - a.corner);
        for (i, j) in around(p.min(q), p.max(q), w.road + ROAD_REACH) {
            let c = at(i, j);
            let t = ((c - p).dot(q - p) / p.distance_squared(q).max(1e-4)).clamp(0.0, 1.0);
            let to = p.lerp(q, t) - c;
            let off = (to.length() - w.road).max(0.0);
            let lit = if off < ROAD_REACH { 1.0 / (1.0 + (off / ROAD_HALF).powi(2)) } else { 0.0 };
            let r = &mut road[j * SIDE + i];
            if lit > r.0 {
                // (Over the road itself it comes from above.)
                *r = (lit, to / to.length().max(w.road.max(2.0)));
            }
        }
    }
    // ── the signs ──
    let mut neon = vec![(0.0f32, Vec3::ZERO); SIDE * SIDE];
    for s in &a.signs {
        let c = Vec2::new(s.at.x, s.at.z) - a.corner;
        let up = s.at.y - (a.ground)(Vec2::new(s.at.x, s.at.z));
        if up > SIGN_UP {
            continue;
        }
        for (i, j) in around(c, c, SIGN_REACH) {
            let d2 = at(i, j).distance_squared(c);
            let within = |reach: f32, up: f32| (1.0 - (d2 + up * up) / (reach * reach)).max(0.0).powi(2);
            let n = &mut neon[j * SIDE + i];
            n.0 += s.area * within(SIGN_REACH, 0.0);
            n.1 += s.color * s.area * within(NEON_REACH, up - 1.5);
        }
    }
    let share = |sum: f32, full: f32| 1.0 - (-sum / full).exp();
    let lamps = (0..SIDE * SIDE).map(|k| {
        let (lit, from) = road[k];
        let to = (a.house)(a.corner + at(k % SIDE, k / SIDE));
        let wall = to.map_or(0.0, |to| 1.0 / (1.0 + to.length_squared() / (WALL_HALF * WALL_HALF)));
        let from = ((from * lit - to.unwrap_or_default().clamp_length_max(1.0) * (WALL_AHEAD * wall)) / (lit + wall).max(1e-3)).clamp_length_max(1.0) * 0.5 + 0.5;
        [OPEN + (1.0 - OPEN) * (1.0 - (1.0 - lit) * (1.0 - wall)), from.x, from.y, share(neon[k].0, SIGN_FULL)]
    });
    let colors = neon.iter().map(|(_, c)| {
        let most = c.max_element();
        let c = *c * (NEON * share(most, NEON_FULL) / most.max(1e-6));
        [c.x, c.y, c.z, 1.0]
    });
    lamps.chain(colors).collect()
}

/// The map as a picture.
pub(super) fn image(map: &[[f32; 4]]) -> Image {
    let size = Extent3d { width: SIDE as u32, height: SIDE as u32, depth_or_array_layers: 2 };
    let bytes = map.iter().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    let mut i = Image::new(size, TextureDimension::D2, bytes, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    i.sampler = ImageSampler::linear();
    i
}

/// The hour's light and the newest map.
pub(super) fn now<'a>(street: &'a StreetMirror, look: &super::sky::SkyLook) -> (StreetLit, Option<&'a Handle<Image>>) {
    let lamp = weathering::street_light(look.daylight).truncate();
    (StreetLit { map: street.lit_at(), lamp: lamp.extend((lamp.x / weathering::STREET_RGB[0]).clamp(0.0, 1.0)) }, street.lit_map())
}

/// Lay them on everyone and every car. (On what falls from the sky:
/// `climate::sync_precipitation`.)
#[allow(clippy::too_many_arguments)]
pub(super) fn sync_street_lit(
    look: Res<super::sky::SkyLook>,
    street: Res<StreetMirror>,
    (vr, near, people): (Res<VehicleRender>, Res<near_people::NearPeople>, Res<people::PeopleRender>),
    (mut cars, mut figures, mut far): (ResMut<Assets<CarPaintMaterial>>, ResMut<Assets<RigMaterial>>, ResMut<Assets<FarPeopleMaterial>>),
) {
    let (lit, map) = now(&street, &look);
    let old = |had: &(StreetLit, Option<Handle<Image>>)| had.0 != lit || had.1.as_ref() != map;
    for h in [&vr.paint, &vr.glass].into_iter().flatten() {
        if cars.get(h).is_some_and(|m| old(&(m.extension.params.lit, m.extension.lit.clone()))) {
            let mut m = cars.get_mut(h).expect("it is there");
            (m.extension.params.lit, m.extension.lit) = (lit, map.cloned());
        }
    }
    for h in near.all_materials() {
        if figures.get(h).is_some_and(|m| old(&(m.extension.params.lit, m.extension.lit.clone()))) {
            let mut m = figures.get_mut(h).expect("it is there");
            (m.extension.params.lit, m.extension.lit) = (lit, map.cloned());
        }
    }
    for h in people.all_materials() {
        if far.get(h).is_some_and(|m| old(&(m.extension.params, m.extension.lit.clone()))) {
            let mut m = far.get_mut(h).expect("it is there");
            (m.extension.params, m.extension.lit) = (lit, map.cloned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::street_mirror::tests::{land, worked_out};
    use super::*;

    /// A street along x (its middle at z = 40, 7 m wide), a house on its north
    /// side from 30 to 90 m along it, a park to the south, and a red sign of
    /// 4 m² on the house's front at x = 60.
    fn street() -> (Vec<Way>, Vec<(Vec2, Vec2)>, Vec<Sign>) {
        let way = Way { a: Vec3::new(-20.0, 0.0, 40.0), b: Vec3::new(280.0, 0.0, 40.0), road: 3.5, corridor: 7.0 };
        (vec![way], vec![(Vec2::new(30.0, 14.0), Vec2::new(90.0, 32.0))], vec![Sign { at: Vec3::new(60.0, 3.5, 32.2), area: 4.0, color: Vec3::new(1.0, 0.05, 0.05) }])
    }

    /// The light on a body at `p` where it faces `n`, the lamps a plain 1.
    fn on(what: &[(Vec3, Vec3)]) -> Vec<Vec3> {
        let (ways, houses, signs) = street();
        let given: Vec<Vec4> = what.iter().flat_map(|(p, n)| [p.extend(0.0), n.normalize().extend(0.0)]).collect();
        let r = worked_out(&land(ways, &houses, signs), true, "found[i] = vec4(street_on_body(given[i * 2u].xyz, given[i * 2u + 1u].xyz, car.lit, street_lit, street_between), 0.0);", &given, what.len(), 1);
        r.chunks_exact(4).map(|c| Vec3::new(c[0], c[1], c[2])).collect()
    }

    /// Whoever walks along a street at night is lit from it, less on the side
    /// away from it, and there is a little light left out in the park. (They
    /// were black before the lit walls.)
    #[test]
    fn a_street_lights_those_beside_it() {
        // On the far sidewalk, away from the sign; 25 m and 80 m into the park.
        let v = Vec3::new;
        let (street, park) = (v(0.0, 0.2, -1.0), v(0.0, 0.2, 1.0));
        let r = on(&[(v(150.0, 1.5, 45.5), street), (v(150.0, 1.5, 45.5), park), (v(150.0, 1.5, 68.0), street), (v(150.0, 1.5, 123.0), street), (v(150.0, 1.5, 40.0), Vec3::Y), (v(150.0, 1.5, 40.0), Vec3::NEG_Y)]);
        let l: Vec<f32> = r.iter().map(|c| c.x).collect();
        assert!(l[0] > 0.6, "facing the street: {l:?}");
        assert!(l[1] < l[0] * 0.5 && l[1] > 0.12, "the back: {l:?}");
        assert!(l[2] < l[0] * 0.4 && l[2] > 0.08, "25 m into the park: {l:?}");
        assert!(l[3] < 0.12 && l[3] > 0.02, "deep in the park: {l:?}");
        assert!(l[4] > 0.6 && l[5] < l[4] * 0.5, "on the road it comes from above: {l:?}");
        assert!(r.iter().all(|c| (c.x - c.y).abs() < 0.02), "no neon that far from the sign: {r:?}");
    }

    /// A red sign on a wall lights red who walks by it, on their side toward it.
    #[test]
    fn a_sign_colors_who_walks_by_it() {
        let v = Vec3::new;
        let by = v(60.0, 1.5, 34.5);
        let r = on(&[(by, v(0.0, 0.2, -1.0)), (by, v(0.0, 0.2, 1.0)), (v(120.0, 1.5, 34.5), v(0.0, 0.2, -1.0))]);
        let red = |c: Vec3| c.x - c.y;
        assert!(red(r[0]) > 0.08 && r[0].x > r[0].y * 1.3, "toward the sign: {r:?}");
        assert!(red(r[1]) < red(r[0]) * 0.6, "toward the road: {r:?}");
        assert!(red(r[2]) < 0.01, "60 m down the street: {r:?}");
    }

    /// The nearest house is told from its own cells outward.
    #[test]
    fn a_house_lights_the_yard_before_it() {
        let v = Vec3::new;
        // North of the house, 18 m and more from the street: its back yard.
        let r = on(&[(v(60.0, 1.5, 11.0), v(0.0, 0.2, 1.0)), (v(200.0, 1.5, 11.0), v(0.0, 0.2, 1.0))]);
        assert!(r[0].x > r[1].x * 1.3, "by the house {}, in the open {}", r[0].x, r[1].x);
    }

    /// Whoever stands before a wall is lit from the open as the wall is, also
    /// where no street is near. (The wall is as bright there as on a street,
    /// and they were cut out of it in black.)
    #[test]
    fn a_wall_far_from_a_street_does_not_cut_out_who_stands_before_it() {
        let v = Vec3::new;
        // The back of the house, seen from the north: 2.5 and 9 m before its
        // wall, and as far from the street where there is no house.
        let north = v(0.0, 0.2, -1.0);
        let r = on(&[(v(60.0, 1.5, 11.5), north), (v(60.0, 1.5, 5.0), north), (v(200.0, 1.5, 11.5), north)]);
        let l: Vec<f32> = r.iter().map(|c| c.x).collect();
        assert!(l[0] > 0.4 && l[0] < 1.0, "right before the wall: {l:?}");
        assert!(l[1] > l[2] * 2.0 && l[1] < l[0] * 0.75, "farther off, and without a wall: {l:?}");
    }

    /// By day there is none, whatever stands about.
    #[test]
    fn by_day_the_street_gives_none() {
        assert!(LIT_SRC.contains("if lit.lamp.w <= 0.0 {\n        return vec3(0.0);"));
        let look = |daylight| super::super::sky::SkyLook { daylight, ..Default::default() };
        let m = StreetMirror::default();
        assert_eq!(now(&m, &look(1.0)).0.lamp, Vec4::ZERO);
        assert!(now(&m, &look(0.0)).0.lamp.w > 0.99);
    }
}
