//! [r34-offroad] Gravel roads and dirt tracks (Harvey 2026-12-03: "gravel
//! and offroads. only special trucks and off-road vehicles can ride on these
//! roads they are bumpy and traffic moves slower. fancy districts cant zone
//! on it.").
//!
//! A track is a street of the plan drawn with a surface other than paved
//! (`roads::WaySurface`), kept per way in `World::way_surfaces` and on every
//! piece laid for it (`Segment::surface`). What follows from that, each in
//! one place:
//!
//! - its shape: no kerbs, no pavements, no bus stops, no kerb parking, never
//!   a highway (`roads::WayProfile`);
//! - its traffic: a low limit (40 km/h gravel, 25 km/h dirt) and a rough ride
//!   (`WaySurface::roughness` on `Lane::rough`, worse on a dirt track in the
//!   rain: [`World::tracks_muddy`]); only off-road capable vehicles route
//!   along it (`vehicle::offroad_capable`, `traffic::TrackRule`), others
//!   only to or from a place on it;
//! - the land along it: only homes, works and parks (farms, cabins, rural
//!   homes, works yards, campgrounds) zone on a parcel that fronts nothing
//!   but tracks (`zoning::Parcel::track_only`), never in a district of an
//!   upmarket story (`Story::upmarket`), and the land value along it is
//!   lowered ([`TRACK_VALUE_HIT`]), so what is built there stays low tier;
//! - its keep: the city's road crews do not resurface it (`road_wear::wears`);
//! - paving it into a street costs [`roads::PAVE_COST_PER_M_LANE`] a metre
//!   and lane ([`World::pave_way`]).

use super::*;
use crate::roads::{WaySurface, PAVE_COST_PER_M_LANE};

/// The land value a track takes off the ground within [`TRACK_VALUE_REACH`]
/// of it (a splat every [`TRACK_VALUE_STEP`] metres along it): no mains
/// drainage, dust, a long way from a paved road. About a fifth of the scale's
/// middle; the Low tier ends at `Tier::MID_FROM`.
pub const TRACK_VALUE_HIT: f32 = 0.09;
pub const TRACK_VALUE_REACH: f32 = 70.0;
pub const TRACK_VALUE_STEP: f32 = 45.0;
/// The most a lot fronting a track is worth (`World::lot_value`): under
/// `Tier::MID_FROM`, so what goes up or is kept there is Low tier (Harvey
/// 2026-12-03: low-tier uses only along gravel).
pub const TRACK_LOT_CAP: f32 = crate::buildings::Tier::MID_FROM - 0.02;
/// How much rougher a dirt track rides in mud (a gravel road drains).
pub const MUD_ROUGH: f32 = 0.3;

/// [r34-offroad] A track's line for the inspector and the remote API.
#[derive(Clone, Debug, Serialize)]
pub struct TrackReport {
    pub way: u64,
    pub surface: &'static str,
    pub label: &'static str,
    pub metres: f32,
    pub lanes: u8,
    pub limit_kmh: f32,
    pub muddy: bool,
    pub pave_cost: f32,
    pub who: &'static str,
}

impl World {
    /// The surface way `way` of the plan was drawn with (paved unless it
    /// is in `way_surfaces`).
    pub fn way_surface(&self, way: GestureId) -> WaySurface {
        self.way_surfaces.get(&way.0).copied().unwrap_or_default()
    }

    /// Set the surface of way `way` (a street of the plan, drawn or
    /// planned): the network is laid again when it is in the city.
    pub fn set_way_surface(&mut self, way: GestureId, surface: WaySurface) {
        if surface.is_track() {
            self.way_surfaces.insert(way.0, surface);
        } else {
            self.way_surfaces.remove(&way.0);
        }
    }

    /// [r34-offroad] Convenience for scripts and tests: a gravel road or dirt
    /// track (one lane each way) laid right away, as `add_road` lays a street.
    pub fn add_track(&mut self, points: &[Vec2], surface: WaySurface) -> GestureId {
        let had_project = self.project.take();
        let id = self.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        self.set_way_surface(id, surface);
        self.implement();
        self.project = had_project;
        id
    }

    /// [r34-offroad] The plan's way under `p` (a built street piece within
    /// 12 m), its surface and length.
    pub fn track_way_at(&self, p: Vec2) -> Option<(GestureId, WaySurface, f32, u8)> {
        let (sid, _, q) = self.roads.nearest_where(p, |s| s.is_street())?;
        if q.distance(p) > 12.0 {
            return None;
        }
        let seg = self.roads.segment(sid);
        let way = seg.way?;
        let (metres, lanes) = self.way_length(way);
        Some((GestureId(way), seg.surface, metres, lanes))
    }

    /// Metres of way `way` as built, and its widest lane count.
    fn way_length(&self, way: u64) -> (f32, u8) {
        self.roads.alive_segments().filter(|(_, s)| s.way == Some(way)).fold((0.0, 0u8), |(m, l), (sid, s)| {
            let (a, b) = self.roads.segment_points(sid);
            (m + a.distance(b), l.max(s.lanes()))
        })
    }

    /// What paving way `way` into a street would cost.
    pub fn pave_cost(&self, way: GestureId) -> f32 {
        let (m, lanes) = self.way_length(way.0);
        m * lanes.max(1) as f32 * PAVE_COST_PER_M_LANE
    }

    /// [r34-offroad] Pave the gravel road or dirt track `way` into a street:
    /// paid from the treasury, the network laid again (its pieces get
    /// kerbs, pavements and the street's limit; every vehicle may use it;
    /// the lots along it may then take any use). Err says why not.
    pub fn pave_way(&mut self, way: GestureId) -> Result<String, String> {
        if !self.way_surface(way).is_track() {
            return Err("it is paved already".into());
        }
        let cost = self.pave_cost(way);
        if cost <= 0.0 {
            return Err("that track is not built yet: change it in the plan instead".into());
        }
        if self.economy.treasury < cost {
            return Err(format!("the treasury has {:.0}; paving it costs {cost:.0}", self.economy.treasury.max(0.0)));
        }
        let what = self.way_surface(way).label();
        let (m, _) = self.way_length(way.0);
        self.economy.debit_item(Flow::Construction, cost, Item::Named("Paving a track".to_string()));
        self.resurface(way, WaySurface::Paved);
        Ok(format!("{what} paved into a street: {m:.0} m for {cost:.0}"))
    }

    /// [r34-offroad] Turn built way `way` (a street) into a gravel road or
    /// dirt track, free (the asphalt is left to break up): the network laid
    /// again. Paving one back is [`World::pave_way`].
    pub fn unpave_way(&mut self, way: GestureId, surface: WaySurface) -> Result<String, String> {
        if !surface.is_track() {
            return self.pave_way(way);
        }
        let (m, lanes) = self.way_length(way.0);
        if m <= 0.0 {
            return Err("no built street there".into());
        }
        if lanes > 2 {
            return Err("only a street of one lane each way can become a track".into());
        }
        self.resurface(way, surface);
        Ok(format!("{m:.0} m of street left to go back to {}", surface.label().to_lowercase()))
    }

    /// Give built way `way` (and the parts of it a pending project cuts off)
    /// `surface`, and lay the network again.
    fn resurface(&mut self, way: GestureId, surface: WaySurface) {
        for part in self.way_parts(way.0) {
            self.set_way_surface(GestureId(part), surface);
        }
        self.relay_surfaces();
    }

    /// [r34-offroad] Lay the network again after a surface changed (the
    /// project, if any, is set aside meanwhile, as placing an airport does).
    pub(in crate::world) fn relay_surfaces(&mut self) {
        let had_project = self.project.take();
        self.plan_changed();
        self.rebuild_from_master();
        self.project = had_project;
        self.plan_changed();
        self.events.push(SimEvent::LotsChanged);
    }

    /// [r34-offroad] A vehicle just put on the road, its body set: when it
    /// may drive the tracks (`Car::offroad`) and the city has some, its
    /// first route is planned as its re-plans are, by the tracks too (its
    /// spawner planned before the body was picked). Nothing in a city with
    /// no tracks.
    pub(in crate::world) fn plan_offroad(&mut self, car: CarId) {
        if !self.traffic.net.has_tracks {
            return;
        }
        let Some(c) = self.traffic.cars.get(car).filter(|c| c.offroad()) else { return };
        let (Some(&goal), s_end) = (c.route.last(), c.s_end) else { return };
        self.traffic.redirect(car, goal, s_end);
    }

    /// [r34-offroad] Does lot `lot` front a gravel road or dirt track (its
    /// front street)? Its land is worth no more than the Low tier's
    /// (`lot_value`) and nothing above Low is built on it, whatever the
    /// district's look (`look_tier_at`).
    pub fn lot_on_track(&self, lot: LotId) -> bool {
        !self.way_surfaces.is_empty() && self.lots.get(lot).is_some_and(|l| self.roads.try_segment(l.front_segment).is_some_and(|s| s.is_track()))
    }

    /// [r34-offroad] Does building `home` front a gravel road or dirt track
    /// (its lot's street)? Its household's cars must be off-road capable
    /// (`VehicleModel::for_tracks`).
    pub(in crate::world) fn home_on_track(&self, home: Option<BuildingId>) -> bool {
        if self.way_surfaces.is_empty() {
            return false;
        }
        home.and_then(|b| self.buildings.get(b)).is_some_and(|b| self.lot_on_track(b.lot))
    }

    /// A dirt track turns to mud in the rain (`Weather::precip`: not in
    /// snow, and never in a desert but in a storm).
    pub fn tracks_muddy(&self) -> bool {
        matches!(self.weather.precip(self.clock.tick), Some((crate::weather::Fall::Rain, _)))
    }

    /// How rough piece `seg` of a track rides now (0 for a paved street):
    /// what `apply_road_wear` sets its lanes to at least.
    pub(in crate::world) fn track_rough(&self, seg: &crate::roads::Segment) -> f32 {
        if !seg.is_track() {
            return 0.0;
        }
        let mud = if seg.surface == WaySurface::Dirt && self.tracks_muddy() { MUD_ROUGH } else { 0.0 };
        (seg.surface.roughness() + mud).min(1.0)
    }

    /// [r34-offroad] On the hour: when the rain starts or stops, the dirt
    /// tracks' lanes take the mud or lose it.
    pub(super) fn hourly_tracks(&mut self) {
        if self.way_surfaces.is_empty() {
            return;
        }
        let muddy = self.tracks_muddy();
        let now = self.traffic.net.lanes.iter().find_map(|l| match l.kind {
            crate::traffic::LaneKind::Road { segment, .. } if l.track && self.roads.try_segment(segment).is_some_and(|s| s.surface == WaySurface::Dirt) => Some(l.rough),
            _ => None,
        });
        let want_mud = |r: f32| r >= WaySurface::Dirt.roughness() + MUD_ROUGH * 0.5;
        if now.is_some_and(|r| want_mud(r) != muddy) {
            self.apply_road_wear();
        }
    }

    /// [r34-offroad] The land along the tracks is worth less
    /// ([`TRACK_VALUE_HIT`]): splats along every track piece.
    pub(super) fn splat_tracks(&self, b: &mut LandValueBuilder) {
        if self.way_surfaces.is_empty() {
            return;
        }
        b.channel(crate::land_value::Channel::Other);
        for (sid, s) in self.roads.alive_segments() {
            if !s.is_track() {
                continue;
            }
            let (p0, p1) = self.roads.segment_points(sid);
            let n = (p0.distance(p1) / TRACK_VALUE_STEP).ceil().max(1.0) as usize;
            for i in 0..n {
                b.splat(p0.lerp(p1, (i as f32 + 0.5) / n as f32), TRACK_VALUE_REACH, -TRACK_VALUE_HIT);
            }
        }
    }

    /// [r34-offroad] Why parcel `i` may not take `lu` because it fronts only
    /// tracks: in a district of an upmarket story (any use), or a use the
    /// parcel's own rule refuses there (`Parcel::refusal`).
    pub(in crate::world) fn track_refusal(&self, i: usize) -> Option<&'static str> {
        let p = self.parcels.parcels.get(i)?;
        if !p.track_only {
            return None;
        }
        let story = self.districts.at(p.center).and_then(|d| d.story)?;
        story.upmarket().then_some("a gravel road or dirt track in an upmarket district: its streets must be paved before it zones")
    }

    /// [r34-offroad] Every way of the plan drawn as a track, as built.
    pub fn track_reports(&self) -> Vec<TrackReport> {
        let muddy = self.tracks_muddy();
        self.way_surfaces
            .iter()
            .map(|(&way, &surface)| {
                let (metres, lanes) = self.way_length(way);
                TrackReport {
                    way,
                    surface: surface.key(),
                    label: surface.label(),
                    metres,
                    lanes,
                    limit_kmh: surface.speed_limit().unwrap_or(0.0) * 3.6,
                    muddy: muddy && surface == WaySurface::Dirt,
                    pave_cost: metres * lanes.max(1) as f32 * PAVE_COST_PER_M_LANE,
                    who: "off-road vehicles (4x4s, pickups, SUVs, farm and quarry lorries, tow trucks, emergency and military vehicles); other traffic only to or from a place on it",
                }
            })
            .collect()
    }
}
