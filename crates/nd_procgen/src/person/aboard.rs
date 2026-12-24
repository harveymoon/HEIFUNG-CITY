//! [r45-people] [r45-cars] People in the seats of a vehicle, seen through its
//! glass up close (`nd_app` `render/close_cars.rs`).
//!
//! They hold still, so everyone is posed for good; but each vertex keeps what
//! it is made of, so they are drawn as everybody else near the camera is
//! (`render/people_rig.rs`: bones that do nothing), faces, cloth and all.

use super::pose::{self, Act, CarSeat, Doing, Wheel};
use super::{dressed, Level};
use crate::people::{PersonKey, Stance};
use crate::people_near::{Carry, NearExtras, NearKey};
use crate::vehicles::Seat;
use crate::MeshData;
use glam::Vec3;

/// `key`'s figure in `seat`, `stature` as tall as an average adult, in the
/// vehicle's own frame: a driver's hands on the wheel, anyone else's in their
/// lap, the heels on the floor as far as the legs reach. Someone too tall for
/// the cabin's roof is drawn as much smaller as it takes (a few parts in a
/// hundred: they slouch).
pub fn seated(key: &NearKey, stature: f32, seat: &Seat) -> MeshData {
    let base = PersonKey { ride: false, bike: 0, stance: Stance::Up, ..key.base };
    let extras = NearExtras { carry: Carry::None, umbrella: false, hood_up: false, ..key.extras };
    let (drawn, look) = dressed(&NearKey { base, extras, ..*key }, Level::Near);
    let mut size = stature;
    loop {
        // In the figure's own space, which is `size` times smaller.
        let own = |slid: f32, bent: f32| CarSeat { feet: ((seat.feet - 0.10 - slid) / size, (seat.floor - seat.hip.y) / size), recline: seat.recline - bent };
        let at = |slid: f32, bent: f32| match &seat.wheel {
            Some(w) => Doing::Drive(Wheel { center: (w.center - seat.hip - Vec3::X * slid) / size, radius: w.radius / size, tilt: w.tilt, turn: 0.0, seat: own(slid, bent) }),
            None => Doing::RideAlong(own(slid, bent)),
        };
        let act = |slid: f32, bent: f32| Act { doing: at(slid, bent), old: extras.old, seed: key.face, ..Act::default() };
        // Short arms: further forward on the seat, as it would be set, then bent
        // toward the wheel (a bus's or a truck's is a long way off).
        let short = |slid: f32, bent: f32| match at(slid, bent) {
            Doing::Drive(w) => pose::short_of(&look.rig, &act(slid, bent), &w) * size,
            _ => 0.0,
        };
        let slid = short(0.0, 0.0).min(0.14);
        let bent = (0..=9).map(|k| k as f32 * 0.05).find(|&b| short(slid, b) < 0.01).unwrap_or(0.45);
        let mut m = drawn.clone();
        pose::settle(&mut m, &pose::bones(&look.rig, &act(slid, bent)));
        let hip = seat.hip + Vec3::X * slid;
        let mut top = f32::MIN;
        for p in &mut m.positions {
            *p = (hip + Vec3::from(*p) * size).to_array();
            top = top.max(p[1]);
        }
        if top <= seat.ceiling || size < stature * 0.6 {
            return m;
        }
        size *= ((seat.ceiling - seat.hip.y) / (top - seat.hip.y)).min(0.995);
    }
}
