//! The freighter: its hull with the bridge and the through-cargo aft, what it
//! shows close up, and the deck places of the real boxes it brings and takes.
//! And the coaster that serves a cargo quay.

use crate::buildings::rail::freighter_cargo;
use crate::color::{mul, rgba};
use crate::mesh::MeshData;
use crate::palette::Palette;
use glam::Vec3;
use nd_sim::ShipKind;

/// [sc-cross] How far its keel is under the waterline (m). A 1500 dwt, 76 m
/// coaster draws 3.9 m (Namikata 1500 dwt general cargo ship), the CC1700
/// river-sea design 3.4 m, bigger coasters about 5 m. The drawn river bed is
/// at most 4.7 m deep (`landscape::raster`), so the hull stays above it.
const DRAFT: f32 = 4.0;
/// Its deck over the water, and the top of the plating laid on it (the
/// boxes stand on this).
const DECK: f32 = 2.5;
const PLATE: f32 = DECK + 0.06;
const HULL: [f32; 3] = [0.18, 0.2, 0.24];
/// Length of the box bays aft of the real boxes', from the stern.
const THROUGH: f32 = 16.0 + crate::CONTAINER_40 + 10.5;

fn hull(m: &mut MeshData) {
    let (len, beam) = super::boat_size(ShipKind::Freighter);
    let (half, b) = (len * 0.5, beam * 0.5);
    let ring = |y: f32| [Vec3::new(-half, y, -b), Vec3::new(half - beam, y, -b), Vec3::new(half, y, 0.0), Vec3::new(half - beam, y, b), Vec3::new(-half, y, b)];
    m.frustum(&ring(-DRAFT), &ring(DECK), rgba(HULL));
    // The deck, paler than the hull, a few centimeters proud of its cap.
    m.cap(&ring(PLATE), Vec3::Y, rgba(mul(HULL, 1.3)));
    m.boxed(Vec3::new(-half + 6.0, 6.5, 0.0), Vec3::new(7.0, 7.0, beam * 0.8), 0.0, rgba([0.9, 0.9, 0.88]));
}

/// A coaster at a cargo quay: the same hull with boxes all along its deck,
/// each in its line's colors.
pub fn coaster(palette: &Palette) -> MeshData {
    let mut m = MeshData::default();
    let (len, beam) = super::boat_size(ShipKind::Freighter);
    hull(&mut m);
    for (_, part) in freighter_cargo(0x5A11, len, beam, PLATE, palette).iter() {
        m.append_transformed(part, Vec3::ZERO, 0.0);
    }
    m
}

/// [r8] The freighter as the game draws it at sea and alongside: through-cargo
/// for other ports in its aft bay only; the forward bays carry the real boxes
/// it brings and takes, drawn on it from their records ([`deck_slots`]).
pub fn freighter_hull(palette: &Palette) -> MeshData {
    let mut m = MeshData::default();
    let (len, beam) = super::boat_size(ShipKind::Freighter);
    let half = len * 0.5;
    hull(&mut m);
    // Hatch coamings and lashing bridges between the bays.
    for k in 0..4 {
        let x = -half + 16.0 + k as f32 * (crate::CONTAINER_40 + 0.5);
        m.boxed(Vec3::new(x, 2.9, 0.0), Vec3::new(0.4, 0.7, beam * 0.9), 0.0, rgba(mul(HULL, 0.8)));
    }
    for (_, part) in freighter_cargo(0x5A11, THROUGH, beam, PLATE, palette).iter() {
        // The through-cargo bay sits just forward of the bridge.
        m.append_transformed(part, Vec3::new(-half + THROUGH * 0.5, 0.0, 0.0), 0.0);
    }
    m
}

/// [r19-port2] (Harvey F12: "nicer freighter hulls") What a freighter shows
/// close up, on top of [`freighter_hull`] (same frame: bow along +x,
/// waterline at 0), drawn only within the near band: the red antifouling
/// at the waterline and a white sheer line, a raised forecastle with its
/// bulwark, the bridge's window band and wings, a funnel in the line's
/// color band, a mast with a radar, lifeboats either side, and deck rails.
pub fn freighter_detail(palette: &Palette) -> MeshData {
    let mut m = MeshData::default();
    let (len, beam) = super::boat_size(ShipKind::Freighter);
    let half = len * 0.5;
    let ring = |y: f32, grow: f32| {
        let b = beam * 0.5 + grow;
        vec![Vec3::new(-half - grow, y, -b), Vec3::new(half - beam, y, -b), Vec3::new(half + grow, y, 0.0), Vec3::new(half - beam, y, b), Vec3::new(-half - grow, y, b)]
    };
    // Antifouling red from just under the water to a little above it, and
    // a white line along the top of the hull.
    m.frustum_capped(&ring(-0.3, 0.04), &ring(0.7, 0.04), false, false, rgba([0.5, 0.1, 0.08]));
    m.frustum_capped(&ring(2.05, 0.04), &ring(2.35, 0.04), false, false, rgba([0.85, 0.85, 0.82]));
    // Forecastle: a raised deck over the bow and a bulwark around it.
    let fo = half - beam - 4.0;
    m.boxed(Vec3::new(fo + 2.0, 3.0, 0.0), Vec3::new(4.0, 1.0, beam * 0.98), 0.0, rgba(mul(HULL, 1.1)));
    for s in [-1.0f32, 1.0] {
        m.beam(Vec3::new(fo, 3.6, s * beam * 0.49), Vec3::new(half - 0.3, 3.6, s * 0.4), 0.35, rgba(mul(HULL, 1.15)));
    }
    // The bridge (the white house of [`freighter_hull`], 7 x 7 at
    // -half + 6): a band of windows near the top, wings out to the ship's
    // sides, a funnel aft with a colored band, a mast with a radar.
    let bx = -half + 6.0;
    m.boxed(Vec3::new(bx + 0.02, 8.9, 0.0), Vec3::new(7.08, 0.9, beam * 0.8 + 0.08), 0.0, rgba(palette.glass_dark));
    m.boxed(Vec3::new(bx + 2.5, 9.6, 0.0), Vec3::new(2.2, 0.25, beam * 1.04), 0.0, rgba([0.9, 0.9, 0.88]));
    m.boxed(Vec3::new(bx, 10.12, 0.0), Vec3::new(7.4, 0.25, beam * 0.84), 0.0, rgba([0.8, 0.8, 0.78]));
    m.boxed(Vec3::new(bx - 2.2, 11.6, 0.0), Vec3::new(2.4, 3.0, 2.6), 0.0, rgba([0.2, 0.2, 0.22]));
    m.boxed(Vec3::new(bx - 2.2, 12.2, 0.0), Vec3::new(2.45, 0.8, 2.65), 0.0, rgba([0.75, 0.18, 0.12]));
    m.boxed(Vec3::new(bx + 1.5, 12.0, 0.0), Vec3::new(0.25, 3.6, 0.25), 0.0, rgba([0.85, 0.85, 0.82]));
    m.boxed(Vec3::new(bx + 1.5, 13.3, 0.0), Vec3::new(0.3, 0.2, 2.6), 0.0, rgba([0.85, 0.85, 0.82]));
    m.boxed(Vec3::new(bx + 1.5, 12.6, 0.0), Vec3::new(0.8, 0.25, 0.4), 0.0, rgba([0.2, 0.2, 0.22]));
    // Lifeboats either side of the house, in their orange.
    for s in [-1.0f32, 1.0] {
        m.boxed(Vec3::new(bx - 1.0, 5.4, s * (beam * 0.4 + 0.9)), Vec3::new(4.2, 1.3, 1.5), 0.0, rgba([0.95, 0.45, 0.08]));
        m.boxed(Vec3::new(bx - 1.0, 6.2, s * (beam * 0.4 + 0.9)), Vec3::new(4.4, 0.15, 1.6), 0.0, rgba([0.85, 0.85, 0.82]));
    }
    // Rails along the deck edges between the house and the forecastle.
    for s in [-1.0f32, 1.0] {
        let z = s * (beam * 0.5 - 0.1);
        m.boxed(Vec3::new((bx + 3.5 + fo) * 0.5, 3.6, z), Vec3::new(fo - bx - 3.5, 0.06, 0.06), 0.0, rgba([0.75, 0.75, 0.72]));
    }
    // A white name board on the stern.
    m.boxed(Vec3::new(-half - 0.06, 1.5, 0.0), Vec3::new(0.1, 0.7, beam * 0.45), 0.0, rgba([0.85, 0.85, 0.82]));
    m
}

/// [r8] The deck places for real boxes on a freighter (ship frame: bow
/// along +x, deck at 2.56 m): the two forward bays, four rows across,
/// three high, forty-foot slots.
pub fn deck_slots() -> Vec<crate::BoxSlot> {
    let (len, beam) = super::boat_size(ShipKind::Freighter);
    let half = len * 0.5;
    let pitch = crate::CONTAINER_40 + 0.5;
    let rows = ((beam * 0.86) / (crate::CONTAINER_W + 0.06)).floor() as i32;
    let mut out = Vec::new();
    for t in 0..3u8 {
        for k in 1..3 {
            let x = -half + 16.0 + pitch * 0.5 + k as f32 * pitch;
            for r in 0..rows {
                let z = (r as f32 - (rows - 1) as f32 * 0.5) * (crate::CONTAINER_W + 0.06);
                out.push(crate::BoxSlot { at: Vec3::new(x, PLATE + t as f32 * crate::CONTAINER_H, z), yaw: 0.0, tier: t, forty: true });
            }
        }
    }
    out
}
