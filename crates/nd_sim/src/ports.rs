//! Docks: shipping ports and ferry terminals. Both stand on the shoreline
//! with a pier built out into the water and a street along their landward
//! side. A shipping port brings freight to and from "elsewhere" by ship,
//! like the rail yard does by train: imports are cheaper and wait at the port
//! for the next freighter, which hands them to lorries; exports earn more.
//! A ferry terminal runs a ferry to every other terminal on connected water,
//! or out to "elsewhere" when it is the only one, carrying passengers for a
//! fare. Ships are drawn moving along their water route, and saved where
//! they are.
//!
//! [ferries] A ferry terminal on water that reaches the edge of the map is
//! also given one or two remote terminals in towns off the map
//! (`RemoteTerminal`), across the edge its water leaves by: a terminal on a
//! west coast only ever sails west. Its ferries alternate between the
//! terminals in town and those towns, sailing out over the edge and back;
//! visitors (`crate::tourism`) and day commuters come in on the returning
//! boats, residents go out on day trips (`world/ferry.rs`). One terminal is
//! enough for all of it.

use crate::buildings::BuildingId;
use crate::landscape::{Landscape, MapEdge, WaterKind};
use crate::traffic::Cargo;
use crate::zoning::LotId;
use glam::Vec2;
use crate::timetable::{Kind, Timeline, Timetable};
use serde::{Deserialize, Serialize};
use slotmap::new_key_type;

new_key_type! {
    pub struct PortId;
    pub struct ShipId;
}

/// [dock-access] Length of a dock's access road, gate to free end; it is
/// shortened (down to `STUB_MIN`) or turned where water, a building or
/// another dock is in the way.
pub const STUB_LENGTH: f32 = 32.0;
pub const STUB_MIN: f32 = 14.0;
/// [dock-access] The access road starts this far off the yard's landward edge.
pub const STUB_GATE: f32 = 3.0;
/// How far from the water's edge a click may be and still find it.
pub const SHORE_REACH: f32 = 90.0;
/// Gap between the footprint and the waterline.
pub const SETBACK: f32 = 3.0;
/// Ships per hour of clock, metres per second.
pub const FREIGHTER_SPEED: f32 = 6.0;
pub const FERRY_SPEED: f32 = 8.0;
/// Sim minutes a ship stands at the pier.
pub const FREIGHTER_DWELL: u32 = 60;
/// (A car ferry; a passenger boat takes `ShipKind::ferry_dwell`.)
pub const FERRY_DWELL: u32 = 20;
/// Minutes between freighters calling at a port, and between ferries.
pub const FREIGHT_HEADWAY: u64 = 240;
pub const FERRY_HEADWAY: u64 = 90;
pub const FERRY_SERVICE_START: u32 = 6 * 60;
pub const FERRY_SERVICE_END: u32 = 22 * 60;
pub const FERRY_CAPACITY: u32 = 150;
pub const FERRY_FARE: f32 = 3.0;
/// [ferries] (D6) A car ferry's drive-on fare, a car and its driver.
pub const CAR_FERRY_FARE: f32 = 14.0;
/// Share of the import bill paid when goods come by ship.
pub const SHIP_IMPORT_FACTOR: f32 = 0.7;
/// Export income multiplier for towns with a working shipping port.
pub const SHIP_EXPORT_BONUS: f32 = 1.25;
pub const MAX_SHIPS: usize = 12;
/// [r19-port] (Harvey F13: "a freight port can never take more then it can
/// handle ... if we have a backlog the boats can just wait") A freighter
/// whose imports the quay has no room for lies at anchor this far short of
/// its berth, in sight, until there is room (at most
/// `ANCHOR_MAX_MINUTES`).
pub const ANCHOR_SHORT: f32 = 260.0;
pub const ANCHOR_MAX_MINUTES: u64 = 16 * 60;
/// [r19-port] A crane alongside waits at most this long for room on the
/// quay before it lands the next box anyway (the last resort; the port's
/// lines clear empties for a ship waiting on room).
pub const CRANE_HOLD_MAX_MINUTES: u64 = 6 * 60;

/// [r19-fix4] (NR1) One crane move against the quay: `held` is since when
/// the crane has been holding for room on this call (if it is), `room`
/// whether the quay has room for the box. Returns whether the crane holds
/// at this move, and the hold clock to keep. The clock runs per call, not
/// per box: once a hold has timed out the boxes after it land without a
/// fresh 6 h wait each; it starts again only after a box landed on room.
pub fn crane_hold_step(held: Option<u64>, room: bool, tick: u64) -> (bool, Option<u64>) {
    if room {
        return (false, None);
    }
    let since = held.unwrap_or(tick);
    (tick.saturating_sub(since) < CRANE_HOLD_MAX_MINUTES, Some(since))
}
/// [ferries] Ferries a terminal runs at once (one can be away off the map
/// while the next sails).
pub const FERRIES_PER_TERMINAL: usize = 2;
/// [r42-transit] The most a terminal runs to keep a short headway
/// (`World::ferry_fleet`).
pub const FERRY_FLEET_MAX: usize = 6;
/// [r42-transit] Minutes locals wait on a pier before they give the boat up.
pub const PIER_PATIENCE: f32 = 90.0;
/// [ferries] How much faster a ship goes once it is beyond the map edge,
/// out of sight, so a run to the next town does not take half a day.
pub const OFF_MAP_SPEEDUP: f32 = 6.0;
/// [ferries] Minutes a ferry stands at its own pier after a run, letting
/// people off.
pub const FERRY_UNLOAD: u32 = 8;
/// [ferries] What a day commuter from over the water costs the business
/// they work a shift at (the wage leaves town with them).
pub const COMMUTER_WAGE: f32 = 50.0;
/// [ferries] Commuters a terminal brings in a morning at most.
pub const MAX_COMMUTERS: u32 = 30;
/// [ferries] Residents a terminal sends out on day trips per day at most.
pub const MAX_DAY_TRIPS: u32 = 24;
/// [ferries] How far from a terminal people live who think of a day trip,
/// and businesses are that take on commuters off the boat.
pub const FERRY_CATCHMENT: f32 = 1500.0;

/// [ferries] Towns off the map a ferry may run to, by the edge they lie
/// beyond. A terminal draws its one or two from the list for its edge.
const REMOTE_TOWNS: [(MapEdge, [&str; 4]); 4] = [
    (MapEdge::North, ["Port Harrow", "Kestrel Sound", "Northwick", "Grey Isles"]),
    (MapEdge::East, ["Eastmere", "Lantern Quay", "Sunhaven", "Cobalt Bay"]),
    (MapEdge::South, ["Saltmarsh", "Coralton", "Tidewater", "Southreach"]),
    (MapEdge::West, ["Westholm", "Driftwood", "Amberport", "Rook Harbour"]),
];

/// [ferries] A terminal in a town off the map that a ferry runs to: its
/// name, the edge of the map it lies beyond (the ferry sails out across
/// it) and how far it is past the edge, for the panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemoteTerminal {
    pub name: String,
    pub edge: MapEdge,
    pub km: f32,
}

/// [ferries] The remote terminals for a terminal at `berth` whose water
/// leaves the map across `edges` (nearest first): one on the nearest edge,
/// and a second where the water reaches another edge or, half the time, a
/// second town on the same one. Never an edge the water does not reach.
/// Seeded by where the berth is, so the same dock always gets the same.
pub fn remote_terminals(berth: Vec2, edges: &[MapEdge]) -> Vec<RemoteTerminal> {
    use rand::{Rng, SeedableRng};
    let Some(&first) = edges.first() else { return Vec::new() };
    let seed = ((berth.x.round() as i64 as u64) << 32) ^ (berth.y.round() as i64 as u64) ^ 0xFE44_7000;
    let mut rng = crate::SimRng::seed_from_u64(seed);
    let town = |edge: MapEdge, k: usize| REMOTE_TOWNS.iter().find(|t| t.0 == edge).map_or("Elsewhere", |t| t.1[k % 4]).to_string();
    let k0 = rng.random_range(0..4usize);
    let mut out = vec![RemoteTerminal { name: town(first, k0), edge: first, km: rng.random_range(8.0..30.0f32).round() }];
    if let Some(&second) = edges.get(1) {
        out.push(RemoteTerminal { name: town(second, rng.random_range(0..4usize)), edge: second, km: rng.random_range(8.0..30.0f32).round() });
    } else if rng.random_bool(0.5) {
        out.push(RemoteTerminal { name: town(first, k0 + 1 + rng.random_range(0..3usize)), edge: first, km: rng.random_range(12.0..40.0f32).round() });
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PortKind {
    ShippingPort,
    FerryTerminal,
    // -- [economy] waterfront businesses on a dock the player places
    // (`world/waterfront.rs`). Appended so saved kinds keep their order. --
    /// A recreational marina: pontoons of small boats.
    MarinaSmall,
    /// A large marina: yacht berths and a clubhouse.
    MarinaLarge,
    /// A small fishing port: a quay and a few trawlers.
    FishingPortSmall,
    /// A large fishing port: a long quay, a crane, an ice house and a fleet.
    FishingPortLarge,
    /// [ferries] (D6) A large ferry terminal: a long pier with a linkspan,
    /// marshalling lanes, and car ferries that take cars as well as
    /// foot passengers. Appended so saved kinds keep their order.
    FerryTerminalLarge,
}

impl PortKind {
    pub const ALL: [PortKind; 7] = [PortKind::ShippingPort, PortKind::FerryTerminal, PortKind::FerryTerminalLarge, PortKind::MarinaSmall, PortKind::MarinaLarge, PortKind::FishingPortSmall, PortKind::FishingPortLarge];

    /// [ferries] (D6) A ferry terminal, small or large.
    pub fn is_ferry(self) -> bool {
        matches!(self, PortKind::FerryTerminal | PortKind::FerryTerminalLarge)
    }

    /// [ferries] (D6) Passengers a ferry from here takes.
    pub fn ferry_capacity(self) -> u32 {
        match self {
            PortKind::FerryTerminalLarge => 380,
            _ => FERRY_CAPACITY,
        }
    }

    /// [ferries] (D6) Cars a ferry from here takes on its car deck.
    pub fn car_deck(self) -> u32 {
        match self {
            PortKind::FerryTerminalLarge => 40,
            _ => 0,
        }
    }

    /// The boat a ferry terminal of this kind runs.
    pub fn ferry_ship(self) -> ShipKind {
        if self.car_deck() > 0 { ShipKind::CarFerry } else { ShipKind::Ferry }
    }

    pub fn label(self) -> &'static str {
        match self {
            PortKind::ShippingPort => "shipping port",
            PortKind::FerryTerminal => "ferry terminal",
            PortKind::FerryTerminalLarge => "large ferry terminal",
            PortKind::MarinaSmall => "small marina",
            PortKind::MarinaLarge => "large marina",
            PortKind::FishingPortSmall => "small fishing port",
            PortKind::FishingPortLarge => "large fishing port",
        }
    }

    /// [economy] A recreational marina, small or large.
    pub fn is_marina(self) -> bool {
        matches!(self, PortKind::MarinaSmall | PortKind::MarinaLarge)
    }

    /// [economy] A fishing port, small or large.
    pub fn is_fishing(self) -> bool {
        matches!(self, PortKind::FishingPortSmall | PortKind::FishingPortLarge)
    }

    /// [economy] The large version of a marina or fishing port.
    pub fn is_large(self) -> bool {
        matches!(self, PortKind::MarinaLarge | PortKind::FishingPortLarge)
    }

    /// [economy] The business that runs a waterfront dock: the city builds
    /// the quay, an operator runs it on its takings (`world/waterfront.rs`).
    pub fn business(self) -> Option<crate::market::BusinessKind> {
        match self {
            PortKind::MarinaSmall | PortKind::MarinaLarge => Some(crate::market::BusinessKind::Marina),
            PortKind::FishingPortSmall | PortKind::FishingPortLarge => Some(crate::market::BusinessKind::FishingPort),
            _ => None,
        }
    }

    /// [economy] Boats moored at the pontoons or quay: drawn at their
    /// berths, a few of them out on the water at a time.
    pub fn berths(self) -> u32 {
        match self {
            PortKind::MarinaSmall => 10,
            PortKind::MarinaLarge => 22,
            PortKind::FishingPortSmall => 4,
            PortKind::FishingPortLarge => 9,
            _ => 0,
        }
    }

    /// [economy] Land use of the dock's lot.
    pub fn land_use(self) -> crate::zoning::LandUse {
        match self {
            PortKind::ShippingPort | PortKind::FishingPortSmall | PortKind::FishingPortLarge => crate::zoning::LandUse::Industrial,
            PortKind::MarinaSmall | PortKind::MarinaLarge => crate::zoning::LandUse::Commercial,
            PortKind::FerryTerminal | PortKind::FerryTerminalLarge => crate::zoning::LandUse::Civic,
        }
    }

    /// Footprint along the shore and back from it, in metres.
    pub fn size(self) -> (f32, f32) {
        match self {
            PortKind::ShippingPort => (96.0, 56.0),
            PortKind::FerryTerminal => (48.0, 30.0),
            PortKind::FerryTerminalLarge => (84.0, 46.0),
            PortKind::MarinaSmall => (44.0, 30.0),
            PortKind::MarinaLarge => (84.0, 46.0),
            PortKind::FishingPortSmall => (46.0, 32.0),
            PortKind::FishingPortLarge => (84.0, 50.0),
        }
    }

    /// Length and width of the pier.
    pub fn pier(self) -> (f32, f32) {
        match self {
            PortKind::ShippingPort => (46.0, 14.0),
            PortKind::FerryTerminal => (30.0, 6.0),
            PortKind::FerryTerminalLarge => (44.0, 12.0),
            // A marina's main pontoon; the finger berths hang off it.
            PortKind::MarinaSmall => (26.0, 3.0),
            PortKind::MarinaLarge => (42.0, 4.0),
            PortKind::FishingPortSmall => (24.0, 6.0),
            PortKind::FishingPortLarge => (38.0, 9.0),
        }
    }

    pub fn cost(self) -> f32 {
        match self {
            PortKind::ShippingPort => 45_000.0,
            PortKind::FerryTerminal => 18_000.0,
            PortKind::FerryTerminalLarge => 48_000.0,
            PortKind::MarinaSmall => 9_000.0,
            PortKind::MarinaLarge => 26_000.0,
            PortKind::FishingPortSmall => 8_000.0,
            PortKind::FishingPortLarge => 22_000.0,
        }
    }

    pub fn upkeep_per_day(self) -> f32 {
        match self {
            PortKind::ShippingPort => 500.0,
            PortKind::FerryTerminal => 250.0,
            PortKind::FerryTerminalLarge => 560.0,
            // The city keeps up the breakwater and the quay; the operator
            // pays its own staff.
            PortKind::MarinaSmall | PortKind::FishingPortSmall => 40.0,
            PortKind::MarinaLarge | PortKind::FishingPortLarge => 90.0,
        }
    }

    pub fn jobs(self) -> u16 {
        match self {
            PortKind::ShippingPort => 30,
            PortKind::FerryTerminal => 8,
            PortKind::FerryTerminalLarge => 22,
            PortKind::MarinaSmall => 3,
            PortKind::MarinaLarge => 9,
            PortKind::FishingPortSmall => 10,
            PortKind::FishingPortLarge => 24,
        }
    }

    /// Narrowest river it can use. Lakes and the sea are always wide enough.
    pub fn min_width(self) -> f32 {
        match self {
            PortKind::ShippingPort => 40.0,
            PortKind::FerryTerminal => 16.0,
            PortKind::FerryTerminalLarge => 34.0,
            PortKind::MarinaSmall | PortKind::FishingPortSmall => 18.0,
            PortKind::MarinaLarge | PortKind::FishingPortLarge => 26.0,
        }
    }
}

/// A dock: a footprint on the shore, a street along its landward edge, a
/// pier into the water and the berth where ships tie up.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Port {
    pub kind: PortKind,
    pub center: Vec2,
    /// Unit vector along the shore.
    pub along: Vec2,
    /// Unit vector from the land into the water.
    pub seaward: Vec2,
    /// The pier: root on the shore, tip out in the water.
    pub pier: [Vec2; 2],
    pub berth: Vec2,
    pub water: WaterKind,
    pub building: Option<BuildingId>,
    #[serde(default)]
    pub lot: Option<LotId>,
    /// The street side reaches the city's roads (streets alone: a lorry
    /// can get there).
    #[serde(default)]
    pub road_connected: bool,
    /// [sweep-sim] People can walk to it from the city: the street side
    /// reaches it over streets or paths. A ferry terminal needs no more.
    #[serde(default)]
    pub walk_connected: bool,
    /// Ships can reach the berth from off the map.
    #[serde(default)]
    pub reaches_elsewhere: bool,
    /// Last tick a ship was sent here.
    #[serde(default)]
    pub last_sailing: u64,
    /// [ferries] Terminals in towns off the map this ferry terminal runs
    /// to (one or two; none when its water does not reach the edge).
    /// Given when the terminal is built, or on the first refresh of an
    /// older save.
    #[serde(default)]
    pub remote: Vec<RemoteTerminal>,
    /// [ferries] Sailings made, to take turns between destinations.
    #[serde(default)]
    pub sailings: u32,
    /// [dock-access] The access road laid with the dock: from its gate
    /// (`[0]`) inland to a free end (`[1]`) that roads are drawn onto to
    /// join it to the network. None when the dock fronted a street already
    /// or came from a save that laid the old street along its landward side.
    #[serde(default)]
    pub stub: Option<[Vec2; 2]>,
    /// [pt-visual] A marina's moorings as the last midnight let them: berths
    /// taken by the town's boat owners, and billionaires' superyachts
    /// lying at its outer pontoon (`World::waterfront_daily`). `None` until
    /// the first count (an older save): every berth drawn taken.
    #[serde(default)]
    pub moored: Option<Moored>,
    /// [r4-timetable] A ferry terminal's sailing hours and headway part by
    /// part; `None` sails every `FERRY_HEADWAY` from 06:00 to 22:00
    /// (`Port::schedule`).
    #[serde(default)]
    pub timetable: Option<Timetable>,
    /// [r4-timetable] A ferry terminal's day hour by hour.
    #[serde(default)]
    pub timeline: Timeline,
    /// [r18-ferries] Sailings today sent before their headway was up (paid
    /// for as they go, `FERRY_RUN_COST` each, so not again at midnight).
    #[serde(default)]
    pub extra_today: u32,
    /// [r19-flags] Still a building site (flag 28: a dock clears what stood
    /// there, then goes up like any city structure): no ships, ferries or
    /// boats until it opens. Kept by `World::refresh_port_links`.
    #[serde(default)]
    pub site: bool,
    /// [r42-transit] Locals the last boat had no room for, still on the pier
    /// (`World::pier_locals`).
    #[serde(default)]
    pub left_behind: f32,
    /// [r42-transit] The most of its ferries out at once today, each beyond
    /// `FERRIES_PER_TERMINAL` paid for at midnight.
    #[serde(default)]
    pub boats_today: u32,
    /// [r42-transit] Minutes its longest run takes a boat, out and back: to
    /// another terminal in town or to a town off the map. Worked out with
    /// the links (`World::refresh_ferry_links`; not saved).
    #[serde(skip)]
    pub longest_run: f32,
    /// [r46-boats] The look its card gives its boats; `None`: like the
    /// district it stands in (`World::dock_livery`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub livery: Option<crate::livery::Livery>,
}

/// [pt-visual] See [`Port::moored`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Moored {
    pub berths_let: u16,
    pub superyachts: u8,
}

/// [pt-visual] Superyachts one large marina takes at its outer pontoon.
pub const MAX_SUPERYACHTS: u8 = 3;

impl Port {
    /// [dock-access] Ships sail from it: a ferry terminal runs its boats on
    /// the water alone (carrying no one until people can reach it); a
    /// port, marina or fishing port needs the roads for what it lands.
    /// [r4-timetable] A ferry terminal's timetable: its own, else a boat
    /// every `FERRY_HEADWAY` through the standard hours.
    pub fn schedule(&self) -> Timetable {
        self.timetable.unwrap_or_else(|| Timetable::flat(Kind::Ferry, FERRY_HEADWAY as u32))
    }

    /// [r4-timetable] Minutes between sailings at minute `m` of the day,
    /// `None` while the boats do not sail.
    pub fn ferry_headway_at(&self, m: u32) -> Option<u64> {
        match &self.timetable {
            Some(t) => t.value_at(m).map(u64::from),
            None => (FERRY_SERVICE_START..FERRY_SERVICE_END).contains(&(m % 1440)).then_some(FERRY_HEADWAY),
        }
    }

    pub fn sails(&self) -> bool {
        match self.kind {
            PortKind::FerryTerminal | PortKind::FerryTerminalLarge => !self.site,
            _ => self.works(),
        }
    }

    /// [r25-flags] (PT30-9) The top of the pier's deck, where people stand
    /// on it: a marina's pontoon floats just off the water, every other
    /// pier stands `PIER_DECK` over the bank. The renderer draws the deck
    /// at this height (`nd_procgen::terrain::works::port_docks`).
    pub fn deck_height(&self) -> f32 {
        if self.kind.is_marina() { crate::landscape::WATER_LEVEL + PONTOON_DECK } else { crate::landscape::BANK_HEIGHT + PIER_DECK }
    }

    /// [r25-flags] Is `p` over the pier's deck (root to tip, its width)?
    pub fn on_pier(&self, p: Vec2) -> bool {
        let [root, tip] = self.pier;
        let hw = self.kind.pier().1 * 0.5 + 0.2;
        if p.x < root.x.min(tip.x) - hw || p.x > root.x.max(tip.x) + hw || p.y < root.y.min(tip.y) - hw || p.y > root.y.max(tip.y) + hw {
            return false;
        }
        crate::roads::project_on_segment(p, root, tip).1.distance(p) <= hw
    }

    /// [sweep-sim] A ferry terminal carries people, so a path from the city
    /// to its gate is enough; a dock that lands goods needs a road.
    pub fn works(&self) -> bool {
        if self.site {
            return false;
        }
        // [economy] Marinas and fishing ports work any water they are on.
        let reached = self.road_connected || (self.kind.is_ferry() && self.walk_connected);
        reached && (self.reaches_elsewhere || self.kind != PortKind::ShippingPort)
    }

    /// [sweep-sim] Working, but reached on foot only (no road yet).
    pub fn walk_only(&self) -> bool {
        self.works() && !self.road_connected
    }

    /// Towards the water, like `Facility::inward`.
    pub fn inward(&self) -> Vec2 {
        self.seaward
    }

    /// Front-left, front-right, back-right, back-left; the front is the
    /// street side, the back the water.
    pub fn corners(&self) -> [Vec2; 4] {
        let (w, d) = self.kind.size();
        let a = self.along;
        let n = self.seaward;
        let c = self.center;
        [c - a * (w * 0.5) - n * (d * 0.5), c + a * (w * 0.5) - n * (d * 0.5), c + a * (w * 0.5) + n * (d * 0.5), c - a * (w * 0.5) + n * (d * 0.5)]
    }

    pub fn footprint(&self) -> Vec<Vec2> {
        self.corners().to_vec()
    }

    pub fn front_mid(&self) -> Vec2 {
        self.center - self.seaward * (self.kind.size().1 * 0.5)
    }

    /// [dock-access] The dock's street stub: its access road from the gate
    /// inland (`[1]` the free end), or for a dock from an older save the
    /// street along the landward side, reaching past both ends.
    pub fn road_line(&self) -> [Vec2; 2] {
        if let Some(stub) = self.stub {
            return stub;
        }
        self.front_line()
    }

    /// The street along the landward side, reaching past both ends (what a
    /// dock laid before it had an access road of its own).
    pub fn front_line(&self) -> [Vec2; 2] {
        let (w, _) = self.kind.size();
        let mid = self.front_mid() - self.seaward * crate::rail::ROAD_GAP;
        [mid - self.along * (w * 0.5 + crate::rail::STUB_LEAD), mid + self.along * (w * 0.5 + crate::rail::STUB_LEAD)]
    }

    /// Where a dock of `kind` would go for a click at `p`: on the nearest
    /// shore within reach, square to it, set back from the waterline, with
    /// its pier. `Err` says why not.
    pub fn plan(kind: PortKind, p: Vec2, land: &Landscape) -> Result<Port, String> {
        let shore = land.nearest_shore(p, SHORE_REACH).ok_or_else(|| format!("{} must be built at the water's edge", crate::names::a(kind.label())))?;
        let w = shore.water;
        match (kind, w.kind) {
            (PortKind::ShippingPort, WaterKind::Lake) => return Err(format!("ships cannot reach this lake: {}; build the port on a river or the sea", land.lake_rule(w.index))),
            (PortKind::ShippingPort, WaterKind::Stream) => return Err("a stream is too narrow for freighters".into()),
            _ => {}
        }
        if matches!(w.kind, WaterKind::River | WaterKind::Stream) && w.width < kind.min_width() {
            return Err(format!("the {} is {:.0} m wide; {} needs {:.0} m", w.kind.label(), w.width, crate::names::a(kind.label()), kind.min_width()));
        }
        let seaward = shore.seaward;
        let along = Vec2::new(seaward.y, -seaward.x);
        let (_, d) = kind.size();
        // Set back far enough that the whole yard is on dry land where the
        // bank curves away under its corners.
        let mut center = shore.point - seaward * (d * 0.5 + SETBACK);
        for k in 0..12 {
            let c = shore.point - seaward * (d * 0.5 + SETBACK + k as f32 * 4.0);
            let (w2, d2) = (kind.size().0 * 0.5, d * 0.5);
            let corners = [c - along * w2 - seaward * d2, c + along * w2 - seaward * d2, c + along * w2 + seaward * d2, c - along * w2 + seaward * d2];
            center = c;
            if !corners.iter().any(|q| land.is_water(*q)) {
                break;
            }
        }
        let back = (shore.point - center).dot(seaward) - d * 0.5;
        let (len, _) = kind.pier();
        let reach = if w.width.is_finite() { (w.width * 0.38).min(len) } else { len };
        let root = shore.point - seaward * (back + 1.0);
        let tip = shore.point + seaward * reach;
        let berth = shore.point + seaward * (reach + if matches!(kind, PortKind::ShippingPort | PortKind::FishingPortLarge) { 9.0 } else { 5.0 }).min(if w.width.is_finite() { w.width * 0.5 } else { f32::MAX });
        let port = Port { kind, center, along, seaward, pier: [root, tip], berth, water: w.kind, building: None, lot: None, road_connected: false, walk_connected: false, reaches_elsewhere: false, last_sailing: 0, remote: Vec::new(), sailings: 0, stub: None, moored: None, timetable: None, timeline: Timeline::default(), extra_today: 0, site: false, left_behind: 0.0, boats_today: 0, longest_run: 0.0, livery: None };
        for c in port.corners().iter().chain(std::iter::once(&center)) {
            if land.is_water(*c) {
                return Err("the shore is too ragged here: part of the dock would stand in the water".into());
            }
        }
        if land.slope_over(&port.footprint()) > crate::landscape::MAX_LOT_SLOPE {
            return Err("the bank is too steep here".into());
        }
        if !land.is_water(tip) {
            return Err("the pier would not reach open water".into());
        }
        Ok(port)
    }
}

/// [r25-flags] A fixed pier's deck over the bank (`BANK_HEIGHT`), metres.
pub const PIER_DECK: f32 = 0.6;
/// [r25-viewdeck] A ferry pier's waiting shelter: from and to (shares of
/// the pier's length from its root), its roof's height over the deck.
pub const FERRY_SHELTER: [f32; 2] = [0.4, 0.8];
pub const FERRY_SHELTER_ROOF: f32 = 2.7;
/// [r25-flags] A marina pontoon's deck over the water, metres.
pub const PONTOON_DECK: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShipKind {
    Freighter,
    Ferry,
    /// [economy] A trawler out of a fishing port.
    FishingBoat,
    /// [economy] A motor yacht out of a large marina.
    Yacht,
    /// [economy] A small sailing or motor boat out of a marina.
    Sailboat,
    /// [ferries] (D6) A car ferry out of a large terminal: cars on its
    /// deck, passengers above.
    CarFerry,
}

impl ShipKind {
    /// [ferries] (D6) A ferry, small or a car ferry.
    pub fn is_ferry(self) -> bool {
        matches!(self, ShipKind::Ferry | ShipKind::CarFerry)
    }

    /// [r42-transit] Minutes a ferry stands at each pier: a passenger boat
    /// ties up, lets off and boards in twelve; cars take longer.
    pub fn ferry_dwell(self) -> u32 {
        if self == ShipKind::Ferry { 12 } else { FERRY_DWELL }
    }

    /// [sc-cross] Air draft: how high it stands over the waterline (m), as
    /// drawn (`nd_procgen` scale probe; the drawn sizes are checked against
    /// real ones in `docs/scale/vehicles.md`). A 70 m coaster's wheelhouse
    /// and mast 10.3 m, a 28 m passenger ferry 7.1 m, the 54 m car ferry
    /// 14.2 m, a 16 m trawler's gantry 8.8 m, a motor yacht 7.6 m, a 30 ft
    /// sailing yacht's mast 11.0 m (real: 12-14 m).
    pub fn air_draft(self) -> f32 {
        match self {
            ShipKind::Freighter => 10.3,
            ShipKind::Ferry => 7.1,
            ShipKind::CarFerry => 14.2,
            ShipKind::FishingBoat => 8.8,
            ShipKind::Yacht => 7.6,
            ShipKind::Sailboat => 11.0,
        }
    }

    /// [r39-people] (PT31-14) The water it keeps to under way: its draft
    /// laden and a margin under the keel (a coaster, a harbor ferry, a
    /// trawler, a yacht), and its beam.
    pub fn hull(self) -> crate::world::HullNeeds {
        let depth = match self {
            ShipKind::Freighter => 4.2,
            ShipKind::CarFerry => 3.6,
            ShipKind::Ferry | ShipKind::FishingBoat => 3.0,
            ShipKind::Yacht => 2.6,
            ShipKind::Sailboat => 2.4,
        };
        crate::world::HullNeeds { depth, beam: Ship::beam_of(self), air: self.air_draft() }
    }

    /// [r4-flags-sim] A ferry or a freighter: the ships that queue for a
    /// berth and keep to the right on a route (not marina or fishing boats).
    pub fn is_big(self) -> bool {
        matches!(self, ShipKind::Ferry | ShipKind::CarFerry | ShipKind::Freighter)
    }

    /// [r25-flagsb] What it is, in words.
    pub fn label(self) -> &'static str {
        match self {
            ShipKind::Freighter => "freighter",
            ShipKind::Ferry => "ferry",
            ShipKind::CarFerry => "car ferry",
            ShipKind::FishingBoat => "harbour fishing boat",
            ShipKind::Yacht => "harbour yacht",
            ShipKind::Sailboat => "harbour sailing boat",
        }
    }
}

/// A ship under way: along `path`, standing `dwell` minutes at each end
/// that is a berth.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ship {
    pub kind: ShipKind,
    pub path: Vec<Vec2>,
    /// Distance along the path now and last tick.
    pub s: f32,
    pub prev_s: f32,
    /// Metres per tick.
    pub speed: f32,
    /// Minutes left standing at the current berth.
    pub dwell: u32,
    /// The port it calls at (freighter) or sails from (ferry).
    pub port: BuildingId,
    /// The port at the far end, for a ferry between two terminals.
    pub to: Option<BuildingId>,
    /// Ships for the berth that are waiting on board.
    pub cargo: Vec<Cargo>,
    pub passengers: u32,
    /// Docked at the berth halfway through a there-and-back sailing.
    pub docked: bool,
    /// Index into the path where the berth is.
    pub berth_s: f32,
    pub color: u8,
    /// [ferries] A run to the remote terminal with this index in the
    /// port's `remote`: out over the edge and back to its own pier.
    #[serde(default)]
    pub remote: Option<u8>,
    /// [ferries] Back at its own pier after the run, letting people off.
    #[serde(default)]
    pub home: bool,
    /// [berthing] A freighter's place alongside the pier head: it turns in
    /// its last `BERTH_TURN` metres to lie broadside there (and back out
    /// as it leaves). None: it noses in along its path (ferries, boats).
    #[serde(default)]
    pub quay: Option<Quay>,
    /// [berthing] Containers the quay crane lands from it (its imports for
    /// the port) and loads onto it (the city's exports since the last
    /// call) while it stands at the berth (`crane_work`).
    #[serde(default)]
    pub boxes_in: u32,
    #[serde(default)]
    pub boxes_out: u32,
    /// [ferries] (D6) Cars on a car ferry's deck.
    #[serde(default)]
    pub cars: u32,
    /// [ferry-islands] Residents aboard on a trip of their own (a
    /// `TransitLeg::Ferry`): set down at the pier their leg ends at.
    #[serde(default)]
    pub riders: Vec<crate::citizens::CitizenId>,
    /// [r19-flags] Flag 29: a ferry's place alongside its own pier (one
    /// side or the other, `Port::ferry_quay`), where it lies at the start
    /// and end of its path; None: at the pier head, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_quay: Option<Quay>,
    /// [r25-flagsb] (PT30-14) How far it lay off its own line last tick and
    /// lies now, keeping clear of other hulls (`World::keep_hulls_clear`).
    #[serde(default, skip_serializing_if = "clear_is_zero")]
    pub clear: [Vec2; 2],
}

/// [r25-flagsb] Lying on its own line (nothing to save).
pub fn clear_is_zero(c: &[Vec2; 2]) -> bool {
    c[0] == Vec2::ZERO && c[1] == Vec2::ZERO
}

/// [berthing] Where a ship lies at the berth: its middle and the way its
/// bow points (a freighter's along the shore, a ferry's out to sea).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quay {
    pub at: Vec2,
    pub dir: Vec2,
    /// [r46-fix] How far straight ahead of there the water is its own: a
    /// ferry turns out there, clear of the pier's head, and backs in along
    /// the pier. 0: it turns as it comes to lie (a freighter).
    #[serde(default)]
    pub lane: f32,
}

impl Quay {
    /// How far along its path a ship is taken off it to lie here.
    pub fn reach(&self) -> f32 {
        self.lane + BERTH_TURN
    }
}

/// [berthing] Meters before (and after) its place, or the end of the lane to
/// it, over which a ship turns the way it will lie.
pub const BERTH_TURN: f32 = 90.0;
/// [r46-boats] The floating pontoon off a ferry pier's head: its length out
/// to sea and its width.
pub const FERRY_PONTOON: [f32; 2] = [8.0, 5.0];
/// [berthing] Minutes of the dwell the crane works (the rest is mooring
/// and casting off). [r19-port] Before Harvey's F12 ("it seems like its
/// moving way too fast") every call's moves were squeezed into these 50
/// minutes, 1.6 minutes a move for a full ship (two seconds on screen);
/// now each move takes `CRANE_MOVE_MINUTES` and the stay is as long as
/// the work (`freighter_dwell`).
pub const CRANE_MINUTES: f32 = 50.0;
/// [r19-port] (F12) Minutes one crane move takes (down, lift, across, set
/// down, back: about six seconds on screen), and the minutes moored before
/// the crane starts and after it is done.
pub const CRANE_MOVE_MINUTES: f32 = 4.0;
pub const MOOR_MINUTES: u32 = 8;
pub const CAST_OFF_MINUTES: u32 = 6;
/// [r19-port] (F12) Boxes a freighter brings in at most (its deck's 24
/// forty-foot slots): the rest of the port's waiting loads go on the next.
pub const SHIP_BOXES: u32 = 24;
/// [r19-port] (F12) Loads waiting at a port that send a second freighter
/// while the first is still there (it waits off the berth, in sight).
pub const SECOND_SHIP_LOADS: usize = 6;
/// [r19-port] (F12) Boxes of loads waiting at a port beyond which new
/// imports go by rail or road instead: what its next three freighters bring.
pub const SEA_BACKLOG_BOXES: u32 = 3 * SHIP_BOXES;
/// [r19-port] Gap between freighters waiting at anchor for one port.
pub const ANCHOR_GAP: f32 = 120.0;

/// [r19-port] (F12) Minutes a freighter stands at the berth for `moves`
/// crane moves: mooring, the moves, casting off.
pub fn freighter_dwell(moves: u32) -> u32 {
    if moves == 0 {
        return FREIGHTER_DWELL;
    }
    MOOR_MINUTES + (moves as f32 * CRANE_MOVE_MINUTES).ceil() as u32 + CAST_OFF_MINUTES
}

/// [r19-port] The dwell left at the start of crane move `m` of `moves`
/// (`World::step_ship_boxes` holds the crane there while the quay is full).
pub fn dwell_at_move(moves: u32, m: u32) -> u32 {
    freighter_dwell(moves).saturating_sub(MOOR_MINUTES + (m as f32 * CRANE_MOVE_MINUTES).ceil() as u32).max(1)
}

/// [berthing] The quay crane at work on a freighter: where its trolley is
/// along the boom, how far the spreader is let down (0 at the boom, 1 at
/// the deck or the quay, `low` saying which) and whether a box hangs from
/// it, and whether it is landing (true) or loading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CraneWork {
    pub trolley: Vec2,
    pub drop: f32,
    pub low: CraneEnd,
    pub carrying: bool,
    pub landing: bool,
    /// The move under way and how many the call has.
    pub n: u32,
    pub of: u32,
}

/// [berthing] Which end of the boom the spreader is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraneEnd {
    Ship,
    Quay,
}

/// [r15-freight] The quay crane's boom: its hinge over the seaward legs,
/// metres past the crane's middle; how far past the berth's centre line it
/// reaches (half a freighter's beam and a little); and its outreach from
/// the hinge, at least and at most (a big real ship-to-shore crane reaches
/// 50-70 m).
pub const CRANE_HINGE: f32 = 6.0;
pub const CRANE_PAST_BERTH: f32 = 8.0;
pub const CRANE_MIN_OUTREACH: f32 = 20.0;
pub const CRANE_MAX_OUTREACH: f32 = 55.0;

impl Port {
    /// [berthing] The ship-to-shore crane's boom: from over the quay (the
    /// foot of the crane drawn with the port) out over the berth.
    pub fn crane_boom(&self) -> (Vec2, Vec2) {
        let (w, d) = self.kind.size();
        let base = self.center + self.seaward * (d * 0.5 - 9.0) + self.along * (w * 0.12);
        let reach = (self.berth - base).dot(self.seaward).max(10.0);
        // [r15-freight] (photo 2026-11-20 F6) Out over the berth and the
        // freighter's far side, never further than a quay crane reaches
        // (the old boom was drawn on across the whole river).
        let hinge = CRANE_HINGE;
        let out = (reach - hinge + CRANE_PAST_BERTH).clamp(CRANE_MIN_OUTREACH, CRANE_MAX_OUTREACH);
        (base, base + self.seaward * (hinge + out))
    }

    /// [r15-freight] Where the quay crane's boom hinges (over its seaward
    /// legs, `CRANE_HINGE` past the crane's middle) and how far it reaches
    /// out from there (`crane_boom`).
    pub fn crane_hinge(&self) -> (Vec2, f32) {
        let (base, tip) = self.crane_boom();
        let hinge = base + self.seaward * CRANE_HINGE;
        (hinge, hinge.distance(tip))
    }

    /// [r19-flags] Flag 29 (Harvey: "ferry ports should allow boats to
    /// come on both sides of its dock not just the top"): a ferry of
    /// length `len` lying alongside the pier on `side` (+1 the `along`
    /// side, -1 the other), bow out, its stern no further in than most of
    /// the pier's length; its lane out as long as it takes to swing round
    /// clear of the pontoon.
    pub fn ferry_quay(&self, len: f32, side: f32) -> Quay {
        let [root, tip] = self.pier;
        let (_, pier_w) = self.kind.pier();
        let beam = len * 0.28;
        let overlap = (root.distance(tip) * 0.8).min(len);
        let at = tip - self.seaward * overlap + self.seaward * (len * 0.5) + self.along * side.signum() * (pier_w * 0.5 + beam * 0.5 + 2.5);
        Quay { at, dir: self.seaward, lane: overlap + FERRY_PONTOON[0] + beam * 0.4 }
    }

    /// [berthing] A freighter's place alongside the pier head, arriving
    /// from `from` (the last point of its way in): broadside along the
    /// shore, its bow the way it was coming round.
    pub fn quay_for(&self, from: Vec2) -> Quay {
        let side = (self.berth - from).dot(self.along);
        let dir = if side >= 0.0 { self.along } else { -self.along };
        Quay { at: self.berth, dir, lane: 0.0 }
    }
}

/// [berthing] What the crane is doing over freighter `ship` at `port`
/// (`frac` of the minute gone): the moves are the boxes it lands, then
/// those it loads, spread over `CRANE_MINUTES` of its stay. None while it
/// is not at the berth or has nothing (left) to move.
pub fn crane_work(port: &Port, ship: &Ship, frac: f32) -> Option<CraneWork> {
    let quay = ship.quay?;
    let of = ship.boxes_in + ship.boxes_out;
    let (n, p) = crane_progress_at(ship, frac)?;
    if n >= of {
        return None;
    }
    let landing = n < ship.boxes_in;
    let (base, tip) = port.crane_boom();
    // [r15-freight] Under the boom, however far out the ship lies.
    let over_ship = base + port.seaward * (quay.at - base).dot(port.seaward).min(base.distance(tip) - 2.0);
    let over_quay = base + port.seaward * 2.0;
    let (src, dst, src_end, dst_end) = if landing { (over_ship, over_quay, CraneEnd::Ship, CraneEnd::Quay) } else { (over_quay, over_ship, CraneEnd::Quay, CraneEnd::Ship) };
    // Down and up at the source, across loaded, down and up at the
    // other end, back empty.
    const LIFT: f32 = 0.15;
    let dip = |q: f32| (q / LIFT * std::f32::consts::PI).sin().max(0.0);
    let ease = |q: f32| q * q * (3.0 - 2.0 * q);
    let (trolley, drop, low) = if p < LIFT {
        (src, dip(p), src_end)
    } else if p < 0.45 {
        (src.lerp(dst, ease((p - LIFT) / (0.45 - LIFT))), 0.0, dst_end)
    } else if p < 0.45 + LIFT {
        (dst, dip(p - 0.45), dst_end)
    } else {
        (dst.lerp(src, ease((p - 0.45 - LIFT) / (1.0 - 0.45 - LIFT))), 0.0, src_end)
    };
    let carrying = (LIFT * 0.5..0.45 + LIFT * 0.5).contains(&p);
    Some(CraneWork { trolley, drop, low, carrying, landing, n, of })
}

/// [r8] How far the quay crane is through its moves on freighter `ship`
/// (`frac` of the minute gone): the move under way (or, once all are done,
/// their number) and how far through it. None while it is not alongside
/// or has nothing to move. The sim takes the boxes' records along with
/// it (`World::step_ship_boxes`), so the box on the crane is the box.
pub fn crane_progress_at(ship: &Ship, frac: f32) -> Option<(u32, f32)> {
    if ship.kind != ShipKind::Freighter || !ship.docked {
        return None;
    }
    let of = ship.boxes_in + ship.boxes_out;
    if of == 0 {
        return None;
    }
    if ship.dwell == 0 {
        return Some((of, 0.0));
    }
    // [r19-port] (F12) Moored, then a move every `CRANE_MOVE_MINUTES`.
    let total = freighter_dwell(of);
    let elapsed = (total - ship.dwell.min(total)) as f32 + frac.clamp(0.0, 1.0) - MOOR_MINUTES as f32;
    if elapsed <= 0.0 {
        return Some((0, 0.0));
    }
    let per = CRANE_MOVE_MINUTES;
    let n = ((elapsed / per) as u32).min(of);
    Some((n, (elapsed / per - n as f32).clamp(0.0, 1.0)))
}

/// [r8] The same at the start of the minute.
pub fn crane_progress(ship: &Ship) -> Option<(u32, f32)> {
    crane_progress_at(ship, 0.0)
}

impl Ship {
    pub fn length(&self) -> f32 {
        Self::length_of(self.kind)
    }

    /// The length of a ship of `kind`, metres.
    pub fn length_of(kind: ShipKind) -> f32 {
        match kind {
            ShipKind::Freighter => 70.0,
            ShipKind::Ferry => 28.0,
            ShipKind::CarFerry => 54.0,
            ShipKind::FishingBoat => 16.0,
            ShipKind::Yacht => 18.0,
            ShipKind::Sailboat => 9.0,
        }
    }

    /// [r25-flagsb] The beam of a ship of `kind`, metres (as drawn).
    pub fn beam_of(kind: ShipKind) -> f32 {
        match kind {
            ShipKind::Freighter => 12.0,
            ShipKind::CarFerry => 14.0,
            ShipKind::Ferry => 8.0,
            ShipKind::FishingBoat => 5.0,
            ShipKind::Yacht => 5.0,
            ShipKind::Sailboat => 3.0,
        }
    }

    /// Position and heading at distance `s`.
    pub fn pose_at(&self, s: f32) -> (Vec2, Vec2) {
        let (p, d) = crate::geom::point_along(&self.path, s);
        // [r19-flags] Flag 29: a ferry at its own pier lies alongside it, easing
        // over from its path near either end. [berthing] A ship turns broadside to
        // the quay near its berth. [r46-tables] Each within the half of the way that
        // is nearer to it: on a river 55 m wide a ferry lay 11 m off its own pier and
        // turned by 158 degrees, half on its way to the other one.
        let Some(home) = self.home_quay else {
            return self.quay.map_or((p, d), |q| ease_to_quay(p, d, q, (s - self.berth_s).abs(), f32::INFINITY));
        };
        let total = crate::geom::path_length(&self.path);
        let (from_home, way) = if self.quay.is_none() { (s.min(total - s), total) } else if s <= self.berth_s { (s, self.berth_s) } else { (total - s, total - self.berth_s) };
        match self.quay.filter(|_| from_home > way * 0.5) {
            Some(q) => ease_to_quay(p, d, q, (s - self.berth_s).abs(), way * 0.5),
            None => ease_to_quay(p, d, home, from_home.max(0.0), way * 0.5),
        }
    }

    pub fn pose(&self) -> (Vec2, Vec2) {
        self.pose_at(self.s)
    }

    /// [r46-boats] The dock whose pier it lies at, letting people or goods on
    /// and off: none under way, casting off, or at a town off the map.
    pub fn at_pier(&self) -> Option<BuildingId> {
        if self.dwell == 0 || self.s != self.prev_s {
            None
        } else if self.kind.is_ferry() && self.docked && !self.home {
            self.to
        } else {
            Some(self.port)
        }
    }

    /// [r25-flagsb] (PT30-14) Where it is drawn at the fraction `f` of the
    /// way from last tick to this one: on its path, off it by as much as
    /// keeps it clear of other hulls.
    pub fn drawn(&self, f: f32) -> (Vec2, Vec2) {
        let (p, d) = self.pose_at(self.prev_s + (self.s - self.prev_s) * f);
        (p + self.clear[0].lerp(self.clear[1], f.clamp(0.0, 1.0)), d)
    }
}

/// [berthing] A ship `off` meters along its path from a berth, eased from
/// its path (`p`, heading `d`) to lie at quay `q`: turned by the end of its
/// lane, then straight down it, all of it within `room`. [r46-fix] Until there
/// were lanes a ferry slid across to its side of the pier through the pier's
/// head, from wherever it came.
fn ease_to_quay(p: Vec2, d: Vec2, q: Quay, off: f32, room: f32) -> (Vec2, Vec2) {
    let lane = q.lane.min(room * 0.5);
    let turn = BERTH_TURN.min(room - lane).max(0.1);
    if off <= lane {
        return (q.at + q.dir * off, q.dir);
    }
    if off >= lane + turn {
        return (p, d);
    }
    let x = 1.0 - (off - lane) / turn;
    let t = x * x * (3.0 - 2.0 * x);
    let (a0, a1) = (d.y.atan2(d.x), q.dir.y.atan2(q.dir.x));
    let mut delta = a1 - a0;
    while delta > std::f32::consts::PI {
        delta -= std::f32::consts::TAU;
    }
    while delta < -std::f32::consts::PI {
        delta += std::f32::consts::TAU;
    }
    let a = a0 + delta * t;
    // To a lane it goes out to sea first and across after, around the head.
    let to = q.at + q.dir * lane - p;
    let out = q.dir * to.dot(q.dir);
    let sooner = if lane > 0.0 { 1.0 - (1.0 - t) * (1.0 - t) } else { t };
    (p + out * sooner + (to - out) * t, Vec2::new(a.cos(), a.sin()))
}

/// Port figures for the panel and the report.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PortStats {
    pub ports: u32,
    pub terminals: u32,
    pub ships_out: u32,
    pub freight_landed_today: u32,
    pub ferry_riders_today: u32,
    pub ferry_fares_today: f32,
    /// [ferries] (D6) Cars carried by the car ferries today.
    #[serde(default)]
    pub cars_ferried_today: u32,
    /// Goods waiting at ports for the next freighter.
    pub waiting_cargo: u32,
    /// [ferries] Runs to towns off the map today, and the people they
    /// brought in and took out: visitors, commuters, residents on day trips.
    #[serde(default)]
    pub remote_sailings_today: u32,
    #[serde(default)]
    pub visitors_in_today: u32,
    #[serde(default)]
    pub visitors_out_today: u32,
    #[serde(default)]
    pub commuters_in_today: u32,
    #[serde(default)]
    pub commuters_out_today: u32,
    #[serde(default)]
    pub day_trips_today: u32,
    #[serde(default)]
    pub day_trippers_back_today: u32,
    /// [ferry-islands] Residents carried today on trips of their own
    /// between terminals in town (to and from the islands).
    #[serde(default)]
    pub own_trips_today: u32,
    /// [ferry-islands] Loads (and lorries) taken across to the islands today.
    #[serde(default)]
    pub loads_ferried_today: u32,
    #[serde(default)]
    pub lorries_ferried_today: u32,
    /// [ferry-islands] Riders still on the pier when the last boat had gone.
    #[serde(default)]
    pub missed_last_boat_today: u32,
    /// [ferry-islands] Island households that moved to the mainland today,
    /// worn down by the crossing.
    #[serde(default)]
    pub islanders_moved_off_today: u32,
    /// [ferry-islands] Mainlanders who gave up a job on an island today.
    #[serde(default)]
    pub island_jobs_quit_today: u32,
    /// [r18-ferries] Residents' own cars and emergency units carried
    /// across by the car ferries today (in `cars_ferried_today` too).
    #[serde(default)]
    pub resident_cars_ferried_today: u32,
    #[serde(default)]
    pub units_ferried_today: u32,
    /// [r18-ferries] Most vehicles in the lanes at once today, and the
    /// minutes the vehicles driven aboard today had waited, all told.
    #[serde(default)]
    pub car_queue_peak_today: u32,
    #[serde(default)]
    pub car_wait_min_today: u32,
    /// [r18-ferries] Sailings sent before their headway was up (a crowded
    /// pier, the last sweep, an emergency) today, and what they cost.
    #[serde(default)]
    pub extra_sailings_today: u32,
    #[serde(default)]
    pub extra_sailing_cost_today: f32,
    /// [r18-ferries] Residents who changed boats on the way (a second
    /// crossing in one trip) today.
    #[serde(default)]
    pub changes_today: u32,
}

/// Every dock and the ships on the water.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ports {
    pub ports: slotmap::SlotMap<PortId, Port>,
    #[serde(default)]
    pub ships: slotmap::SlotMap<ShipId, Ship>,
    /// Imports waiting at a port for the next freighter: (port building, load).
    #[serde(default)]
    pub inbound: Vec<(BuildingId, Cargo)>,
    #[serde(default)]
    pub stats: PortStats,
    /// [ferries] People waiting at a terminal for the next boat out of
    /// town (visitors going home, commuters after their shift): terminal →
    /// count, taken aboard by the next run to a town off the map.
    #[serde(default)]
    pub boarding: std::collections::BTreeMap<BuildingId, u32>,
    /// [review] Of `boarding`, the day-trippers who paid both legs at the
    /// terminal: carried without a fare.
    #[serde(default)]
    pub prepaid: std::collections::BTreeMap<BuildingId, u32>,
    /// [ferries] Residents on their way to a terminal for a day trip.
    /// On arrival they board.
    #[serde(default)]
    pub trippers: Vec<DayTrip>,
    /// [ferries] Per terminal today: commuters brought in and day trips
    /// set off, against the daily caps.
    #[serde(default)]
    pub commuters_today: std::collections::BTreeMap<BuildingId, u32>,
    #[serde(default)]
    pub trips_today: std::collections::BTreeMap<BuildingId, u32>,
    /// [ferry-routes] People carried today on each ferry route, by the
    /// terminal a run sailed from and where it went (`world/ferry_routes.rs`).
    #[serde(default)]
    pub line_riders: Vec<LineRiders>,
    /// [berthing] The city's exports (units) waiting on the quay for the
    /// next freighter's crane: added each hour while a shipping port
    /// works, taken by the containerful when one calls.
    #[serde(default)]
    pub outbound: f32,
    /// [r19-port] (Harvey F13) Freighters lying at anchor out at sea for
    /// room on their port's quay, and since when (tick).
    #[serde(default)]
    pub anchored: std::collections::BTreeMap<ShipId, u64>,
    /// [r19-port] Freighters alongside whose crane waits for room on the
    /// quay before landing its next box, and since when (tick).
    #[serde(default)]
    pub crane_held: std::collections::BTreeMap<ShipId, u64>,
    /// [ferry-islands] Loads for an island with no road from the city,
    /// waiting at the mainland terminal for the next boat across (a car
    /// ferry drives the lorry aboard; a passenger boat takes a few
    /// pallets in its hold).
    #[serde(default)]
    pub ferry_freight: Vec<FerryLoad>,
    /// [ferry-islands] Residents on their way to a pier from far off.
    #[serde(default)]
    pub to_pier: Vec<ToPier>,
    /// [ferry-islands] Every pair of ferry terminals in town that a boat
    /// can sail between, worked out with the port links (not saved).
    #[serde(skip)]
    pub links: Vec<FerryLink>,
    /// [ferry-islands] Riders on a pier who have been told the last boat
    /// has gone (so it is said once a night).
    #[serde(default)]
    pub missed: std::collections::BTreeSet<crate::citizens::CitizenId>,
    /// [r18-ferries] Vehicles in the marshalling lanes of a terminal for
    /// the car ferry across, and those on its deck now (`aboard`):
    /// residents' own cars and emergency units. Lorries for the islands
    /// wait in `ferry_freight`.
    #[serde(default)]
    pub car_queue: Vec<QueuedCar>,
    /// [r18-ferries] Residents driving to a terminal to take their car
    /// across: at the ramp the car joins `car_queue`.
    #[serde(default)]
    pub car_bound: Vec<CarBound>,
    /// [r18-ferries] Emergency units driving to a terminal for the car
    /// ferry across (to a call on an island, back from one, or with a
    /// patient for the hospital over the water).
    #[serde(default)]
    pub ramp_units: Vec<RampUnit>,
}

/// [r18-ferries] Who is in a car ferry's queue (or on its deck).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Crossing {
    /// A resident with their own car (`citizen` sits in it).
    Resident { citizen: crate::citizens::CitizenId, car: crate::vehicle::VehicleId },
    /// An emergency unit, for `dest` on the far side, lights on (`siren`)
    /// or not.
    Unit { unit: crate::services::UnitId, dest: (crate::roads::SegmentId, Vec2), siren: bool },
}

/// [r18-ferries] A vehicle at terminal `at` for the car ferry to `to`,
/// in the lanes since `since`; `aboard` once it has driven onto a deck
/// (the boat itself, `ship`; one aboard a boat that is gone drives off at
/// `to`).
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct QueuedCar {
    pub at: BuildingId,
    pub to: BuildingId,
    pub since: u64,
    pub who: Crossing,
    #[serde(default)]
    pub aboard: bool,
    #[serde(default)]
    pub ship: Option<ShipId>,
}

impl QueuedCar {
    pub fn is_unit(&self) -> bool {
        matches!(self.who, Crossing::Unit { .. })
    }
}

/// [r18-ferries] A resident driving to terminal `board` to take the car
/// ferry to `alight`, then on to `target`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct CarBound {
    pub citizen: crate::citizens::CitizenId,
    pub board: BuildingId,
    pub alight: BuildingId,
    pub target: BuildingId,
    pub purpose: crate::citizens::Purpose,
    pub since: u64,
}

/// [r18-ferries] An emergency unit driving to terminal `board` for the car
/// ferry to `alight`, then on to `dest`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct RampUnit {
    pub unit: crate::services::UnitId,
    pub board: BuildingId,
    pub alight: BuildingId,
    pub dest: (crate::roads::SegmentId, Vec2),
    pub siren: bool,
    pub since: u64,
}

/// [ferry-islands] Someone on their way to terminal `board` (by bus, car or
/// on foot, as any trip) to take the ferry to `alight` and go on to
/// `target`: at the terminal they walk out onto the pier.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ToPier {
    pub citizen: crate::citizens::CitizenId,
    pub board: BuildingId,
    pub alight: BuildingId,
    pub target: BuildingId,
    pub purpose: crate::citizens::Purpose,
    pub since: u64,
}

/// [ferry-islands] A load on its way to an island: off the road at
/// terminal `at`, for the boat to `to`, then on to `cargo.to`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct FerryLoad {
    pub at: BuildingId,
    pub to: BuildingId,
    pub cargo: Cargo,
    pub since: u64,
}

/// [ferry-islands] Two ferry terminals in town joined by water: the
/// sailing between them (metres) and whether both have a linkspan for
/// a car ferry (large terminals).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FerryLink {
    pub a: BuildingId,
    pub b: BuildingId,
    pub metres: f32,
    pub cars: bool,
}

impl FerryLink {
    /// The other end, seen from `x` (one of its ends).
    pub fn other(&self, x: BuildingId) -> Option<BuildingId> {
        if self.a == x {
            Some(self.b)
        } else if self.b == x {
            Some(self.a)
        } else {
            None
        }
    }
}

/// [ferry-islands] Pallets a passenger boat takes across in its hold;
/// lorries per car ferry come off its car deck (`PortKind::car_deck`).
pub const HOLD_LOADS: usize = 2;
/// [ferry-islands] Of a car ferry's deck, the share kept for lorries to
/// the islands (the rest for cars).
pub const LORRY_LANES: u32 = 4;

/// [ferry-routes] Riders today on the runs from `from` to another
/// terminal (`to`) or to a town off the map (`town`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineRiders {
    pub from: BuildingId,
    pub to: Option<BuildingId>,
    pub town: Option<u8>,
    pub riders: u32,
}

/// [ferries] A resident heading for a terminal to take the ferry to a
/// town off the map for the day (`town`: index into the port's `remote`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DayTrip {
    pub citizen: crate::citizens::CitizenId,
    pub terminal: BuildingId,
    pub town: u8,
    /// Tick they set off; a trip that has not reached the pier in four
    /// hours is forgotten.
    pub since: u64,
}

impl Ports {
    /// [ferry-routes] Count `n` riders on a run from `from` to `to` (a
    /// terminal) or `town` (off the map).
    pub fn count_line_riders(&mut self, from: BuildingId, to: Option<BuildingId>, town: Option<u8>, n: u32) {
        match self.line_riders.iter_mut().find(|l| l.from == from && l.to == to && l.town == town) {
            Some(l) => l.riders += n,
            None => self.line_riders.push(LineRiders { from, to, town, riders: n }),
        }
    }

    pub fn port_of(&self, b: BuildingId) -> Option<&Port> {
        self.ports.values().find(|p| p.building == Some(b))
    }

    pub fn kind_of(&self, b: BuildingId) -> Option<PortKind> {
        self.port_of(b).map(|p| p.kind)
    }

    /// [r46-boats] The first of a line's two terminals: the one placed
    /// first, which a line is drawn from (`WaterLine::from`) and named for.
    pub fn first_of(&self, a: BuildingId, b: BuildingId) -> BuildingId {
        self.ports.values().filter_map(|p| p.building).find(|x| *x == a || *x == b).unwrap_or(a)
    }

    /// [dock-access] Ferry terminals whose boats run (on the water alone).
    pub fn sailing(&self, kind: PortKind) -> Vec<BuildingId> {
        self.ports.values().filter(|p| p.kind == kind && p.sails()).filter_map(|p| p.building).collect()
    }

    /// Working shipping ports' buildings.
    pub fn working(&self, kind: PortKind) -> Vec<BuildingId> {
        self.ports.values().filter(|p| p.kind == kind && p.works()).filter_map(|p| p.building).collect()
    }

    /// [ferries] Working ferry terminals with a ferry to a town off the
    /// map: the way in for visitors and commuters by water.
    pub fn remote_terminals(&self) -> Vec<BuildingId> {
        self.ports.values().filter(|p| p.kind.is_ferry() && p.works() && !p.remote.is_empty()).filter_map(|p| p.building).collect()
    }
}

/// [ferries] (D6) A ferry terminal's estimate before it is built
/// (`World::ferry_estimate`).
#[derive(Clone, Debug, PartialEq)]
pub struct FerryEstimate {
    /// Residents within 500 m of the pier with no other terminal nearer.
    pub near: u32,
    /// Towns off the map its water reaches, other terminals it would link.
    pub towns: u32,
    pub terminals: u32,
    /// Sailings, riders and cars a day; fares a day against upkeep.
    pub sailings: u32,
    pub riders: u32,
    pub cars: u32,
    pub fares: f32,
    pub upkeep: f32,
}

impl FerryEstimate {
    pub fn text(&self) -> String {
        if self.sailings == 0 {
            return format!("no ferries would run: its water reaches no other terminal and no town off the map ({} residents within 500 m)", self.near);
        }
        let cars = if self.cars > 0 { format!(" and {} cars", self.cars) } else { String::new() };
        format!("about {} riders{cars} a day on {} sailings ({} residents within 500 m and nearest to it; {} town{} off the map, {} other terminal{}): fares about {:.0} a day against {:.0} upkeep", self.riders, self.sailings, self.near, self.towns, if self.towns == 1 { "" } else { "s" }, self.terminals, if self.terminals == 1 { "" } else { "s" }, self.fares, self.upkeep)
    }
}

