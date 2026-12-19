//! One road profile: what a way is and how wide it is, from what it was
//! drawn as. Every "is it a highway, does it front lots, may people walk
//! it, how wide is its deck" question is answered here, by one function
//! ([`profile`]) for a built piece ([`Segment::profile`]) and for a road
//! being drawn ([`WaySpec::laying`]) alike, so the tools, the checks and
//! the build cannot disagree about a road.
//!
//! The inputs: the kind, the lanes each way, the use the player set
//! (`car_only`, `None` for roads with none set: then a one-way street of
//! three lanes or more is a highway), whether it is a
//! roundabout's ring, and where it sits in the network ([`Topology`]: a
//! built slip road or tunnel; a road being drawn has no topology yet).

use super::*;

/// What a way was drawn as: the inputs of its profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WaySpec {
    pub kind: RoadKind,
    /// Lanes running along the way's points (a -> b).
    pub lanes_fwd: u8,
    /// Lanes running against them.
    pub lanes_bwd: u8,
    /// The use the player set ([`Segment::car_only`]).
    pub car_only: Option<bool>,
    /// A piece of a roundabout's ring: a one-way street that is never a
    /// highway, whatever its lanes.
    pub ring: bool,
    /// [r34-offroad] Paved, or a gravel road or dirt track: never a
    /// highway nor a road for cars only, no kerbs, no pavements, no bus
    /// stops and no kerb parking.
    pub surface: WaySurface,
}

/// Where a way sits in the network, which its own spec cannot tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Topology {
    /// A road being drawn or planned: whether a narrow one-way street
    /// becomes a slip road is known only once it is built.
    #[default]
    Laying,
    /// A built piece: `ramp` as `RoadNetwork::classify` found it, `tunnel`
    /// as the world's rebuild set it.
    Built { ramp: bool, tunnel: bool },
}

/// The half widths of a way, metres from its centre line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Widths {
    /// The running lanes alone (a path's or a track's tread).
    pub lanes: f32,
    /// The lanes and their shoulders: the asphalt, kerb to kerb.
    pub carriageway: f32,
    /// The pavement on each side (0 where nobody walks beside the lanes).
    pub pavement: f32,
    /// The ground the way takes from the land: where parcels start and how
    /// wide the built ground is graded (a highway keeps a pavement's width
    /// of verge, a path or track a metre).
    pub corridor: f32,
    /// A raised way's deck: the carriageway and its pavements, or a
    /// parapet's 0.6 m where there are none.
    pub deck: f32,
}

/// What a way is, worked out once from its spec and topology.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayProfile {
    pub spec: WaySpec,
    pub topology: Topology,
    /// A highway carriageway: a one-way street of three lanes or more not
    /// set to Mixed and not a ring. Fast, grade-separated, fronts nothing.
    pub highway: bool,
    /// For cars only: no pavements, fronts nothing. A highway, a slip road,
    /// or any street set to cars only.
    pub motorway: bool,
    /// A built slip road (`Segment::ramp`).
    pub ramp: bool,
    /// A bored tunnel (`Segment::tunnel`).
    pub tunnel: bool,
}

impl WaySpec {
    pub fn new(kind: RoadKind, lanes_fwd: u8, lanes_bwd: u8, car_only: Option<bool>) -> Self {
        Self { kind, lanes_fwd, lanes_bwd, car_only, ring: false, surface: WaySurface::Paved }
    }

    /// A street with these lanes, its use read from them.
    pub fn street(lanes_fwd: u8, lanes_bwd: u8) -> Self {
        Self::new(RoadKind::Street, lanes_fwd, lanes_bwd, None)
    }

    /// A roundabout's ring of `lanes` lanes.
    pub fn ring(lanes: u8) -> Self {
        Self { ring: true, ..Self::street(lanes, 0) }
    }

    /// [r34-offroad] This spec surfaced `surface` (a street only).
    pub fn surfaced(self, surface: WaySurface) -> Self {
        Self { surface: if self.kind == RoadKind::Street { surface } else { WaySurface::Paved }, ..self }
    }

    /// [r34-offroad] A gravel road or dirt track.
    pub fn is_track(self) -> bool {
        self.is_street() && self.surface.is_track()
    }

    pub fn lanes(self) -> u8 {
        self.lanes_fwd + self.lanes_bwd
    }

    /// [r41-rail] A railway's tracks: its lanes are its tracks, one each
    /// way (`lanes_fwd` 1, `lanes_bwd` 1) on a double-track line; a line
    /// drawn with none (every line before round 41) is single track.
    pub fn tracks(self) -> u8 {
        if self.kind == RoadKind::Rail && self.lanes_fwd > 0 && self.lanes_bwd > 0 {
            2
        } else {
            1
        }
    }

    pub fn is_street(self) -> bool {
        self.kind == RoadKind::Street
    }

    /// A one-way street.
    pub fn one_way(self) -> bool {
        self.is_street() && (self.lanes_fwd == 0) != (self.lanes_bwd == 0)
    }

    /// The profile of the road being drawn.
    pub fn laying(self) -> WayProfile {
        profile(self, Topology::Laying)
    }

    /// The profile of a built piece of it.
    pub fn built(self, ramp: bool, tunnel: bool) -> WayProfile {
        profile(self, Topology::Built { ramp, tunnel })
    }

    /// Its half widths as it is drawn. They are a built piece's
    /// ([`Segment::widths`]) for every piece but one: a one-way street with
    /// no use set (`car_only` None) that the network makes a slip road
    /// drops its pavements when built, which a road being drawn cannot
    /// know. The build's columns are judged on the pieces as built
    /// (`World::lay_roads`).
    pub fn widths(self) -> Widths {
        self.laying().widths()
    }

    /// [r30-roads] The deck half width of a way laid before r30
    /// (`World::legacy_ways`, laid before `RULES_R30`): read from the lanes alone, a one-way street
    /// counted as a highway (a 0.6 m parapet, no pavements) whatever its
    /// use. The sim cleared lots under, and stood columns for, decks this
    /// wide; a city laid then keeps them so loading it takes no building.
    pub fn legacy_deck(self) -> f32 {
        let old = WaySpec { car_only: Some(self.is_street() && self.one_way()), ring: false, ..self };
        old.laying().widths().deck
    }

    /// What it carries, as the player sees it: its kind, and for a street
    /// the use set, or (`None`) what its lanes made it.
    pub fn road_use(self) -> RoadUse {
        self.laying().road_use()
    }
}

/// The one function: the profile of a way drawn as `spec` at `topology`.
pub fn profile(spec: WaySpec, topology: Topology) -> WayProfile {
    let street = spec.is_street();
    // [r34-offroad] A track is never a highway nor for cars only.
    let track = spec.is_track();
    let highway = street && !track && !spec.ring && spec.car_only != Some(false) && spec.one_way() && spec.lanes() >= 3;
    let (ramp, tunnel) = match topology {
        Topology::Laying => (false, false),
        Topology::Built { ramp, tunnel } => (ramp, tunnel),
    };
    let motorway = match spec.car_only {
        // [w1-roads] A road set to cars only fronts nothing whatever its
        // lanes; one set to Mixed is a street even joined to a highway.
        Some(car_only) => car_only && street && !spec.ring && !track,
        // Roads with no use set: the highway and (built) its slip roads. A
        // road being drawn is not a slip road yet: as the build lays it
        // unless the network makes it one.
        None => (ramp && !track) || highway,
    };
    WayProfile { spec, topology, highway, motorway, ramp, tunnel }
}

impl WayProfile {
    pub fn is_street(&self) -> bool {
        self.spec.is_street()
    }

    /// What it carries ([`RoadUse`]); a ring is always Mixed.
    pub fn road_use(&self) -> RoadUse {
        match self.spec.kind {
            _ if self.spec.ring => RoadUse::Mixed,
            RoadKind::Path => RoadUse::Pedestrian,
            RoadKind::Rail => RoadUse::CarOnly,
            RoadKind::Street => match self.spec.car_only {
                Some(true) => RoadUse::CarOnly,
                Some(false) => RoadUse::Mixed,
                None if self.highway => RoadUse::CarOnly,
                None => RoadUse::Mixed,
            },
        }
    }

    /// Its part in grade separation (`separated`): for a built piece what
    /// the network made it, for a road being drawn what it may meet.
    pub fn class(&self) -> WayClass {
        match self.topology {
            Topology::Built { .. } => {
                if self.highway {
                    WayClass::Highway
                } else if self.ramp {
                    WayClass::Ramp
                } else if self.spec.kind == RoadKind::Path {
                    WayClass::Foot
                } else {
                    WayClass::Street
                }
            }
            Topology::Laying => {
                if self.spec.kind == RoadKind::Path {
                    WayClass::Foot
                } else if self.highway {
                    WayClass::Highway
                } else if self.eases_ramp_ends() {
                    WayClass::OneWay
                } else {
                    WayClass::Street
                }
            }
        }
    }

    /// Fronts nothing: no parcels, lots or kerb parking along it (a road
    /// for cars only, or a bored tunnel).
    pub fn fronts_nothing(&self) -> bool {
        self.motorway || self.tunnel
    }

    /// Lots may front it.
    pub fn fronts_lots(&self) -> bool {
        !self.fronts_nothing()
    }

    /// Cars may stop at its kerb (legally or not): a street that fronts lots.
    pub fn kerb_parking(&self) -> bool {
        self.is_street() && self.fronts_lots() && !self.spec.is_track()
    }

    /// [r34-offroad] A gravel road or dirt track.
    pub fn is_track(&self) -> bool {
        self.spec.is_track()
    }

    /// People may walk (and ride) along it: a footpath at any depth, or a
    /// street with pavements (a street tunnel only when set to Mixed: it
    /// has walkways along its bore). Never a road for cars only or the
    /// railway.
    pub fn walkable(&self) -> bool {
        match self.spec.kind {
            RoadKind::Rail => false,
            RoadKind::Path => true,
            RoadKind::Street => !self.motorway && (!self.tunnel || self.spec.car_only == Some(false)),
        }
    }

    /// A bus stop may stand at its kerb: any street but a bored tunnel or
    /// a highway carriageway (slip roads have a shoulder to pull onto).
    pub fn stops(&self) -> bool {
        self.is_street() && !self.tunnel && !self.highway && !self.spec.is_track()
    }

    /// May a roundabout cut it and join it? Streets (not highways, which
    /// pass over) and paths; never the railway.
    pub fn ring_cuts(&self) -> bool {
        match self.spec.kind {
            RoadKind::Street => !self.highway,
            RoadKind::Path => true,
            RoadKind::Rail => false,
        }
    }

    /// Its ends are eased into a highway they land on (`ease_ramp_ends`):
    /// a one-way street too narrow to be a highway, not set to Mixed, not
    /// a ring.
    pub fn eases_ramp_ends(&self) -> bool {
        self.spec.one_way() && !self.spec.ring && !self.highway && self.spec.car_only != Some(false)
    }

    /// Laid straight between height samples (`sample_heights`): the
    /// highway and the railway.
    pub fn sampled_heights(&self) -> bool {
        self.highway || self.spec.kind == RoadKind::Rail
    }

    /// Its half widths.
    pub fn widths(&self) -> Widths {
        let lanes_half = |n: u8| n as f32 * LANE_WIDTH * 0.5;
        let lanes = match self.spec.kind {
            RoadKind::Street => lanes_half(self.spec.lanes()),
            RoadKind::Path => PATH_HALF_WIDTH,
            // [r41-rail] Double track: the far rails' ballast shoulder.
            RoadKind::Rail => RAIL_HALF_WIDTH + (self.spec.tracks() - 1) as f32 * (RAIL_CORRIDOR - RAIL_HALF_WIDTH),
        };
        // [r34-offroad] A gravel road has a half-metre verge of loose stone
        // beyond its lanes, a dirt track none; neither has a pavement (the
        // corridor keeps a street's, a grass verge people walk along).
        let shoulder = match self.spec.surface {
            _ if !self.is_street() => 0.0,
            WaySurface::Paved => SHOULDER,
            WaySurface::Gravel => TRACK_SHOULDER,
            WaySurface::Dirt => 0.0,
        };
        let carriageway = lanes + shoulder;
        let paved = self.is_street() && !self.motorway && !self.spec.is_track();
        let pavement = if paved { crate::zoning::SIDEWALK } else { 0.0 };
        let corridor = match self.spec.kind {
            RoadKind::Street => carriageway + crate::zoning::SIDEWALK,
            RoadKind::Path => carriageway + 1.0,
            // [r41-rail] The same land for one track or two.
            RoadKind::Rail => RAIL_CORRIDOR,
        };
        // A street drawn with no lanes still has a two-lane deck.
        let deck_carriageway = if self.is_street() && self.spec.lanes() == 0 { lanes_half(2) + shoulder } else { carriageway };
        let deck = deck_carriageway + if paved { crate::zoning::SIDEWALK } else { 0.6 };
        // [r41-rail] (second pass) A railway's bridge deck stays inside its
        // corridor: a double line's (its bed and 0.6 m) came out 0.6 m wider
        // each side than the land the line takes, over the lots beside it.
        let deck = if self.spec.kind == RoadKind::Rail { deck.min(corridor) } else { deck };
        Widths { lanes, carriageway, pavement, corridor, deck }
    }
}

impl Segment {
    /// What it was drawn as.
    pub fn spec(&self) -> WaySpec {
        WaySpec { kind: self.kind, lanes_fwd: self.lanes_fwd, lanes_bwd: self.lanes_bwd, car_only: self.car_only, ring: self.ring, surface: self.surface }
    }

    /// Its profile, as built.
    pub fn profile(&self) -> WayProfile {
        self.spec().built(self.ramp, self.tunnel)
    }

    /// Its half widths.
    pub fn widths(&self) -> Widths {
        self.profile().widths()
    }

    /// [r34-offroad] A gravel road or dirt track.
    pub fn is_track(&self) -> bool {
        self.is_street() && self.surface.is_track()
    }
}
