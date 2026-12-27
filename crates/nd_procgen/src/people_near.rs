//! [r17-people] The near figure's key: on top of the far figure's
//! [`PersonKey`] (skin, hair, build, outfit, riding, sitting) a few
//! [`NearExtras`] (what the person carries, an umbrella or the hood up in
//! the rain, an older person's stoop) and the seed of their own face.
//!
//! [r45-people] The figure itself, at both its near levels, is
//! [`crate::person`]'s ([`crate::person::mesh`]).

use crate::people::{Duty, PersonKey, Stance};
use nd_sim::looks::Outfit;

/// What a near figure carries in their hand or on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Carry {
    None,
    /// A bag on a strap across the chest, at the hip.
    ShoulderBag,
    /// A backpack (a child's school bag).
    Backpack,
    /// A tote or shopping bag in the left hand.
    Tote,
    /// A briefcase in the left hand (suits).
    Briefcase,
    /// A phone held up in the left hand, its screen lit.
    Phone,
}

/// The near figure's own extras, on top of the [`PersonKey`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NearExtras {
    pub carry: Carry,
    /// An umbrella up in the right hand (heavy rain or snow).
    pub umbrella: bool,
    /// A hoodie's hood up (heavy rain or snow, no umbrella).
    pub hood_up: bool,
    /// [r45-polish] On foot in it with neither.
    pub wet: bool,
    /// Older: a stoop and a shorter stride.
    pub old: bool,
}

impl NearExtras {
    /// Nothing with them, and it is dry.
    pub const NONE: NearExtras = NearExtras { carry: Carry::None, umbrella: false, hood_up: false, wet: false, old: false };
}

/// A near figure's whole look.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NearKey {
    pub base: PersonKey,
    pub extras: NearExtras,
    /// [r45-people] Their own face ([`face_of`]).
    pub face: u32,
}

/// [r45-people] The face of someone with this seed: which way each of its
/// sliders goes ([`crate::person::look`]).
pub fn face_of(seed: u64) -> u32 {
    crate::hash::hash2(seed, 0x6F77_6E66_6163_65) as u32
}

/// Age from which a figure stoops a little.
pub const OLD_AGE: u8 = 72;

/// The extras of a citizen with `seed`, age and the base key, in rain or
/// not. Only hashes of the seed: no draw from any generator.
pub fn near_extras(k: &PersonKey, seed: u64, age: u8, rain: bool) -> NearExtras {
    let old = age >= OLD_AGE && !k.child;
    // At work, at play or in the water nobody has a bag or an umbrella along.
    if !matches!(k.duty, Duty::Own | Duty::Hooded | Duty::Swim) || !matches!(k.stance, Stance::Up | Stance::Bench | Stance::Ground) {
        return NearExtras { old, ..NearExtras::NONE };
    }
    let up = k.stance == Stance::Up;
    let h = crate::hash::hash2(seed, 0x6E65_6172_5F66_6967);
    let roll = (h % 100) as u8;
    let outfit = Outfit::ALL[(k.outfit as usize).min(Outfit::ALL.len() - 1)];
    let carry = if k.ride || !up && k.child {
        if k.ride && roll < 25 { Carry::Backpack } else { Carry::None }
    } else if k.tourist {
        if roll < 30 { Carry::Phone } else { Carry::None }
    } else if k.child {
        if roll < 45 { Carry::Backpack } else { Carry::None }
    } else {
        match roll {
            0..=14 => Carry::ShoulderBag,
            15..=26 => Carry::Backpack,
            27..=36 => {
                if outfit == Outfit::Suit {
                    Carry::Briefcase
                } else {
                    Carry::Tote
                }
            }
            37..=49 if up => Carry::Phone,
            37..=49 => Carry::None,
            _ if outfit == Outfit::Suit && roll < 70 => Carry::Briefcase,
            _ => Carry::None,
        }
    };
    let hood = outfit == Outfit::Hoodie;
    // Most put an umbrella up; a hoodie's hood does instead for most, on a
    // bike too. Whoever has neither hurries, and nobody stands reading.
    let t = (h >> 8) % 100;
    let umbrella = rain && up && !k.ride && k.duty != Duty::Hooded && if hood { t < 30 } else { t < 76 };
    let hood_up = rain && up && hood && !umbrella;
    let wet = rain && up && !k.ride && !umbrella && !hood_up;
    let carry = if (umbrella || wet) && carry == Carry::Phone { Carry::None } else { carry };
    NearExtras { carry, umbrella, hood_up, wet, old }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extras_come_from_the_seed_alone() {
        let k = PersonKey { outfit: 1, build: 1, skin: 3, fav: [0, 9], wear: 1, ..PersonKey::default() };
        let mut umbrellas = 0;
        let mut carried = 0;
        for seed in 0..1000u64 {
            let a = near_extras(&k, seed, 30, true);
            assert_eq!(a, near_extras(&k, seed, 30, true));
            assert!(!(a.umbrella && a.hood_up));
            umbrellas += a.umbrella as u32;
            carried += (a.carry != Carry::None) as u32;
            let dry = near_extras(&k, seed, 30, false);
            assert!(!dry.umbrella && !dry.hood_up);
        }
        assert!(umbrellas > 100 && carried > 200, "{umbrellas} umbrellas, {carried} carrying");
    }

    /// [r45-people] Nobody fights a fire with a handbag, or holds an umbrella
    /// up in a crane.
    #[test]
    fn hands_at_work_are_free() {
        let k = PersonKey { outfit: 1, ..PersonKey::default() };
        let free = |k: PersonKey| (0..400).all(|seed| near_extras(&k, seed, 30, true) == NearExtras::NONE);
        for duty in [Duty::Site, Duty::Fire, Duty::Police, Duty::Medic, Duty::Cook, Duty::Guard, Duty::Home, Duty::Away] {
            assert!(free(PersonKey { duty, ..k }), "{duty:?}");
        }
        for stance in [Stance::Hose(crate::people::Tilt::LEVEL), Stance::Haul, Stance::Panel, Stance::Levers, Stance::Swim, Stance::Cheer, Stance::Lie] {
            assert!(free(PersonKey { stance, ..k }), "{stance:?}");
        }
    }
}
