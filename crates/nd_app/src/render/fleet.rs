//! [r46-boats] What all drawn boats share (`ships`: ferries and freighters,
//! `fishing`: the fishing boats): the meshes of each look, made once and worn
//! by every boat of it (`nd_procgen::terrain::boats`), the people aboard, and
//! the lamps.
//!
//! - **A boat** is an entity moved by whoever knows where it is, with its
//!   parts for children: hull and fittings in the detail bands all meshes
//!   share, clear panes close by and dark ones farther off, and what is there
//!   only at times (the gangway at a pier, the canvas in the rain, the lamps'
//!   light on its decks at night).
//! - **People** aboard are [`Someone`]s, each with a place of their own on the
//!   boat ([`Aboard`]) for as long as they are aboard, so nobody changes seats
//!   between two looks; they are moved with the deck. Those out of reach of
//!   the eye are not there.
//! - **Its lamps** join the street's (`street_look::StreetLamps::afloat`), so
//!   the nearest of them are real lights on the people, the pier and the
//!   water.

use super::cell_jobs::CellJob;
use super::mesh_util::{band_range, detail_range};
use super::stand_ins::{self, Someone};
use super::*;
use bevy::camera::visibility::VisibilityRange;
use nd_procgen::hash::hash2;
use nd_procgen::people::{tourist_key, Duty, StandIn, Stance};
use nd_procgen::terrain::boats::{self, BoatModel, Place, Post, Side, When};
use nd_procgen::{DetailBand, Lod};
use nd_sim::livery::Livery;
use std::sync::Arc;

/// People aboard are drawn within this of the eye: past it what shows of
/// someone on a bench is a pixel or two.
pub(super) const PEOPLE_REACH: f32 = 420.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum BoatLook {
    Ferry(Livery),
    CarFerry(Livery),
    /// A fishing boat, in one of its paints.
    Fishing(Livery, u8),
    Sampan(u8),
    /// Not a boat: the boxes one lands on the quay.
    Landed,
}

impl BoatLook {
    fn model(self) -> BoatModel {
        match self {
            BoatLook::Ferry(l) => boats::ferry(l),
            BoatLook::CarFerry(l) => boats::car_ferry(l),
            BoatLook::Fishing(l, paint) => boats::fishing_boat(l, paint),
            BoatLook::Sampan(paint) => boats::sampan(paint),
            BoatLook::Landed => boats::landed_boxes(),
        }
    }
}

/// The look a boat has now: its port's (`now`) is read again only while it
/// lies at a quay. A district painted over, or another look picked for the
/// port, changes no boat out on the water.
pub(super) fn wears(was: Option<BoatLook>, moored: bool, now: impl FnOnce() -> BoatLook) -> BoatLook {
    was.filter(|_| !moored).unwrap_or_else(now)
}

/// What a part wears.
#[derive(Clone, Copy, PartialEq)]
enum Skin {
    /// One of the boats' own surfaces ([`Fleet::afloat`]).
    Lit(Surface),
    /// Lamps and lit windows (`lights::tag_windows`).
    Glow,
    /// Clear panes, as the vehicles'.
    Glass,
    /// The lamps' light, added to what it falls on.
    Light,
}

struct Part<M = Handle<Mesh>> {
    mesh: M,
    skin: Skin,
    range: Option<VisibilityRange>,
    /// Only the hull and the houses cast a shadow, not the fittings.
    shadow: bool,
}

/// One look of boat, ready to be drawn.
pub(super) struct Drawn<M = Handle<Mesh>> {
    hull: Vec<Part<M>>,
    light: Vec<Part<M>>,
    at_times: Vec<(When, Vec<Part<M>>)>,
    /// Its places, lamps and lanes (the meshes are gone from it).
    pub model: BoatModel,
}

impl Drawn<Mesh> {
    /// The whole of it but for the city's stock of meshes: a big boat is
    /// 50,000 triangles with the light on its decks, too long for a frame.
    fn make(look: BoatLook) -> Self {
        let mut m = look.model();
        let parts = |g: &mut Geometry, afar: bool| -> Vec<Part<Mesh>> {
            lights::tag_windows(g, None);
            let g = &*g;
            let near = Lod::DETAIL.into_iter().flat_map(|l| g.detail_iter(l).map(move |(s, m)| (l, s, m)));
            g.iter()
                .map(|(s, m)| (Lod::Base, s, m))
                .chain(near)
                .map(|(lod, s, mesh)| {
                    let range = if afar {
                        // From where the clear panes end.
                        Some(VisibilityRange { start_margin: DetailBand::Close.fade(), end_margin: f32::MAX..f32::MAX, use_aabb: false })
                    } else {
                        (lod != Lod::Base).then(|| detail_range(lod))
                    };
                    Part { mesh: shared_mesh(mesh, !s.is_glow()), shadow: !s.is_glow() && !afar && matches!(lod, Lod::Base | Lod::Mid), skin: if s.is_glow() { Skin::Glow } else { Skin::Lit(s) }, range }
                })
                .collect()
        };
        let mut hull = parts(&mut m.geo, false);
        hull.extend(parts(&mut m.afar, true));
        let at_times = std::mem::take(&mut m.at_times).into_iter().map(|(w, mut g)| (w, parts(&mut g, false))).collect();
        if !m.glass.is_empty() {
            hull.push(Part { mesh: shared_mesh(&m.glass, false), skin: Skin::Glass, range: Some(band_range(DetailBand::Close)), shadow: false });
        }
        let light = if m.lit.is_empty() { Vec::new() } else { vec![Part { mesh: shared_mesh(&m.lit, false), skin: Skin::Light, range: None, shadow: false }] };
        (m.geo, m.glass, m.afar, m.lit) = default();
        Drawn { hull, light, at_times, model: m }
    }

    fn stock(self, meshes: &mut Assets<Mesh>) -> Drawn {
        let mut stock = |parts: Vec<Part<Mesh>>| parts.into_iter().map(|p| Part { mesh: meshes.add(p.mesh), skin: p.skin, range: p.range, shadow: p.shadow }).collect::<Vec<Part>>();
        Drawn { hull: stock(self.hull), light: stock(self.light), at_times: self.at_times.into_iter().map(|(w, p)| (w, stock(p))).collect(), model: self.model }
    }
}

#[derive(Resource, Default)]
pub(super) struct Fleet {
    looks: HashMap<BoatLook, Arc<Drawn>>,
    /// Those asked for and not made yet.
    making: HashMap<BoatLook, CellJob<Drawn<Mesh>>>,
    /// The surfaces without the drift of tone and the stains they have by
    /// where they lie in the city, which would run over a moving boat.
    afloat: HashMap<Surface, Handle<StandardMaterial>>,
    light: Option<Handle<StandardMaterial>>,
    glass: Option<Handle<car_paint::CarPaintMaterial>>,
    /// How strong `light` is now, in 32nds.
    lit: Option<i32>,
}

/// Every part of a boat (and its root).
#[derive(Component, Clone, Copy)]
pub(super) struct BoatPart;

/// A boat's entities.
pub(super) struct Hull {
    pub root: Entity,
    light: Entity,
    at_times: Vec<(When, Entity)>,
    /// The lines to the bollards of its quay.
    lines: Option<Entity>,
    /// What it was shown for: in the dark, in the rain, doing what.
    shows: Option<(bool, bool, Now)>,
}

/// What a boat is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Now {
    /// The dock it lies at, and on which side of it.
    pub quay: Option<(nd_sim::BuildingId, Side)>,
    /// Its nets are over the side.
    pub nets: bool,
    pub under_way: bool,
    /// Quarters of a day's catch on its deck.
    pub laden: u8,
}

impl Now {
    fn is(self, w: When, rain: bool) -> bool {
        let side = self.quay.map(|(_, s)| s);
        match w {
            When::Rain => rain,
            When::Alongside(s) => side == Some(s),
            When::Closed(s) => side != Some(s),
            When::NetsOut => self.nets,
            When::NetsIn => !self.nets,
            When::UnderWay => self.under_way,
            When::AtRest => !self.under_way,
            When::Laden(k) => self.laden >= k,
        }
    }
}

impl Fleet {
    /// Whole paint, on steel or on a yacht's gelcoat.
    pub fn paint(&self) -> Handle<StandardMaterial> {
        self.afloat.get(&Surface::Matte).cloned().unwrap_or_default()
    }

    /// What this frame's boats are drawn with.
    fn ready(&mut self, mats: &Materials, vr: &VehicleRender, materials: &mut Assets<StandardMaterial>) {
        self.glass = vr.cabin_glass.clone();
        if self.light.is_none() {
            self.light = Some(materials.add(StandardMaterial { base_color: Color::BLACK, unlit: true, alpha_mode: AlphaMode::Add, depth_bias: AFTER_GLASS, ..default() }));
        }
        if self.afloat.is_empty() {
            for s in Surface::ALL.into_iter().filter(|s| !s.is_glow()) {
                if matches!(s, Surface::Leaves | Surface::Bark) {
                    // The plants' own shader knows them by this one.
                    self.afloat.insert(s, mats.surface(s));
                    continue;
                }
                let Some(mut m) = materials.get(&mats.surface(s)).cloned() else { continue };
                m.parallax_mapping_method = bevy::pbr::ParallaxMappingMethod::Relief { max_steps: materials::surface_code(s) & 0xff00_ff00 };
                if s == Surface::Matte {
                    // Whole paint on steel. The city's is scratched for poles
                    // and grilles, and a cabin's side in it looks like plaster.
                    let mean = materials::ALBEDO_GAIN * 0.5;
                    m = StandardMaterial { base_color: LinearRgba::rgb(mean, mean, mean).into(), perceptual_roughness: 0.55, reflectance: m.reflectance, parallax_mapping_method: m.parallax_mapping_method, ..default() };
                }
                self.afloat.insert(s, materials.add(m));
            }
        }
    }

    /// `look`'s meshes, made once for all its boats, beside the frames. None:
    /// they are on their way (the loading card waits for them).
    pub fn look(&mut self, look: BoatLook) -> Option<Arc<Drawn>> {
        let d = self.looks.get(&look).cloned();
        if d.is_none() {
            self.making.entry(look).or_insert_with(|| CellJob::detached(move |_| Some(Drawn::make(look))));
        }
        d
    }

    /// Take in the looks that are made, whoever still wants them.
    fn take(&mut self, meshes: &mut Assets<Mesh>) {
        for (look, mut job) in self.making.extract_if(|_, j| j.finished()) {
            if let Some(d) = job.take() {
                self.looks.insert(look, Arc::new(d.stock(meshes)));
            }
        }
    }

    fn part(&self, commands: &mut Commands, mats: &Materials, p: &Part, of: Entity) -> Entity {
        let mut e = commands.spawn((Mesh3d(p.mesh.clone()), Transform::IDENTITY, BoatPart, ShipTag, ChildOf(of)));
        match p.skin {
            Skin::Lit(s) => e.insert(MeshMaterial3d(self.afloat.get(&s).cloned().unwrap_or_default())),
            Skin::Glow => e.insert((MeshMaterial3d(mats.windows.clone()), NotShadowReceiver)),
            Skin::Glass => e.insert((MeshMaterial3d(self.glass.clone().unwrap_or_default()), NotShadowReceiver)),
            Skin::Light => e.insert((MeshMaterial3d(self.light.clone().unwrap_or_default()), NotShadowReceiver)),
        };
        if !p.shadow {
            e.insert(NotShadowCaster);
        }
        if let Some(r) = &p.range {
            e.insert(r.clone());
        }
        e.id()
    }

    /// A new boat of a look, hidden till it is placed.
    pub fn launch(&self, commands: &mut Commands, mats: &Materials, d: &Drawn) -> Hull {
        let root = commands.spawn((Transform::IDENTITY, Visibility::Hidden, BoatPart, ShipTag)).id();
        let mut group = |parts: &[Part]| {
            let e = commands.spawn((Transform::IDENTITY, Visibility::Hidden, BoatPart, ChildOf(root))).id();
            for p in parts {
                self.part(commands, mats, p, e);
            }
            e
        };
        let light = group(&d.light);
        let at_times = d.at_times.iter().map(|(w, parts)| (*w, group(parts))).collect();
        for p in &d.hull {
            self.part(commands, mats, p, root);
        }
        Hull { root, light, at_times, lines: None, shows: None }
    }
}

/// How the boats are lit and kept this frame, the same for all of them.
#[derive(Clone, Copy)]
pub(super) struct Weather {
    pub eye: Vec3,
    /// The deck lamps are on.
    pub dark: bool,
    pub rain: bool,
    pub time: f32,
}

/// What a frame's boats need of the app, together.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Yard<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub sim: Res<'w, Sim>,
    pub mats: Res<'w, Materials>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub fleet: ResMut<'w, Fleet>,
    pub lamps: ResMut<'w, street_look::StreetLamps>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    lighting: Res<'w, Lighting>,
    look: Res<'w, sky::SkyLook>,
    time: Res<'w, Time>,
    camera: Query<'w, 's, &'static GlobalTransform, With<Camera3d>>,
    parts: Query<'w, 's, (&'static mut Transform, &'static mut Visibility), (With<BoatPart>, Without<Someone>)>,
    people: Query<'w, 's, (&'static mut Someone, &'static mut Transform), Without<BoatPart>>,
}

impl Yard<'_, '_> {
    pub fn weather(&mut self) -> Weather {
        let night = street_look::lamp_night(self.look.daylight);
        let k = (night * 32.0).round() as i32;
        if self.fleet.lit != Some(k) {
            self.fleet.lit = Some(k);
            if let Some(mut m) = self.fleet.light.as_ref().and_then(|h| self.materials.get_mut(h)) {
                let k = DECK_LIGHT * k as f32 / 32.0;
                m.base_color = LinearRgba::rgb(k, k, k).into();
            }
        }
        Weather { eye: self.camera.iter().next().map_or(Vec3::ZERO, |t| t.translation()), dark: k > 0, rain: climate::umbrella_weather(&self.sim.world, &self.lighting), time: self.time.elapsed_secs() }
    }

    /// Put a boat where it is, with what shows of it while it does `now`.
    pub fn place(&mut self, h: &mut Hull, d: &Drawn, at: Transform, w: Weather, now: Now) {
        // (Launched this frame: its entities are there from the next one on.)
        let Ok((mut tf, mut vis)) = self.parts.get_mut(h.root) else { return };
        tf.set_if_neq(at);
        vis.set_if_neq(Visibility::Inherited);
        let shows = (w.dark, w.rain, now);
        if h.shows != Some(shows) {
            if h.shows.is_none_or(|(_, _, n)| n.quay != now.quay) {
                self.moor(h, d, at, now);
            }
            h.shows = Some(shows);
            let mut show = |e: Entity, on: bool| {
                if let Ok((_, mut v)) = self.parts.get_mut(e) {
                    v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
                }
            };
            show(h.light, w.dark);
            for (when, e) in &h.at_times {
                show(*e, now.is(*when, w.rain));
            }
        }
        if w.dark && at.translation.distance(w.eye) < street_look::LAMP_REACH {
            self.lamps.afloat.extend(d.model.lamps.iter().filter(|l| l.real).map(|l| street_look::AfloatLamp { at: at.transform_point(l.at), rgb: l.rgb, k: l.k }));
        }
    }

    /// Its lines from the foremost and the last cleat of the quay's side to
    /// the nearest bollards, while it lies there.
    fn moor(&mut self, h: &mut Hull, d: &Drawn, at: Transform, now: Now) {
        if let Some(e) = h.lines.take() {
            self.commands.entity(e).despawn();
        }
        let Some((port, side)) = now.quay.and_then(|(b, s)| Some((self.sim.world.ports.port_of(b)?, s))) else { return };
        let bollards = nd_procgen::terrain::bollards(port);
        let to_boat = at.compute_affine().inverse();
        let cleats = || d.model.cleats.iter().copied().filter(|c| c.z * side.sign() >= 0.0);
        let ends = [cleats().max_by(|a, b| a.x.total_cmp(&b.x)), cleats().min_by(|a, b| a.x.total_cmp(&b.x))];
        let mut m = MeshData::default();
        for c in ends.into_iter().flatten() {
            let Some(b) = bollards.iter().map(|b| to_boat.transform_point3(*b)).min_by(|a, b| a.distance(c).total_cmp(&b.distance(c))) else { continue };
            if b.distance(c) < LINE {
                m.wire(c, b - Vec3::Y * 0.18, 0.05 * b.distance(c), 0.045, [0.42, 0.36, 0.25, 1.0]);
            }
        }
        if !m.is_empty() {
            let rope = Part { mesh: self.meshes.add(shared_mesh(&m, true)), skin: Skin::Lit(Surface::Matte), range: Some(band_range(DetailBand::Near)), shadow: false };
            h.lines = Some(self.fleet.part(&mut self.commands, &self.mats, &rope, h.root));
        }
    }

    /// Put something of a boat's that is not part of it where it is, or away.
    pub fn set(&mut self, e: Entity, at: Option<Transform>) {
        let Ok((mut tf, mut vis)) = self.parts.get_mut(e) else { return };
        if let Some(at) = at {
            tf.set_if_neq(at);
        }
        vis.set_if_neq(if at.is_some() { Visibility::Inherited } else { Visibility::Hidden });
    }

    pub fn scrap(&mut self, h: &Hull) {
        self.commands.entity(h.root).despawn();
    }
}

/// How far a mooring line reaches.
const LINE: f32 = 16.0;

/// The additive light's strength at night. Its mesh has what falls on a square
/// meter from lamps of `k` times a street lamp's light (`cos / d²`, times what
/// the deck gives back); a street lamp's `LAMP_LUMENS` a meter away light a
/// white floor to this on the screen.
const DECK_LIGHT: f32 = 66.0;

/// The light in a saloon is drawn after its panes, whichever of the two lies
/// nearer to the eye: added to what they let through, it would flicker as one
/// goes around the boat.
const AFTER_GLASS: f32 = 40.0;

/// Before the frame's boats are placed: what they are drawn with, and none of
/// last frame's lamps.
pub(super) fn fit_out(mut lamps: ResMut<street_look::StreetLamps>, mut fleet: ResMut<Fleet>, mats: Res<Materials>, vr: Res<VehicleRender>, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    fleet.ready(&mats, &vr, &mut materials);
    fleet.take(&mut meshes);
    if !lamps.afloat.is_empty() {
        lamps.afloat.clear();
    }
}

/// Someone aboard, as whoever knows them has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Who {
    Citizen(nd_sim::CitizenId),
    Visitor(nd_sim::tourism::TouristId),
    /// Counted aboard and not known by name: the boat's n-th.
    Passenger(u32),
    /// The boat's `n`-th hand (0: its skipper), at the `spot`-th place there
    /// is for a post: whatever they do, the same person.
    Crew { n: u8, post: Post, spot: u8 },
}

/// Looks passengers nobody knows by name share: more than one sees at once.
const STRANGERS: u64 = 144;

impl Who {
    /// How they look at `p` on the boat with the seed `boat`; None: gone.
    fn someone(self, w: &World, boat: u64, p: &Place) -> Option<Someone> {
        let stance = match p.post {
            Post::Seat | Post::Mend => Stance::Bench,
            Post::Helm => Stance::Panel,
            Post::Haul => Stance::Haul,
            Post::Rail | Post::Gangway(_) => Stance::Up,
        };
        let who = match self {
            Who::Citizen(id) => Someone::from(&StandIn::of(w.citizens.get(id)?, Vec3::ZERO, 0.0).as_(Duty::Own, stance)),
            Who::Visitor(id) => {
                let t = w.tourism.tourists.get(id)?;
                let look = nd_sim::looks::Appearance::of_seed(t.seed, t.age, t.class);
                let mut key = tourist_key(&look, t.age, t.class);
                key.stance = stance;
                Someone::new(key, look.stature(t.age), t.seed)
            }
            Who::Passenger(n) => {
                let seed = hash2(boat, n as u64);
                let of = hash2(seed % STRANGERS, 0x50A7);
                // (Few children on their own way, few very old.)
                let age = match of % 20 {
                    0 | 1 => 6 + (of >> 8) % 11,
                    2..=4 => 60 + (of >> 8) % 22,
                    _ => 18 + (of >> 8) % 42,
                };
                let class = [nd_sim::Tier::Low, nd_sim::Tier::Low, nd_sim::Tier::Mid, nd_sim::Tier::Mid, nd_sim::Tier::High][((of >> 20) % 5) as usize];
                Someone::from(&StandIn::new(of, age as u8, class, Vec3::ZERO, 0.0).as_(Duty::Own, stance).faced(seed))
            }
            Who::Crew { n, post, .. } => {
                let seed = hash2(boat, 0xC3E3 ^ (n as u64) << 8);
                let duty = if matches!(post, Post::Gangway(_)) { Duty::Site } else { Duty::Own };
                Someone::from(&StandIn::new(seed, 24 + (seed % 38) as u8, nd_sim::Tier::Low, Vec3::ZERO, 0.0).as_(duty, stance))
            }
        };
        Some(Someone { carried: true, reach: PEOPLE_REACH, ..who })
    }
}

/// The people drawn aboard one boat, each at a place of their own.
#[derive(Default)]
pub(super) struct Aboard {
    at: HashMap<Who, (usize, Entity)>,
    taken: HashSet<usize>,
    /// The places for passengers in the order they are taken.
    order: Vec<usize>,
    /// Whom the last [`Yard::seat`] was for (None: nobody is drawn).
    key: Option<u64>,
}

/// The passengers' places in the order they fill: all over the boat, some at
/// the rail before the benches are full.
fn seating(places: &[Place], boat: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..places.len()).filter(|&k| matches!(places[k].post, Post::Seat | Post::Rail)).collect();
    order.sort_by_key(|&k| hash2(boat, k as u64));
    order
}

impl Yard<'_, '_> {
    /// Have just these people aboard, and no one if the boat is out of reach:
    /// `crew` at their posts, `passengers` where there is room. `key`: changes
    /// when either does.
    pub fn seat(&mut self, a: &mut Aboard, places: &[Place], boat: u64, key: u64, crew: impl FnOnce() -> Vec<Who>, passengers: impl FnOnce(&World) -> Vec<Who>) {
        if a.key == Some(key) {
            return;
        }
        if a.key.replace(key).is_none() {
            a.order = seating(places, boat);
        }
        let mut want = crew();
        want.extend(passengers(&self.sim.world).into_iter().take(a.order.len()));
        let keep: HashSet<Who> = want.iter().copied().collect();
        let gone: Vec<Who> = a.at.keys().copied().filter(|w| !keep.contains(w)).collect();
        for w in gone {
            if let Some((k, e)) = a.at.remove(&w) {
                a.taken.remove(&k);
                self.commands.entity(e).despawn();
            }
        }
        let mut free = 0;
        for who in want {
            if a.at.contains_key(&who) {
                continue;
            }
            let place = match who {
                Who::Crew { post, spot, .. } => (0..places.len()).filter(|&k| places[k].post == post).nth(spot as usize),
                _ => {
                    while a.order.get(free).is_some_and(|k| a.taken.contains(k)) {
                        free += 1;
                    }
                    a.order.get(free).copied()
                }
            };
            let Some(k) = place else { continue };
            let Some(s) = who.someone(&self.sim.world, boat, &places[k]) else { continue };
            let e = self.commands.spawn(stand_ins::bundle(s, Transform::from_xyz(0.0, -500.0, 0.0))).id();
            a.taken.insert(k);
            a.at.insert(who, (k, e));
        }
    }

    /// Everyone aboard goes ashore, or out of sight.
    pub fn clear(&mut self, a: &mut Aboard) {
        for (_, (_, e)) in a.at.drain() {
            self.commands.entity(e).despawn();
        }
        a.taken.clear();
        a.key = None;
    }

    /// Those aboard stand and sit on the deck where it is now.
    pub fn carry(&mut self, a: &Aboard, places: &[Place], at: Transform) {
        for (k, e) in a.at.values() {
            if let Ok((s, mut t)) = self.people.get_mut(*e) {
                t.set_if_neq(at * s.stand(places[*k].at, places[*k].yaw));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The district is painted over while a boat is out: it keeps its look
    /// until its next call.
    #[test]
    fn a_boat_changes_its_look_at_the_quay_only() {
        let (old, new) = (BoatLook::Ferry(Livery::Kowloon), BoatLook::Ferry(Livery::Steam));
        assert_eq!(wears(Some(old), false, || new), old);
        assert_eq!(wears(Some(old), true, || new), new);
        // One seen for the first time, wherever it is.
        assert_eq!(wears(None, false, || new), new);
    }

    /// The gangway is out on the pier's side while the boat lies there, and
    /// chains close every other gate.
    #[test]
    fn a_gate_is_open_or_chained() {
        let at_pier = Now { quay: Some((nd_sim::BuildingId::default(), Side::Port)), ..default() };
        for (now, port, starboard) in [(at_pier, true, false), (Now { under_way: true, ..default() }, false, false)] {
            for (side, open) in [(Side::Port, port), (Side::Starboard, starboard)] {
                assert_eq!(now.is(When::Alongside(side), false), open);
                assert_eq!(now.is(When::Closed(side), false), !open);
            }
        }
        assert!(at_pier.is(When::AtRest, false) && !at_pier.is(When::UnderWay, false));
        assert!(at_pier.is(When::Rain, true) && !at_pier.is(When::Rain, false));
    }

    /// What burns after dark only is out by day, on every boat: the window
    /// shader knows it by its mark (`lights::window_dark`).
    #[test]
    fn a_boats_lights_are_out_by_day() {
        let looks = Livery::ALL.into_iter().flat_map(|l| [BoatLook::Ferry(l), BoatLook::CarFerry(l), BoatLook::Fishing(l, 0)]);
        for look in looks {
            let m = look.model();
            let marked = |g: &Geometry| g.iter().filter(|(s, _)| s.is_glow()).flat_map(|(_, m)| &m.colors).filter(|c| (c[3] - nd_procgen::NIGHT_MARK).abs() < 0.01).count();
            let night = marked(&m.geo) + marked(&m.afar);
            let d = Drawn::make(look);
            let glow = d.hull.iter().filter(|p| p.skin == Skin::Glow).filter_map(|p| p.mesh.attribute(Mesh::ATTRIBUTE_UV_0));
            let out = glow.map(|uv| if let bevy::mesh::VertexAttributeValues::Float32x2(uv) = uv { uv.iter().filter(|uv| uv[0] == -3.0).count() } else { 0 }).sum::<usize>();
            assert!(night > 0 && out == night, "{look:?}: {out} of {night} night lights are out by day");
        }
    }

    /// A look is made beside the frames, and taken in though nobody asks for
    /// it again: the loading card waits until no job is out.
    #[test]
    fn a_look_is_made_beside_the_frames() {
        let (mut fleet, mut meshes) = (Fleet::default(), Assets::<Mesh>::default());
        let look = BoatLook::Sampan(1);
        assert!(fleet.look(look).is_none(), "made while the frame waits");
        for _ in 0..4000 {
            fleet.take(&mut meshes);
            if fleet.making.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(fleet.making.is_empty(), "never taken in");
        assert!(fleet.look(look).is_some_and(|d| d.hull.iter().all(|p| meshes.get(&p.mesh).is_some())));
    }

    /// The same boat fills the same way each time, each place once.
    #[test]
    fn a_boat_fills_the_same_way_each_time() {
        let m = boats::ferry(Livery::Kowloon);
        let (a, b) = (seating(&m.places, 9), seating(&m.places, 9));
        assert_eq!(a, b);
        assert_ne!(a, seating(&m.places, 10));
        let seats = m.places.iter().filter(|p| matches!(p.post, Post::Seat | Post::Rail)).count();
        assert_eq!(a.iter().collect::<HashSet<_>>().len(), seats);
    }
}
