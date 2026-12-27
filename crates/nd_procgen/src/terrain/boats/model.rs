//! What a boat is to the renderer: its meshes, and what is aboard that is not
//! mesh (places for people and cars, lamps, cleats).

use crate::mesh::MeshData;
use crate::surface::Geometry;
use glam::Vec3;

/// What someone at a place does there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Post {
    /// Sits on a seat [`crate::people::BENCH_SEAT`] up.
    Seat,
    /// Stands at the rail and looks out.
    Rail,
    /// At the wheel.
    Helm,
    /// The deckhand's, by the gangway on one side.
    Gangway(Side),
    /// Hauls the nets, or works the catch.
    Haul,
    /// Sits and mends them.
    Mend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Port,
    Starboard,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Port, Side::Starboard];

    /// Its way across the boat (+z is starboard).
    pub fn sign(self) -> f32 {
        if self == Side::Starboard { 1.0 } else { -1.0 }
    }

    pub fn of(z: f32) -> Side {
        if z >= 0.0 { Side::Starboard } else { Side::Port }
    }
}

/// When something on a boat is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum When {
    /// The canvas let down over the open sides.
    Rain,
    /// The gangway out to a pier on that side.
    Alongside(Side),
    /// Not so: that side's gate closed.
    Closed(Side),
    /// A fishing boat's nets aboard, and over the side.
    NetsIn,
    NetsOut,
    /// Under way (sails set), and not (furled).
    UnderWay,
    AtRest,
    /// At least so many quarters of a day's catch in boxes.
    Laden(u8),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The deck under them.
    pub at: Vec3,
    /// The way they face: radians from the bow (+x) toward starboard (+z).
    pub yaw: f32,
    pub post: Post,
}

/// A lamp that lights the deck under it after dark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckLamp {
    pub at: Vec3,
    pub rgb: [f32; 3],
    /// Its light against a street lamp's.
    pub k: f32,
    /// Not a lantern but the light of those about it, to be a real light
    /// (on the people, the pier, the water) while there are some to spare:
    /// two or four of them a boat.
    pub real: bool,
}

/// One boat in its own coordinates: the bow along +x, starboard +z, the
/// waterline at y 0.
#[derive(Clone, Debug, Default)]
pub struct BoatModel {
    /// Hull, decks and houses, and their detail layers. Its glow is lamps
    /// and signs ([`crate::NIGHT_MARK`] after dark only).
    pub geo: Geometry,
    /// Clear panes, for within [`crate::DetailBand::Close`].
    pub glass: MeshData,
    /// What closes the windows farther off: dark panes, lit after dark.
    pub afar: Geometry,
    /// The lamps' light on the decks and ceilings, to be added to them after
    /// dark: how a covered deck reads from across the water.
    pub lit: MeshData,
    /// The floors and ceilings it is for, until it is laid (`light::shine`).
    pub(super) rooms: Vec<super::light::Room>,
    /// What is there only at times.
    pub at_times: Vec<(When, Geometry)>,
    pub places: Vec<Place>,
    pub lamps: Vec<DeckLamp>,
    /// The lanes of a car deck, each from its foremost end to its last: cars
    /// stand in them nose to tail, all heading for the bow.
    pub lanes: Vec<[Vec3; 2]>,
    /// Where a mooring line is made fast.
    pub cleats: Vec<Vec3>,
}

impl BoatModel {
    /// What is there only at `w`.
    pub fn when(&mut self, w: When) -> &mut Geometry {
        let k = self.at_times.iter().position(|(x, _)| *x == w).unwrap_or_else(|| {
            self.at_times.push((w, Geometry::default()));
            self.at_times.len() - 1
        });
        &mut self.at_times[k].1
    }

    pub fn places_for(&self, post: Post) -> impl Iterator<Item = &Place> {
        self.places.iter().filter(move |p| p.post == post)
    }

    /// Triangles drawn from far off, and from as close as can be.
    pub fn triangles(&self) -> [usize; 2] {
        let far = self.geo.base_triangle_count();
        [far + self.afar.triangle_count(), self.geo.triangle_count() + self.glass.indices.len() / 3]
    }
}
