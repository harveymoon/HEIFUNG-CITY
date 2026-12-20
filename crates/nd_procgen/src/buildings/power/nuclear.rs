//! A nuclear station: containments, turbine halls, cooling towers and a switchyard.

use super::*;
use crate::surface::Lod;

/// [plant-scale] A nuclear station's units in lot coordinates: one or two
/// reactors (a domed containment with its turbine and service hall), two to
/// four cooling towers, and a switchyard, laid out at their own sizes on
/// the lot rather than stretched across it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NuclearLayout {
    /// Containments: center, radius.
    pub reactors: Vec<(Vec2, f32)>,
    /// Service and turbine halls: center, half size, height.
    pub halls: Vec<(Vec2, Vec2, f32)>,
    /// Cooling towers: base, radius at the foot.
    pub towers: Vec<(Vec2, f32)>,
    pub switchyard: Option<Vec2>,
    pub gate: Option<Vec2>,
}

pub(crate) fn nuclear_layout(poly: &[Vec2], seed: u64, scale: f32) -> NuclearLayout {
    let mut rng = rng_for(seed, 0x0A70);
    let s = scale.clamp(0.3, 3.0);
    let (lo, hi) = bounds(poly);
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    let at = |fu: f32, fv: f32| Vec2::new(lo.x + fu * w, lo.y + fv * d);
    let reach = w.max(d);
    let mut pk = Packer::new(poly);
    let mut lay = NuclearLayout::default();
    let reactors = if s >= 1.6 { 2 } else { 1 };
    let r = (8.0 + 3.0 * s.min(1.6)).min(w.min(d) * 0.22).max(5.0);
    for k in 0..reactors {
        let want = at(0.3 + 0.32 * k as f32, 0.62);
        if let Some(p) = pk.place(want, Vec2::splat(r), 2.0, 2.0, reach * 0.5).or_else(|| pk.place(want, Vec2::splat(r * 0.7), 1.5, 1.5, reach * 0.5)) {
            let rr = pk.taken.last().map_or(r, |(a, b)| (b.x - a.x) * 0.5);
            lay.reactors.push((p, rr));
            let hh = Vec2::new(rng.random_range(6.0..8.0), rng.random_range(5.0..7.0));
            if let Some(q) = pk.place(p + Vec2::new(rr + hh.x + 3.0, 0.0), hh, 1.5, 1.5, reach * 0.4) {
                lay.halls.push((q, hh, rng.random_range(14.0..18.0)));
            }
        }
    }
    let towers = 2 + usize::from(s >= 1.2) + usize::from(s >= 1.9);
    let rb = (7.5 + 2.0 * s.min(1.5)).min(w.min(d) * 0.2).max(3.0);
    for k in 0..towers {
        let fu = (k as f32 + 0.5) / towers as f32;
        if let Some(q) = pk.place(at(fu, 0.2), Vec2::splat(rb), 1.5, 2.0, reach) {
            lay.towers.push((q, rb));
        }
    }
    lay.switchyard = pk.place(at(0.9, 0.9), Vec2::new(6.3, 5.3), 0.8, 1.0, reach * 0.5);
    lay.gate = pk.place(at(0.75, 0.05), Vec2::new(2.0, 1.6), 1.5, 0.5, reach * 0.3);
    lay
}

pub fn nuclear(g: &mut Geometry, c: &Ctx, rng: &mut impl Rng) {
    let f = &c.frame;
    let pal = c.palette;
    let yard = yard(g, c, 0.5, Asphalt, mul(pal.asphalt, 1.4));
    let (lo, hi) = bounds(&c.lot_poly);
    let concrete = mul(pal.concrete(0), 1.15);
    let lay = nuclear_layout(&c.lot_poly, c.seed, c.plant_scale);
    let panel = mul(pick(rng, &pal.panel), 0.95);
    // Containment: a cylinder with a dome.
    for &(cc, r) in &lay.reactors {
        let w = f.to_world(cc.x, cc.y);
        // The dome stands on the drum: the caps between them, and between
        // the dome's rings, are hidden and left out.
        g.part(Concrete).cylinder_capped(w, r, r, 0.0, r * 1.8, 20, true, false, rgba(concrete));
        let mut prev = MeshData::ngon(w, r, 20, 0.0, r * 1.8);
        for k in 1..=5 {
            let t = k as f32 / 5.0;
            let a = t * std::f32::consts::FRAC_PI_2;
            // The last ring keeps a small radius so no side quad collapses.
            let ring = MeshData::ngon(w, (r * a.cos()).max(r * 0.05), 20, 0.0, r * 1.8 + r * 0.9 * a.sin());
            g.part(Concrete).frustum_capped(&prev, &ring, false, k == 5, rgba(mul(concrete, 1.0 - 0.05 * k as f32)));
            prev = ring;
        }
        aviation_light(g, pal, Vec3::new(w.x, r * 2.75, w.y), 0.4);
        // [r41-industry] The drum's pour lifts and tendon buttresses, the
        // ring beam at the dome's spring, the equipment hatch's airlock
        // and a cable-tray bridge to the hall (Mid).
        g.lod(Lod::Mid, |g| {
            let lifts = ((r * 1.8 / 2.6) as i32).clamp(2, 12);
            for k in 1..lifts {
                let y = r * 1.8 * k as f32 / lifts as f32;
                g.part(Concrete).cylinder(w, r + 0.04, r + 0.04, y - 0.05, y + 0.05, 20, rgba(mul(concrete, 0.82)));
            }
            g.part(Concrete).cylinder(w, r + 0.35, r + 0.35, r * 1.8 - 0.6, r * 1.8, 20, rgba(mul(concrete, 0.92)));
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::TAU / 3.0 + 0.4;
                let q = cc + Vec2::new(a.cos(), a.sin()) * (r + 0.25);
                f.bx_yaw(g, Concrete, q.x, r * 0.9, q.y, Vec3::new(0.6, r * 1.8, 1.4), mul(concrete, 0.95), a);
            }
            let q = cc + Vec2::new(0.0, -(r + 1.6));
            if c.all_inside(&[q + Vec2::new(-2.0, -1.8), q + Vec2::new(2.0, -1.8)]) {
                f.bx(g, Concrete, q.x, 2.5, q.y, Vec3::new(4.0, 5.0, 3.4), mul(concrete, 0.9));
                f.bx(g, Metal, q.x, 2.0, q.y - 1.72, Vec3::new(2.6, 3.4, 0.05), mul(pal.metal_paint(1), 0.6));
            }
        });
    }
    // Turbine and reactor service halls.
    for &(p, h, hh) in &lay.halls {
        let hall = rect(p.x, p.y, h.x, h.y);
        extrude(g, f, Panel, &hall, 0.0, hh, panel);
        cornice(g, c, &hall, hh - 0.5, 1.0, 0.3, Panel, mul(panel, 0.8));
        for (i, face) in c.faces(&hall).iter().enumerate() {
            if face.len > 6.0 {
                band_windows(g, c, rng, face, hh * 0.62, 1, 4.0);
                band_frame(g, c, face, hh * 0.62, 1, 4.0, mul(panel, 0.8));
            }
            // [r41-industry] Cladding laps and replaced sheets, rain runs,
            // a big door on the long side, a crew door.
            cladding(g, c, face, 0.0, hh - 0.5, Panel, panel, 0x9C00 + i as u64);
            streaks(g, c, face, hh - 0.5, (face.len / 5.0) as i32 + 1, Panel, panel, false, 0x9C10 + i as u64);
            if face.len > 10.0 && i == 0 && c.reach_out(face) > 3.0 {
                dock_door(g, c, face, -face.len * 0.2, 6.0, 7.0, mul(pal.metal_paint(1), 0.7), Dock::PLAIN, 0x9C20);
                service_door(g, c, face, face.len * 0.25, mul(panel, 0.7), 0x9C21);
            }
        }
        flat_roof_kit(g, c, &hall, hh, 0x9C30);
    }
    // Cooling towers: hyperboloids from stacked frustums, with a steam plume.
    for &(p, rb) in &lay.towers {
        let w = f.to_world(p.x, p.y);
        // [r41-industry] The shell starts over the legs, at 6.5 % of the height.
        let profile = [(0.065f32, 0.97f32), (0.3, 0.78), (0.6, 0.62), (0.8, 0.6), (1.0, 0.68)];
        let th = rb * 3.6;
        let last = profile.len() - 2;
        for (k, seg) in profile.windows(2).enumerate() {
            let a = MeshData::ngon(w, rb * seg[0].1, 18, 0.0, th * seg[0].0);
            let b = MeshData::ngon(w, rb * seg[1].1, 18, 0.0, th * seg[1].0);
            // Darker up the shell: the plume's rain stains the top most.
            let stain = [0.95, 0.92, 0.84, 0.72][k.min(3)];
            g.part(Concrete).frustum_capped(&a, &b, k == 0, k == last, rgba(mul(concrete, stain)));
        }
        // [r41-industry] The tower stands on its ring of raking legs over
        // the dark air inlet (the inlet in the base mesh, so the shell
        // never floats; the legs in Mid); a ring beam around the lip;
        // weather bands down the shell (Mid).
        g.part(Matte).cylinder(w, rb * 0.95, rb * 0.95, 0.0, th * 0.065, 18, rgba([0.06, 0.06, 0.065]));
        g.lod(Lod::Mid, |g| {
            let n = 24;
            for k in 0..n {
                let a0 = k as f32 / n as f32 * std::f32::consts::TAU;
                let a1 = a0 + std::f32::consts::TAU / n as f32;
                let foot = w + Vec2::new(a0.cos(), a0.sin()) * (rb * 1.0 + 0.1);
                let head = w + Vec2::new(a1.cos(), a1.sin()) * (rb * 0.97);
                g.part(Concrete).beam(Vec3::new(foot.x, 0.0, foot.y), Vec3::new(head.x, th * 0.065, head.y), 0.35, rgba(mul(concrete, 0.9)));
            }
            g.part(Concrete).cylinder(w, rb * 0.69, rb * 0.69, th - 0.6, th, 18, rgba(mul(concrete, 0.85)));
            for (y, k) in [(0.35f32, 0.9f32), (0.55, 0.86), (0.75, 0.92)] {
                let rr = rb * (0.78 - (y - 0.3) * 0.53) + 0.03;
                g.part(Concrete).cylinder(w, rr, rr, th * y, th * y + 1.2, 18, rgba(mul(concrete, k)));
            }
        });
        for s in 0..4 {
            let y = th + 1.0 + s as f32 * 4.0;
            g.part(Matte).cylinder(w + Vec2::new(s as f32 * 0.5, 0.0), rb * 0.5 + s as f32 * 0.4, rb * 0.55 + s as f32 * 0.4, y, y + 3.5, 10, rgba([0.9, 0.9, 0.92]));
        }
    }
    // Switchyard, double fence, floodlights, gatehouse.
    if let Some(sy) = lay.switchyard {
        let pen = rect(sy.x, sy.y, 6.0, 5.0);
        ground(g, f, Dirt, &pen, 0.05, pal.gravel);
        fence_poly(g, c, &pen, 2.2, None, true);
        for k in 0..4u64 {
            let p = sy + Vec2::new((k as f32 - 1.5) * 3.0, 0.0);
            transformer(g, c, p, mul(pal.metal_paint(1), 0.9), 0x9C40 + k);
        }
        f.bx(g, Matte, sy.x, 5.3, sy.y, Vec3::new(11.0, 0.08, 0.08), [0.5, 0.5, 0.5]);
        f.bx(g, Matte, sy.x, 5.3, sy.y + 1.2, Vec3::new(11.0, 0.08, 0.08), [0.5, 0.5, 0.5]);
    }
    let front = c.front_face(&yard);
    fence_lot(g, c, &yard, 3.0, true);
    fence_lot(g, c, &offset_poly(&yard, 1.5), 2.4, true);
    for p in [front.at(-front.len * 0.42, -2.0), front.at(front.len * 0.42, -2.0), Vec2::new(lo.x + 3.0, hi.y - 3.0), Vec2::new(hi.x - 3.0, lo.y + 3.0)] {
        if c.inside_local(p) {
            floodlight(g, c, p, 12.0);
        }
    }
    if let Some(gate) = lay.gate {
        // [r41-industry] The kit's gatehouse and barrier (was a lit box).
        gatehouse(g, c, gate, 3.5, mul(panel, 0.9));
    }
    bollards(g, c, &front, 6, -1.4);
    sign_board(g, c, rng, &front, 0.0, 3.2, (front.len * 0.4).min(10.0), 1.0);
}
