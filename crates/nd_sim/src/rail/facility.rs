//! Rail facilities (stations, the central station, freight yards) and how
//! they link to the track and the streets.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RailFacility {
    Station,
    FreightYard,
    /// [subway] The city's main station: intercity platforms, a metro
    /// station and a bus terminal under one grand roof.
    Central,
}

impl RailFacility {
    pub const ALL: [RailFacility; 3] = [RailFacility::Station, RailFacility::FreightYard, RailFacility::Central];

    /// [r37-app] (audit 11) The one key the remote API, the tools and
    /// `Placeable::parse` use for it.
    pub fn key(self) -> &'static str {
        match self {
            RailFacility::Station => "station",
            RailFacility::FreightYard => "freight_yard",
            RailFacility::Central => "central_station",
        }
    }

    /// [r37-app] (audit 11) The key back, with its aliases.
    pub fn from_key(s: &str) -> Option<RailFacility> {
        match s.trim().to_ascii_lowercase().as_str() {
            "station" => Some(RailFacility::Station),
            "freight_yard" | "yard" => Some(RailFacility::FreightYard),
            "central_station" | "central" | "main_station" => Some(RailFacility::Central),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RailFacility::Station => "railway station",
            RailFacility::FreightYard => "freight yard",
            RailFacility::Central => "Central Station",
        }
    }

    /// Passenger trains call here.
    pub fn is_passenger(self) -> bool {
        matches!(self, RailFacility::Station | RailFacility::Central)
    }

    /// Length of the platform (or apron) along the track.
    pub fn platform_length(self) -> f32 {
        match self {
            RailFacility::Station => STATION_PLATFORM,
            RailFacility::FreightYard => YARD_APRON,
            RailFacility::Central => CENTRAL_PLATFORM,
        }
    }

    /// How far people walk to it to take a train.
    pub fn reach(self) -> f32 {
        match self {
            RailFacility::Central => CENTRAL_REACH,
            _ => RAIL_REACH,
        }
    }

    pub fn cost(self) -> f32 {
        match self {
            RailFacility::Station => STATION_COST,
            RailFacility::FreightYard => YARD_COST,
            RailFacility::Central => CENTRAL_COST,
        }
    }

    pub fn upkeep_per_day(self) -> f32 {
        match self {
            RailFacility::Station => STATION_UPKEEP_PER_DAY,
            RailFacility::FreightYard => YARD_UPKEEP_PER_DAY,
            RailFacility::Central => CENTRAL_UPKEEP_PER_DAY,
        }
    }

    pub fn jobs(self) -> u16 {
        match self {
            RailFacility::Station => STATION_JOBS,
            RailFacility::FreightYard => YARD_JOBS,
            RailFacility::Central => CENTRAL_JOBS,
        }
    }
}

/// How a building sits on the railway: the track beside it and the
/// platform or apron along that track, on the building's side.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RailLink {
    pub kind: RailFacility,
    pub segment: SegmentId,
    /// Platform ends in world coordinates, parallel to the track.
    pub platform: [Vec2; 2],
    /// +1 or -1: which side of the track (relative to its a->b direction).
    pub side: f32,
    /// Whether the track beside it reaches the rest of the railway, and the
    /// building's street reaches the city. Nothing runs until both do.
    #[serde(default)]
    pub rail_connected: bool,
    #[serde(default)]
    pub road_connected: bool,
    /// [sweep-sim] The street stub reaches the city over streets or paths:
    /// enough for a passenger station (people walk in), not for a yard.
    #[serde(default)]
    pub walk_connected: bool,
    /// [r41-rail] The track beside it is a double-track line: the platform
    /// is along the near track.
    #[serde(default)]
    pub double: bool,
    /// [r41-rail] A station on a double-track line with room for a second
    /// platform along the far track (across the line, over a footbridge):
    /// trains each way call at their own platform. Without one, trains
    /// from the far track cross over to the near one to call.
    #[serde(default)]
    pub far_platform: bool,
    /// [r41-rail] (fix pass) A freight yard's loading track (siding 1,
    /// `yard_siding`): where its turnouts are, in meters along the platform
    /// from `platform[0]` (the first below 0, the second past the platform's
    /// length). It runs on past the yard's lot along the rail corridor over
    /// clear ground, as far as the longest freight train needs
    /// (`yard_room`). `None`: inside the lot, as the other sidings.
    #[serde(default)]
    pub loading: Option<[f32; 2]>,
    /// [r41-rail] (fix pass) An island station's near track: over how many
    /// meters past each end of the platform it eases back to its place
    /// (`island_bend`): up to [`TRACK_BLEND`](super::TRACK_BLEND), as long as
    /// the bent track keeps off the lots there (`island_room`). Zero: no
    /// room for it, no island.
    #[serde(default)]
    pub island_ease: [f32; 2],
}

impl RailLink {
    pub fn works(&self) -> bool {
        self.rail_connected && (self.road_connected || (self.kind.is_passenger() && self.walk_connected))
    }

    /// [sweep-sim] Working, but reached on foot only (no road yet).
    pub fn walk_only(&self) -> bool {
        self.works() && !self.road_connected
    }
}

/// A station or yard placed as a piece, Cities Skylines style: a stretch of
/// track along one side, a stretch of street along the other. Set down
/// beside existing track or street it fuses to them; otherwise the stubs
/// are laid for the player to join up.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Facility {
    pub kind: RailFacility,
    pub center: Vec2,
    /// Unit direction of the track side; the rail lies on `perp(along)`.
    pub along: Vec2,
    pub building: Option<BuildingId>,
    #[serde(default)]
    pub lot: Option<crate::zoning::LotId>,
}

impl Facility {
    /// Footprint along the track and across, in metres.
    pub fn size(kind: RailFacility) -> (f32, f32) {
        match kind {
            RailFacility::Station => (64.0, 28.0),
            RailFacility::FreightYard => (110.0, 56.0),
            RailFacility::Central => (150.0, 64.0),
        }
    }

    /// Towards the rail side.
    pub fn inward(&self) -> Vec2 {
        Vec2::new(-self.along.y, self.along.x)
    }

    /// Corners as the lot code expects them: front-left, front-right,
    /// back-right, back-left, with the street side as the front.
    pub fn corners(&self) -> [Vec2; 4] {
        let (w, d) = Self::size(self.kind);
        let a = self.along;
        let n = self.inward();
        let c = self.center;
        [c - a * (w * 0.5) - n * (d * 0.5), c + a * (w * 0.5) - n * (d * 0.5), c + a * (w * 0.5) + n * (d * 0.5), c - a * (w * 0.5) + n * (d * 0.5)]
    }

    pub fn footprint(&self) -> Vec<Vec2> {
        self.corners().to_vec()
    }

    /// Centreline of the track stub along the rail side.
    pub fn rail_line(&self) -> [Vec2; 2] {
        let (w, d) = Self::size(self.kind);
        let off = self.inward() * (d * 0.5 + RAIL_GAP);
        [self.center + off - self.along * (w * 0.5 + STUB_LEAD), self.center + off + self.along * (w * 0.5 + STUB_LEAD)]
    }

    /// Centreline of the street stub along the road side.
    pub fn road_line(&self) -> [Vec2; 2] {
        let (w, d) = Self::size(self.kind);
        let off = -self.inward() * (d * 0.5 + ROAD_GAP);
        [self.center + off - self.along * (w * 0.5 + STUB_LEAD), self.center + off + self.along * (w * 0.5 + STUB_LEAD)]
    }

    /// Midpoint of the street-side edge: the building's entrance.
    pub fn front_mid(&self) -> Vec2 {
        let (_, d) = Self::size(self.kind);
        self.center - self.inward() * (d * 0.5)
    }

    pub fn rail_mid(&self) -> Vec2 {
        let (_, d) = Self::size(self.kind);
        self.center + self.inward() * (d * 0.5)
    }

    /// Where a facility of `kind` would go for a click at `p`: aligned and
    /// shifted onto track within reach, else onto a street, else free.
    /// Returns the facility and whether the rail and road sides fuse to
    /// something already there.
    pub fn plan(kind: RailFacility, p: Vec2, roads: &RoadNetwork) -> (Facility, bool, bool) {
        let (_, d) = Self::size(kind);
        let mut f = Facility { kind, center: p, along: Vec2::X, building: None, lot: None };
        let mut rail_fused = false;
        let mut road_fused = false;
        if let Some((sid, _, q)) = roads.nearest_rail(p).filter(|(_, _, q)| q.distance(p) <= FUSE_RAIL) {
            let (a, b) = roads.segment_points(sid);
            let dir = (b - a).normalize_or_zero();
            let n = Vec2::new(-dir.y, dir.x);
            // The building sits on the click's side of the track, with the
            // rail on its inward side.
            let side = if (p - q).dot(n) >= 0.0 { 1.0 } else { -1.0 };
            // inward must point from the building to the track: -side * n.
            let inward = -n * side;
            f.along = Vec2::new(inward.y, -inward.x);
            f.center = q + n * side * (d * 0.5 + RAIL_GAP);
            rail_fused = true;
        } else if let Some((sid, _, q)) = roads.nearest_street(p).filter(|(_, _, q)| q.distance(p) <= FUSE_ROAD) {
            let (a, b) = roads.segment_points(sid);
            let dir = (b - a).normalize_or_zero();
            let n = Vec2::new(-dir.y, dir.x);
            let side = if (p - q).dot(n) >= 0.0 { 1.0 } else { -1.0 };
            // The street is on the outward (front) side: inward points away from it.
            let inward = n * side;
            f.along = Vec2::new(inward.y, -inward.x);
            let hw = roads.segment(sid).half_width();
            f.center = q + n * side * (hw + crate::zoning::SIDEWALK + d * 0.5);
            road_fused = true;
        } else if let Some((sid, _, _)) = roads.nearest_street(p).filter(|(_, _, q)| q.distance(p) <= 160.0) {
            // Free-standing, but square to the nearest street for tidiness.
            let (a, b) = roads.segment_points(sid);
            f.along = (b - a).normalize_or_zero();
        }
        if rail_fused {
            // A street already along the road side counts too.
            let mid = f.front_mid() - f.inward() * ROAD_GAP;
            if fuses_to_street(roads, mid) {
                road_fused = true;
            }
        }
        (f, rail_fused, road_fused)
    }
}

impl RailLink {
    /// The track beside a lot, if any comes within reach and runs along the
    /// lot's street frontage (track on one side, road on the other), with a
    /// platform of `length` centered on the lot.
    /// [sc-street] A station's platform (105 m, longer than its 64 m lot)
    /// runs on past the lot only over clear ground beside the track: not
    /// into `others` (the lots around it), not over a way crossing or
    /// joining the track at grade (a level crossing, a path), and no
    /// further than the station's own track stub (`STUB_LEAD` past the
    /// lot). Where it cannot run the full length it is as long as there is
    /// room for, on its own lot at least.
    pub fn beside(roads: &RoadNetwork, polygon: &[Vec2], center: Vec2, front: [Vec2; 2], kind: RailFacility, length: f32, others: &[&[Vec2]]) -> Option<RailLink> {
        let front_dir = (front[1] - front[0]).normalize_or_zero();
        let n = polygon.len();
        let mut samples: Vec<Vec2> = polygon.to_vec();
        for i in 0..n {
            samples.push((polygon[i] + polygon[(i + 1) % n]) * 0.5);
        }
        let mut best: Option<(f32, SegmentId)> = None;
        for p in &samples {
            if let Some((sid, _, q)) = roads.nearest_rail(*p) {
                let d = p.distance(q);
                let (a, b) = roads.segment_points(sid);
                let dir = (b - a).normalize_or_zero();
                let skew = dir.dot(front_dir).abs().clamp(0.0, 1.0).acos();
                if d <= STATION_REACH && skew <= PLATFORM_SKEW && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, sid));
                }
            }
        }
        let (_, segment) = best?;
        let (a, b) = roads.segment_points(segment);
        let seg_len = a.distance(b).max(1.0);
        let d = (b - a) / seg_len;
        let right = Vec2::new(-d.y, d.x);
        let (_, q) = project_on_segment(center, a, b);
        let side = if (center - q).dot(right) >= 0.0 { 1.0 } else { -1.0 };
        // The platform may run on along the straight the segment is part
        // of: track is split wherever anything joins or crosses it, and a
        // long platform (the Central Station's) must not be cut to one
        // short piece of it.
        let (lo, hi) = straight_run(roads, segment);
        let t = (center - a).dot(d);
        // [r41-rail] Along the near track of a double line.
        let double = roads.segment(segment).tracks() == 2;
        let off = right * side * (RAIL_HALF_WIDTH + 1.4 + if double { super::TRACK_OFFSET } else { 0.0 });
        let station = kind == RailFacility::Station;
        let (lo, hi) = if station { station_room(roads, polygon, others, a, d, off, (lo, hi)) } else { (lo, hi) };
        let half = (length * 0.5).min((hi - lo) * if station { 0.5 } else { 0.45 });
        let mid_t = mid_along(t, lo, hi, half);
        let mid = a + d * mid_t;
        // The piece of track beside the platform's middle, which is what
        // trains route to and turn at (`plan_train_route`).
        let segment = roads.nearest_rail(mid).filter(|(_, _, q)| q.distance(mid) < 1.0).map_or(segment, |(sid, _, _)| sid);
        let far_platform = double && kind.is_passenger() && far_room(roads, others, mid, d, -right * side, half);
        let island_ease = if double && kind.is_passenger() && !far_platform { island_room(roads, others, mid, d, right * side, half) } else { [0.0; 2] };
        let loading = (kind == RailFacility::FreightYard).then(|| yard_room(roads, polygon, others, a + d * (mid_t - half) + off, d, right * side, 2.0 * half, (lo - (mid_t - half), hi - (mid_t - half)), double));
        Some(RailLink { kind, segment, platform: [mid - d * half + off, mid + d * half + off], side, rail_connected: false, road_connected: false, walk_connected: false, double, far_platform, loading, island_ease })
    }

    /// [r41-rail] The far platform's line (as `platform` is the near one's),
    /// when it has one.
    pub fn far_line(&self) -> Option<[Vec2; 2]> {
        if !self.far_platform {
            return None;
        }
        let along = self.along();
        let out = Vec2::new(-along.y, along.x) * self.side;
        // From the near platform's line across both tracks to the far one's.
        let across = 2.0 * (RAIL_HALF_WIDTH + 1.4 + super::TRACK_OFFSET);
        Some([self.platform[0] - out * across, self.platform[1] - out * across])
    }

    pub fn centre(&self) -> Vec2 {
        (self.platform[0] + self.platform[1]) * 0.5
    }

    /// [r41-rail] (second pass) A station on a double line with no room
    /// across it for a far platform (dc2's Clinic Station: lots right up to
    /// the line): an island platform between the two tracks instead of the
    /// near one, the near track bent out around it (`island_bend`), reached
    /// over a footbridge from the station. Trains each way call at it from
    /// their own track, and nobody walks over a running track.
    /// [r41-rail] (fix pass) Only where the bent track has room past the
    /// platform's ends (`island_ease`).
    pub fn island(&self) -> bool {
        self.double && self.kind.is_passenger() && !self.far_platform && self.island_ease.iter().all(|e| *e > 0.0)
    }

    /// [r41-rail] (second pass) Unit way from the track to the building
    /// (from the line's center to the near track on a double line).
    pub fn out(&self) -> Vec2 {
        let along = self.along();
        Vec2::new(-along.y, along.x) * self.side
    }

    /// [r41-rail] (second pass) The line's center beside the platform's
    /// ends (on a double line; the track's center on a single one).
    pub fn line_ends(&self) -> [Vec2; 2] {
        let back = RAIL_HALF_WIDTH + 1.4 + if self.double { super::TRACK_OFFSET } else { 0.0 };
        let out = self.out();
        [self.platform[0] - out * back, self.platform[1] - out * back]
    }

    /// [r41-rail] (second pass) An island station's near track, bent out
    /// by [`ISLAND_SHIFT`] along the platform (`RoadNetwork::rail_bends`).
    /// [r41-rail] (fix pass) Along the line as laid (`line_walk`: around a
    /// curve past the platform's ends), easing over `island_ease`.
    pub fn island_bend(&self, roads: &RoadNetwork) -> Option<super::TrackBend> {
        if !self.island() {
            return None;
        }
        let [a, b] = self.line_ends();
        let d = self.along();
        let [e0, e1] = self.island_ease;
        let mut back = super::line_walk(roads, a, -d, e0, 2.0);
        back.reverse();
        let lo = crate::geom::path_length(&back);
        let ahead = super::line_walk(roads, a, d, a.distance(b) + e1, 2.0);
        let line: Vec<Vec2> = back.into_iter().chain(ahead.into_iter().skip(1)).collect();
        let hi = super::project_on_poly(&line, b).map_or(lo, |(s, _)| s);
        Some(super::TrackBend { line, lo, hi, side: self.out(), shift: ISLAND_SHIFT })
    }

    /// [r41-rail] (second pass) The island platform's middle line (`out`
    /// from the line's center by `ISLAND_MID`), when it has one.
    pub fn island_line(&self) -> Option<[Vec2; 2]> {
        let [a, b] = self.line_ends();
        let out = self.out();
        self.island().then(|| [a + out * ISLAND_MID, b + out * ISLAND_MID])
    }

    /// [r45-crowd] The middle line of the platform its passengers wait on:
    /// the island between the tracks, or the one beside the station.
    pub fn waiting_line(&self) -> [Vec2; 2] {
        self.island_line().unwrap_or(self.platform)
    }

    /// [r41-rail] (second pass) A freight yard's siding `k` (1 nearest the
    /// line), as the yard is laid: off the track beside it (the near track
    /// of a double line) at each end of the yard, `YARD_SIDING_SPACING`
    /// apart, its turnouts kept to the lot's length along the track (`lot`:
    /// its outline). [r41-rail] (fix pass) Siding 1, the loading track, runs
    /// on to the turnouts `loading` gives (past the lot over clear ground),
    /// easing out over [`YARD_RAMP`]. The yard draws its sidings from this
    /// (`nd_procgen::buildings::rail`), and freight trains calling there run
    /// through siding 1 (`loading_track`).
    pub fn yard_siding(&self, k: usize, lot: &[Vec2]) -> Vec<Vec2> {
        let [pa, pb] = self.platform;
        let along = self.along();
        let out = self.out();
        let length = pa.distance(pb);
        let main = -(RAIL_HALF_WIDTH + 1.4);
        let off = main + YARD_SIDING_SPACING * k as f32;
        let (s0, s1) = match self.loading {
            Some([s0, s1]) if k == 1 => (s0, s1),
            _ => yard_in_lot(k, length, lot.iter().map(|p| (*p - pa).dot(along)).fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)))),
        };
        // Out to the siding's line over the ramp at each end.
        let f0 = (s0 + YARD_RAMP).min(0.0);
        let f1 = (s1 - YARD_RAMP).max(length);
        let a0 = pa + along * s0 + out * main;
        let a1 = pa + along * (f0 + (s0 - f0) * 0.25) + out * (main + (off - main) * 0.55);
        let b1 = pa + along * (f1 + (s1 - f1) * 0.25) + out * (main + (off - main) * 0.55);
        let b0 = pa + along * s1 + out * main;
        crate::plan::sample_curve(&[a0, a1, pa + along * f0 + out * off, pa + along * f1 + out * off, b1, b0])
    }

    /// [r41-rail] (second pass) Where freight trains calling at a yard
    /// stand: its loading track (siding 1), under the crane, off the
    /// running line (`running_line`). [r41-rail] (fix pass) On single track
    /// too: a freight train loading there leaves a branch's track free for
    /// other trains (`Train::parked`). `None` for other facilities.
    pub fn loading_track(&self, lot: &[Vec2]) -> Option<Vec<Vec2>> {
        (self.kind == RailFacility::FreightYard).then(|| self.yard_siding(1, lot))
    }

    /// [r41-rail] (fix pass) How long a train may be to stand on this
    /// yard's loading track, clear of both turnouts (`turnout_length`).
    pub fn loading_room(&self, lot: &[Vec2]) -> Option<f32> {
        self.loading_track(lot).map(|pts| {
            let (t0, t1) = super::turnout_lengths(&pts);
            super::path_length(&pts) - t0 - t1 - 2.0 * YARD_STAND_MARGIN
        })
    }

    /// [sc-street] The length a train calling here stands along: a
    /// station's platform as laid (`beside` keeps it to the room there
    /// is), the other facilities' as before (their full length).
    pub fn stand_length(&self) -> f32 {
        match self.kind {
            RailFacility::Station => self.platform[0].distance(self.platform[1]),
            k => k.platform_length(),
        }
    }

    /// Unit direction along the platform.
    pub fn along(&self) -> Vec2 {
        (self.platform[1] - self.platform[0]).normalize_or_zero()
    }
}

/// [r41-rail] (second pass) How much further out an island station's near
/// track runs (making room for the island between the tracks): its edges
/// 1.65 m off each track (`PLATFORM_EDGE` in the station drawing) leave a
/// 3.3 m island, in the meter of verge and the near platform's ground.
pub const ISLAND_SHIFT: f32 = 2.6;
/// [r45-crowd] How high a platform stands over its station's ground, meters.
pub const PLATFORM_TOP: f32 = 0.95;
/// [r41-rail] (second pass) The island's middle and half width, from the
/// line's center towards the station.
pub const ISLAND_MID: f32 = ISLAND_SHIFT * 0.5;
pub const ISLAND_HALF: f32 = (2.0 * super::TRACK_OFFSET + ISLAND_SHIFT - 2.0 * 1.65) * 0.5;
/// [r41-rail] (second pass) Between a freight yard's sidings, meters.
pub const YARD_SIDING_SPACING: f32 = 4.6;
/// [r41-rail] (fix pass) Over how much track at most a siding eases out
/// from the line to its own place (where it has the room).
pub const YARD_RAMP: f32 = 30.0;
/// [r41-rail] (fix pass) The clear track a train standing on a loading
/// track keeps from each turnout.
pub const YARD_STAND_MARGIN: f32 = 2.0;
/// [r41-rail] (fix pass) How long a loading track's turnouts may lie
/// apart at most: the longest freight train between its turnouts and the
/// ramps (`yard_room` lays it no longer than that).
pub const YARD_TRACK_NEED: f32 = LOCO_LEN + MAX_WAGONS as f32 * (WAGON_LEN + COUPLING) + 2.0 * YARD_STAND_MARGIN + 2.0 * YARD_RAMP + 8.0;

/// [r41-rail] (fix pass) Siding `k`'s turnouts kept to the yard's lot
/// (`lot`: the lot's extent along the platform, from its start), on a
/// platform `length` long: the old rule, and every siding but the loading
/// track.
fn yard_in_lot(k: usize, length: f32, lot: (f32, f32)) -> (f32, f32) {
    let (lot_lo, lot_hi) = (lot.0.min(-2.0), lot.1.max(length + 2.0));
    let reach = 26.0 + 8.0 * k as f32;
    ((-reach).max(lot_lo), (length + reach).min(lot_hi))
}

/// [r41-rail] (fix pass) Where a freight yard's loading track's turnouts
/// go (`RailLink::loading`), in meters from the platform's start `p0`
/// (`d` along the track, `out` towards the yard, `length` the platform's
/// length, `run` the straight the platform is on, from `p0`): from the
/// lot's own sidings' ends on along the rail corridor, a meter at a time,
/// alternately each way, while the siding's strip there is clear of other
/// lots, of streets and paths at grade and of other track, the line
/// runs straight on (a turnout's ease clear of its ends) and does not
/// end nearby (a spur), and the track is shorter than the longest freight train needs
/// ([`YARD_TRACK_NEED`]).
/// (It was kept to the lot, shorter than a 200 m train: the train's tail
/// stood on the running line for its whole call, and the trains behind it
/// waited up to 30 minutes.)
#[allow(clippy::too_many_arguments)]
fn yard_room(roads: &RoadNetwork, polygon: &[Vec2], others: &[&[Vec2]], p0: Vec2, d: Vec2, out: Vec2, length: f32, run: (f32, f32), double: bool) -> [f32; 2] {
    let lot = polygon.iter().map(|p| (*p - p0).dot(d)).fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)));
    let (mut s0, mut s1) = yard_in_lot(1, length, lot);
    // From the platform line to the line's center, and on to the siding.
    let back = RAIL_HALF_WIDTH + 1.4 + if double { super::TRACK_OFFSET } else { 0.0 };
    let siding = back - (RAIL_HALF_WIDTH + 1.4) + YARD_SIDING_SPACING;
    let (run_lo, run_hi) = (run.0 + super::TRACK_BLEND + 5.0, run.1 - super::TRACK_BLEND - 5.0);
    let clear = |s: f32| -> bool {
        if s < run_lo || s > run_hi {
            return false;
        }
        let centre = p0 + d * s - out * back;
        let on = centre + out * siding;
        if [-1.3f32, 0.0, 1.3].iter().any(|w| {
            let p = on + out * *w;
            others.iter().any(|o| o.len() >= 3 && crate::geom::point_in_polygon(p, o))
        }) {
            return false;
        }
        let pad = Vec2::splat(20.0);
        !roads.segments_in_box(on - pad, on + pad).any(|sid| {
            let sg = roads.segment(sid);
            if !sg.alive || sg.tunnel || sg.bridge {
                return false;
            }
            let (q0, q1) = roads.segment_points(sid);
            let dist = project_on_segment(on, q0, q1).1.distance(on);
            if sg.is_rail() {
                // Other track (a branch's switch): the line itself lies
                // further off than its corridor (and a meter).
                dist < sg.corridor_half_width() + 1.0
            } else {
                dist <= sg.half_width() + 2.0
            }
        })
    };
    // Not towards a dead end on the straight (a spur's buffers): a train
    // calling there turns at the platform's far end (`plan_train_route`),
    // and runs through the loading track only where it lies short of that.
    let dead_end = |s: f32| -> bool {
        if s < -YARD_TRACK_NEED || s > length + YARD_TRACK_NEED {
            return false;
        }
        let p = p0 + d * s - out * back;
        roads.nearest_rail(p).is_some_and(|(sid, _, q)| {
            let sg = roads.segment(sid);
            q.distance(p) < 1.5 && [sg.a, sg.b].into_iter().any(|n| roads.node(n).pos.distance(p) < 2.0 && roads.neighbors(n).filter(|(_, s)| roads.segment(*s).is_rail()).count() <= 1)
        })
    };
    // Nor at all on a line that ends nearby (a spur's yard: the train turns
    // by the platform on the spur's own track, `plan_train_route`; a
    // loading track run on one way only lengthened its visits there).
    let spur = dead_end(run.0) || dead_end(run.1);
    let mut grow = [s0 > run_lo && !spur, s1 < run_hi && !spur];
    while s1 - s0 < YARD_TRACK_NEED && (grow[0] || grow[1]) {
        if grow[0] {
            if clear(s0 - 1.0) {
                s0 -= 1.0;
            } else {
                grow[0] = false;
            }
        }
        if s1 - s0 >= YARD_TRACK_NEED {
            break;
        }
        if grow[1] {
            if clear(s1 + 1.0) {
                s1 += 1.0;
            } else {
                grow[1] = false;
            }
        }
    }
    [s0, s1]
}

/// [r41-rail] (third pass) Whether a street or path (no rail, none in a
/// tunnel; none on a bridge unless `bridges`) comes within `reach` of `p`
/// past its own half width: a way crossing or joining the track at grade
/// there. One check for a platform's room, a far platform's and an island
/// station's bent track. With `sidewalks` it is measured from the way's
/// whole corridor (a level crossing's box spans its sidewalks too).
fn way_near(roads: &RoadNetwork, p: Vec2, reach: f32, bridges: bool, sidewalks: bool) -> bool {
    let pad = Vec2::splat(reach + 16.0);
    roads.segments_in_box(p - pad, p + pad).any(|sid| {
        let s = roads.segment(sid);
        if !s.alive || s.is_rail() || s.tunnel || (s.bridge && !bridges) {
            return false;
        }
        let (p0, p1) = roads.segment_points(sid);
        project_on_segment(p, p0, p1).1.distance(p) <= if sidewalks { s.corridor_half_width() } else { s.half_width() } + reach
    })
}

/// [r41-rail] (fix pass) The shortest ease an island station's bent track
/// takes back to its place past the platform's end.
pub const ISLAND_EASE_MIN: f32 = 12.0;

/// [r41-rail] (fix pass) Over how many meters past each end of an island
/// platform of half-length `half` about `mid` (on the line's center,
/// running `d`; `out` towards the station) the bent near track may ease
/// back (`RailLink::island_ease`): the longest, up to `TRACK_BLEND`,
/// whose ease keeps the bent track's outer rail off the lots there
/// (`others`), as `station_room` keeps the platform off them; 0 (no
/// island) where even [`ISLAND_EASE_MIN`] does not fit. Along the line as
/// laid (`line_walk`). [r41-rail] (third pass) Nor over a street or path
/// crossing the line (a level crossing's rails and walk band are drawn for
/// the track in its place): the ease ends short of it.
fn island_room(roads: &RoadNetwork, others: &[&[Vec2]], mid: Vec2, d: Vec2, out: Vec2, half: f32) -> [f32; 2] {
    let edge = super::TRACK_OFFSET + RAIL_HALF_WIDTH * 0.6;
    [-1.0f32, 1.0].map(|way| {
        let end = mid + d * (half * way);
        let line = super::line_walk(roads, end, d * way, super::TRACK_BLEND, 1.0);
        let fits = |e: f32| {
            let mut s = 0.0f32;
            line.windows(2).all(|w| {
                s += w[0].distance(w[1]);
                if s > e {
                    return true;
                }
                let along = (w[1] - w[0]).normalize_or_zero();
                let side = Vec2::new(-along.y, along.x);
                let side = if side.dot(out) >= 0.0 { side } else { -side };
                let shift = ISLAND_SHIFT * (1.0 - crate::geom::smoothstep(0.0, e, s));
                let p = w[1] + side * (edge + shift);
                let bent = w[1] + side * (super::TRACK_OFFSET + shift);
                !others.iter().any(|o| o.len() >= 3 && crate::geom::point_in_polygon(p, o)) && (shift < 0.05 || !way_near(roads, bent, RAIL_HALF_WIDTH + 0.8, false, true))
            })
        };
        let longest = crate::geom::path_length(&line).min(super::TRACK_BLEND);
        let mut e = longest;
        while e >= ISLAND_EASE_MIN && !fits(e) {
            e -= 2.0;
        }
        if e >= ISLAND_EASE_MIN { e } else { 0.0 }
    })
}

/// [r41-rail] Half the width of the far platform's strip, about its middle
/// line, and how far that middle lies off the line's center: its edge 1.65
/// m off the far track, 2.6 m wide.
pub const FAR_PLATFORM_HALF: f32 = 1.3;
pub const FAR_PLATFORM_MID: f32 = super::TRACK_OFFSET + 1.65 + FAR_PLATFORM_HALF;

/// [r41-rail] Whether a far platform of half-length `half` about `mid`
/// (on the line's center, running `d`) has room on side `away`: its strip
/// clear of the lots around it and of other ways.
fn far_room(roads: &RoadNetwork, others: &[&[Vec2]], mid: Vec2, d: Vec2, away: Vec2, half: f32) -> bool {
    let steps = (half / 3.0).ceil().max(1.0) as i32;
    (-steps..=steps).all(|k| {
        let along = d * (half * k as f32 / steps as f32);
        [-FAR_PLATFORM_HALF, 0.0, FAR_PLATFORM_HALF].into_iter().all(|w| {
            let p = mid + along + away * (FAR_PLATFORM_MID + w);
            if others.iter().any(|o| o.len() >= 3 && crate::geom::point_in_polygon(p, o)) {
                return false;
            }
            !way_near(roads, p, 1.0, true, false)
        })
    })
}

/// [sc-street] The stretch along the track (metres from `a` along `d`,
/// within the straight `run`) a station's platform may take: its own lot's
/// length, and on from each end of it while the platform's strip (`off`
/// from the track) is clear of the lots around it and of ways crossing or
/// joining the track at grade, up to the station's track stub
/// (`STUB_LEAD`).
fn station_room(roads: &RoadNetwork, polygon: &[Vec2], others: &[&[Vec2]], a: Vec2, d: Vec2, off: Vec2, run: (f32, f32)) -> (f32, f32) {
    let (plo, phi) = polygon.iter().map(|p| (*p - a).dot(d)).fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), t| (l.min(t), h.max(t)));
    if !plo.is_finite() {
        return run;
    }
    let (plo, phi) = (plo.max(run.0), phi.min(run.1));
    // The platform's half width about its line (it is drawn 1.65 m to
    // about 4 m from the track's center), with a little margin.
    let reach = 2.4;
    let blocked = |s: f32| -> bool {
        let p = a + d * s + off;
        if others.iter().any(|o| o.len() >= 3 && crate::geom::point_in_polygon(p, o)) {
            return true;
        }
        way_near(roads, p, reach, false, false)
    };
    const STEP: f32 = 1.0;
    let mut lo = plo;
    while lo - STEP >= (plo - STUB_LEAD).max(run.0) && !blocked(lo - STEP) {
        lo -= STEP;
    }
    let mut hi = phi;
    while hi + STEP <= (phi + STUB_LEAD).min(run.1) && !blocked(hi + STEP) {
        hi += STEP;
    }
    (lo, hi.max(lo))
}

/// How far the track runs straight on either side of `segment`'s start,
/// along its direction: rail segments joined end to end and in line with it
/// (each next node within half a metre of its line). Metres from its `a`
/// end.
pub(crate) fn straight_run(roads: &RoadNetwork, segment: SegmentId) -> (f32, f32) {
    let (a, b) = roads.segment_points(segment);
    let len = a.distance(b);
    if len < 0.01 {
        return (0.0, len);
    }
    let d = (b - a) / len;
    let in_line = |p: Vec2| {
        let off = p - a;
        (off.dot(d), (off - d * off.dot(d)).length())
    };
    let (mut lo, mut hi) = (0.0f32, len);
    let seg = roads.segment(segment);
    for (start, forward) in [(seg.a, false), (seg.b, true)] {
        let mut node = start;
        let mut came = segment;
        // Bounded: a straight longer than a few kilometres is the trunk
        // running off the map, and no platform needs that much of it.
        for _ in 0..400 {
            let next = roads.neighbors(node).find(|(other, sid)| {
                *sid != came && roads.segment(*sid).is_rail() && {
                    let (t, off) = in_line(roads.node(*other).pos);
                    off < 0.5 && if forward { t > in_line(roads.node(node).pos).0 + 0.01 } else { t < in_line(roads.node(node).pos).0 - 0.01 }
                }
            });
            let Some((other, sid)) = next else { break };
            let (t, _) = in_line(roads.node(other).pos);
            if forward {
                hi = hi.max(t);
            } else {
                lo = lo.min(t);
            }
            node = other;
            came = sid;
        }
    }
    (lo, hi)
}

/// [crash 2026-12-02] Where a platform of half-length `half` centers on a
/// straight from `lo` to `hi`, as near `t` as fits. When the platform
/// fills the room exactly, `lo + half` can come out a hair above
/// `hi - half` in floating point (Harvey's crash placing a passenger
/// station: "min > max, min = 6.3165936, max = 6.316593"): then it sits in
/// the middle.
fn mid_along(t: f32, lo: f32, hi: f32, half: f32) -> f32 {
    let (a, b) = (lo + half, hi - half);
    if a <= b {
        t.clamp(a, b)
    } else {
        (lo + hi) * 0.5
    }
}

#[cfg(test)]
mod mid_along_tests {
    use super::mid_along;

    #[test]
    fn a_platform_that_fills_its_room_sits_in_the_middle() {
        let (lo, hi) = (0.0f32, 12.633187);
        let half = (hi - lo) * 0.5;
        let m = mid_along(3.0, lo, hi, half);
        assert!((m - hi * 0.5).abs() < 1e-3, "{m}");
        // The values from Harvey's crash.
        assert!(mid_along(0.0, 6.3165936 - 6.3165936, 6.316593 + 6.3165936, 6.3165936).is_finite());
        assert_eq!(mid_along(5.0, 0.0, 100.0, 10.0), 10.0);
        assert_eq!(mid_along(50.0, 0.0, 100.0, 10.0), 50.0);
    }
}
