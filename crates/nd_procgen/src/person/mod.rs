//! [r45-people] People, from one body: everyone drawn, near or far, walking
//! or at a steering wheel, is a mix of `nd_people`'s corner bodies in clothes
//! cut to fit it.
//!
//! - [`body`]: the mix, its joints, and a part put into a mesh.
//! - [`look`]: who a [`crate::people::PersonKey`] is: body, face, skin, hair.
//! - [`wardrobe`]: who wears what; [`cloth`]: what it is made of.
//! - [`pose`]: how they hold themselves and move, bone by bone.
//! - [`gait`]: the poses those far off share.
//! - [`props`]: what they carry, and a rider's bike.
//! - [`aboard`]: in the seats of a car, a truck or a bus, or astride a bike.
//!
//! A look's mesh stands as the parts were drawn, each vertex with its bones
//! in the second UV set ([`body::rig_aux`]). Close by, the renderer works
//! out every figure's bones each frame and the vertex shader poses the shared
//! mesh; for good, [`pose::bake`] does it here ([`posed`]).

pub mod aboard;
pub mod body;
pub mod cloth;
pub mod gait;
pub mod look;
pub mod pose;
pub mod props;
pub mod wardrobe;

pub use aboard::{astride, seated};
pub use body::{Rig, Stuff};
pub use look::Look;
pub use nd_people::Level;
pub use pose::{Act, Bones, CarSeat, Doing, Saddle, Wheel, SLOTS};

use crate::people::{PersonKey, Stance};
use crate::people_near::NearKey;
use crate::MeshData;

/// A near figure's mesh at a level, to be posed by its bones.
pub fn mesh(key: &NearKey, level: Level) -> MeshData {
    dressed(key, level).0
}

fn dressed(key: &NearKey, level: Level) -> (MeshData, Look) {
    let look = Look::near(key);
    let mut m = look.mesh(level);
    props::add(&mut m, key, &look, level);
    (m, look)
}

/// A figure posed for good: no bones to work out later, its rig channel
/// dropped. For someone who holds still far off; [`Doing::Astride`] with its
/// own [`Saddle`] for a jet ski's rider, the hips at the origin. (Behind a
/// car's glass: [`seated`]; on a motorcycle or a scooter: [`astride`].)
pub fn posed(key: &NearKey, level: Level, act: &Act) -> MeshData {
    let (mut m, look) = dressed(key, level);
    pose::bake(&mut m, &pose::bones(&look.rig, act));
    m
}

/// How a key says someone holds themselves.
pub fn held(k: &PersonKey) -> Doing {
    match k.stance {
        _ if k.ride => Doing::Ride,
        Stance::Up => Doing::Up,
        Stance::Bench => Doing::Bench,
        Stance::Ground => Doing::Ground,
        Stance::Lie => Doing::Lie,
        Stance::Hose(tilt) => Doing::Hose(tilt),
        Stance::Panel => Doing::Panel,
        Stance::Levers => Doing::Levers,
        Stance::Swim => Doing::Swim,
        Stance::Cheer => Doing::Cheer,
        Stance::Kneel => Doing::Kneel,
        Stance::Astride => Doing::Astride(Saddle::default()),
        Stance::Haul => Doing::Haul,
    }
}

/// What someone with this key does when nothing else is known of them.
pub fn doing(key: &NearKey) -> Doing {
    match held(&key.base) {
        Doing::Up if key.extras.carry == crate::people_near::Carry::Phone => Doing::Phone,
        d => d,
    }
}

/// The still parts of a figure's [`Act`]; the renderer adds phase, pace and
/// time.
pub fn act_of(key: &NearKey, seed: u32) -> Act {
    use crate::people_near::Carry;
    Act {
        doing: doing(key),
        seed,
        umbrella: key.extras.umbrella,
        wet: key.extras.wet,
        bag: matches!(key.extras.carry, Carry::Tote | Carry::Briefcase),
        old: key.extras.old,
        bike: crate::people::bike_scale(&key.base),
        ..Act::default()
    }
}

#[cfg(test)]
mod tests;
