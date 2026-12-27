//! [bike-parking] Where bikes are (`crate::bike_parking`): the racks worked
//! out from the city, every rider's bike followed from tick to tick, bike
//! and ride at the stops, and the bike parks the player places.

use super::*;
use slotmap::Key as _;
use crate::citizens::TripMode;
use crate::bike_parking::{rack_key, BikeParkSize, BikeRack, BikeSpot, RackKind, AT_DOOR, FETCH_AFTER_DAYS, LEFT_AFTER, MAX_WALK};

/// How often the racks are worked out again from the city, minutes.
const REFRESH_EVERY: u64 = 60;
/// A bike parked this close to where a trip starts can be taken (a few
/// minutes' walk back to it, as a driver walks to the car).
const BIKE_REACH: f32 = 350.0;
/// [bike-parking] A bike at home is to hand this close to home: the owner
/// pops back for it on the way (out to the shop round the corner on foot,
/// then off across town: 7,700 of 10,400 ride-length walks a day on
/// Harvey's city were bikes left at home, and the long walks left people
/// hungry, away from the kitchen, and some left town). [r19-rf] RF5 Not
/// for a trip home or a ride from where they stand (`home_bike_away`):
/// the bike appeared from nowhere. The door-only reach for every trip
/// cost attendance (54.0% -> 52.1%) and hunger (+13%) on Harvey's day-82
/// city, so trips out keep it until a trip can go by home for the bike.
const HOME_REACH: f32 = 600.0;
/// [QA3-5] A corner loop keeps this far from any other loop (a loop of six
/// is 4.5 m long).
const CORNER_CLEAR: f32 = 6.0;

impl World {
    /// [bike-parking] Work the racks out from the city: a building's own
    /// rack for its staff, pavement loops at shops and cafes and at their
    /// corners, racks at stops and stations (sized by kind), the player's
    /// bike parks. Bikes keep their places (by the racks' stable keys).
    pub fn refresh_bike_racks(&mut self) {
        crate::prof_scope!("refresh_bike_racks");
        let mut racks: BTreeMap<u64, BikeRack> = BTreeMap::new();
        let parks = self.vehicles.bikes.parks.clone();
        // Shop fronts, for the corner loops.
        let mut shop_fronts: HashMap<(i32, i32), Vec<Vec2>> = HashMap::new();
        // [r47-small] The ways into the metro stations: no bikes before them.
        let mut ways_in: Vec<(Vec2, Vec2, f32)> = Vec::new();
        for (bid, b) in &self.buildings {
            // [QA3-4] Racks once it is open: a bike park too, so none stand
            // in a tower still being pulled down or on a fenced site (it
            // used to have racks from the day it was placed, and 25 bikes
            // stood inside a 7-floor block under the wrecking ball).
            if !b.operating() {
                continue;
            }
            let Some(lot) = self.lots.get(b.lot) else { continue };
            // [r47-small] (Those on one lot share what stands before it: each had its own rack,
            // all at one spot, and the drawing slid them apart, some across a street.)
            let (id, on) = (bid.data().as_ffi(), b.lot.data().as_ffi());
            let front = lot.front_dir.normalize_or_zero();
            let along = (lot.front_edge[1] - lot.front_edge[0]).normalize_or(Vec2::new(-front.y, front.x));
            let width = lot.front_edge[0].distance(lot.front_edge[1]);
            let door = lot.entrance();
            // On the lot just inside its front edge, beside the door.
            let inside = |off: f32| door - front * 1.4 + along * off;
            // On the pavement's kerb side (the furniture strip).
            let kerb = |off: f32| door + front * (crate::zoning::SIDEWALK - 0.9) + along * off;
            if let Some(&size) = parks.get(&bid) {
                // A block of rows that fits the plot.
                let mid = (lot.corners[0] + lot.corners[1] + lot.corners[2] + lot.corners[3]) * 0.25;
                let axis = (lot.corners[1] - lot.corners[0]).normalize_or(along);
                let (row, cap, _) = crate::bike_parking::park_block(size, &lot.polygon, mid, axis, lot.width(), lot.depth());
                racks.insert(rack_key(6, id, 0), BikeRack { kind: RackKind::Park(size), pos: mid, along: axis, capacity: cap, used: 0, building: Some(bid), row });
                continue;
            }
            if let Some(r) = &b.rail {
                let cap = match r.kind {
                    crate::rail::RailFacility::Central => 90,
                    crate::rail::RailFacility::Station => 40,
                    _ => 0,
                };
                if cap > 0 {
                    racks.insert(rack_key(5, id, 0), BikeRack { kind: RackKind::Rail, pos: inside(width * 0.28), along, capacity: cap, used: 0, building: Some(bid), row: 0 });
                    continue;
                }
            }
            if b.metro {
                // [r47-small] A row on either side of the way in, no longer than the front of the
                // station. (Of two rows of 24 on one side the outer one stood on the street, at
                // nearly every station, and where a street comes in beside it both went across.)
                ways_in.push((door, door + front * crate::zoning::SIDEWALK, crate::bike_parking::WAY_IN - 0.5));
                let capacity = (((width * 0.5 - crate::bike_parking::WAY_IN) / crate::bike_parking::SLOT).max(0.0) as u16).min(crate::bike_parking::METRO_SIDE);
                let mid = crate::bike_parking::WAY_IN + capacity as f32 * crate::bike_parking::SLOT * 0.5;
                for (k, side) in [(1, 1.0f32), (3, -1.0)].into_iter().filter(|_| capacity >= 3) {
                    racks.insert(rack_key(5, id, k), BikeRack { kind: RackKind::Metro, pos: kerb(mid * side), along: along * side, capacity, used: 0, building: Some(bid), row: 0 });
                }
                continue;
            }
            if b.cable {
                racks.insert(rack_key(5, id, 2), BikeRack { kind: RackKind::Cable, pos: inside(width * 0.25), along, capacity: 12, used: 0, building: Some(bid), row: 0 });
                continue;
            }
            if b.land_use == LandUse::Residential || b.land_use == LandUse::Park {
                continue;
            }
            let shop = b.business().is_some_and(|z| !z.closed && z.kind.customers_per_job().is_some()) && b.land_use == LandUse::Commercial;
            if shop && lot.usable() {
                // Three loops (six bikes) a group; a wide front has two groups. For
                // each shop on the lot, that is, as far as they fit beside the door.
                let groups: &[f32] = if width > 16.0 { &[-0.3, 0.3] } else { &[0.3] };
                let most = ((width * 0.4 / crate::bike_parking::SLOT) as u16).max(6);
                for (k, off) in groups.iter().enumerate() {
                    let r = racks.entry(rack_key(2, on, k as u64)).or_insert(BikeRack { kind: RackKind::Loop, pos: kerb(width * off), along, capacity: 0, used: 0, building: Some(bid), row: 0 });
                    r.capacity = (r.capacity + 6).min(most);
                }
                shop_fronts.entry(((door.x / 64.0).floor() as i32, (door.y / 64.0).floor() as i32)).or_default().push(door);
            }
            // Staff racks: offices, works, schools and the city's buildings.
            let staff = b.jobs >= 4 && (!shop || b.jobs >= 30);
            if staff {
                let cap = (4 + b.jobs / 3).clamp(6, 80);
                let r = racks.entry(rack_key(1, on, 0)).or_insert(BikeRack { kind: RackKind::Building, pos: inside(-width * 0.3), along, capacity: 0, used: 0, building: Some(bid), row: 0 });
                // (Two rows at most, unless one of them alone needs more: the outer ones stand on the
                // sidewalk, or in the wall behind.)
                r.capacity = (r.capacity + cap).min(48).max(r.capacity).max(cap);
            }
        }
        // Loops at street corners by the shops: on the pavement in the
        // quarter the nearest shop front is in.
        for (i, node) in self.roads.nodes.iter().enumerate() {
            if node.level.abs() > 0.5 {
                continue;
            }
            let streets: Vec<&crate::roads::Segment> = node.segments.iter().map(|s| self.roads.segment(*s)).filter(|s| s.alive && s.is_street() && !s.bridge && !s.viaduct && !s.tunnel).collect();
            if streets.len() < 3 {
                continue;
            }
            let (cx, cy) = ((node.pos.x / 64.0).floor() as i32, (node.pos.y / 64.0).floor() as i32);
            let mut best: Option<(f32, Vec2)> = None;
            for x in cx - 1..=cx + 1 {
                for y in cy - 1..=cy + 1 {
                    for p in shop_fronts.get(&(x, y)).into_iter().flatten() {
                        let d = p.distance(node.pos);
                        if d < 40.0 && best.is_none_or(|b| d < b.0) {
                            best = Some((d, *p));
                        }
                    }
                }
            }
            let Some((_, shop)) = best else { continue };
            let hw = streets.iter().map(|s| s.half_width()).fold(0.0f32, f32::max);
            let dir = (shop - node.pos).normalize_or_zero();
            if dir == Vec2::ZERO {
                continue;
            }
            // Snap to the nearest diagonal between two of the streets.
            let mut angles: Vec<f32> = streets.iter().map(|s| {
                let other = if self.roads.node(s.a).pos.distance(node.pos) < 0.5 { s.b } else { s.a };
                let v = self.roads.node(other).pos - node.pos;
                v.y.atan2(v.x)
            }).collect();
            angles.sort_by(|a, b| a.total_cmp(b));
            let want = dir.y.atan2(dir.x);
            let mut corner = None;
            for k in 0..angles.len() {
                let a = angles[k];
                let b = if k + 1 < angles.len() { angles[k + 1] } else { angles[0] + std::f32::consts::TAU };
                let mut w = want;
                if w < a {
                    w += std::f32::consts::TAU;
                }
                if w >= a && w <= b && b - a > 0.6 {
                    let mid = (a + b) * 0.5;
                    let half = (b - a) * 0.5;
                    let r = (hw + crate::zoning::SIDEWALK * 0.55) / half.sin().max(0.35);
                    corner = Some((Vec2::new(mid.cos(), mid.sin()), r.min(hw + 9.0)));
                }
            }
            let Some((d, r)) = corner else { continue };
            // Back from the very corner, along the side of the shop.
            let pos = node.pos + d * r;
            // [QA3-5] Not on a shop's own loops (a corner loop by the
            // door of Midnight Ramen stood in them: twelve bikes in a heap).
            if racks.values().any(|o| matches!(o.kind, RackKind::Loop | RackKind::Corner) && o.pos.distance(pos) < CORNER_CLEAR) {
                continue;
            }
            racks.insert(rack_key(3, i as u64, 0), BikeRack { kind: RackKind::Corner, pos, along: Vec2::new(-d.y, d.x), capacity: 6, used: 0, building: None, row: 0 });
        }
        // Bus stops: a rack on the sidewalk by each stop (shared by the lines
        // that call there: bigger for more of them). [r46-tables] Ahead of it,
        // where the bus goes on to: behind it is where people stand in line for
        // the bus (`standing::stop_place`), and on one side of every street they
        // stood in the bikes.
        let mut stops: BTreeMap<(i32, i32), (Vec2, Vec2, u16)> = BTreeMap::new();
        for r in self.transit.routes.values() {
            for s in &r.stops {
                let Some(seg) = self.roads.segments.get(s.segment.0 as usize).filter(|g| g.alive) else { continue };
                let (a, b) = (self.roads.node(seg.a).pos, self.roads.node(seg.b).pos);
                let dir = (b - a).normalize_or_zero();
                if dir == Vec2::ZERO {
                    continue;
                }
                let n = Vec2::new(-dir.y, dir.x);
                let side = if (s.pos - a).dot(n) >= 0.0 { 1.0 } else { -1.0 };
                let on_line = a + dir * (s.pos - a).dot(dir);
                let pos = on_line + n * side * (seg.half_width() + crate::zoning::SIDEWALK * 0.6);
                let key = ((pos.x / 6.0).round() as i32, (pos.y / 6.0).round() as i32);
                // (Traffic keeps right.)
                let e = stops.entry(key).or_insert((pos, dir * side, 4));
                e.2 = (e.2 + 4).min(20);
            }
        }
        for ((x, y), (stop, ahead, cap)) in stops {
            let pos = stop + ahead * (crate::bike_parking::PAST_A_STOP + cap as f32 * crate::bike_parking::SLOT * 0.5);
            racks.insert(rack_key(4, x as u32 as u64, y as u32 as u64), BikeRack { kind: RackKind::BusStop, pos, along: ahead, capacity: cap, used: 0, building: None, row: 0 });
        }
        // [bike-parking] Street racks stand clear of what else is on the
        // pavement: footbridge stairs (and their landings) and bus stops.
        // One that would stand in the way slides along the kerb, or goes.
        // [r46-estates] And of the gates of the estates.
        // [r40-junction] (PT31-5) Nor on a street's asphalt (a junction
        // edit paved the corner they stood on): one there moves out to the
        // new curb first.
        let mut blocks = ways_in;
        for fb in &self.walk.footbridges {
            for i in 0..2 {
                blocks.push((fb.top[i], fb.foot[i], fb.width * 0.5 + 1.2));
                blocks.push((fb.foot[i], fb.foot[i], 2.5));
            }
        }
        for r in self.transit.routes.values() {
            for st in &r.stops {
                blocks.push((st.pos, st.pos, 3.5));
            }
        }
        blocks.extend(self.housing_gates().map(|g| g.apron()).map(|[a, b]| (a, b, 3.0)));
        let roads = &self.roads;
        // Asphalt counts only under the middle of the bikes (`stands_on`):
        // a shop's loops stand 0.9 m from the curb by design.
        // [r47-small] A stop's and a station's stand on the sidewalk all along, not in the
        // yards behind it where the street bends away, nor before a crosswalk.
        let on_walk = |q: Vec2| {
            let Some((s, _, p)) = roads.nearest_street(q) else { return false };
            let seg = roads.segment(s);
            let past_crosswalk = |n, other| {
                let at = roads.node(n).pos;
                let out = (roads.node(other).pos - at).normalize_or_zero();
                !crate::walk::is_junction(roads, n) || (q - at).dot(out) > crate::walk::crosswalk_setback(roads, n, s) + crate::walk::CROSSWALK_HALF + 0.5
            };
            p.distance(q) < seg.half_width() + crate::zoning::SIDEWALK && past_crosswalk(seg.a, seg.b) && past_crosswalk(seg.b, seg.a)
        };
        let clear = |r: &BikeRack| {
            let half = r.capacity as f32 * crate::bike_parking::SLOT * 0.5 + 0.4;
            let out = Vec2::new(-r.along.y, r.along.x);
            let street = r.kind.on_pavement();
            r.stands_on().all(|q| !roads.on_asphalt(q) && (!(street && r.kind.transit()) || on_walk(q)))
                && (!street
                    || (-2..=2).all(|i| {
                        (-1..=1).all(|j| {
                            let q = r.pos + r.along * (half * i as f32 * 0.5) + out * (j as f32 * 0.9);
                            blocks.iter().all(|(a, b, r)| crate::geom::project_on_segment(q, *a, *b).1.distance(q) > *r)
                        })
                    }))
        };
        // Out of the asphalt to the curb: on the pavement of the street
        // whose asphalt it is on, square out from its middle.
        let to_curb = |pos: Vec2| -> Vec2 {
            let Some(sid) = roads.asphalt_at(pos, -1.0, |_| false) else { return pos };
            let (a, b) = roads.segment_points(sid);
            let q = crate::geom::project_on_segment(pos, a, b).1;
            q + (pos - q).normalize_or(Vec2::new(-(b - a).y, (b - a).x).normalize_or_zero()) * (roads.segment(sid).half_width() + crate::zoning::SIDEWALK * 0.55)
        };
        // [r47-small] Nor does one stand in another. Those inside their lots have their places
        // first, then those of the stops and stations, the shops' and the corners'.
        let rank = |k: RackKind| match k {
            RackKind::Loop => 2,
            RackKind::Corner => 3,
            k => u8::from(k.on_pavement()),
        };
        let mut keys: Vec<(u8, u64)> = racks.iter().filter(|(_, r)| !matches!(r.kind, RackKind::Park(_))).map(|(k, r)| (rank(r.kind), *k)).collect();
        keys.sort_unstable();
        let cell = |p: Vec2| (p / 48.0).floor().as_ivec2();
        let mut stand: HashMap<glam::IVec2, Vec<BikeRack>> = HashMap::new();
        for (_, k) in keys {
            let r = racks[&k];
            let beside: Vec<BikeRack> = (-1..=1).flat_map(|x| (-1..=1).map(move |y| glam::IVec2::new(x, y))).filter_map(|o| stand.get(&(cell(r.pos) + o))).flatten().copied().collect();
            let clear = |r: &BikeRack| clear(r) && !beside.iter().any(|o| r.stands_in(o));
            if clear(&r) {
                stand.entry(cell(r.pos)).or_default().push(r);
                continue;
            }
            // [r47-small] Shorter where it does not fit whole; a stop's begins
            // beside the stop all the same, a station's beside its way in.
            let of = |capacity: u16| {
                let less = if r.kind.transit() { (r.capacity - capacity) as f32 * crate::bike_parking::SLOT * 0.5 } else { 0.0 };
                BikeRack { capacity, pos: r.pos - r.along * less, ..r }
            };
            let moved = [r.capacity, 24, 12, 8, 4].into_iter().filter(|&c| c <= r.capacity).map(of).find_map(|r| {
                [r.pos, to_curb(r.pos)].into_iter().flat_map(|p| [0.0f32, 2.5, -2.5, 5.0, -5.0, 7.5, -7.5].map(|d| BikeRack { pos: p + r.along * d, ..r })).find(|r| clear(r))
            });
            match moved {
                Some(m) => {
                    stand.entry(cell(m.pos)).or_default().push(m);
                    racks.insert(k, m)
                }
                None => racks.remove(&k),
            };
        }
        let bp = &mut self.vehicles.bikes;
        let old = std::mem::replace(&mut bp.racks, racks);
        // Where people stand goes by the racks as well.
        let ground = |racks: &BTreeMap<u64, BikeRack>| racks.values().map(|r| r.ground()).collect::<Vec<_>>();
        if ground(&old) != ground(&bp.racks) {
            self.peds.places.forget();
        }
        bp.reindex();
        bp.recount(&old);
        bp.refreshed = self.clock.tick.max(1);
    }

    /// [bike-parking] Each tick: a rider who set off has the bike along; a
    /// rider who stopped (indoors, on a bench, waiting for a ride without
    /// it on the rack) locks it up: at home in the building, else at the
    /// best rack with room near the door, else the next one further (a
    /// little walk back, a little pain), else to a pole.
    pub(in crate::world) fn step_bikes(&mut self) {
        crate::prof_scope!("step_bikes");
        if self.vehicles.bikes.disabled {
            return;
        }
        let tick = self.clock.tick;
        // After a load the saved racks are indexed as they were (so a loaded
        // game goes on as the saved one would); they are worked out again
        // on the hour, at :47.
        if !self.vehicles.bikes.indexed() && !self.vehicles.bikes.racks.is_empty() {
            self.vehicles.bikes.reindex();
        }
        if self.vehicles.bikes.racks.is_empty() && self.vehicles.bikes.refreshed == 0 || tick % REFRESH_EVERY == 47 {
            self.refresh_bike_racks();
        }
        let mut notes: Vec<(CitizenId, f32, Option<&'static str>)> = Vec::new();
        let bp = &mut self.vehicles.bikes;
        // [r44-tick] (Each one's own bike is the only one its turn changes.)
        let mut away: slotmap::SecondaryMap<CitizenId, crate::bike_parking::ParkedBike> = slotmap::SecondaryMap::with_capacity(self.citizens.capacity());
        away.extend(bp.bikes.iter().map(|(&id, &b)| (id, b)));
        for (id, c) in &self.citizens {
            let entry = away.get(id).copied();
            if !c.owns_bike {
                if entry.is_some() {
                    bp.home(id);
                }
                continue;
            }
            let riding = c.mode == TravelMode::Bike && matches!(c.activity, Activity::Traveling { .. });
            let carried = c.transit.is_some_and(|t| t.bike);
            let along = matches!(entry, Some(e) if e.at == BikeSpot::Along);
            if riding || (carried && c.activity.is_traveling()) {
                if !along {
                    bp.take(id, tick);
                }
                continue;
            }
            if !along {
                // [r19-rf] RF6 Home with the bike left in town (at work,
                // at a venue, at a park after a lift or a ride home by
                // metro or taxi): it comes home with them now, as the
                // midnight round does (`daily_bikes`), not a day later.
                // People did the next day on foot with the bike "locked at
                // Lounge Voltage (18 h ago)". A bike and ride bike at a
                // station's rack waits there for the way back, as before.
                let home_now = c.home.is_some() && (c.inside == c.home || matches!(c.activity, Activity::AtHome));
                if home_now {
                    if let Some(e) = entry {
                        let at_transit = matches!(e.at, BikeSpot::Rack(k) if bp.racks.get(&k).is_some_and(|r| r.kind.transit()));
                        if !at_transit {
                            bp.home(id);
                            bp.today.fetched += 1;
                        }
                    }
                }
                continue;
            }
            // With the bike and not moving on: lock it up, unless still on
            // the way somewhere (wheeling it, or off a bus and walking on).
            let waiting_with_bike = carried && matches!(c.activity, Activity::Waiting { .. });
            if waiting_with_bike || c.activity.is_traveling() {
                continue;
            }
            let home = c.home.filter(|h| c.inside == Some(*h) || matches!(c.activity, Activity::AtHome));
            if home.is_some() {
                bp.home(id);
                continue;
            }
            let at = c.pos;
            let dest = c.inside;
            let waiting = matches!(c.activity, Activity::Waiting { .. });
            let lot_of = |b: Option<BuildingId>| b.and_then(|b| self.buildings.get(b)).map(|b| b.lot);
            let lot = lot_of(dest);
            // The best rack with room: the destination's own first, the
            // transit racks for someone waiting for a ride, then nearest.
            let pick = bp
                .near(at, MAX_WALK)
                .into_iter()
                .filter(|(_, r, _)| r.free() > 0)
                .map(|(k, r, d)| {
                    let own = lot.is_some() && lot_of(r.building) == lot;
                    let score = d - if own { 25.0 } else { 0.0 } - if waiting && r.kind.transit() { 20.0 } else { 0.0 } - if matches!(r.kind, RackKind::Park(_)) { 6.0 } else { 0.0 };
                    (k, d, score)
                })
                .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
            match pick {
                Some((k, d, _)) => {
                    bp.lock_at(id, k, tick);
                    bp.today.parked += 1;
                    if waiting {
                        bp.today.park_ride += 1;
                    }
                    if d > AT_DOOR {
                        bp.today.walked += 1;
                        // A bad half-hour is 30 minutes; walking back costs a
                        // couple of minutes either way.
                        notes.push((id, (d / 80.0) / 30.0 * 2.0, Some("The racks by the door were full. Left the bike down the street.")));
                    }
                }
                None => {
                    // A lamp post or a railing a step to the side.
                    let off = Vec2::new(crate::hash::mix01(id.data().as_ffi(), 3) - 0.5, crate::hash::mix01(id.data().as_ffi(), 5) - 0.5) * 3.0;
                    bp.lock_to_pole(id, at + off, tick);
                    bp.today.no_rack += 1;
                    notes.push((id, 0.12, Some("No room at any bike rack. Locked it to a lamp post.")));
                }
            }
        }
        for (id, pain, thought) in notes {
            if let Some(c) = self.citizens.get_mut(id) {
                let slot = &mut c.commute.pain[TripMode::Bike.index()];
                *slot = (*slot + pain).min(4.0);
                if let Some(t) = thought {
                    if c.thought.is_empty() || !c.activity.is_traveling() {
                        c.thought = t.to_string();
                    }
                }
            }
        }
    }

    /// [bike-parking] Midnight: bikes away for days are fetched home, bikes
    /// left over a day are counted (untidy), gone owners' bikes go, the
    /// city pays for its bike parks.
    pub(super) fn daily_bikes(&mut self) {
        let tick = self.clock.tick;
        let buildings = &self.buildings;
        self.vehicles.bikes.parks.retain(|b, _| buildings.contains_key(*b));
        let parks: Vec<(BuildingId, f32)> = self.vehicles.bikes.parks.iter().map(|(b, s)| (*b, s.upkeep_per_day())).collect();
        for (b, upkeep) in parks {
            self.economy.debit_item(Flow::ServiceUpkeep, upkeep, Item::Building(b));
        }
        let gone: Vec<CitizenId> = self.vehicles.bikes.bikes.keys().copied().filter(|id| !self.citizens.get(*id).is_some_and(|c| c.owns_bike)).collect();
        let bp = &mut self.vehicles.bikes;
        for id in gone {
            bp.home(id);
        }
        let mut left = 0;
        let mut fetch = Vec::new();
        let citizens = &self.citizens;
        for (id, b) in &bp.bikes {
            if b.at == BikeSpot::Along {
                continue;
            }
            let age = tick.saturating_sub(b.since);
            // Home for the night with the bike left in town (at work, at
            // the shops): it came home with them on foot, wheeled or on
            // the bus's rack, as people do (only a bike and ride rider's
            // bike waits at the station for the way back).
            let at_transit = matches!(b.at, BikeSpot::Rack(k) if bp.racks.get(&k).is_some_and(|r| r.kind.transit()));
            let home_tonight = citizens.get(*id).is_some_and(|c| c.home.is_some() && (c.inside == c.home || matches!(c.activity, Activity::AtHome)));
            if age >= FETCH_AFTER_DAYS * 1440 || (home_tonight && !at_transit) {
                fetch.push(*id);
            } else if age >= LEFT_AFTER {
                left += 1;
            }
        }
        for id in &fetch {
            bp.home(*id);
        }
        bp.today.fetched += fetch.len() as u32;
        bp.today.left = left;
        bp.yesterday = std::mem::take(&mut bp.today);
    }

    /// [bike-parking] Whether this citizen's bike is where a trip from
    /// `from` starts: with them, at home when they set off from home, or
    /// locked within reach.
    pub fn bike_here(&self, id: CitizenId, from: Vec2) -> bool {
        let Some(c) = self.citizens.get(id) else { return false };
        if !c.owns_bike {
            return false;
        }
        if self.vehicles.bikes.disabled {
            return true;
        }
        match self.vehicles.bikes.bikes.get(&id).map(|b| b.at) {
            None => {
                let Some(h) = c.home else { return true };
                c.inside == Some(h) || matches!(c.activity, Activity::AtHome) || self.building_entrance(h).is_none_or(|e| e.distance(from) < HOME_REACH)
            }
            Some(BikeSpot::Along) => true,
            Some(BikeSpot::Rack(k)) => self.vehicles.bikes.racks.get(&k).is_none_or(|r| r.pos.distance(from) < BIKE_REACH),
            Some(BikeSpot::Pole(p)) => p.distance(from) < BIKE_REACH,
        }
    }

    /// [r19-rf] RF5 The bike is at home and the owner is away from it,
    /// further than the home door from `from`: `bike_here` counts it (the
    /// owner pops back for it on a trip out), but a trip home or a ride
    /// from where they stand cannot have it.
    pub fn home_bike_away(&self, id: CitizenId, from: Vec2) -> bool {
        let Some(c) = self.citizens.get(id).filter(|c| c.owns_bike) else { return false };
        if self.vehicles.bikes.disabled || self.vehicles.bikes.bikes.contains_key(&id) {
            return false;
        }
        let Some(h) = c.home else { return false };
        if c.inside == Some(h) || matches!(c.activity, Activity::AtHome) {
            return false;
        }
        self.building_entrance(h).is_some_and(|e| e.distance(from) >= super::cars::BIKE_AT_HOME_DOOR)
    }

    /// [bike-parking] The bike is locked up near `from`, away from home
    /// (left at the station this morning, at work, at the shops): the rider
    /// takes it on, even for a short hop.
    pub fn bike_waiting_here(&self, id: CitizenId, from: Vec2) -> bool {
        self.citizens.get(id).is_some_and(|c| c.owns_bike) && self.vehicles.bikes.parked_pos(id).is_some_and(|p| p.distance(from) < BIKE_REACH)
    }

    /// [bike-parking] Where this citizen's bike is, in words, for the
    /// person pane (None: no bike).
    pub fn bike_whereabouts(&self, id: CitizenId) -> Option<String> {
        let c = self.citizens.get(id)?;
        if !c.owns_bike {
            return None;
        }
        let bp = &self.vehicles.bikes;
        let since = |t: u64| {
            let m = self.clock.tick.saturating_sub(t);
            if m < 90 { format!("{m} min") } else if m < 2880 { format!("{} h", m / 60) } else { format!("{} days", m / 1440) }
        };
        Some(match bp.bikes.get(&id) {
            // [r19-follow] Without a home it goes where they go.
            None if c.home.is_none() => "with them".to_string(),
            None => "at home".to_string(),
            Some(b) => match b.at {
                BikeSpot::Along if c.transit.is_some_and(|t| t.bike) => "on the bus's front rack".to_string(),
                BikeSpot::Along if c.mode == TravelMode::Bike && c.activity.is_traveling() => "riding it".to_string(),
                BikeSpot::Along => "with them".to_string(),
                BikeSpot::Rack(k) => match bp.racks.get(&k) {
                    Some(r) => {
                        let at = r.building.and_then(|b| self.buildings.get(b)).map(|b| format!(" at {}", b.name)).unwrap_or_default();
                        format!("locked at the {}{at} ({} ago)", r.kind.label(), since(b.since))
                    }
                    None => "locked up in town".to_string(),
                },
                BikeSpot::Pole(_) => format!("locked to a lamp post (no rack free, {} ago)", since(b.since)),
            },
        })
    }

    /// [bike-parking] The racks that belong to building `b` (its own, its
    /// loops out front, its station racks, the bike park itself). [r47-small]
    /// Where people work, also those it shares with the others on its lot.
    pub fn bike_racks_of(&self, b: BuildingId) -> Vec<BikeRack> {
        let lot = self.buildings.get(b).filter(|b| b.jobs > 0).map(|b| b.lot);
        let shared = |o: BuildingId| lot.is_some() && self.buildings.get(o).map(|o| o.lot) == lot;
        self.vehicles.bikes.racks.values().filter(|r| r.building.is_some_and(|o| o == b || shared(o))).copied().collect()
    }

    /// [bike-parking] Put down a public bike park (Build, Transit): on any
    /// lot, buying out what grew there; its racks fill the plot.
    pub fn build_bike_park(&mut self, lot_id: LotId, size: BikeParkSize) -> Result<BuildingId, String> {
        let what = crate::services::Placeable::BikePark(size);
        if let Some(problem) = self.placement_problem(what, lot_id) {
            return Err(problem);
        }
        let cost = size.cost();
        if self.economy.treasury < cost {
            return Err(format!("the treasury has {:.0}; {} costs {:.0}", self.economy.treasury, crate::names::a(size.label()), cost));
        }
        self.take_over_lot(lot_id, size.label())?;
        self.take_for_city(lot_id);
        self.economy.debit_item(Flow::Construction, cost, Item::Named(size.label().to_string()));
        let n = self.fresh_seed() % 90 + 1;
        let name = match size {
            BikeParkSize::Small => format!("Bike Park {n}"),
            BikeParkSize::Large => format!("Bike Station {n}"),
        };
        let id = self.place_special(lot_id, name, 1, 0, |b| {
            b.tier = Tier::Mid;
            b.floors = 0;
            // The city's own ground (a road does not buy it out).
            b.city_parking = true;
            b.land_use = LandUse::Commercial;
        });
        self.vehicles.bikes.parks.insert(id, size);
        // [QA3-4] It goes up as a building site, after what stood is
        // cleared ([r19-civic]); its racks come with its opening.
        self.start_civic_site(id);
        self.refresh_bike_racks();
        Ok(id)
    }
}

/// [bike-parking] Bike and ride only when the stop is further than this
/// (a shorter way is walked).
pub(crate) const PARK_RIDE_MIN: f32 = 200.0;

impl World {
    /// [bike-parking] Bike and ride is on offer (not with bike parking off).
    pub(crate) fn park_ride_on(&self) -> bool {
        !self.vehicles.bikes.disabled
    }
}

impl World {
    /// [bike-parking] Bike and ride: ride to the stop or station, lock the
    /// bike at its rack (`step_bikes`, on arrival), wait for the ride. The
    /// bike stays for the way back (`bike_waiting_here`).
    /// [r40-people] False when the stop is over open water from here.
    pub(in crate::world) fn bike_and_ride(&mut self, id: CitizenId, stop: Vec2, leg: TransitLeg, target: BuildingId, purpose: Purpose, count: bool) -> bool {
        let from_node = self.origin_for(id).map(|o| o.2);
        let to_node = self.roads.nearest_where(stop, |s| s.is_street() && !s.fronts_nothing()).map(|(sid, t, _)| self.roads.nearest_endpoint(sid, t));
        let streets = from_node.zip(to_node).and_then(|(a, b)| self.bike_route(a, b).or_else(|| self.roads.foot_path(a, b)));
        if !self.walk_to_transit(id, stop, leg, target, purpose, count) {
            return false;
        }
        let Some(nodes) = streets.filter(|n| n.len() >= 2) else { return true };
        if !matches!(self.citizens[id].activity, Activity::Traveling { purpose: Purpose::ToStop, .. }) {
            return true;
        }
        let Some(path) = self.street_path(&nodes, TravelMode::Bike, self.citizens[id].pos, stop) else { return true };
        let c = &mut self.citizens[id];
        c.mode = TravelMode::Bike;
        if let Activity::Traveling { path: p, idx, .. } = &mut c.activity {
            *p = path;
            *idx = 0;
        }
        true
    }
}
