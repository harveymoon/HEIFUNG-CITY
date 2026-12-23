//! [looks] Citizens drawn with their own look.
//!
//! Every figure is a small vertex-coloured mesh (`nd_procgen::people`),
//! built once per quantised look (`PersonKey`) and shared by everyone who
//! looks alike; size is the entity's scale. All of them use one lit
//! material whose emissive map is the trim palette, so the whole crowd is a
//! single material (batched across meshes) however varied it is.
//!
//! The mesh cache is bounded (`FigureCache`): only people outdoors hold a
//! figure (indoors they drop back to the plain stand-in, releasing it), and
//! when the cache is full the look least recently on the street goes. The
//! people nearest the camera claim their figures first, so when more looks
//! are outdoors than the cache holds it is the distant ones that borrow a
//! cached figure of the same silhouette.

use super::*;
use nd_sim::hash::{FastMap, FastSet};
use nd_procgen::people::{emissive_palette, person_key, person_mesh, FigureCache, PersonKey, EMISSIVE_CELLS};

/// Figures kept at most.
pub const MESH_CAP: usize = 1024;

#[derive(Resource)]
pub(super) struct PeopleRender {
    material: Option<Handle<StandardMaterial>>,
    pub(super) cache: FigureCache<Handle<Mesh>>,
    /// [r45-people] Figures built for this frame, on their way to the cache.
    ready: HashMap<PersonKey, Mesh>,
    night_key: Option<i32>,
    /// [r11-adopt-frames] The crowd as `sync_citizens` last worked it out.
    pub(super) crowd: Crowd,
}

/// [r11-adopt-frames] Who is out and how they look, kept while the city on
/// screen stays the same (`SimCore::changes`).
#[derive(Default)]
pub(super) struct Crowd {
    /// What the crowd was worked out for: the city's change count, its
    /// generation, the Underground view, plain figures.
    pub(super) key: Option<(u64, u64, bool, bool)>,
    /// Everyone shown.
    pub(super) outdoors: Vec<Outdoors>,
    /// [r44-tick] The looks among them, each once, and where each is in it.
    pub(super) looks_out: Vec<PersonKey>,
    pub(super) look_at: FastMap<PersonKey, u32>,
    /// [r44-tick] `outdoors` nearest the eye first (distance squared,
    /// index), where the eye stood when they were sorted, and the looks of
    /// the nearest: those no newcomer pushes out of the cache.
    pub(super) order: Vec<(f32, u32)>,
    pub(super) sorted_from: Option<SVec2>,
    protected: Vec<u32>,
    /// [r44-tick] What `spots`, `away`, `down`, `homeless` and `cars` were
    /// read for: the city (as `key`) and the shop doors drawn.
    placed: Option<((u64, u64, bool, bool), u64)>,
    /// Where those stand who are drawn elsewhere than the sim has them, and
    /// which way they face (`citizens::lunch_spots` and the others).
    pub(super) spots: FastMap<CitizenId, (SVec2, f32)>,
    /// Those of them shown though the sim has them indoors: at an
    /// observatory's viewers, on a site's crew, up in a cab.
    pub(super) away: FastSet<CitizenId>,
    /// The operators up in cabs (the cab's floor, their heading).
    pub(super) cabs: HashMap<CitizenId, (Vec3, f32)>,
    pub(super) down: HashSet<CitizenId>,
    /// [r11-adopt-frames] The households sleeping rough, gathered once (each
    /// idle figure's pose looked through the whole list).
    pub(super) homeless: HashSet<nd_sim::HouseholdId>,
    /// [r29-cycling] The cars on the road, for the riders beside them.
    pub(super) cars: crate::rider_pose::CarCells,
    /// [r11-adopt-frames] Looks drawn from seeds, by citizen ([`kept_look`]).
    pub(super) looks: FastMap<CitizenId, KeptLook>,
    /// Everyone's entity and looks pass flags: shown (1), in the spotlight (2).
    pub(super) flags: Vec<(CitizenId, Entity, u8)>,
    /// What the materials were last chosen for (generation, Underground
    /// view, plain figures, the selected citizen, the figures' material):
    /// when it moves, everyone is set again.
    pub(super) looks_key: Option<(u64, bool, bool, Option<CitizenId>, AssetId<StandardMaterial>)>,
    /// The city change count the looks pass last ran for, the flags each
    /// figure was last set by (only those whose flags moved are set
    /// again), and whether some figure was not reachable yet (spawned that
    /// frame).
    pub(super) looks_seen: Option<u64>,
    pub(super) applied: FastMap<CitizenId, u8>,
    pub(super) looks_missed: bool,
}

/// [r44-tick] Someone shown: their figure, its look (in `Crowd::looks_out`),
/// their stature and where they stand.
#[derive(Clone, Copy)]
pub(super) struct Outdoors {
    pub(super) id: CitizenId,
    pub(super) e: Entity,
    pub(super) look: u32,
    pub(super) stature: f32,
    pub(super) at: SVec2,
}

impl Crowd {
    /// [r44-tick] Where those are drawn that the sim has elsewhere, who is
    /// down, who sleeps rough and the cars on the road, read again when the
    /// city changed (`key`), a shop door was drawn or a cab moved. True:
    /// someone may stand elsewhere than before.
    pub(super) fn place(&mut self, w: &nd_sim::World, key: (u64, u64, bool, bool)) -> bool {
        let now = (key, citizens::doors_drawn());
        let cabs = crate::machine_select::cab_seats();
        if self.placed == Some(now) && self.cabs == cabs {
            return false;
        }
        if self.placed.is_none_or(|(k, _)| k != key) {
            self.down = w.down_on_street();
            self.homeless = w.homeless_households();
            self.cars = crate::rider_pose::road_cars(w);
        }
        self.placed = Some(now);
        self.spots.clear();
        self.away.clear();
        // [r19-feat2] Where each of them stands: at their shop's own door.
        self.spots.extend(citizens::lunch_spots(w));
        // [r25-viewdeck] Observatory visitors out at its coin-op viewers.
        let viewing = citizens::viewer_spots(w);
        self.away.extend(viewing.keys());
        self.spots.extend(viewing);
        // [r25-viewdeck] Ferry riders on the pier in a queue for the gangway
        // (under the shelter in the rain).
        self.spots.extend(citizens::ferry_queue_spots(w));
        self.spots.extend(citizens::bus_stop_spots(w));
        // [r34-builders] Site and clean-up crews at work, on the job where
        // they work (`machine_select::crew_spots`), and the operators up in
        // the cabs of the cranes and excavators (at the cab floor's height).
        let crew = crate::machine_select::crew_spots(w);
        self.away.extend(crew.keys());
        self.spots.extend(crew);
        self.away.extend(cabs.keys());
        self.spots.extend(cabs.iter().map(|(k, (p, h))| (*k, (SVec2::new(p.x, p.z), *h))));
        self.cabs = cabs;
        true
    }

    /// [r44-tick] Sort those outdoors by their distance from `eye`: the
    /// nearest claim figures before the distant.
    pub(super) fn sort_from(&mut self, eye: SVec2) {
        self.sorted_from = Some(eye);
        let spots = &self.spots;
        self.order.clear();
        self.order.extend(self.outdoors.iter().enumerate().map(|(k, o)| (spots.get(&o.id).map_or(o.at, |x| x.0).distance_squared(eye), k as u32)));
        self.order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        self.protected.clear();
        let mut taken = vec![false; self.looks_out.len()];
        for &(_, k) in &self.order {
            if self.protected.len() >= MESH_CAP {
                break;
            }
            let look = self.outdoors[k as usize].look;
            if !std::mem::replace(&mut taken[look as usize], true) {
                self.protected.push(look);
            }
        }
    }
}

impl Default for PeopleRender {
    fn default() -> Self {
        Self { material: None, cache: FigureCache::new(MESH_CAP), ready: HashMap::default(), night_key: None, crowd: Crowd::default() }
    }
}

impl PeopleRender {
    /// The one material every figure uses.
    pub(super) fn material(&mut self, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Handle<StandardMaterial> {
        if let Some(m) = &self.material {
            return m.clone();
        }
        let srgb = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
            (s * 255.0).round() as u8
        };
        let data: Vec<u8> = emissive_palette().iter().flat_map(|c| [srgb(c[0]), srgb(c[1]), srgb(c[2]), 255]).collect();
        let mut img = Image::new(
            Extent3d { width: EMISSIVE_CELLS as u32, height: 1, depth_or_array_layers: 1 },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.sampler = ImageSampler::nearest();
        let palette = images.add(img);
        let m = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.85,
            reflectance: 0.3,
            emissive: LinearRgba::BLACK,
            emissive_texture: Some(palette),
            ..default()
        });
        self.material = Some(m.clone());
        m
    }

    /// The trim and the clothes glow with the night (`night` 0 day to 1).
    pub(super) fn set_night(&mut self, night: f32, materials: &mut Assets<StandardMaterial>) {
        let key = (night * 32.0).round() as i32;
        if self.night_key == Some(key) {
            return;
        }
        self.night_key = Some(key);
        if let Some(mut m) = self.material.as_ref().and_then(|h| materials.get_mut(h)) {
            // A touch by day (the trim catches the eye), more at night.
            let k = 0.15 + 2.2 * key as f32 / 32.0;
            m.emissive = LinearRgba::rgb(k, k, k);
        }
    }

    /// The looks nearest the camera are on screen this frame: none of them
    /// makes room for another.
    pub(super) fn touch_protected(&mut self) {
        for &k in &self.crowd.protected {
            self.cache.touch(&self.crowd.looks_out[k as usize]);
        }
    }

    /// [r45-people] Build those of these looks the cache has none of and room
    /// for, side by side (a rush hour brings fifty with a tick, and one after
    /// another they held up the frame): [`Self::mesh_for`] takes them in.
    pub(super) fn prepare(&mut self, looks: &[PersonKey]) {
        self.ready.clear();
        let mut missing: Vec<PersonKey> = looks.iter().filter(|k| !self.cache.contains(k)).copied().collect();
        if missing.is_empty() {
            return;
        }
        let _b = crate::frame_stats::span("fig_build");
        missing.truncate(self.cache.room());
        self.ready.extend(citizens::par_filter_map(&missing, 4, |k| Some((*k, figure(k)))));
    }

    pub(super) fn mesh_for(&mut self, key: PersonKey, meshes: &mut Assets<Mesh>) -> Option<Handle<Mesh>> {
        let ready = &mut self.ready;
        self.cache.get_or_build(key, |k| meshes.add(ready.remove(k).unwrap_or_else(|| figure(k))))
    }
}

fn figure(k: &PersonKey) -> Mesh {
    shared_mesh(&person_mesh(k), false)
}

/// `ND_PLAIN_PEOPLE=1`: draw everyone as the old plain figure, for
/// comparing frame rates.
pub(super) fn plain() -> bool {
    static PLAIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PLAIN.get_or_init(|| std::env::var("ND_PLAIN_PEOPLE").is_ok_and(|v| v == "1"))
}

/// The key and size of a citizen's figure as they are now (tests).
#[cfg(test)]
pub(super) fn figure_of(c: &nd_sim::Citizen) -> (PersonKey, f32) {
    figure_with(c, c.appearance())
}

/// [r11-adopt-frames] [`figure_of`] with the citizen's look given (as
/// `Citizen::appearance` has it, perhaps kept from before: [`kept_look`]).
pub(super) fn figure_with(c: &nd_sim::Citizen, look: nd_sim::looks::Appearance) -> (PersonKey, f32) {
    let riding = c.mode == nd_sim::citizens::TravelMode::Bike && c.activity.is_traveling();
    (person_key(&look, c.age, c.class(), riding), look.stature(c.age))
}

/// [r11-adopt-frames] A look drawn from a citizen's seed, with what it was
/// drawn from (seed, age, class).
pub(super) type KeptLook = (u64, u8, nd_sim::Tier, nd_sim::looks::Appearance);

/// [r11-adopt-frames] A citizen's look as `Citizen::appearance` gives it:
/// their own, or the one kept for them while their seed, age and class
/// stay the same, or drawn afresh (several seeded generators, ~1 µs; a
/// 38,000-person city's crowd was drawn afresh with every batch). The
/// second value is a look drawn afresh, to keep.
pub(super) fn kept_look(c: &nd_sim::Citizen, kept: Option<&KeptLook>) -> (nd_sim::looks::Appearance, Option<KeptLook>) {
    if let Some(l) = c.look {
        return (l, None);
    }
    let class = c.class();
    match kept {
        Some(k) if (k.0, k.1, k.2) == (c.seed, c.age, class) => (k.3, None),
        _ => {
            let l = c.appearance();
            (l, Some((c.seed, c.age, class, l)))
        }
    }
}

/// [r44-tick] The crowd sorted from the eye: the nearest first (someone
/// drawn elsewhere by where they are drawn), each look protected once.
#[cfg(test)]
#[test]
fn the_crowd_is_sorted_from_where_it_is_drawn() {
    let mut keys: slotmap::SlotMap<CitizenId, ()> = Default::default();
    let ids: Vec<CitizenId> = (0..4).map(|_| keys.insert(())).collect();
    let mut c = Crowd::default();
    let look = figure_with_seed(1);
    c.looks_out = vec![look, PersonKey { child: !look.child, ..look }];
    c.outdoors = ids.iter().enumerate().map(|(k, &id)| Outdoors { id, e: Entity::PLACEHOLDER, look: (k % 2) as u32, stature: 1.0, at: SVec2::new(k as f32 * 10.0, 0.0) }).collect();
    c.sort_from(SVec2::ZERO);
    assert_eq!(c.order.iter().map(|o| o.1).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_eq!(c.protected, [0, 1]);
    // The third is out at a door right by the eye.
    c.spots.insert(ids[2], (SVec2::new(-1.0, 0.0), 0.0));
    c.sort_from(SVec2::ZERO);
    assert_eq!(c.order.iter().map(|o| o.1).collect::<Vec<_>>(), [0, 2, 1, 3]);
    c.sort_from(SVec2::new(30.0, 0.0));
    assert_eq!(c.order.iter().map(|o| o.1).collect::<Vec<_>>(), [3, 1, 0, 2]);
    assert_eq!(c.protected, [1, 0]);
}

#[cfg(test)]
fn figure_with_seed(seed: u64) -> PersonKey {
    person_key(&nd_sim::looks::Appearance::of_seed(seed, 30, nd_sim::Tier::Mid), 30, nd_sim::Tier::Mid, false)
}
