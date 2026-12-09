//! [r34-offroad] A gravel road or dirt track (`nd_sim::roads::WaySurface`):
//! no kerbs, no pavements, no paint, no lamps. Loose stone or bare earth
//! the width of its lanes, two worn wheel ruts each way, a grass crown down
//! the middle of a dirt track, a ragged verge where the stone thins into the
//! ground, potholes and puddles, a scatter of stones at the edges and a
//! timber marker post now and then. The dust behind the vehicles and their
//! bobbing are drawn with the vehicles (`nd_app` `render::vehicles`).

use super::*;
use crate::color::{mix, mul};
use nd_sim::roads::WaySurface;

/// The track's colours: the running surface, the ruts, the verge.
pub fn track_colours(pal: &Palette, surface: WaySurface) -> ([f32; 3], [f32; 3], [f32; 3]) {
    match surface {
        WaySurface::Dirt => (pal.dirt, mul(pal.dirt, 0.68), mix(pal.dirt, pal.foliage_dry, 0.45)),
        _ => (pal.gravel, mix(pal.gravel, pal.dirt, 0.55), mix(pal.gravel, pal.foliage_dry, 0.4)),
    }
}

/// Draw run `run` (points `pts`, carriageway half width `hw`) as a track.
pub(super) fn track_run(g: &mut Geometry, pal: &Palette, pts: &[Vec2], hw: f32, lanes: u8, surface: WaySurface, rng: &mut impl Rng) {
    let len = path_length(pts);
    if len < 0.5 {
        return;
    }
    let (base, rut, verge) = track_colours(pal, surface);
    let dirt = surface == WaySurface::Dirt;
    // The verge first, a little lower and wider: stone thinning into earth.
    g.part(Dirt).path_strip(pts, 0.0, hw * 2.0 + if dirt { 1.4 } else { 1.8 }, ASPHALT_Y - 0.015, rgba(verge));
    // The running surface.
    g.part(Dirt).path_strip(pts, 0.0, hw * 2.0, ASPHALT_Y, rgba(base));
    // Wheel ruts: each lane's two wheel paths, worn darker (deeper on dirt).
    let lane_w = nd_sim::roads::LANE_WIDTH;
    let n = lanes.max(1) as f32;
    let rut_w = if dirt { 0.55 } else { 0.45 };
    for k in 0..lanes.max(1) {
        let centre = -n * 0.5 * lane_w + (k as f32 + 0.5) * lane_w;
        for side in [-0.82f32, 0.82] {
            g.part(Dirt).path_strip(pts, centre + side, rut_w, ASPHALT_Y + 0.004, rgba(rut));
        }
    }
    // A dirt track's grass crown between the ruts of a lane, and the
    // middle where the two lanes' inner wheels never run.
    if dirt {
        let crown = mix(pal.foliage_dry, pal.dirt, 0.35);
        g.part(Dirt).path_strip(pts, 0.0, 0.7, ASPHALT_Y + 0.006, rgba(crown));
    }
    let line = Polyline::new(pts);
    let at = |s: f32, off: f32| {
        let (p, d) = line.at(s);
        let right = Vec2::new(-d.y, d.x);
        (p + right * off, d)
    };
    // Potholes and (on dirt) puddles, a few per hundred metres.
    let mut s = 6.0 + rng.random_range(0.0..14.0);
    let hole = mul(rut, 0.6);
    let puddle = [0.10, 0.11, 0.12];
    while s < len - 4.0 {
        let off = rng.random_range(-hw * 0.8..hw * 0.8);
        let (p, d) = at(s, off);
        let right = Vec2::new(-d.y, d.x);
        let (a, b) = (rng.random_range(0.5..1.3), rng.random_range(0.4..0.9));
        let poly: Vec<Vec2> = (0..7).map(|i| {
            let t = i as f32 / 7.0 * std::f32::consts::TAU;
            let r = 1.0 + 0.18 * ((i * 5 + 3) % 4) as f32 / 3.0;
            p + d * (t.cos() * a * r) + right * (t.sin() * b * r)
        }).collect();
        let c = if dirt && rng.random_bool(0.4) { puddle } else { hole };
        g.part(Dirt).ground_polygon(&poly, ASPHALT_Y + 0.008, rgba(c));
        s += rng.random_range(18.0..42.0);
    }
    // Loose stones at the edges, a handful every few metres.
    let stone = mix(pal.gravel, pal.concrete(0), 0.3);
    let mut s = 1.0;
    while s < len - 1.0 {
        let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let (p, d) = at(s, side * (hw + rng.random_range(0.1..0.8)));
        let sz = rng.random_range(0.12..0.32);
        g.part(Stone).boxed(Vec3::new(p.x, ASPHALT_Y + sz * 0.3, p.y), Vec3::new(sz, sz * 0.6, sz * 0.8), d.y.atan2(d.x) + rng.random_range(0.0..1.5), rgba(mul(stone, rng.random_range(0.75..1.1))));
        s += rng.random_range(1.5..4.0);
    }
    // Timber marker posts with a reflector on the outside of bends and
    // every 60 m or so on the straight.
    let post = mul(pal.wood, 0.8);
    let mut s = 10.0 + rng.random_range(0.0..20.0);
    let mut side = 1.0;
    while s < len - 6.0 {
        let (p, d) = at(s, side * (hw + 1.1));
        g.part(Wood).boxed(Vec3::new(p.x, 0.55, p.y), Vec3::new(0.12, 1.1, 0.12), d.y.atan2(d.x), rgba(post));
        g.part(Glow).boxed(Vec3::new(p.x, 0.95, p.y), Vec3::new(0.13, 0.12, 0.13), d.y.atan2(d.x), rgba([1.4, 0.7, 0.1]));
        s += rng.random_range(45.0..75.0);
        side = -side;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_has_ruts_a_verge_and_no_kerb() {
        let pal = Palette::default();
        let mut g = Geometry::default();
        let mut rng = nd_sim::rng_for(7, 3);
        let pts = vec![Vec2::new(0.0, 0.0), Vec2::new(120.0, 0.0)];
        track_run(&mut g, &pal, &pts, 4.0, 2, WaySurface::Dirt, &mut rng);
        assert!(g.get(Dirt).positions.len() > 40, "surface, verge, ruts, crown and holes");
        assert!(g.get(Concrete).positions.is_empty(), "no kerb");
        assert!(g.get(Paint).positions.is_empty(), "no paint");
        assert!(!g.get(Wood).positions.is_empty(), "marker posts");
    }
}
