//! [bike-parking] Where people leave their bikes (Harvey 2026-11-26: "where
//! do people put their bikes?").
//!
//! Every owned bike is somewhere, like a car: at home (the building's bike
//! room or hall: no entry here), along with its rider (ridden, wheeled or on
//! a bus's front rack), locked at a rack, or locked to a pole when no rack
//! near had room. Racks are street furniture and building fittings, worked
//! out from the city (`World::refresh_bike_racks`): a building's own rack
//! for its staff, loops on the pavement in front of shops and cafes and at
//! their corners, racks at every bus stop, metro, cable and rail station
//! (sized by kind), and the public bike parks the player places (Build,
//! Transit). The World side is `world/bike_parking.rs`.

use crate::buildings::BuildingId;
use crate::citizens::CitizenId;
use glam::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Grid cell for the rack index, metres.
pub const CELL: f32 = 64.0;
/// A rack this close to where the rider stops is "at the door": no hunt.
pub const AT_DOOR: f32 = 45.0;
/// The furthest a rider walks back from a rack (the next one further).
pub const MAX_WALK: f32 = 160.0;
/// A bike parked away from home this many days is fetched home.
pub const FETCH_AFTER_DAYS: u64 = 3;
/// A bike at a rack (or a pole) longer than this, minutes, counts as left
/// (untidy): racks are for the day, not for storage.
pub const LEFT_AFTER: u64 = 26 * 60;
/// Distance between bikes at a rack (and between loops), metres.
pub const SLOT: f32 = 0.75;
/// Distance between rows of racks in a bike park (a bike's length and an
/// aisle), metres.
pub const ROW: f32 = 2.2;
/// The length of a bike, or a little less.
const BIKE: f32 = 1.6;

/// [r47-small] A bike whose rack has gone finds its place at one this close (m) to where it was.
const BESIDE: f32 = 10.0;

/// [r47-small] A metro station's bikes stand on either side of its way in, from this far from
/// the middle of it on, at most so many a side.
pub const WAY_IN: f32 = 2.5;
pub const METRO_SIDE: u16 = 20;

/// [r46-tables] The first bike of a bus stop's rack stands this far ahead of the
/// stop's pole: past its bin, and past what a rack keeps from any stop.
pub const PAST_A_STOP: f32 = 4.4;

/// What a rack is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RackKind {
    /// A building's own rack or bike room (offices, works, schools, civic).
    Building,
    /// Sheffield loops on the pavement in front of shops and cafes.
    Loop,
    /// Loops on the pavement at a corner by the shops.
    Corner,
    /// A rack by a bus stop.
    BusStop,
    /// The forecourt racks of a railway station.
    Rail,
    /// Racks by a metro entrance.
    Metro,
    /// Racks at a cable car station.
    Cable,
    /// A public bike park the player placed.
    Park(BikeParkSize),
}

impl RackKind {
    pub fn key(self) -> &'static str {
        match self {
            RackKind::Building => "building",
            RackKind::Loop => "loop",
            RackKind::Corner => "corner",
            RackKind::BusStop => "bus_stop",
            RackKind::Rail => "rail",
            RackKind::Metro => "metro",
            RackKind::Cable => "cable",
            RackKind::Park(BikeParkSize::Small) => "bike_park_small",
            RackKind::Park(BikeParkSize::Large) => "bike_park_large",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RackKind::Building => "building's bike rack",
            RackKind::Loop => "pavement bike loops",
            RackKind::Corner => "bike loops on the corner",
            RackKind::BusStop => "bus stop bike rack",
            RackKind::Rail => "station bike racks",
            RackKind::Metro => "metro bike racks",
            RackKind::Cable => "cable car bike racks",
            RackKind::Park(BikeParkSize::Small) => "bike park",
            RackKind::Park(BikeParkSize::Large) => "covered bike park",
        }
    }

    /// Street furniture on the pavement (drawn by the bike renderer),
    /// rather than inside a lot.
    pub fn on_pavement(self) -> bool {
        matches!(self, RackKind::Loop | RackKind::Corner | RackKind::BusStop | RackKind::Metro)
    }

    /// At a stop or station: where bike and ride riders leave the bike.
    pub fn transit(self) -> bool {
        matches!(self, RackKind::BusStop | RackKind::Rail | RackKind::Metro | RackKind::Cable)
    }
}

/// A public bike park's size (Build, Transit).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BikeParkSize {
    /// Rows of open racks.
    Small,
    /// A covered shelter with two-tier racks.
    Large,
}

impl BikeParkSize {
    pub const ALL: [BikeParkSize; 2] = [BikeParkSize::Small, BikeParkSize::Large];

    pub fn key(self) -> &'static str {
        match self {
            BikeParkSize::Small => "bike_park",
            BikeParkSize::Large => "bike_shelter",
        }
    }

    pub fn from_key(s: &str) -> Option<BikeParkSize> {
        match s {
            "bike_park" | "bike_park_small" | "bike_racks" | "bike_rack" | "bikes" => Some(BikeParkSize::Small),
            "bike_shelter" | "bike_park_large" | "covered_bike_park" | "bike_station" => Some(BikeParkSize::Large),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BikeParkSize::Small => "bike park",
            BikeParkSize::Large => "covered bike park",
        }
    }

    pub fn menu_label(self) -> &'static str {
        match self {
            BikeParkSize::Small => "Bike park (open racks)",
            BikeParkSize::Large => "Bike park (covered shelter, large)",
        }
    }

    /// Bikes on a plot of `area` m²: a bike and its aisle take `SLOT` by
    /// `ROW` (1.65 m²); open racks fill about two thirds of the plot (paths
    /// and planting round them), a shelter four fifths.
    pub fn capacity_for(self, area: f32) -> u16 {
        let per = SLOT * ROW;
        match self {
            BikeParkSize::Small => (area * 0.62 / per).clamp(16.0, 400.0) as u16,
            BikeParkSize::Large => (area * 0.8 / per).clamp(60.0, 1500.0) as u16,
        }
    }

    pub fn min_area(self) -> f32 {
        match self {
            BikeParkSize::Small => 60.0,
            BikeParkSize::Large => 150.0,
        }
    }

    pub fn cost(self) -> f32 {
        match self {
            BikeParkSize::Small => 1_200.0,
            BikeParkSize::Large => 5_500.0,
        }
    }

    pub fn upkeep_per_day(self) -> f32 {
        match self {
            BikeParkSize::Small => 6.0,
            BikeParkSize::Large => 25.0,
        }
    }

    /// A roof over the racks.
    pub fn covered(self) -> bool {
        self == BikeParkSize::Large
    }
}

/// [bike-parking] A bike park's block of racks on its plot: bikes a row and
/// places, for a plot `poly` whose frame is centred on `centre` with rows
/// along `along`, `width` by `depth` (the frame's). The block shrinks until
/// it (and a shelter roof's overhang) stands inside the outline; the last
/// value says whether it does (an odd plot may hold none: draw no racks). The sim
/// and the mesh call this with the same plot, in world and lot coordinates.
pub fn park_block(size: BikeParkSize, poly: &[Vec2], centre: Vec2, along: Vec2, width: f32, depth: f32) -> (u16, u16, bool) {
    let area = crate::geom::polygon_area(poly).abs();
    let mut row = ((width - 2.0) / SLOT).floor().max(2.0) as u16;
    let mut rows = ((depth - 2.0) / ROW).floor().max(1.0) as u16;
    // [SR3] No bigger than the places it is to hold: a big plot started
    // from hundreds of rows and shrank one at a time, each try sampling
    // the block every half metre (a million point tests an hour on a big L).
    let need = size.capacity_for(area).max(2) as u32;
    row = row.min(need.min(u16::MAX as u32) as u16).max(2);
    rows = rows.min(need.div_ceil(row as u32).min(u16::MAX as u32) as u16).max(1);
    let back = Vec2::new(-along.y, along.x);
    // Points every metre or so round and across the block (an L-shaped plot
    // can hold the corners and not the middle).
    let fits = |row: u16, rows: u16| {
        let hu = row as f32 * SLOT * 0.5 + 0.9;
        let hv = rows as f32 * ROW * 0.5 + 0.9;
        let (nu, nv) = ((hu * 2.0).ceil() as i32, (hv * 2.0).ceil() as i32);
        (0..=nu).all(|i| (0..=nv).all(|j| {
            let (u, v) = (-hu + 2.0 * hu * i as f32 / nu as f32, -hv + 2.0 * hv * j as f32 / nv as f32);
            crate::geom::point_in_polygon(centre + along * u + back * v, poly)
        }))
    };
    while !fits(row, rows) && (row > 2 || rows > 1) {
        if (row as f32 * SLOT >= rows as f32 * ROW && row > 2) || rows <= 1 {
            row -= 1;
        } else {
            rows -= 1;
        }
    }
    // [SR3] In u32: `row * rows` wrapped in u16 on a huge plot.
    let cap = (size.capacity_for(area) as u32).min(row as u32 * rows as u32).max(2) as u16;
    (row, cap, fits(row, rows))
}

/// One rack (or a row of loops) and the bikes locked at it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BikeRack {
    pub kind: RackKind,
    /// The middle of the rack.
    pub pos: Vec2,
    /// Unit vector along which the bikes stand side by side.
    pub along: Vec2,
    pub capacity: u16,
    pub used: u16,
    /// The building it belongs to (its own rack, a station, a bike park).
    pub building: Option<BuildingId>,
    /// Bikes a row (0: by kind, `per_row`); a bike park's block fits its plot.
    #[serde(default)]
    pub row: u16,
}

impl BikeRack {
    pub fn free(&self) -> u16 {
        self.capacity.saturating_sub(self.used)
    }

    /// Where the `i`th bike stands: rows of `per_row` along `along`, rows
    /// a bike's length apart behind each other (away from `out`, the side
    /// the bikes are wheeled in from: the perpendicular of `along`).
    pub fn slot(&self, i: u16) -> Vec2 {
        let per_row = self.per_row();
        let row = (i / per_row) as f32 - (self.rows() as f32 - 1.0) * 0.5;
        let k = (i % per_row) as f32 - (per_row.min(self.capacity.max(1)) as f32 - 1.0) * 0.5;
        let back = Vec2::new(-self.along.y, self.along.x);
        self.pos + self.along * (k * SLOT) + back * (row * ROW)
    }

    /// Bikes per row: street racks are one row; a bike park a square block
    /// of rows (`ROW` apart), two tiers under a shelter's roof.
    pub fn per_row(&self) -> u16 {
        if self.row > 0 {
            return self.row;
        }
        match self.kind {
            RackKind::Park(_) => ((self.capacity as f32 * ROW / SLOT).sqrt().ceil() as u16).max(4),
            RackKind::Rail => 20,
            _ => self.capacity.clamp(1, 24),
        }
    }

    /// Rows of racks.
    pub fn rows(&self) -> u16 {
        self.capacity.div_ceil(self.per_row().max(1)).max(1)
    }

    /// [r40-junction] The points under its bikes that must not lie on a street's
    /// asphalt: the one rule the rack refresh and the asphalt check
    /// (`World::placed_on_asphalt`) share. [r47-small] One at every other bike of
    /// every row (its ends and its middle can be off a street that its bikes stand
    /// right across: 20 beside a bus stop, where the street bends).
    pub fn stands_on(&self) -> impl Iterator<Item = Vec2> {
        let (row, rows) = (self.per_row().min(self.capacity), self.rows());
        let (half, n) = (self.along * (row as f32 * SLOT * 0.5), row.div_ceil(2).max(2));
        let first = self.pos - self.along.perp() * ((rows as f32 - 1.0) * 0.5 * ROW);
        let next = self.along.perp() * ROW;
        (0..rows).flat_map(move |j| (0..=n).map(move |k| first + next * j as f32 + half * (2.0 * k as f32 / n as f32 - 1.0)))
    }

    /// [r47-small] Do bikes of the two stand in each other? In one line a place
    /// apart is far enough, else it takes a bike's length.
    pub fn stands_in(&self, other: &BikeRack) -> bool {
        let reach = |r: &BikeRack| r.per_row() as f32 * SLOT * 0.5 + r.rows() as f32 * ROW * 0.5;
        if self.pos.distance(other.pos) > reach(self) + reach(other) + BIKE {
            return false;
        }
        let in_line = self.along.dot(other.along).abs() > 0.9;
        (0..self.capacity).any(|i| {
            (0..other.capacity).any(|j| {
                let d = self.slot(i) - other.slot(j);
                if in_line { d.dot(self.along).abs() < SLOT * 0.9 && d.perp_dot(self.along).abs() < BIKE } else { d.length() < BIKE }
            })
        })
    }

    /// [r46-tables] The ground its bikes stand on: a line, and how far to each side
    /// of it.
    pub fn ground(&self) -> (Vec2, Vec2, f32) {
        let half = self.along * (self.per_row().min(self.capacity) as f32 * SLOT * 0.5);
        (self.pos - half, self.pos + half, self.rows() as f32 * ROW * 0.5)
    }
}

/// Where a bike is when it is not at home.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BikeSpot {
    /// With its rider: ridden, wheeled, or on a bus's front rack.
    Along,
    /// Locked at the rack with this key.
    Rack(u64),
    /// Locked to a pole, a railing or a sign here (no rack with room).
    Pole(Vec2),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParkedBike {
    pub at: BikeSpot,
    /// The tick it was left there (or taken).
    pub since: u64,
}

/// The day's bike parking figures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BikeDay {
    /// Bikes locked at a rack.
    pub parked: u32,
    /// Of those, at a rack further than the door (the near ones were full).
    pub walked: u32,
    /// Locked to a pole: no rack with room within reach.
    pub no_rack: u32,
    /// Bike and ride: left at a stop or station's rack to take the ride.
    pub park_ride: u32,
    /// Fetched home after days away.
    pub fetched: u32,
    /// Bikes left at racks or poles over a day by midnight (untidy).
    pub left: u32,
    /// Ride-length trips its owner walked because the bike was elsewhere:
    /// all, and with the bike at home, at a stop or station's rack, or
    /// locked up elsewhere in town.
    pub walked_no_bike: u32,
    pub no_bike_home: u32,
    pub no_bike_station: u32,
    pub no_bike_town: u32,
}

/// [bike-parking] Every bike away from home and every rack in town.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BikeParking {
    /// Racks by a stable key (`rack_key`).
    pub racks: BTreeMap<u64, BikeRack>,
    /// Bikes not at home. A bike owner with no entry has it at home.
    pub bikes: BTreeMap<CitizenId, ParkedBike>,
    /// The public bike parks the player placed.
    pub parks: BTreeMap<BuildingId, BikeParkSize>,
    pub today: BikeDay,
    pub yesterday: BikeDay,
    /// The minute the racks were last worked out (0: never).
    pub refreshed: u64,
    /// Off (probes' "before" runs, `ND_BIKE_PARKING=0`): every bike is to
    /// hand wherever its owner is and none is parked, as before bike parking.
    #[serde(skip)]
    pub disabled: bool,
    /// Rack keys by grid cell. Rebuilt with the racks; not saved.
    #[serde(skip)]
    grid: crate::hash::FastMap<(i32, i32), Vec<u64>>,
    #[serde(skip)]
    indexed: bool,
}

fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32)
}

/// A rack's key: its kind's tag and what it hangs off (a building's or
/// lot's id, a node, a stop's place), mixed.
pub fn rack_key(tag: u64, a: u64, b: u64) -> u64 {
    crate::hash::mix(crate::hash::mix(tag.wrapping_mul(0x9E37_79B9), a), b)
}

impl BikeParking {
    /// The rack index, built when the racks changed or after a load.
    pub fn reindex(&mut self) {
        self.grid.clear();
        for (k, r) in &self.racks {
            self.grid.entry(cell(r.pos)).or_default().push(*k);
        }
        self.indexed = true;
    }

    pub fn indexed(&self) -> bool {
        self.indexed
    }

    /// Racks within `r` metres of `p` (key, rack, distance), nearest first;
    /// ties by key, so the pick is deterministic.
    pub fn near(&self, p: Vec2, r: f32) -> Vec<(u64, &BikeRack, f32)> {
        let mut out = Vec::new();
        if self.indexed {
            let (x0, y0) = cell(p - Vec2::splat(r));
            let (x1, y1) = cell(p + Vec2::splat(r));
            for x in x0..=x1 {
                for y in y0..=y1 {
                    for k in self.grid.get(&(x, y)).into_iter().flatten() {
                        if let Some(rack) = self.racks.get(k) {
                            let d = rack.pos.distance(p);
                            if d <= r {
                                out.push((*k, rack, d));
                            }
                        }
                    }
                }
            }
        } else {
            out.extend(self.racks.iter().map(|(k, rack)| (*k, rack, rack.pos.distance(p))).filter(|x| x.2 <= r));
        }
        out.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        out
    }

    /// Free places at racks within `r` of `p`.
    pub fn free_near(&self, p: Vec2, r: f32) -> u32 {
        self.near(p, r).iter().map(|(_, rack, _)| rack.free() as u32).sum()
    }

    /// Where the bike is now (None: at home, or with its rider).
    pub fn parked_pos(&self, id: CitizenId) -> Option<Vec2> {
        match self.bikes.get(&id)?.at {
            BikeSpot::Along => None,
            BikeSpot::Rack(k) => self.racks.get(&k).map(|r| r.pos),
            BikeSpot::Pole(p) => Some(p),
        }
    }

    /// Take the bike out of its spot (free the rack place).
    pub fn take(&mut self, id: CitizenId, tick: u64) {
        if let Some(b) = self.bikes.get(&id) {
            if let BikeSpot::Rack(k) = b.at {
                if let Some(r) = self.racks.get_mut(&k) {
                    r.used = r.used.saturating_sub(1);
                }
            }
        }
        self.bikes.insert(id, ParkedBike { at: BikeSpot::Along, since: tick });
    }

    /// The bike is home (or gone with its owner).
    pub fn home(&mut self, id: CitizenId) {
        if let Some(b) = self.bikes.remove(&id) {
            if let BikeSpot::Rack(k) = b.at {
                if let Some(r) = self.racks.get_mut(&k) {
                    r.used = r.used.saturating_sub(1);
                }
            }
        }
    }

    /// Lock the bike at rack `k` (which has room).
    pub fn lock_at(&mut self, id: CitizenId, k: u64, tick: u64) {
        self.home(id);
        if let Some(r) = self.racks.get_mut(&k) {
            r.used += 1;
        }
        self.bikes.insert(id, ParkedBike { at: BikeSpot::Rack(k), since: tick });
    }

    pub fn lock_to_pole(&mut self, id: CitizenId, at: Vec2, tick: u64) {
        self.home(id);
        self.bikes.insert(id, ParkedBike { at: BikeSpot::Pole(at), since: tick });
    }

    /// Count the bikes at each rack again (after the racks were rebuilt and
    /// indexed). A bike whose rack has gone, or has become too short for it, goes
    /// to one with room [`BESIDE`] it, else it is locked to a pole where it stood.
    pub fn recount(&mut self, old: &BTreeMap<u64, BikeRack>) {
        for r in self.racks.values_mut() {
            r.used = 0;
        }
        let mut left = Vec::new();
        for (&id, b) in &self.bikes {
            let BikeSpot::Rack(k) = b.at else { continue };
            match self.racks.get_mut(&k).filter(|r| r.used < r.capacity) {
                Some(r) => r.used += 1,
                None => left.push((id, old.get(&k).map_or(Vec2::ZERO, |r| r.pos))),
            }
        }
        for (id, at) in left {
            let to = self.near(at, BESIDE).into_iter().find(|(_, r, _)| r.free() > 0).map(|(k, ..)| k);
            if let Some(r) = to.and_then(|k| self.racks.get_mut(&k)) {
                r.used += 1;
            }
            if let Some(b) = self.bikes.get_mut(&id) {
                b.at = to.map_or(BikeSpot::Pole(at), BikeSpot::Rack);
            }
        }
    }

    /// Bikes locked at racks and poles now: (at racks, on poles).
    pub fn parked_counts(&self) -> (u32, u32) {
        let mut out = (0, 0);
        for b in self.bikes.values() {
            match b.at {
                BikeSpot::Rack(_) => out.0 += 1,
                BikeSpot::Pole(_) => out.1 += 1,
                BikeSpot::Along => {}
            }
        }
        out
    }

    /// Places and bikes at all racks of each kind: (kind, racks, capacity, used).
    pub fn by_kind(&self) -> Vec<(RackKind, u32, u32, u32)> {
        let mut out: Vec<(RackKind, u32, u32, u32)> = Vec::new();
        for r in self.racks.values() {
            match out.iter_mut().find(|x| x.0 == r.kind) {
                Some(x) => {
                    x.1 += 1;
                    x.2 += r.capacity as u32;
                    x.3 += r.used as u32;
                }
                None => out.push((r.kind, 1, r.capacity as u32, r.used as u32)),
            }
        }
        out.sort_by_key(|x| x.0.key());
        out
    }

    /// Bikes locked to poles, where (for the renderer and the map).
    pub fn poles(&self) -> impl Iterator<Item = (CitizenId, Vec2)> + '_ {
        self.bikes.iter().filter_map(|(id, b)| match b.at {
            BikeSpot::Pole(p) => Some((*id, p)),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slotmap::SlotMap;

    fn rack(pos: Vec2, cap: u16) -> BikeRack {
        BikeRack { kind: RackKind::Loop, pos, along: Vec2::X, capacity: cap, used: 0, building: None, row: 0 }
    }

    #[test]
    fn locking_and_taking_keep_the_count() {
        let mut ids: SlotMap<CitizenId, ()> = SlotMap::with_key();
        let (a, b) = (ids.insert(()), ids.insert(()));
        let mut p = BikeParking::default();
        p.racks.insert(1, rack(Vec2::ZERO, 2));
        p.racks.insert(2, rack(Vec2::new(100.0, 0.0), 4));
        p.reindex();
        p.lock_at(a, 1, 5);
        p.lock_at(b, 1, 6);
        assert_eq!(p.racks[&1].free(), 0);
        assert_eq!(p.free_near(Vec2::ZERO, 50.0), 0);
        assert_eq!(p.free_near(Vec2::ZERO, 150.0), 4);
        p.take(a, 7);
        assert_eq!(p.racks[&1].used, 1);
        assert_eq!(p.bikes[&a].at, BikeSpot::Along);
        p.home(b);
        assert_eq!(p.racks[&1].used, 0);
        assert!(!p.bikes.contains_key(&b));
        // A rack that goes leaves its bikes on a pole where it stood.
        p.lock_at(b, 2, 8);
        let old = p.racks.clone();
        p.racks.remove(&2);
        p.recount(&old);
        assert_eq!(p.bikes[&b].at, BikeSpot::Pole(Vec2::new(100.0, 0.0)));
        assert_eq!(p.parked_counts(), (0, 1));
    }

    #[test]
    fn slots_line_up_along_the_rack() {
        let r = rack(Vec2::new(10.0, 10.0), 4);
        let s: Vec<Vec2> = (0..4).map(|i| r.slot(i)).collect();
        assert!((s[0].x - (10.0 - 1.5 * SLOT)).abs() < 1e-4);
        assert!((s[3].x - (10.0 + 1.5 * SLOT)).abs() < 1e-4);
        assert!(s.iter().all(|p| (p.y - 10.0).abs() < 1e-4));
        // [r47-small] And what lies under them is looked at for every row.
        let two = BikeRack { kind: RackKind::Building, along: Vec2::from_angle(0.6), capacity: 40, ..r };
        let under: Vec<Vec2> = two.stands_on().collect();
        assert_eq!(two.rows(), 2);
        assert!((0..40).all(|i| under.iter().any(|p| p.distance(two.slot(i)) < SLOT)), "{under:?}");
    }

    /// [r47-small] Two racks in one line stand a place apart, others a bike's length.
    #[test]
    fn bikes_do_not_stand_in_each_other() {
        let r = rack(Vec2::new(10.0, 5.0), 6);
        let at = |x: f32, y: f32| rack(Vec2::new(x, y), 6);
        assert!(r.stands_in(&r) && r.stands_in(&at(11.0, 5.0)) && r.stands_in(&at(13.0, 5.8)));
        assert!(!r.stands_in(&at(10.0 + 6.0 * SLOT, 5.0)) && !r.stands_in(&at(40.0, 5.0)) && !r.stands_in(&at(10.0, 5.0 + ROW)));
        let across = |y: f32| BikeRack { along: Vec2::Y, ..at(10.0, y) };
        assert!(r.stands_in(&across(5.8)) && across(8.0).stands_in(&r) && !r.stands_in(&across(5.0 + 3.0 * SLOT + BIKE)));
    }

    #[test]
    fn bike_park_sizes_parse_and_scale() {
        for s in BikeParkSize::ALL {
            assert_eq!(BikeParkSize::from_key(s.key()), Some(s));
            assert!(s.capacity_for(s.min_area()) > 0);
        }
        assert!(BikeParkSize::Large.capacity_for(400.0) > BikeParkSize::Small.capacity_for(400.0));
    }
}
