//! Projects: the player's drafts of road and zoning work, their gestures,
//! undo and redo, and the plan they make with the master.

use super::*;

/// [r25-roadfix] (A2) A Bulldoze click this far outside a piece of the
/// road's half width still takes that piece (the pointer on the pavement,
/// or the piece under a footpath ramp).
const PIECE_SLACK: f32 = 3.0;

impl World {
    /// Convenience for scripts and tests: lay track right away.
    pub fn add_rail(&mut self, points: &[Vec2]) -> GestureId {
        self.add_rail_tracks(points, 1)
    }

    /// [r41-rail] A railway of one track or two (a double-track line, one
    /// track each way: its lanes are its tracks).
    pub fn add_rail_tracks(&mut self, points: &[Vec2], tracks: u8) -> GestureId {
        let n = u8::from(tracks >= 2);
        let had_project = self.project.take();
        let id = self.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd: n, lanes_bwd: n, curved: false, kind: RoadKind::Rail, elevation: Vec::new(), car_only: None });
        self.implement();
        self.project = had_project;
        id
    }

    pub fn has_project(&self) -> bool {
        self.project.is_some()
    }

    /// The active project, then the parked ones.
    pub fn all_projects(&self) -> impl Iterator<Item = &Project> {
        self.project.iter().chain(self.parked_projects.iter())
    }

    /// "Project n" for the smallest n not taken.
    pub(super) fn unused_project_name(&self) -> String {
        (1..).map(|n| format!("Project {n}")).find(|n| !self.all_projects().any(|p| &p.name == n)).unwrap_or_default()
    }

    pub(super) fn fresh_project(&mut self, name: Option<&str>) -> Project {
        self.next_project = self.next_project.max(1);
        let id = self.next_project;
        self.next_project += 1;
        let name = match name.map(str::trim) {
            Some(n) if !n.is_empty() => n.to_string(),
            _ => self.unused_project_name(),
        };
        Project { id, name, ..Project::default() }
    }

    /// Number and name an active project that has neither (a save from
    /// before named projects).
    pub(in crate::world) fn name_active_project(&mut self) {
        if self.project.as_ref().is_some_and(|p| p.id == 0) {
            let fresh = self.fresh_project(None);
            let p = self.project.as_mut().expect("checked is_some_and");
            p.id = fresh.id;
            if p.name.is_empty() {
                p.name = fresh.name;
            }
        }
    }

    /// Every pending project, by id, with what it shares with the others.
    pub fn projects(&self) -> Vec<ProjectInfo> {
        let active = self.project.as_ref().map(|p| p.id);
        let mut out: Vec<ProjectInfo> = self
            .all_projects()
            .map(|p| {
                let mut conflicts = Vec::new();
                let mut shared = 0;
                let painted = p.painted();
                for o in self.all_projects().filter(|o| o.id != p.id) {
                    conflicts.extend(p.conflicts_with(o).into_iter().map(|g| (g, o.id)));
                    if !painted.is_empty() {
                        shared += o.painted().intersection(&painted).count();
                    }
                }
                ProjectInfo { id: p.id, name: p.name.clone(), active: Some(p.id) == active, steps: p.steps.len(), redo: p.redo.len(), conflicts, shared_parcels: shared }
            })
            .collect();
        out.sort_by_key(|i| i.id);
        out
    }

    /// Start a new, empty project and make it the active one; the one that
    /// was active is parked. Returns its id.
    pub fn new_project(&mut self, name: Option<&str>) -> u64 {
        self.name_active_project();
        let fresh = self.fresh_project(name);
        let id = fresh.id;
        if let Some(old) = self.project.replace(fresh) {
            self.parked_projects.push(old);
        }
        self.plan_changed();
        id
    }

    /// Make a parked project the active one (the active one is parked).
    pub fn switch_project(&mut self, id: u64) -> bool {
        if self.project.as_ref().is_some_and(|p| p.id == id) {
            return true;
        }
        let Some(i) = self.parked_projects.iter().position(|p| p.id == id) else { return false };
        self.name_active_project();
        let p = self.parked_projects.remove(i);
        if let Some(old) = self.project.replace(p) {
            self.parked_projects.push(old);
        }
        self.parked_projects.sort_by_key(|p| p.id);
        self.plan_changed();
        true
    }

    /// Park the active project: nothing is being edited, every project is
    /// previewed dimmed.
    pub fn park_project(&mut self) -> bool {
        self.name_active_project();
        let Some(p) = self.project.take() else { return false };
        self.parked_projects.push(p);
        self.parked_projects.sort_by_key(|p| p.id);
        self.plan_changed();
        true
    }

    pub(super) fn project_mut(&mut self, id: u64) -> Option<&mut Project> {
        if self.project.as_ref().is_some_and(|p| p.id == id) {
            return self.project.as_mut();
        }
        self.parked_projects.iter_mut().find(|p| p.id == id)
    }

    pub fn rename_project(&mut self, id: u64, name: &str) -> bool {
        let name = name.trim().to_string();
        if name.is_empty() {
            return false;
        }
        match self.project_mut(id) {
            Some(p) => {
                p.name = name;
                true
            }
            None => false,
        }
    }

    /// Throw a project away, active or parked.
    pub fn delete_project(&mut self, id: u64) -> bool {
        if self.project.as_ref().is_some_and(|p| p.id == id) {
            self.discard_project();
            return true;
        }
        let Some(i) = self.parked_projects.iter().position(|p| p.id == id) else { return false };
        let gone = self.parked_projects.remove(i);
        self.let_picks_go(&gone);
        self.plan_changed();
        true
    }

    /// Undo the last step of any project; the others are untouched.
    pub fn undo_project(&mut self, id: u64) -> bool {
        let ok = self.project_mut(id).is_some_and(|p| p.undo());
        if ok {
            self.plan_changed();
        }
        ok
    }

    pub fn redo_project(&mut self, id: u64) -> bool {
        let ok = self.project_mut(id).is_some_and(|p| p.redo());
        if ok {
            self.plan_changed();
        }
        ok
    }

    /// What implementing `project` now would override or be overridden by:
    /// gestures and parcels other pending projects also change. Implemented
    /// in turn, each project's version is built over the last, so the
    /// project implemented later wins.
    pub(super) fn conflict_warnings(&self, project: &Project) -> Vec<String> {
        let mut out = Vec::new();
        let painted = project.painted();
        let name = |p: &Project| if p.name.is_empty() { "this project".to_string() } else { p.name.clone() };
        for o in self.all_projects().filter(|o| o.id != project.id) {
            let shared = project.conflicts_with(o);
            if !shared.is_empty() {
                let ids: Vec<String> = shared.iter().map(|g| g.0.to_string()).collect();
                out.push(format!("{} and {} both change gesture {}: {}'s version is built now, and {} will build its own over it if implemented later.", name(project), o.name, ids.join(", "), name(project), o.name));
            }
            let both = if painted.is_empty() { 0 } else { o.painted().intersection(&painted).count() };
            if both > 0 {
                out.push(format!("{} and {} both paint {both} parcel{}: the one implemented later decides them.", name(project), o.name, if both == 1 { "" } else { "s" }));
            }
        }
        out
    }

    /// Implement one project (active or parked) over the master plan.
    /// The active project, if it is another, stays active. Returns the
    /// conflict warnings (also left in `plan_warnings`), or None for an
    /// unknown id.
    pub fn implement_project(&mut self, id: u64) -> Option<Vec<String>> {
        if self.project.as_ref().is_some_and(|p| p.id == id) {
            if let Err(why) = self.try_implement() {
                return Some(vec![why]);
            }
            return Some(self.plan_warnings.clone());
        }
        let i = self.parked_projects.iter().position(|p| p.id == id)?;
        let p = self.parked_projects.remove(i);
        let active = self.project.replace(p);
        if let Err(why) = self.try_implement() {
            // Refused: it goes back to waiting where it was.
            if let Some(p) = self.project.take() {
                self.parked_projects.insert(i, p);
            }
            self.project = active;
            self.plan_changed();
            return Some(vec![why]);
        }
        self.project = active;
        self.plan_changed();
        Some(self.plan_warnings.clone())
    }

    /// Every parked project as it would look built over today's master.
    pub fn inactive_previews(&self) -> Vec<ProjectPreview> {
        self.parked_projects
            .iter()
            .map(|p| {
                let effective = p.apply_to(&self.master);
                let zoning = parcel_zoning(&self.parcels, &effective)
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, z)| {
                        let lu = z.map(|(l, _)| l);
                        (lu != self.parcels.parcels[i].land_use).then_some((i, lu))
                    })
                    .collect();
                ProjectPreview { id: p.id, name: p.name.clone(), preview: preview(&self.master, p), zoning }
            })
            .collect()
    }

    /// Make sure there is an active project, starting a fresh one if not.
    pub fn start_project(&mut self) {
        if self.project.is_none() {
            self.project = Some(self.fresh_project(None));
            self.plan_changed();
        }
    }

    pub fn discard_project(&mut self) {
        if let Some(gone) = self.project.take() {
            self.let_picks_go(&gone);
            self.plan_changed();
        }
    }

    /// Edit the project (starting one if need be), then refresh the plan.
    pub(in crate::world) fn edit_project(&mut self, f: impl FnOnce(&mut Project)) {
        self.start_project();
        f(self.project.as_mut().expect("start_project starts one"));
        self.plan_changed();
    }

    pub fn add_gesture(&mut self, gesture: Gesture) -> GestureId {
        // [parks] (D5) A path drawn into a park's interior (its hub gate)
        // ends at the park's edge gate: the park walks it on to the hub.
        let gesture = match gesture {
            Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind: RoadKind::Path, elevation, .. } => {
                let mut points = self.path_into_parks(&points);
                // [r4-crossings] An end dropped on a street meets it at a
                // node of the street when one is a few steps off: no stub
                // cut off it, and one crossing where two paths face each
                // other across it (`RoadNetwork::path_end_join`).
                let n = points.len();
                if n >= 2 {
                    for i in [0, n - 1] {
                        if let Some(q) = self.roads.path_end_join(points[i], elevation.get(i).copied().unwrap_or(0.0)) {
                            points[i] = q;
                        }
                    }
                }
                Gesture::Road { points, lanes_fwd, lanes_bwd, curved, kind: RoadKind::Path, elevation, car_only: None }
            }
            g => g,
        };
        let id = GestureId(self.next_gesture);
        self.next_gesture += 1;
        self.edit_project(|p| p.push(id, Some(gesture)));
        id
    }

    /// Replace a gesture in the project. With `commit == false` the last step
    /// is amended instead of a new one being recorded (continuous drags).
    pub fn set_gesture(&mut self, id: GestureId, gesture: Gesture, commit: bool) {
        self.edit_project(|p| if commit { p.push(id, Some(gesture)) } else { p.amend(id, Some(gesture)) });
    }

    /// [fix/roads-tools] Replace several gestures as one step (a junction
    /// dragged with every road attached to it). With `commit == false` the
    /// last step is amended if it touches exactly these gestures.
    pub fn set_gestures(&mut self, changes: Vec<(GestureId, Gesture)>, commit: bool) {
        let changes: Vec<(GestureId, Option<Gesture>)> = changes.into_iter().map(|(id, g)| (id, Some(g))).collect();
        self.edit_project(|p| if commit { p.push_many(changes) } else { p.amend_many(changes) });
    }

    pub fn remove_gesture(&mut self, id: GestureId) {
        self.edit_project(|p| p.push(id, None));
    }

    /// [pt-ux] The stretch of road `id` a bulldozer click at `p` takes: from
    /// junction to junction (or road end), as metres along its drawn
    /// polyline. `piece` is the built piece under the click, if any.
    ///
    /// [r25-roadfix] (A2) Measured on the road as built: the pieces laid for
    /// this road (`Segment::way`), not whatever piece is highest under the
    /// pointer, nor how near a piece lies to the drawn line. Harvey's click
    /// on Nakamura Boulevard by the Cinder Circus ring (day 108) picked the
    /// footpath ramp passing 2.5 m above, and the boulevard's own piece
    /// there lies 4 m off the line he drew (it was snapped onto the ring):
    /// both fell back to the whole 1.7 km road, 46 buildings. Now:
    /// - the piece under the pointer if it is this road's, else this road's
    ///   piece nearest the pointer (within its half width and a few metres);
    ///   its run between junctions is the stretch;
    /// - none (a click inside a junction): the stretch between the nearest
    ///   junctions of this road either side of the click;
    /// - a road only planned (nothing laid for it): the whole road, which the
    ///   tools say and ask about (`road_piece_whole`).
    pub fn road_piece_span(&self, id: GestureId, piece: Option<crate::roads::SegmentId>, p: Vec2) -> Option<(f32, f32)> {
        let g = self.gesture(id)?;
        if !matches!(g, Gesture::Road { .. }) {
            return None;
        }
        let line = g.road_polyline();
        let total: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
        let whole = Some((0.0, total));
        let own = |sid: crate::roads::SegmentId| self.roads.try_segment(sid).is_some_and(|s| s.alive && s.way == Some(id.0));
        // This road's pieces near the click (a network laid before pieces
        // knew their road has none: the older rule below).
        let reach = Vec2::splat(40.0);
        let mine: Vec<crate::roads::SegmentId> = self.roads.segments_in_box(p - reach, p + reach).filter(|&s| own(s)).collect();
        if mine.is_empty() && !self.roads.segments.iter().any(|s| s.alive && s.way.is_some()) {
            return self.road_piece_span_by_line(&line, total, piece, p);
        }
        let near = |sid: crate::roads::SegmentId| {
            let (a, b) = self.roads.segment_points(sid);
            crate::geom::project_on_segment(p, a, b).1.distance(p)
        };
        // (Inside a junction no piece is under the click: the junction is
        // no one road's.)
        let in_junction = piece.is_none() && self.junction_at(p, 0.0).is_some();
        let under = piece.filter(|&s| own(s)).or_else(|| {
            if in_junction {
                return None;
            }
            mine.iter()
                .copied()
                .map(|s| (near(s), s))
                .filter(|(d, s)| *d <= self.roads.segment(*s).half_width() + PIECE_SLACK)
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map(|(_, s)| s)
        });
        if let Some(sid) = under {
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for s in self.road_run(sid).into_iter().filter(|&s| own(s)) {
                let s = self.roads.segment(s);
                for n in [s.a, s.b] {
                    let a = crate::plan::arc_of(&line, self.roads.node(n).pos);
                    lo = lo.min(a);
                    hi = hi.max(a);
                }
            }
            return if lo < hi { Some((lo, hi)) } else { whole };
        }
        // No piece of this road under the click (inside a junction, or off
        // the asphalt): the stretch between its junctions either side.
        let at = crate::plan::arc_of(&line, p);
        if crate::geom::distance_to_polyline(p, &line) > 30.0 {
            return whole;
        }
        let mut stops: Vec<f32> = vec![0.0, total];
        for (_, seg) in self.roads.alive_segments().filter(|(s, _)| own(*s)) {
            for n in [seg.a, seg.b] {
                if self.roads.neighbors(n).count() != 2 {
                    stops.push(crate::plan::arc_of(&line, self.roads.node(n).pos));
                }
            }
        }
        let lo = stops.iter().copied().filter(|&a| a < at - 0.5).fold(0.0f32, f32::max);
        let hi = stops.iter().copied().filter(|&a| a > at + 0.5).fold(total, f32::min);
        if lo < hi { Some((lo, hi)) } else { whole }
    }

    /// [r30-roads] The built pieces of road `id` (`Segment::way`) in the
    /// stretch `span` (metres along its drawn line, as `road_piece_span`
    /// gives it): what a Bulldoze click there takes, as Bulldoze shows it.
    /// Empty for a road only planned.
    pub fn road_piece_lines(&self, id: GestureId, span: (f32, f32)) -> Vec<(Vec2, Vec2)> {
        let Some(g) = self.gesture(id).filter(|g| g.is_road()) else { return Vec::new() };
        let line = g.road_polyline();
        let within = |p: Vec2| {
            let a = crate::plan::arc_of(&line, p);
            a >= span.0 - 0.5 && a <= span.1 + 0.5
        };
        self.roads
            .alive_segments()
            .filter(|(_, s)| s.way == Some(id.0))
            .map(|(sid, _)| self.roads.segment_points(sid))
            .filter(|&(a, b)| within(a) && within(b))
            .collect()
    }

    /// [r25-roadfix] Does the stretch `span` of road `id` take all of it?
    /// The tools then say "whole road" and ask first.
    pub fn road_piece_whole(&self, id: GestureId, span: (f32, f32)) -> bool {
        self.road_length(id).is_some_and(|total| span.0 <= 0.5 && span.1 >= total - 0.5)
    }

    /// [r25-roadfix] Road `id`'s length along its drawn polyline (as
    /// `road_piece_span` measures).
    pub fn road_length(&self, id: GestureId) -> Option<f32> {
        let g = self.gesture(id)?;
        let line = g.road_polyline();
        Some(line.windows(2).map(|w| w[0].distance(w[1])).sum())
    }

    /// [r25-roadfix] The street name road `id` is built as by `at` (a road
    /// may run through several named streets): its piece nearest there.
    pub fn road_name(&self, id: GestureId, at: Vec2) -> Option<String> {
        self.roads
            .alive_segments()
            .filter(|(_, s)| s.way == Some(id.0))
            .map(|(sid, _)| {
                let (a, b) = self.roads.segment_points(sid);
                (crate::geom::project_on_segment(at, a, b).1.distance(at), sid)
            })
            .min_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)))
            .and_then(|(_, sid)| self.streets.of(sid))
            .map(|st| st.name.clone())
    }

    /// [pt-ux] The older rule, for a network whose pieces do not know their
    /// road: the piece's run, where it lies within 3 m of the drawn line.
    fn road_piece_span_by_line(&self, line: &[Vec2], total: f32, piece: Option<crate::roads::SegmentId>, p: Vec2) -> Option<(f32, f32)> {
        let whole = Some((0.0, total));
        let Some(sid) = piece.filter(|s| self.roads.try_segment(*s).is_some_and(|s| s.alive)) else { return whole };
        // The piece must lie on this road (not a neighbour met at a joint).
        let seg = self.roads.segment(sid);
        let mid = (self.roads.node(seg.a).pos + self.roads.node(seg.b).pos) * 0.5;
        if crate::geom::distance_to_polyline(mid, line) > 3.0 || crate::geom::distance_to_polyline(p, line) > 30.0 {
            return whole;
        }
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for s in self.road_run(sid) {
            let s = self.roads.segment(s);
            for n in [s.a, s.b] {
                let q = self.roads.node(n).pos;
                // A run carrying on into another road ends where this one does.
                if crate::geom::distance_to_polyline(q, line) > 3.0 {
                    continue;
                }
                let a = crate::plan::arc_of(line, q);
                lo = lo.min(a);
                hi = hi.max(a);
            }
        }
        if !(lo < hi) {
            return whole;
        }
        Some((lo, hi))
    }

    /// [pt-ux] Take the stretch `s0`..`s1` metres along road `id` out of the
    /// plan, leaving the road either side (one undo step). The piece after
    /// the gap is a new gesture, with the road's bus lane and surface. How
    /// many roads are left of it.
    pub fn remove_road_piece(&mut self, id: GestureId, s0: f32, s1: f32) -> usize {
        let Some(g) = self.gesture(id) else { return 0 };
        let parts = g.cut_out(s0, s1);
        let left = parts.len();
        let mut it = parts.into_iter();
        let mut changes = vec![(id, it.next())];
        let mut cut = Vec::new();
        for rest in it {
            let nid = GestureId(self.next_gesture);
            self.next_gesture += 1;
            // [r42-bridges] What is left past the gap has the same bridge
            // picked for it (one that stands keeps its kind by its place).
            if let Some(kind) = self.way_bridge(id) {
                self.bridges.chosen.insert(nid.0, kind);
            }
            changes.push((nid, Some(rest)));
            cut.push((nid, id));
            // [r42-transit] What the city keeps by the way's number.
            if self.bus_lanes.contains(&id.0) {
                self.bus_lanes.insert(nid.0);
            }
            self.set_way_surface(nid, self.way_surface(id));
        }
        self.edit_project(|p| {
            p.push_many(changes);
            p.cut_from.extend(cut);
        });
        left
    }

    /// [r42-transit] Way `way` and every part of it a pending project cuts
    /// off: one street until the project is built, so what is done to the
    /// street meanwhile (a bus lane, paving) is done to its parts.
    pub(in crate::world) fn way_parts(&self, way: u64) -> Vec<u64> {
        let mut out = vec![way];
        for p in self.all_projects() {
            // (A part's number is higher than its road's: parts of parts too.)
            for (part, of) in &p.cut_from {
                if out.contains(&of.0) {
                    out.push(part.0);
                }
            }
        }
        out
    }

    /// Change the land use of a zone gesture in place.
    /// (Painted parcels are repainted with `paint_parcels`.)
    pub fn repaint_zone(&mut self, id: GestureId, land_use: LandUse) -> bool {
        match self.gesture(id) {
            Some(Gesture::Zone { polygon, .. }) => {
                self.set_gesture(id, Gesture::Zone { polygon, land_use }, true);
                true
            }
            _ => false,
        }
    }

    pub fn undo(&mut self) -> bool {
        let ok = self.project.as_mut().map_or(false, |p| p.undo());
        if ok {
            self.plan_changed();
        }
        ok
    }

    pub fn redo(&mut self) -> bool {
        let ok = self.project.as_mut().map_or(false, |p| p.redo());
        if ok {
            self.plan_changed();
        }
        ok
    }

    /// The master plan with the project applied, as of `plan_version`.
    /// Borrowed, not cloned: it is cached by `plan_changed`.
    pub fn effective_plan(&self) -> &Plan {
        match &self.plan_cache {
            Some((v, p)) if *v == self.plan_version => p,
            // Every mutation refreshes the cache; a miss means `plan_version`
            // was bumped from outside, and the master is the honest fallback.
            _ => &self.master,
        }
    }

    pub fn gesture(&self, id: GestureId) -> Option<Gesture> {
        self.effective_plan().gestures.get(&id).cloned()
    }

    pub fn preview(&self) -> PlanPreview {
        match &self.project {
            Some(p) => preview(&self.master, p),
            None => PlanPreview::default(),
        }
    }

    /// Convenience for scripts and tests: build a road right away.
    pub fn add_road(&mut self, points: &[Vec2], lanes_fwd: u8, lanes_bwd: u8) -> GestureId {
        let had_project = self.project.take();
        let id = self.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd, lanes_bwd, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        self.implement();
        self.project = had_project;
        id
    }

    /// [r19-midnight] `add_road` without the project check's trial rebuild:
    /// for works that check what the road took themselves (`cut_alley`).
    /// A `trial` stops once the lots and buildings are settled (the world
    /// is then only fit to be read and put back).
    pub(in crate::world) fn add_road_unchecked(&mut self, points: &[Vec2], lanes_fwd: u8, lanes_bwd: u8, trial: bool) -> GestureId {
        let had_project = self.project.take();
        let id = self.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd, lanes_bwd, curved: false, kind: RoadKind::Street, elevation: Vec::new(), car_only: None });
        if trial {
            self.implement_trial();
        } else {
            self.implement_unchecked();
        }
        self.project = had_project;
        id
    }

    /// Convenience for scripts and tests: a walking and cycling path right away.
    pub fn add_path(&mut self, points: &[Vec2]) -> GestureId {
        let had_project = self.project.take();
        let id = self.add_gesture(Gesture::Road { points: points.to_vec(), lanes_fwd: 0, lanes_bwd: 0, curved: false, kind: RoadKind::Path, elevation: Vec::new(), car_only: None });
        self.implement();
        self.project = had_project;
        id
    }

    /// Convenience for scripts and tests: zone right away.
    pub fn add_zone(&mut self, polygon: Vec<Vec2>, land_use: LandUse) -> Option<GestureId> {
        if polygon.len() < 3 {
            return None;
        }
        let had_project = self.project.take();
        let id = self.add_gesture(Gesture::Zone { polygon, land_use });
        self.implement();
        self.project = had_project;
        Some(id)
    }

    /// Stamp a roundabout into the active project (one undo step). The
    /// centre snaps onto a junction or road within a few metres; radius and
    /// lanes are brought within limits. Errors if another roundabout
    /// already takes the ground.
    pub fn add_roundabout(&mut self, center: Vec2, radius: f32, lanes: u8) -> Result<GestureId, String> {
        self.add_roundabout_at(center, radius, lanes, 0.0)
    }

    /// [w1-roads] [`World::add_roundabout`] at `level` metres above the
    /// ground (negative below): a raised roundabout, or one in a tunnel.
    /// Its centre snaps only onto a junction or street at about its level.
    pub fn add_roundabout_at(&mut self, center: Vec2, radius: f32, lanes: u8, level: f32) -> Result<GestureId, String> {
        let center = if level.abs() < crate::roads::GRADE_SEPARATION { self.roundabout_snap(center) } else { center };
        let ring = crate::roads::Ring::new(center, radius, lanes).at_level(level);
        if crate::plan::ring_effect(self.effective_plan(), ring).blocked {
            return Err("another roundabout already takes this ground".into());
        }
        Ok(self.add_gesture(Gesture::Roundabout { center: ring.center, radius: ring.radius, lanes: ring.lanes, level: ring.level }))
    }

    /// [r17-roundabouts] Give the roundabout nearest `near` (its centre
    /// within 30 m; of rings nested round one centre, the one whose radius
    /// is nearest `radius`, else the smallest) `lanes` ring lanes, in the
    /// active project (one undo step; implement to build it). Its outer
    /// edge stays where it is: the new lanes come out of the island, so
    /// nothing more around it is taken (a ring too small for that grows
    /// outward instead, to the smallest radius). Errors when there is no
    /// ring there or it already has those lanes.
    pub fn widen_roundabout(&mut self, near: Vec2, radius: Option<f32>, lanes: u8) -> Result<GestureId, String> {
        let lanes = lanes.clamp(1, crate::roads::RING_MAX_LANES);
        let key = |r: &crate::roads::Ring| ((r.center.distance(near) * 10.0) as i64, ((r.radius - radius.unwrap_or(0.0)).abs() * 10.0) as i64);
        let (id, ring) = self
            .effective_plan()
            .roundabouts()
            .filter(|(_, r)| r.center.distance(near) < 30.0)
            .min_by_key(|(_, r)| key(r))
            .ok_or_else(|| format!("no roundabout within 30 m of ({:.0}, {:.0})", near.x, near.y))?;
        if ring.lanes == lanes {
            return Err(format!("the roundabout already has {lanes} lane{}", if lanes == 1 { "" } else { "s" }));
        }
        let wider = crate::roads::Ring::widened(ring, lanes);
        self.set_gesture(id, Gesture::Roundabout { center: wider.center, radius: wider.radius, lanes: wider.lanes, level: wider.level }, true);
        Ok(id)
    }

    /// [r17-roundabouts] Lots with a building that changing ring `old`
    /// into `new` takes and `old` did not: under the new ring road and its
    /// pavements, or on the island where the ring grows inward (the
    /// island's lots are cut again to the smaller island and what stood
    /// there comes down).
    pub fn ring_change_takes(&self, old: crate::roads::Ring, new: crate::roads::Ring) -> Vec<LotId> {
        let before = self.roundabout_takes(old);
        let mut out: Vec<LotId> = self.roundabout_takes(new).into_iter().filter(|l| !before.contains(l)).collect();
        if new.inner_radius() < old.inner_radius() - 0.1 {
            let grid = LotGrid::new(&self.lots);
            for id in grid.near(old.center, old.inner_radius()) {
                let l = &self.lots[id];
                let far = l.polygon.iter().map(|p| p.distance(old.center)).fold(0.0, f32::max);
                if l.building.is_some() && l.center.distance(old.center) < old.inner_radius() && far > new.inner_radius() - 0.5 && !out.contains(&id) {
                    out.push(id);
                }
            }
        }
        out
    }

    /// Where a roundabout centre dropped at `p` lands: on a junction within
    /// 12 m (that junction becomes the roundabout), else on a street within
    /// 6 m, else `p`.
    pub fn roundabout_snap(&self, p: Vec2) -> Vec2 {
        let junction = self.roads.nodes.iter().enumerate().filter(|(i, n)| n.pos.distance(p) < 12.0 && self.roads.street_degree(NodeId(*i as u32)) >= 3).min_by(|a, b| a.1.pos.distance(p).total_cmp(&b.1.pos.distance(p)));
        if let Some((_, n)) = junction {
            return n.pos;
        }
        match self.roads.nearest_street(p) {
            Some((_, _, q)) if q.distance(p) < 6.0 => q,
            _ => p,
        }
    }

    /// Lots with a building that a roundabout here would take (their
    /// ground reaches under the ring road or its pavements; the inside of
    /// the ring is not taken): demolished on implement, as for any road
    /// works.
    pub fn roundabout_takes(&self, ring: crate::roads::Ring) -> Vec<LotId> {
        // [w1-roads] A ring high enough to span the lots, or bored in a
        // tunnel, takes none.
        if ring.level >= crate::pillars::SPAN_LEVEL || ring.level <= crate::roads::TUNNEL_LEVEL {
            return Vec::new();
        }
        let reach = ring.outer_radius();
        let grid = LotGrid::new(&self.lots);
        grid.near(ring.center, reach)
            .into_iter()
            .filter(|&id| {
                let l = &self.lots[id];
                // Only ground under the ring road and its pavements: the
                // inside of the ring stays open land.
                let near = if l.contains(ring.center) { 0.0 } else { crate::geom::distance_to_outline(ring.center, &l.polygon) };
                let far = l.polygon.iter().map(|p| p.distance(ring.center)).fold(0.0, f32::max);
                l.building.is_some() && near < reach && far > ring.inner_radius()
            })
            .collect()
    }
}
