//! [r46-boats] The boats: ferries, car ferries and fishing boats in the look
//! of the district their port stands in (`nd_sim::livery`), one file a kind.
//!
//! All are put together alike: a lofted hull (`hull`), decks and houses over
//! it (`decks`), and what they are fitted out with (`kit`), of smooth sheets
//! (`sheet`). What comes out is a [`BoatModel`]: the boat in its own
//! coordinates (the bow along +x, the waterline at y 0) in the detail layers
//! all meshes share, and the places aboard for people, cars and lamps. A look
//! changes the shape and the colors, never the ship kind's size.

mod car_ferry;
mod decks;
mod empire;
mod fishing;
mod freighter;
mod glass;
mod harbor;
mod hull;
mod kit;
mod kowloon;
mod light;
mod model;
mod neon;
mod patchwork;
mod plain;
mod private;
pub(crate) mod sheet;
mod solar;
mod steam;
#[cfg(test)]
mod tests;

pub use fishing::{fishing_boat, fishing_build, landed_boxes, sampan, Build, FISHING_PAINTS};
pub(super) use kit::bollard;
pub use freighter::{coaster, deck_slots as freighter_deck_slots, freighter_detail, freighter_hull};
pub use model::*;
pub use private::{boat_look_mesh, private_boat_mesh, private_boat_places, private_boat_variants, BoatLook, SUPERYACHT, WORKS_BARGE_DECK_Y};

use crate::surface::Surface;
use nd_sim::livery::Livery;
use nd_sim::ShipKind;

/// Length and beam of a boat of each kind (m): every look keeps within them.
pub fn boat_size(kind: ShipKind) -> (f32, f32) {
    match kind {
        ShipKind::Freighter => (70.0, 12.0),
        ShipKind::Ferry => (28.0, 8.0),
        ShipKind::CarFerry => (54.0, 14.0),
        ShipKind::FishingBoat => (16.0, 5.0),
        ShipKind::Yacht => (22.0, 6.0),
        ShipKind::Sailboat => (9.0, 3.0),
    }
}

/// The pier's deck over the water (`nd_sim::ports::Port::deck_height`), and
/// how far off the middle of a ferry that lies there its edge is
/// (`Port::ferry_quay`), for the 28 m and the 54 m one.
pub(super) const PIER: f32 = nd_sim::landscape::BANK_HEIGHT + nd_sim::ports::PIER_DECK;
pub(super) const QUAY: f32 = 28.0 * 0.14 + 2.5;
pub(super) const CAR_QUAY: f32 = 54.0 * 0.14 + 2.5;

/// What a look's steel is like: well kept, or worked for years.
fn plating(l: Livery) -> Surface {
    match l {
        Livery::Harbor | Livery::Glass | Livery::Solar => Surface::Matte,
        _ => Surface::Rust,
    }
}

/// Where a passenger ferry has its gates, however it is built: meters from
/// its middle toward the bow, the same to either side.
pub(super) fn gates(l: Livery) -> &'static [f32] {
    match l {
        Livery::Plain => &[-10.4],
        Livery::Kowloon => &[-6.2, 6.2],
        Livery::Harbor => &[-7.0],
        Livery::Steam => &[-8.6],
        Livery::Empire => &[-2.94, 2.94],
        Livery::Glass => &[-8.75],
        Livery::Solar => &[-7.4],
        Livery::Neon => &[-10.6],
        Livery::Patchwork => &[-5.2],
    }
}

/// The car ferry's for those on foot, by the shore: its pier ends short of
/// the other one.
pub(super) const CAR_GATE: f32 = -10.9;

/// Half a gangway's width.
pub(super) const GANGWAY: f32 = 0.56;

/// The passenger ferry.
pub fn ferry(l: Livery) -> BoatModel {
    let p = &l.paint();
    light::shine(match l {
        Livery::Kowloon => kowloon::ferry(p),
        Livery::Harbor => harbor::ferry(p),
        Livery::Steam => steam::ferry(p),
        Livery::Empire => empire::ferry(p),
        Livery::Glass => glass::ferry(p),
        Livery::Solar => solar::ferry(p),
        Livery::Neon => neon::ferry(p),
        Livery::Patchwork => patchwork::ferry(p),
        Livery::Plain => plain::ferry(p),
    })
}

/// The car ferry.
pub fn car_ferry(l: Livery) -> BoatModel {
    light::shine(car_ferry::car_ferry(l, &l.paint()))
}
