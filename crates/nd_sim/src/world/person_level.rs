//! [r39-people] At what level a person outdoors is: on the ground, up on a
//! raised way (a viaduct, an elevated path, a bridge, a street's sunken
//! approach to a tunnel), or down in a tunnel's bore. The one rule for the
//! sim (whose crossings a rider stops at), the figures, the ring and the
//! click, the route drawn ahead and the camera.
//!
//! The sim read a leg's height one way and the renderer another: where the
//! leg named no way, the figure went to "the surface nearest its last
//! height", so people came out on decks 20 m over the bench they sat on,
//! riders beside a tunnel's approach sank into their street, and whoever
//! stood more than 1.5 m under the ground raster was not drawn at all while
//! the traffic still waited for them (Harvey's flag PT31-16).

use super::*;
use crate::citizens::TravelMode;

/// Where a person stands: the surface under their feet, before the climb
/// up a footbridge's stairs (`World::walker_level`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PersonLevel {
    /// On the ground.
    Ground,
    /// On a way that is not at the ground there, at this height.
    Way(f32),
    /// Down in a walkable tunnel, its floor at this height.
    Bore(f32),
}

impl PersonLevel {
    /// The height (absolute, as `road_height`), None on the ground.
    pub fn height(self) -> Option<f32> {
        match self {
            PersonLevel::Ground => None,
            PersonLevel::Way(z) | PersonLevel::Bore(z) => Some(z),
        }
    }
}

/// [r45-crowd] What someone stands on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Footing {
    /// The height of the street or the way there (or of the step itself);
    /// None: on open ground.
    pub way: Option<f32>,
    /// How far what is laid there (a sidewalk, asphalt, a lawn) stands over
    /// that.
    pub top: f32,
}

impl Footing {
    /// The height of the feet; None on the ground, whose height is the
    /// caller's to say (`top` over it).
    pub fn height(&self) -> Option<f32> {
        self.way.map(|z| z + self.top)
    }
}

/// How many legs back and on along the path one that names its way is
/// looked for (a rider's curve through a junction is eight short legs).
const LEGS_LOOKED: usize = 14;

/// [r45-crowd] A way this near to the height of the ground is on it, meters.
const AT_GRADE: f32 = 0.5;

/// How far past the last leg that names its way someone is still on it,
/// meters; further off they have stepped down from it (across a forecourt).
const STILL_ON: f32 = 12.0;

/// A street this far over the ground raster spans a cut (a tunnel's
/// approach passing under it): who walks along it is on its deck.
const SPANS: f32 = 1.0;

/// [r40-people] A way within this of the height someone stands at is at
/// their level (a street's grade and its kerb on a slope); and how far a
/// way at their level is looked for to set off along, meters.
const LEVEL_STEP: f32 = 3.0;
const SET_OFF_REACH: f32 = 80.0;

/// How far a rider's leg may be off a way's bike line (meters, and twenty
/// for its whole turn away) for it to be the way ridden.
const ON_LINE: f32 = 0.6;

impl World {
    /// [r45-crowd] What person `c`, drawn at `d`, stands on.
    pub fn footing(&self, c: &Citizen, d: &crate::rider_pose::DrawnAt) -> Footing {
        match &c.activity {
            Activity::Traveling { path, .. } if c.inside.is_none() && !path.is_empty() => self.footing_on(c.mode, path, d.leg.min(path.len() - 1), d.pos),
            _ => self.footing_at(self.person_level(c, d.pos), d.pos),
        }
    }

    /// The same of someone traveling in `mode` at `pos` on leg `leg` of
    /// `path`: on a footbridge the deck or the step there (`BridgeFloors`).
    pub fn footing_on(&self, mode: TravelMode, path: &[Vec2], leg: usize, pos: Vec2) -> Footing {
        if let (Some(a), Some(b)) = (leg.checked_sub(1).map(|k| path[k]), path.get(leg)) {
            if let Some(z) = self.walk.floors.on_leg(a, *b, pos) {
                return Footing { way: Some(z), top: 0.0 };
            }
        }
        self.footing_at(self.path_level(mode, path, leg, pos), pos)
    }

    /// The same of a visitor.
    pub fn visitor_footing(&self, t: &crate::tourism::Tourist, d: &crate::rider_pose::DrawnAt) -> Footing {
        match &t.state {
            crate::tourism::TouristState::Walking { path, .. } if !path.is_empty() => self.footing_on(TravelMode::Walk, path, d.leg.min(path.len() - 1), d.pos),
            _ => self.footing_at(self.pier_deck_at(d.pos).map_or(PersonLevel::Ground, PersonLevel::Way), d.pos),
        }
    }

    /// [r45-crowd] How far over the ground someone traveling in `mode` at
    /// `pos` on leg `idx` of `path` is: up on a footbridge, a viaduct or a
    /// pier, down in a tunnel (below 0). Who is in whose way
    /// (`standing::Room`) goes by it.
    pub(super) fn level_over_ground(&self, mode: TravelMode, path: &[Vec2], idx: usize, pos: Vec2) -> f32 {
        let Some(&to) = path.get(idx) else { return 0.0 };
        let climb = self.walk.level_on_leg(idx.checked_sub(1).map_or(pos, |k| path[k]), to, pos);
        if climb != 0.0 {
            return climb;
        }
        self.path_level(mode, path, idx, pos).height().map_or(0.0, |z| z - self.ground_height(pos))
    }

    /// What someone at `pos` stands on who is up or down on nothing: the
    /// street there, or open ground.
    pub fn ground_footing(&self, pos: Vec2) -> Footing {
        self.footing_at(PersonLevel::Ground, pos)
    }

    /// The same of someone at `pos` on `level`.
    fn footing_at(&self, level: PersonLevel, pos: Vec2) -> Footing {
        let way = level.height();
        // (Down from a street to a beach: the leg names the street.)
        if let Some(z) = self.walk.steps.at(pos).filter(|z| way.is_none_or(|w| (w - z).abs() < LEVEL_STEP)) {
            return Footing { way: Some(z), top: 0.0 };
        }
        // (A street is drawn at its own height, not at that of the ground
        // graded to it every 4 m: up to a meter apart beside a steep one.)
        match self.paved_at(pos, way.unwrap_or_else(|| self.ground_height(pos))) {
            Some((z, top)) => Footing { way: way.or(Some(z)), top },
            None if way.is_some() => Footing { way, top: 0.0 },
            None => Footing { way: self.sand_at(pos), top: crate::walk::GROUND_TOP },
        }
    }

    /// [r46-fix] The sand at `pos` of a beach that lies under its street: its
    /// own floor right up to the wall, as it is drawn. (The ground is graded
    /// to the street every 4 m: whoever walked by the wall or lay near it was
    /// up to a meter over the sand.)
    fn sand_at(&self, pos: Vec2) -> Option<f32> {
        let id = self.parcels.at(pos).and_then(|i| self.parcels.parcels.get(i))?.lot?;
        let beach = self.lots.get(id).is_some_and(|l| l.shore.beach) && self.walk.steps.all().iter().any(|(l, _)| *l == id);
        beach.then(|| self.ground.steps.get(&id).map_or(self.lot_pad(id), |s| s.pad_at(pos, self.lot_pad(id))))
    }

    /// The level person `c` is at, outdoors at `pos` (where they are, or
    /// where they are drawn between ticks).
    pub fn person_level(&self, c: &Citizen, pos: Vec2) -> PersonLevel {
        if c.inside.is_some() {
            return PersonLevel::Ground;
        }
        if let Activity::Traveling { path, idx, .. } = &c.activity {
            // (Past the last point, just arrived: as on the leg there.)
            if !path.is_empty() {
                return self.path_level(c.mode, path, (*idx).min(path.len() - 1), pos);
            }
        }
        if let Some(z) = self.pier_deck_at(pos).or_else(|| self.platform_under(c, pos)) {
            return PersonLevel::Way(z);
        }
        // Not going anywhere: as high as they walked there (`Citizen::up`);
        // a bench is on its park's ground.
        if c.up == 0.0 || !self.relief || matches!(c.activity, Activity::Sitting { .. }) {
            return PersonLevel::Ground;
        }
        let want = self.ground_height(pos) + c.up;
        let mut best = self.surface_height_near(pos, want);
        self.ways_at(pos, |_, _, _, _, z| {
            if (z - want).abs() < (best - want).abs() {
                best = z;
            }
        });
        self.off_ground(pos, best)
    }

    /// [r45-crowd] The top of the station platform `c` waits for a train on
    /// at `pos`.
    fn platform_under(&self, c: &Citizen, pos: Vec2) -> Option<f32> {
        let (Activity::Waiting { .. }, Some(crate::transit::TransitLeg::Rail { board, .. })) = (&c.activity, c.transit.map(|t| t.leg)) else { return None };
        let b = self.buildings.get(board)?;
        let [p, q] = b.rail.as_ref()?.waiting_line();
        (crate::geom::project_on_segment(pos, p, q).1.distance(pos) < 4.0).then(|| self.lot_pad(b.lot) + crate::rail::PLATFORM_TOP)
    }

    /// Someone on their way stops here, or turns to go elsewhere: keep how
    /// far over the ground they stand (`Citizen::up`), which only the way
    /// they came by tells.
    pub(super) fn keep_level(&mut self, id: CitizenId) {
        let Some(c) = self.citizens.get(id) else { return };
        let up = match c.activity {
            Activity::Traveling { .. } => match self.person_level(c, c.pos) {
                PersonLevel::Way(z) if self.pier_deck_at(c.pos).is_none() => z - self.ground_height(c.pos),
                _ => 0.0,
            },
            Activity::Idle | Activity::Waiting { .. } => return,
            // Out of a door, a car or a train: from there on foot.
            _ => 0.0,
        };
        self.citizens[id].up = up;
    }

    /// [r40-people] The way someone outdoors sets off along: `nearest` (the
    /// nearest way they could walk or ride, as segment, `t` and the point
    /// on it) when it is at the level they stand at, else the nearest one
    /// within [`SET_OFF_REACH`] that is. Standing on the ground beside (or
    /// under) a viaduct or an elevated path, its deck was often the
    /// nearest, and the trip began up there: the rider was put up in mid-air
    /// at once. With no way at their level in reach, `nearest` as before.
    pub(super) fn way_at_their_level(&self, c: &Citizen, nearest: (SegmentId, f32, Vec2)) -> (SegmentId, f32, Vec2) {
        if !self.relief {
            return nearest;
        }
        let pos = c.pos;
        let stand = self.person_level(c, pos).height().unwrap_or_else(|| self.surface_height_near(pos, self.ground_height(pos)));
        let at_level = |sid: SegmentId, t: f32| (self.road_height(sid, t) - stand).abs() <= LEVEL_STEP;
        if at_level(nearest.0, nearest.1) {
            return nearest;
        }
        let mut best: Option<(f32, (SegmentId, f32, Vec2))> = None;
        for sid in self.roads.segments_near(pos, SET_OFF_REACH) {
            let s = self.roads.segment(sid);
            if !s.alive || s.is_rail() || s.fronts_nothing() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            let (t, q) = crate::geom::project_on_segment(pos, a, b);
            let d = q.distance(pos);
            if d <= SET_OFF_REACH && at_level(sid, t) && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, (sid, t, q)));
            }
        }
        best.map_or(nearest, |(_, w)| w)
    }

    /// The level someone traveling in `mode` is at at `pos` on leg `idx`
    /// of `path` (from point `idx - 1`, or from where they stood, to point
    /// `idx`).
    pub fn path_level(&self, mode: TravelMode, path: &[Vec2], idx: usize, pos: Vec2) -> PersonLevel {
        let Some(&to) = path.get(idx) else { return PersonLevel::Ground };
        let from = idx.checked_sub(1).map(|k| path[k]);
        let level = self.leg_level(mode, from, to, pos).unwrap_or_else(|| self.level_from_neighbors(mode, path, idx, pos));
        // [r25-flags] (PT30-9) On a dock's pier: on its deck.
        if level == PersonLevel::Ground { self.pier_deck_at(pos).map_or(level, PersonLevel::Way) } else { level }
    }

    /// The level on leg `idx` of `path`, which does not tell it by itself (a
    /// rider's curve through a junction, the step from a door): between the
    /// nearest leg before it that does and the nearest after.
    fn level_from_neighbors(&self, mode: TravelMode, path: &[Vec2], idx: usize, pos: Vec2) -> PersonLevel {
        if self.all_at_grade(pos) {
            return PersonLevel::Ground;
        }
        let floor = |l: PersonLevel, p: Vec2| l.height().unwrap_or_else(|| self.surface_height_near(p, self.ground_height(p)));
        // (how far off along the path, the level, the height)
        let mut far = idx.checked_sub(1).map_or(0.0, |k| path[k].distance(pos));
        let mut back = None;
        for k in (idx.saturating_sub(LEGS_LOOKED).max(1)..idx).rev() {
            if let Some(l) = self.leg_level(mode, Some(path[k - 1]), path[k], path[k]) {
                back = Some((far, l, floor(l, path[k])));
                break;
            }
            far += path[k - 1].distance(path[k]);
        }
        let mut far = path[idx].distance(pos);
        let mut on = None;
        for k in idx + 1..path.len().min(idx + LEGS_LOOKED) {
            if let Some(l) = self.leg_level(mode, Some(path[k - 1]), path[k], path[k - 1]) {
                on = Some((far, l, floor(l, path[k - 1])));
                break;
            }
            far += path[k - 1].distance(path[k]);
        }
        match (back, on) {
            (None, None) | (Some((_, PersonLevel::Ground, _)), None | Some((_, PersonLevel::Ground, _))) | (None, Some((_, PersonLevel::Ground, _))) => PersonLevel::Ground,
            (Some((da, la, za)), Some((db, lb, zb))) => {
                let z = za + (zb - za) * (da / (da + db).max(1e-3));
                match if da <= db { la } else { lb } {
                    PersonLevel::Bore(_) => PersonLevel::Bore(z),
                    _ => self.on_surface(pos, z),
                }
            }
            (Some((d, l, z)), None) | (None, Some((d, l, z))) => match l {
                PersonLevel::Bore(_) => l,
                _ if d <= STILL_ON => self.on_surface(pos, z),
                _ => self.off_ground(pos, self.surface_height_near(pos, z)),
            },
        }
    }

    /// Is every way about `pos` laid on the ground?
    fn all_at_grade(&self, pos: Vec2) -> bool {
        self.roads.segments_near(pos, 12.0).into_iter().all(|sid| {
            let s = self.roads.segment(sid);
            !s.tunnel && !self.off_grade(s) && {
                let (a, b) = self.roads.segment_points(sid);
                let (t, q) = crate::geom::project_on_segment(pos, a, b);
                self.road_height(sid, t) - self.ground_height(q) <= SPANS
            }
        })
    }

    /// A way off the ground: a bridge, a viaduct, a cutting, an embankment.
    fn off_grade(&self, s: &crate::roads::Segment) -> bool {
        s.bridge || s.viaduct || self.roads.node(s.a).level.abs() > 0.3 || self.roads.node(s.b).level.abs() > 0.3
    }

    /// The level of someone at `pos` on the leg from `from` (None: from
    /// where they stood) to `to`, as that leg alone tells it; None when it
    /// does not.
    fn leg_level(&self, mode: TravelMode, from: Option<Vec2>, to: Vec2, pos: Vec2) -> Option<PersonLevel> {
        let a = from.unwrap_or(pos);
        // [walk-networks] Down in a tunnel: by the leg's walk nodes, a
        // rider's (laid along the roads, not through nodes) by the way it
        // runs along.
        if self.leg_in_tunnel(a, to, pos, mode == TravelMode::Bike) {
            return self.bore_height_on_leg(a, to, pos).map(PersonLevel::Bore);
        }
        if !self.relief {
            return Some(PersonLevel::Ground);
        }
        let (na, nb) = (self.walk.stands_on(a), self.walk.stands_on(to));
        // (A ride may come off the walk graph onto its line, or go back to
        // it: up a raised path's ramp from the crosswalk at its foot.)
        let off = (na.is_none() && nb.is_none(), mode == TravelMode::Bike && (na.is_none() || nb.is_none()));
        if off.0 || off.1 {
            let ridden = self.way_ridden(mode, a, to, pos);
            if off.0 || ridden.is_some() {
                return ridden;
            }
        }
        // A leg of the walk graph: its nodes say which way they are laid
        // along, so whatever else runs overhead or beside it is nothing to
        // whoever walks it ([r4-metroloop]: the loop round a station lot a
        // viaduct's ramp passes over was drawn up on the ramp).
        let way = |n: Option<(bool, Option<(SegmentId, f32)>)>| n.and_then(|n| n.1).filter(|w| self.roads.try_segment(w.0).is_some());
        let lifted = [na, nb].iter().any(|n| n.is_some_and(|n| n.0));
        let t = crate::geom::project_on_segment(pos, a, to).0;
        let ground = |p: Vec2| self.surface_height_near(p, self.ground_height(p));
        // [r45-crowd] On a street's sidewalk (one end of the leg may be up on
        // a ramp's): as high as the street is right there. On a steep one, or
        // around its corner, the ends of the leg told of another place.
        let beside = |z: f32| {
            let up = [na, nb].iter().all(|n| n.is_some_and(|n| n.0));
            if up { None } else { self.paved_at(pos, z).map(|s| s.0) }
        };
        let z = match (way(na), way(nb)) {
            (None, None) => return Some(PersonLevel::Ground),
            (Some(x), Some(y)) if x.0 == y.0 => self.height_on(x.0, x.1 + (y.1 - x.1) * t, pos),
            // Between two ways: as high as the one the leg runs along (to a
            // corner of the next street), or else (across) between the two.
            (Some(x), Some(y)) => {
                let dir = (to - a).normalize_or_zero();
                let along = [x, y].into_iter().find_map(|w| {
                    let (p, q) = self.roads.segment_points(w.0);
                    let s = crate::geom::project_on_segment(pos, p, q).0;
                    (dir.dot((q - p).normalize_or_zero()).abs() > 0.9 && s > 0.0 && s < 1.0).then(|| self.height_on(w.0, s, pos))
                });
                let (za, zb) = (self.road_height(x.0, x.1), self.road_height(y.0, y.1));
                along.unwrap_or(za + (zb - za) * t)
            }
            // Off it to a door, a stop or a lot's own walks.
            (Some(x), None) | (None, Some(x)) => {
                let (z, far) = (self.road_height(x.0, x.1), if way(na).is_some() { a.distance(pos) } else { to.distance(pos) });
                if let Some(z) = (z - self.ground_height(pos) > SPANS).then(|| beside(z)).flatten() {
                    return Some(self.off_ground(pos, z));
                }
                return Some(if far <= STILL_ON && (lifted || z - ground(pos) > SPANS) { self.on_surface(pos, z) } else { self.off_ground(pos, self.surface_height_near(pos, z)) });
            }
        };
        // (Up a footbridge's stairs or on its deck: what those stand on.)
        Some(if lifted || z - self.ground_height(pos) > SPANS { PersonLevel::Way(beside(z).unwrap_or(z)) } else { PersonLevel::Ground })
    }

    /// The surface at `pos` at about `z`, or `z` itself where none is drawn
    /// in the sim's rasters (the corner of a junction up on a viaduct).
    fn on_surface(&self, pos: Vec2, z: f32) -> PersonLevel {
        let s = self.surface_height_near(pos, z);
        if (s - z).abs() < SPANS { self.off_ground(pos, s) } else { PersonLevel::Way(z) }
    }

    /// `z` at `pos` as a level: the ground when that is what it is.
    fn off_ground(&self, pos: Vec2, z: f32) -> PersonLevel {
        if (z - self.surface_height_near(pos, self.ground_height(pos))).abs() < 0.05 { PersonLevel::Ground } else { PersonLevel::Way(z) }
    }

    /// The height of what the walk node at `p` stands on: the way it is laid
    /// along when that is off the ground, else the ground.
    pub fn node_base(&self, p: Vec2) -> f32 {
        let ground = self.surface_height_near(p, self.ground_height(p));
        match self.walk.stands_on(p) {
            Some((lifted, Some((sid, t)))) if self.roads.try_segment(sid).is_some() => {
                let z = self.road_height(sid, t);
                if lifted || z - ground > SPANS { z } else { ground }
            }
            _ => ground,
        }
    }

    /// [r45-crowd] How high the footbridges' decks and steps are, on the
    /// streets and the ground as they are now (`walk::BridgeFloors`), and the
    /// steps down to the beaches (`walk::GroundSteps`).
    pub fn lay_walk_floors(&mut self) {
        let sidewalk = |p: Vec2| {
            let base = self.node_base(p);
            self.paved_at(p, base).map_or(base, |(z, top)| z + top)
        };
        self.walk.floors = crate::walk::BridgeFloors::of(&self.walk, |p| self.node_base(p), sidewalk);
        self.walk.steps = crate::walk::GroundSteps::of(self.lots.keys().filter_map(|id| Some((id, self.beach_steps(id)?))));
    }

    /// [r45-crowd] The street or footpath `p` is on, about as high as
    /// `about`: its height there, and how far what is laid on it (asphalt, a
    /// sidewalk's paving) stands over that. None: on none.
    pub fn paved_at(&self, p: Vec2, about: f32) -> Option<(f32, f32)> {
        use crate::walk::{ASPHALT_TOP, SIDEWALK_TOP};
        let r = Vec2::splat(crate::roads::PAVEMENT_REACH_MAX);
        // The nearest one's height (on a sidewalk, of those `p` is beside
        // before those it is past the end of); asphalt where any carriageway
        // is.
        let mut best: Option<((bool, f32), SegmentId, f32)> = None;
        let mut on_asphalt = false;
        for sid in self.roads.segments_in_box(p - r, p + r) {
            let Some(s) = self.roads.try_segment(sid).filter(|s| s.alive && !s.is_rail()) else { continue };
            let (a, b) = self.roads.segment_points(sid);
            let (t, q) = crate::geom::project_on_segment(p, a, b);
            let off = q.distance(p) - s.half_width();
            if off > if s.is_street() && !s.fronts_nothing() { crate::zoning::SIDEWALK } else { 0.0 } {
                continue;
            }
            if (self.road_height(sid, t) - about).abs() > LEVEL_STEP {
                continue;
            }
            on_asphalt |= off <= 0.0;
            let far = (off > 0.0 && (t <= 0.0 || t >= 1.0), off);
            if best.is_none_or(|(d, ..)| far < d) {
                best = Some((far, sid, t));
            }
        }
        best.map(|(_, sid, t)| (self.height_on(sid, t, p), if on_asphalt { ASPHALT_TOP } else { SIDEWALK_TOP - self.curb_cut_at(p) }))
    }

    /// How far a crosswalk's curb cut lowers the sidewalk at `p`.
    fn curb_cut_at(&self, p: Vec2) -> f32 {
        let r = Vec2::splat(crate::walk::CURB_WIDTH + crate::walk::CUT_LANDING + crate::walk::CUT_RAMP);
        let cuts = self.peds.cross_grid.in_box(p - r, p + r).into_iter().filter_map(|k| {
            use crate::walk::CrossingKind::{Junction, Zebra};
            let c = self.walk.crossings.get(k as usize).filter(|c| matches!(c.kind, Junction | Zebra))?;
            let half = self.roads.try_segment(c.segment)?.half_width();
            let (a, b) = self.roads.segment_points(c.segment);
            let (along, d) = ((b - a).normalize_or_zero(), p - c.mid);
            Some(crate::walk::curb_cut(d.perp_dot(along).abs() - half, d.dot(along)))
        });
        cuts.fold(0.0, f32::max)
    }

    /// The way someone off the walk graph (a rider, or a walk along the
    /// streets) goes along on the leg `a`..`to`: the one whose line
    /// (`route_path`) the leg lies on. None when it lies on none, or on
    /// those of two ways at different heights.
    fn way_ridden(&self, mode: TravelMode, a: Vec2, to: Vec2, pos: Vec2) -> Option<PersonLevel> {
        use crate::zoning::SIDEWALK;
        let dir = (a.distance(to) > 0.5).then(|| (to - a).normalize())?;
        // On the leg, not where the figure is drawn beside it.
        let at = crate::geom::project_on_segment(pos, a, to).1;
        // The best of the ways off the ground, and of those on it.
        let mut best: [Option<(f32, f32)>; 2] = [None; 2];
        self.ways_at(at, |off, along, d, s, z| {
            let hw = s.half_width();
            use super::trips::travel::{BESIDE_PARKED, BESIDE_PARKED_ONCE, PATH_LINE, PATH_LINE_ONCE};
            let lines: &[f32] = match (s.is_street(), mode == TravelMode::Bike) {
                (false, _) => &[PATH_LINE, PATH_LINE_ONCE],
                (true, false) => &[hw + SIDEWALK * 0.55],
                (true, true) => &[hw - crate::roads::SHOULDER * 0.5, hw - BESIDE_PARKED, hw - BESIDE_PARKED_ONCE, hw + SIDEWALK * 0.35],
            };
            let aside = lines.iter().map(|l| (d - l).abs()).fold(f32::MAX, f32::min);
            let score = aside + 20.0 * (1.0 - dir.dot(along).abs());
            let slot = &mut best[!off as usize];
            if score < ON_LINE && slot.is_none_or(|(b, _)| score < b) {
                *slot = Some((score, z));
            }
        });
        let at_grade = |z: f32| if z - self.ground_height(pos) > SPANS { PersonLevel::Way(z) } else { PersonLevel::Ground };
        match best {
            [None, None] => None,
            [Some((_, z)), None] => Some(PersonLevel::Way(z)),
            [None, Some((_, z))] => Some(at_grade(z)),
            // Both (where a ramp leaves the ground): the same height there,
            // or else the leg does not tell.
            [Some((_, z)), Some((_, g))] => ((z - g).abs() < SPANS).then_some(PersonLevel::Way(z)),
        }
    }

    /// Every walkable way but a tunnel whose corridor `pos` is in: whether
    /// it is off the ground, its direction, how far `pos` is from its
    /// middle, and its height there.
    fn ways_at(&self, pos: Vec2, mut f: impl FnMut(bool, Vec2, f32, &crate::roads::Segment, f32)) {
        for sid in self.roads.segments_near(pos, 12.0) {
            let s = self.roads.segment(sid);
            if !s.walkable() || s.tunnel {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            let reach = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.0 } + 1.5;
            let (t, q) = crate::geom::project_on_segment(pos, a, b);
            let d = q.distance(pos);
            if d <= reach {
                f(self.off_grade(s), (b - a).normalize_or_zero(), d, s, self.height_on(sid, t, pos));
            }
        }
    }

    /// `person_level`'s height: the way they are on, None on the ground.
    pub fn walker_way_height(&self, c: &Citizen, pos: Vec2) -> Option<f32> {
        self.person_level(c, pos).height()
    }

    /// [footbridge] The height of the way someone at `pos` on the leg
    /// `from`..`to` is on, as that leg alone tells it; None on the ground.
    pub fn way_height_on_leg(&self, from: Vec2, to: Vec2, pos: Vec2) -> Option<f32> {
        self.leg_level(TravelMode::Walk, Some(from), to, pos).and_then(PersonLevel::height)
    }

    /// [bridge-riders] The height (absolute, as `road_height`) of someone
    /// traveling in `mode` at `pos` on leg `idx` of `path`, up a
    /// footbridge's stairs too. None in a flat city at grade, where every
    /// way is.
    pub fn path_height(&self, mode: TravelMode, path: &[Vec2], idx: usize, pos: Vec2) -> Option<f32> {
        let climb = match (idx.checked_sub(1), path.get(idx)) {
            (Some(k), Some(&to)) => self.walk.level_on_leg(path[k], to, pos).max(0.0),
            _ => 0.0,
        };
        match self.path_level(mode, path, idx, pos).height() {
            Some(z) => Some(z + climb),
            None if self.relief => Some(self.ground_height(pos) + climb),
            None => (climb > 0.0).then_some(climb),
        }
    }

    /// [walk-networks] Is this walker or rider down in a tunnel now (shown
    /// in the underground view, like someone on a metro platform)?
    pub fn citizen_in_tunnel(&self, c: &Citizen) -> bool {
        c.activity.is_traveling() && matches!(self.person_level(c, c.pos), PersonLevel::Bore(_))
    }

    /// [walk-networks] The height of the walkable tunnel (a pedestrian
    /// tunnel, a Mixed street tunnel) running along the leg at `pos`.
    fn bore_height_on_leg(&self, from: Vec2, to: Vec2, pos: Vec2) -> Option<f32> {
        let leg = to - from;
        let dir = (leg.length() > 0.5).then(|| leg.normalize());
        let mut best: Option<(f32, f32)> = None;
        for sid in self.roads.segments_near(pos, 12.0) {
            let s = self.roads.segment(sid);
            if !s.tunnel || !s.walkable() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            if dir.is_some_and(|d| d.dot((b - a).normalize_or_zero()).abs() < 0.7) {
                continue;
            }
            let (t, q) = crate::geom::project_on_segment(pos, a, b);
            let d = q.distance(pos);
            if d <= s.half_width() + crate::zoning::SIDEWALK + 1.5 && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, self.road_height(sid, t)));
            }
        }
        best.map(|(_, z)| z)
    }

    /// [r6-perf] Is the leg `from`..`to` plain: both ends at grade, and no
    /// tunnel, bridge, viaduct or way off the ground within `reach` of it?
    /// Then for anyone within `reach - 12` m of the leg (the reach the
    /// height queries look round them) [`walker_way_height`] is None,
    /// [`citizen_in_tunnel`] false and [`walker_level`] 0: the renderer
    /// checks a leg once instead of searching the roads round every
    /// walker every frame.
    ///
    /// [`walker_way_height`]: Self::walker_way_height
    /// [`citizen_in_tunnel`]: Self::citizen_in_tunnel
    /// [`walker_level`]: Self::walker_level
    pub fn leg_is_plain(&self, from: Vec2, to: Vec2, reach: f32) -> bool {
        if self.walk.level_at_node(from) != 0.0 || self.walk.level_at_node(to) != 0.0 {
            return false;
        }
        // [r25-flags] A leg onto a pier is not plain: its deck is up.
        if self.leg_near_pier(from, to, reach) {
            return false;
        }
        let r = Vec2::splat(reach);
        self.roads.segments_near_box(from.min(to) - r, from.max(to) + r).into_iter().all(|sid| {
            let s = self.roads.segment(sid);
            !s.tunnel && !s.bridge && !s.viaduct && self.roads.node(s.a).level.abs() <= 0.3 && self.roads.node(s.b).level.abs() <= 0.3
        })
    }

    /// [r45-crowd] Does the leg `from`..`to` of a way in `mode` run along the
    /// ground, though something else runs over it or under it (`leg_is_plain`:
    /// nothing does)? Then whoever is on it is not over it
    /// (`level_over_ground`), but for a hand or two.
    pub(super) fn leg_at_grade(&self, mode: TravelMode, from: Vec2, to: Vec2) -> bool {
        let n = (from.distance(to) / 8.0).ceil().clamp(1.0, 24.0) as usize;
        self.walk.level_at_node(from) == 0.0
            && self.walk.level_at_node(to) == 0.0
            && (0..=n).map(|k| from.lerp(to, k as f32 / n as f32)).all(|p| {
                let on_the_ground = match self.leg_level(mode, Some(from), to, p) {
                    Some(PersonLevel::Way(z)) => (z - self.ground_height(p)).abs() < AT_GRADE,
                    level => level == Some(PersonLevel::Ground),
                };
                on_the_ground && self.pier_deck_at(p).is_none()
            })
    }

    /// [walk-networks] Is someone at `pos` on the leg `from`..`to` down in a
    /// tunnel, so the crossings, level crossings and traffic of the ways
    /// above are nothing to them? A walk-graph leg is when an end node is
    /// below ground. With `along_roads` (a rider's path, laid along the
    /// roads' shoulders), also when the leg runs closely along a walkable
    /// tunnel and along no way at the surface there.
    pub fn leg_in_tunnel(&self, from: Vec2, to: Vec2, pos: Vec2, along_roads: bool) -> bool {
        if self.walk.level_at_node(from) < 0.0 || self.walk.level_at_node(to) < 0.0 {
            return true;
        }
        if !along_roads {
            return false;
        }
        let leg = to - from;
        let len = leg.length();
        let dir = (len > 0.5).then(|| leg / len);
        let mut bore = false;
        for sid in self.roads.segments_near(pos, 12.0) {
            let s = self.roads.segment(sid);
            if s.is_rail() {
                continue;
            }
            let (a, b) = self.roads.segment_points(sid);
            if dir.is_some_and(|d| d.dot((b - a).normalize_or_zero()).abs() < 0.9) {
                continue;
            }
            let reach = s.half_width() + if s.is_street() { crate::zoning::SIDEWALK } else { 0.0 } + 0.5;
            if crate::geom::project_on_segment(pos, a, b).1.distance(pos) > reach {
                continue;
            }
            if !s.tunnel {
                return false;
            }
            bore |= s.walkable();
        }
        bore
    }

    /// [bridge-riders] Is the leg `from`..`to` part of a raised walkway (a
    /// footbridge's stairs or deck, a ring of decks round a junction)? Up
    /// there nobody is in the street below, whatever is under them.
    pub fn leg_raised(&self, from: Vec2, to: Vec2) -> bool {
        !self.walk.raised.is_empty() && (self.walk.level_at_node(from) > 0.0 || self.walk.level_at_node(to) > 0.0)
    }

    /// [r45-crowd] Is the leg `from`..`to` of the walkers' way one the bike is
    /// walked over: up a footbridge, or over a crosswalk?
    pub(super) fn wheels_over(&self, from: Vec2, to: Vec2) -> bool {
        self.leg_raised(from, to) || self.walk.crossing_between(from, to).is_some()
    }

    /// [r4-crossings] A cyclist on a footbridge's stairs or deck (a raised
    /// walkway leg): the bike is wheeled there (`step_rider` slows them to
    /// a walk), so the figure is drawn on foot, not riding up the steps.
    /// [r45-crowd] And who walks it over a crosswalk or past a queue, or
    /// stands by it (at a door, with no room in the street yet). Along the
    /// sidewalk to the stairs they ride.
    pub fn wheeling_bike(&self, id: CitizenId) -> bool {
        let Some(c) = self.citizens.get(id).filter(|c| c.mode == TravelMode::Bike) else { return false };
        let Activity::Traveling { path, idx, .. } = &c.activity else { return false };
        let at_a_walk = c.pos.distance(c.prev_pos) <= self.config.walk_speed * super::pedestrians::STEP_TO_PLACE;
        *idx > 0 && *idx < path.len() && self.leg_raised(path[*idx - 1], path[*idx]) || at_a_walk && self.peds.riders.get(&id).is_some_and(|r| r.on_foot.is_some())
    }

    /// [r25-roadfix] (A1) Is the leg `from`..`to` a leg of the walk graph
    /// (both ends exactly on walk nodes)? A bike's own ride runs along the
    /// roads, offset to the shoulder, never through walk nodes; only the
    /// part spliced in to take it over a footbridge (`bike_over_footbridges`:
    /// the stairs, the decks, and round a ring of decks the walkers' way,
    /// sidewalks included) does. There the rider goes as a walker.
    pub fn leg_on_walk_graph(&self, from: Vec2, to: Vec2) -> bool {
        self.walk.lifted_at_node(from).is_some() && self.walk.lifted_at_node(to).is_some()
    }

    /// [bridge-riders] Is crossing `cr`'s street at another level from
    /// someone at height `z` (`path_height`): a street under the
    /// elevated path or viaduct they ride, or one up on a viaduct over
    /// the street they ride? Then they are not in its road, and its
    /// drivers have nobody there to stop for.
    pub fn crossing_apart_from(&self, cr: u32, z: f32) -> bool {
        let Some(c) = self.walk.crossings.get(cr as usize) else { return false };
        if self.roads.try_segment(c.segment).is_none() {
            return false;
        }
        let (a, b) = self.roads.segment_points(c.segment);
        let (t, _) = crate::geom::project_on_segment(c.mid, a, b);
        (self.road_height(c.segment, t) - z).abs() > crate::pedestrians::LEVEL_APART
    }

    /// How high a walker stands above the ground: up the stairs and on the
    /// deck of a raised walkway, 0 elsewhere.
    pub fn walker_level(&self, c: &Citizen, pos: Vec2) -> f32 {
        if self.walk.raised.is_empty() {
            return 0.0;
        }
        // [walk-networks] Down in a tunnel the way's own height says how
        // deep (`walker_way_height`); this is only ever a lift.
        match &c.activity {
            Activity::Traveling { path, idx, .. } if *idx > 0 && *idx < path.len() => self.walk.level_on_leg(path[*idx - 1], path[*idx], pos).max(0.0),
            _ => 0.0,
        }
    }
}
