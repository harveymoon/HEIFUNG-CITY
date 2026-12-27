//! One material swapper for every view that redraws the city in stand-in
//! materials: drone heat vision (`heat`) and the Traffic and Crime focus
//! views (`focus`).
//!
//! Each mesh keeps wearing its own material handle; while a view is on it
//! wears a stand-in derived from that material instead, and the material it
//! stands in for is kept on the entity ([`SwapOriginal`]). There is only
//! ever one original per entity, whatever the view, and a stand-in is always
//! derived from that original, never from another view's stand-in. Two
//! swappers that each kept their own original could hand each other their
//! stand-ins: turning heat vision off with the Traffic layer on used to make
//! the focus view take heat's stand-ins for originals and put them back
//! when it ended, leaving the city in heat colours.
//!
//! [r36-trees] The extended materials built on a `StandardMaterial` (car
//! paint, foliage) swap the same way ([`swap_ext`]): a stand-in is the
//! extended material with the stand-in of its base.
//!
//! Systems that pick a material for an entity (signals, citizens) compare
//! against [`SwapOriginal`] when it is there, and simply set the material
//! they want: the swapper sees the change and swaps the new one.

use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use std::collections::{HashMap, HashSet};

use super::focus::{self, Focus};
use super::car_paint::{CarPaint, CarPaintMaterial};
use super::far_trees::{FarTree, FarTreeMaterial};
use super::far_walk::{FarPeople, FarPeopleMaterial};
use super::foliage::{Foliage, FoliageMaterial};
use super::{heat, lights::WindowMaterial, BotTag, CarTag, CitizenTag, Lighting, Materials, Overlays, ParkedTag, ShipTag, TrainTag};

/// Which view the city is drawn in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(super) enum View {
    #[default]
    Normal,
    Focus(Focus),
    Heat,
    /// [pt-ux] Some things drawn see-through over the rest (`Ghost`).
    Ghost(Ghost),
}

/// [pt-ux] What a ghost view makes see-through.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Ghost {
    /// The Underground view: the surface is hidden (`depth`)
    /// but trains and aircraft, which pass over the tunnels, stay as
    /// ghosts so the city above can still be read.
    Underground,
    /// The Zone tool: buildings see-through so the zoning under them shows
    /// (F29).
    Zoning,
}

/// How see-through a ghost is (alpha).
pub(super) const GHOST_ALPHA: f32 = 0.22;

impl Ghost {
    /// Which ghost view the tools ask for.
    pub(super) fn wanted(tools: &crate::tools::ToolState) -> Option<Ghost> {
        if tools.depth == crate::tools::Depth::Underground {
            Some(Ghost::Underground)
        } else if tools.tool == crate::tools::Tool::Zone {
            Some(Ghost::Zoning)
        } else {
            None
        }
    }

    /// Whether a mesh with these tags (building, aircraft, train) goes
    /// see-through.
    pub(super) fn ghosts(self, (building, air, train): (bool, bool, bool)) -> bool {
        match self {
            Ghost::Underground => air || train,
            Ghost::Zoning => building,
        }
    }

    /// Window lights (only buildings wear them) go see-through too.
    fn ghosts_windows(self) -> bool {
        self == Ghost::Zoning
    }
}

/// [pt-ux] The see-through copy of a material: its own look, blended.
pub(super) fn ghost_of(o: &StandardMaterial) -> StandardMaterial {
    let mut m = o.clone();
    m.base_color.set_alpha(o.base_color.alpha() * GHOST_ALPHA);
    m.alpha_mode = AlphaMode::Blend;
    m
}

impl View {
    /// Heat vision wins over the focus views; the focus views stand down
    /// under it, so the two never stack.
    pub(super) fn wanted(o: &Overlays, l: &Lighting, ghost: Option<Ghost>) -> View {
        if l.heat {
            View::Heat
        } else if let Some(f) = Focus::wanted(o, l) {
            View::Focus(f)
        } else if let Some(g) = ghost {
            View::Ghost(g)
        } else {
            View::Normal
        }
    }
}

/// The material an entity wears outside the stand-in views.
#[derive(Component)]
pub(super) struct SwapOriginal(pub(super) Handle<StandardMaterial>);

#[derive(Component)]
pub(super) struct SwapOriginalWindow(pub(super) Handle<WindowMaterial>);

/// [r17-cars] The extended material (car paint; [r36-trees] foliage) an
/// entity wears outside the stand-in views.
#[derive(Component)]
pub(super) struct SwapOriginalExt<E: MaterialExtension>(pub(super) Handle<ExtendedMaterial<StandardMaterial, E>>);

/// [r36-trees] An extended material's stand-ins by original and derivation,
/// and every stand-in (to tell them from originals).
pub(super) struct ExtSwap<E: MaterialExtension> {
    derived: HashMap<(AssetId<ExtendedMaterial<StandardMaterial, E>>, Key), Handle<ExtendedMaterial<StandardMaterial, E>>>,
    stand_ins: HashSet<AssetId<ExtendedMaterial<StandardMaterial, E>>>,
}

impl<E: MaterialExtension> Default for ExtSwap<E> {
    fn default() -> Self {
        Self { derived: HashMap::new(), stand_ins: HashSet::new() }
    }
}

/// How a stand-in is derived from its original.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Heat(heat::HeatClass),
    Focus(focus::Class),
    Ghost,
}

#[derive(Resource, Default)]
pub(super) struct SwapState {
    active: View,
    /// Stand-ins by original material and derivation.
    derived: HashMap<(AssetId<StandardMaterial>, Key), Handle<StandardMaterial>>,
    /// Every stand-in, to tell them from originals.
    stand_ins: HashSet<AssetId<StandardMaterial>>,
    windows: HashMap<(AssetId<WindowMaterial>, View), Handle<WindowMaterial>>,
    window_stand_ins: HashSet<AssetId<WindowMaterial>>,
    /// [r17-cars] Car paint stand-ins.
    paints: ExtSwap<CarPaint>,
    /// [r36-trees] Leaf and bark stand-ins.
    foliage: ExtSwap<Foliage>,
    /// [r46-trees] The far trees'.
    far_trees: ExtSwap<FarTree>,
    /// [r45-walk] The far people's.
    people: ExtSwap<FarPeople>,
}

impl SwapState {
    /// The view the city is drawn in now.
    pub(super) fn view(&self) -> View {
        self.active
    }
}

/// What an entity is, for heat (how hot) and the focus views (what lights up).
type HeatTags = (Has<CarTag>, Has<CitizenTag>, Has<BotTag>, Has<TrainTag>, Has<ParkedTag>, Has<ShipTag>, Has<super::emergency::EmergencyTag>, Has<super::stunts::StuntTag>, Has<super::air::AirTag>, Has<super::haze::Puff>, Has<super::stand_ins::Someone>);
type GhostTags = (Has<super::BuildingTag>, Has<super::air::AirTag>, Has<TrainTag>);
type FocusTags = (Has<CarTag>, Has<focus::UnitTag>, Has<focus::PoliceTag>, Has<focus::FocusKeep>, Has<super::emergency::EmergencyTag>);
/// [r45-cars] What hangs on a vehicle (its nearer models, wheels, panes,
/// lamps, trailer) and has no tags of its own: it counts as the vehicle.
type OnVehicle = Or<(With<super::vehicles::CarDetail>, With<super::vehicles::TrailerTag>, With<super::switch_lamps::SwitchLamp>)>;

/// Put every mesh in the material the current view wants: a stand-in of its
/// original, or the original itself. A view change revisits every mesh; in
/// between, only meshes whose material was just set (spawned, or changed by
/// another system) are looked at.
#[allow(clippy::type_complexity)]
pub(super) fn swap_materials(
    mut commands: Commands,
    lighting: Res<Lighting>,
    overlays: Res<Overlays>,
    mats: Res<Materials>,
    tools: Option<Res<crate::tools::ToolState>>,
    sim: Option<Res<crate::sim::Sim>>,
    mut state: ResMut<SwapState>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut window_materials: ResMut<Assets<WindowMaterial>>,
    mut q: Query<(Entity, &mut MeshMaterial3d<StandardMaterial>, Option<&SwapOriginal>, HeatTags, FocusTags, GhostTags)>,
    mut windows: Query<(Entity, &mut MeshMaterial3d<WindowMaterial>, Option<&SwapOriginalWindow>)>,
    mut paint_mats: ResMut<Assets<CarPaintMaterial>>,
    mut paints: Query<(Entity, &mut MeshMaterial3d<CarPaintMaterial>, Option<&SwapOriginalExt<CarPaint>>)>,
    mut fol_mats: ResMut<Assets<FoliageMaterial>>,
    mut fols: Query<(Entity, &mut MeshMaterial3d<FoliageMaterial>, Option<&SwapOriginalExt<Foliage>>, HeatTags, FocusTags, GhostTags)>,
    // (One parameter: a system has sixteen.)
    ((tags, hung), (mut far_mats, mut fars), (mut people_mats, mut people)): (
        (Query<(HeatTags, FocusTags, GhostTags)>, Query<&ChildOf, OnVehicle>),
        (ResMut<Assets<FarTreeMaterial>>, Query<(Entity, &mut MeshMaterial3d<FarTreeMaterial>, Option<&SwapOriginalExt<FarTree>>, HeatTags, FocusTags, GhostTags)>),
        (ResMut<Assets<FarPeopleMaterial>>, Query<(Entity, &mut MeshMaterial3d<FarPeopleMaterial>, Option<&SwapOriginalExt<FarPeople>>, HeatTags, FocusTags, GhostTags)>),
    ),
) {
    // What an entity counts as.
    let counts_as = |mut e: Entity| {
        while let Ok(on) = hung.get(e) {
            e = on.parent();
        }
        tags.get(e).unwrap_or_default()
    };
    let want = View::wanted(&overlays, &lighting, tools.as_deref().and_then(Ghost::wanted));
    // [r25-quickfix] A data layer's lit city by day, flat after dark.
    let want = match (want, sim.as_deref()) {
        (View::Focus(f), Some(sim)) => View::Focus(f.at_hour(lighting.shown_hour(&sim.world.clock))),
        (v, _) => v,
    };
    let changed = want != state.active;
    if want == View::Normal && !changed {
        return;
    }
    state.active = want;
    let overlay = mats.overlay.id();
    for (e, mut mat, orig, mut heat_tags, mut focus_tags, mut ghost_tags) in &mut q {
        if !changed && !mat.is_changed() {
            continue;
        }
        if hung.contains(e) {
            (heat_tags, focus_tags, ghost_tags) = counts_as(e);
        }
        let showing_stand_in = state.stand_ins.contains(&mat.0.id());
        // What the entity really wears: the original behind a stand-in, or
        // the material it was just given.
        let original = if showing_stand_in {
            match orig {
                Some(o) => o.0.clone(),
                None => continue,
            }
        } else {
            mat.0.clone()
        };
        let id = original.id();
        let key = materials.get(id).and_then(|o| key_for(want, o, heat_tags, focus_tags, ghost_tags, id == overlay));
        let Some(key) = key else {
            if showing_stand_in {
                mat.0 = original;
            }
            if orig.is_some() {
                commands.entity(e).remove::<SwapOriginal>();
            }
            continue;
        };
        let handle = match state.derived.get(&(id, key)) {
            Some(h) => h.clone(),
            None => {
                let Some(o) = materials.get(id) else { continue };
                let m = match key {
                    Key::Heat(c) => heat::stand_in(o, c),
                    Key::Focus(c) => focus::stand_in(o, c),
                    Key::Ghost => ghost_of(o),
                };
                let h = materials.add(m);
                state.stand_ins.insert(h.id());
                state.derived.insert((id, key), h.clone());
                h
            }
        };
        if mat.0 != handle {
            mat.0 = handle;
        }
        if orig.is_none_or(|o| o.0 != original) {
            commands.entity(e).insert(SwapOriginal(original));
        }
    }
    // [r17-cars] Vehicle bodies in the car paint: the paint's effects off
    // in a stand-in.
    for (e, mut mat, orig) in &mut paints {
        if !changed && !mat.is_changed() {
            continue;
        }
        let (heat_tags, focus_tags, ghost_tags) = counts_as(e);
        let key_of = |o: &StandardMaterial| key_for(want, o, heat_tags, focus_tags, ghost_tags, false);
        swap_ext(&mut commands, e, &mut mat, orig, key_of, &mut state.paints, &mut paint_mats, |p| p.params.look.z = 1.0);
    }
    // [r36-trees] Leaves and bark in the foliage material: scenery, as the
    // rest of the plant (its core, its pot); nothing cut in a stand-in.
    for (e, mut mat, orig, heat_tags, focus_tags, ghost_tags) in &mut fols {
        if !changed && !mat.is_changed() {
            continue;
        }
        let key_of = |o: &StandardMaterial| key_for(want, o, heat_tags, focus_tags, ghost_tags, false);
        swap_ext(&mut commands, e, &mut mat, orig, key_of, &mut state.foliage, &mut fol_mats, |f| f.cut = Default::default());
    }
    for (e, mut mat, orig, heat_tags, focus_tags, ghost_tags) in &mut fars {
        if !changed && !mat.is_changed() {
            continue;
        }
        let key_of = |o: &StandardMaterial| key_for(want, o, heat_tags, focus_tags, ghost_tags, false);
        swap_ext(&mut commands, e, &mut mat, orig, key_of, &mut state.far_trees, &mut far_mats, |_| ());
    }
    // [r45-walk] Far people walk on in their stand-ins (no street light on
    // them there).
    for (e, mut mat, orig, heat_tags, focus_tags, ghost_tags) in &mut people {
        if !changed && !mat.is_changed() {
            continue;
        }
        let key_of = |o: &StandardMaterial| key_for(want, o, heat_tags, focus_tags, ghost_tags, false);
        swap_ext(&mut commands, e, &mut mat, orig, key_of, &mut state.people, &mut people_mats, |p| p.params = default());
    }
    let window_k = match want {
        View::Normal => None,
        View::Ghost(g) if !g.ghosts_windows() => None,
        // A ghost window keeps its colour (the alpha is what changes).
        View::Ghost(_) => Some(-1.0),
        View::Heat => Some(heat::COOL_WINDOW),
        View::Focus(f) => Some(f.dim().2),
    };
    for (e, mut mat, orig) in &mut windows {
        if !changed && !mat.is_changed() {
            continue;
        }
        let showing_stand_in = state.window_stand_ins.contains(&mat.0.id());
        let original = if showing_stand_in {
            match orig {
                Some(o) => o.0.clone(),
                None => continue,
            }
        } else {
            mat.0.clone()
        };
        let Some(k) = window_k else {
            if showing_stand_in {
                mat.0 = original;
            }
            if orig.is_some() {
                commands.entity(e).remove::<SwapOriginalWindow>();
            }
            continue;
        };
        let id = original.id();
        let handle = match state.windows.get(&(id, want)) {
            Some(h) => h.clone(),
            None => {
                let Some(o) = window_materials.get(id) else { continue };
                let mut m = o.clone();
                // [chase-cam] Nothing is cut in these views.
                m.extension.cut = Default::default();
                if k < 0.0 {
                    m.base = ghost_of(&o.base);
                } else {
                    m.base.base_color = Color::linear_rgb(k, k, k);
                }
                let h = window_materials.add(m);
                state.window_stand_ins.insert(h.id());
                state.windows.insert((id, want), h.clone());
                h
            }
        };
        if mat.0 != handle {
            mat.0 = handle;
        }
        if orig.is_none_or(|o| o.0 != original) {
            commands.entity(e).insert(SwapOriginalWindow(original));
        }
    }
}

/// How the stand-in for an entity's material is derived in a view (`None`:
/// it wears its original).
type HeatFlags = (bool, bool, bool, bool, bool, bool, bool, bool, bool, bool, bool);
fn key_for(want: View, o: &StandardMaterial, heat_tags: HeatFlags, focus_tags: (bool, bool, bool, bool, bool), ghost_tags: (bool, bool, bool), overlay: bool) -> Option<Key> {
    match want {
        View::Normal => None,
        View::Heat => Some(Key::Heat(heat::class_of(o, heat::temperature(heat_tags)))),
        View::Focus(f) => focus::classify(f, focus_tags, heat_tags.1, overlay, o).map(Key::Focus),
        View::Ghost(g) => (g.ghosts(ghost_tags) && !overlay).then_some(Key::Ghost),
    }
}

/// [r17-cars] [r36-trees] Swap one entity's extended material (built on a
/// `StandardMaterial`): a stand-in is the material with the stand-in of
/// its base and `off` applied to its extension (the effects a flat view
/// has no use for), derived once per original and kind.
#[allow(clippy::too_many_arguments)]
fn swap_ext<E: MaterialExtension + Clone>(
    commands: &mut Commands,
    e: Entity,
    mat: &mut Mut<MeshMaterial3d<ExtendedMaterial<StandardMaterial, E>>>,
    orig: Option<&SwapOriginalExt<E>>,
    key_of: impl FnOnce(&StandardMaterial) -> Option<Key>,
    st: &mut ExtSwap<E>,
    assets: &mut Assets<ExtendedMaterial<StandardMaterial, E>>,
    off: impl FnOnce(&mut E),
) {
    let showing_stand_in = st.stand_ins.contains(&mat.0.id());
    let original = if showing_stand_in {
        match orig {
            Some(o) => o.0.clone(),
            None => return,
        }
    } else {
        mat.0.clone()
    };
    let id = original.id();
    let key = assets.get(id).and_then(|m| key_of(&m.base));
    let Some(key) = key else {
        if showing_stand_in {
            mat.0 = original;
        }
        if orig.is_some() {
            commands.entity(e).remove::<SwapOriginalExt<E>>();
        }
        return;
    };
    let handle = match st.derived.get(&(id, key)) {
        Some(h) => h.clone(),
        None => {
            let Some(o) = assets.get(id) else { return };
            let mut m = o.clone();
            m.base = match key {
                Key::Heat(c) => heat::stand_in(&o.base, c),
                Key::Focus(c) => focus::stand_in(&o.base, c),
                Key::Ghost => ghost_of(&o.base),
            };
            off(&mut m.extension);
            let h = assets.add(m);
            st.stand_ins.insert(h.id());
            st.derived.insert((id, key), h.clone());
            h
        }
    };
    if mat.0 != handle {
        mat.0 = handle;
    }
    if orig.is_none_or(|o| o.0 != original) {
        commands.entity(e).insert(SwapOriginalExt(original));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [pt-ux] What each ghost view makes see-through, and that heat
    /// vision and the focus layers win over it.
    #[test]
    fn ghosts_by_view() {
        // (building, aircraft, train)
        assert!(Ghost::Underground.ghosts((false, true, false)));
        assert!(Ghost::Underground.ghosts((false, false, true)));
        assert!(!Ghost::Underground.ghosts((true, false, false)));
        assert!(Ghost::Zoning.ghosts((true, false, false)));
        assert!(!Ghost::Zoning.ghosts((false, true, true)));
        let o = Overlays::default();
        let mut l = Lighting::default();
        assert_eq!(View::wanted(&o, &l, Some(Ghost::Zoning)), View::Ghost(Ghost::Zoning));
        assert_eq!(View::wanted(&o, &l, None), View::Normal);
        l.heat = true;
        assert_eq!(View::wanted(&o, &l, Some(Ghost::Zoning)), View::Heat);
        let m = ghost_of(&StandardMaterial::default());
        assert!(matches!(m.alpha_mode, AlphaMode::Blend));
        assert!((m.base_color.alpha() - GHOST_ALPHA).abs() < 1e-6);
    }

    /// Heat vision on and off with the Traffic layer on, in every order:
    /// every mesh ends up in its own material, never a stand-in.
    #[test]
    fn views_restore_the_originals() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(AssetPlugin::default());
        app.init_asset::<StandardMaterial>().init_asset::<WindowMaterial>().init_asset::<CarPaintMaterial>().init_asset::<FoliageMaterial>().init_asset::<FarTreeMaterial>().init_asset::<FarPeopleMaterial>().init_asset::<Image>();
        app.init_resource::<Lighting>().init_resource::<Overlays>().init_resource::<SwapState>();
        let (red, car_paint, overlay) = {
            let mut m = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            (m.add(StandardMaterial { base_color: Color::linear_rgb(1.0, 0.0, 0.0), ..default() }), m.add(StandardMaterial::default()), m.add(StandardMaterial { unlit: true, ..default() }))
        };
        let windows = {
            let lit = app.world_mut().resource_mut::<Assets<Image>>().add(Image::default());
            app.world_mut().resource_mut::<Assets<WindowMaterial>>().add(WindowMaterial { base: StandardMaterial::default(), extension: super::super::lights::WindowLights { lit, clock: Vec4::ZERO, cut: Default::default() } })
        };
        app.insert_resource(Materials::for_test(overlay.clone(), windows.clone()));
        app.add_systems(Update, swap_materials);
        let wall = app.world_mut().spawn(MeshMaterial3d(red.clone())).id();
        let car = app.world_mut().spawn((MeshMaterial3d(car_paint.clone()), CarTag)).id();
        let glow = app.world_mut().spawn(MeshMaterial3d(windows.clone())).id();
        // [r36-trees] A tree's leaves (review r36-trees #1: they kept their
        // photo colours in heat vision and every data layer).
        let leaf_mat = app.world_mut().resource_mut::<Assets<FoliageMaterial>>().add(FoliageMaterial { base: StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), ..default() }, extension: Foliage { cut: Default::default(), params: Default::default() } });
        let leaves = app.world_mut().spawn(MeshMaterial3d(leaf_mat.clone())).id();
        // [r46-trees] And the same tree far off.
        let far_mat = app.world_mut().resource_mut::<Assets<FarTreeMaterial>>().add(FarTreeMaterial { base: StandardMaterial::default(), extension: FarTree { cut: Default::default(), params: Default::default(), table: Default::default(), color: None, normal: None, depth: None } });
        let far = app.world_mut().spawn(MeshMaterial3d(far_mat.clone())).id();
        let check = |app: &mut App, stand_in: bool| {
            let w = app.world();
            let wall_m = &w.get::<MeshMaterial3d<StandardMaterial>>(wall).unwrap().0;
            let car_m = &w.get::<MeshMaterial3d<StandardMaterial>>(car).unwrap().0;
            let glow_m = &w.get::<MeshMaterial3d<WindowMaterial>>(glow).unwrap().0;
            let leaves_m = &w.get::<MeshMaterial3d<FoliageMaterial>>(leaves).unwrap().0;
            assert_eq!(*leaves_m != leaf_mat, stand_in);
            assert_eq!(w.get::<MeshMaterial3d<FarTreeMaterial>>(far).unwrap().0 != far_mat, stand_in);
            if stand_in {
                // Cut out as the leaf it stands in for.
                let f = w.resource::<Assets<FoliageMaterial>>();
                assert!(matches!(f.get(leaves_m).unwrap().base.alpha_mode, AlphaMode::Mask(_)));
            }
            assert_eq!(*wall_m != red, stand_in);
            assert_eq!(*car_m != car_paint, stand_in);
            assert_eq!(*glow_m != windows, stand_in);
        };
        // Traffic on, heat on, traffic off, heat off; and the other orders.
        let steps: [(bool, bool); 8] = [(true, false), (true, true), (false, true), (false, false), (false, true), (true, true), (true, false), (false, false)];
        for (traffic, heat) in steps {
            app.world_mut().resource_mut::<Overlays>().traffic = traffic;
            app.world_mut().resource_mut::<Lighting>().heat = heat;
            app.update();
            app.update();
            check(&mut app, traffic || heat);
        }
        // The originals are untouched.
        let m = app.world().resource::<Assets<StandardMaterial>>();
        assert_eq!(m.get(&red).unwrap().base_color, Color::linear_rgb(1.0, 0.0, 0.0));
        assert!(app.world().get::<SwapOriginal>(wall).is_none());
        assert!(app.world().get::<SwapOriginalExt<Foliage>>(leaves).is_none());
    }

    /// [r45-cars] What hangs on a vehicle, however deep, is drawn as the
    /// vehicle is: a unit's nearer model and its lamps stay in the Crime
    /// layer while the rest goes dark, and a car's glow in heat vision.
    #[test]
    fn what_hangs_on_a_vehicle_counts_as_the_vehicle() {
        use super::super::{switch_lamps, vehicles::CarDetail};
        let mut app = App::new();
        app.add_plugins(MinimalPlugins).add_plugins(AssetPlugin::default());
        app.init_asset::<StandardMaterial>().init_asset::<WindowMaterial>().init_asset::<CarPaintMaterial>().init_asset::<FoliageMaterial>().init_asset::<FarTreeMaterial>().init_asset::<FarPeopleMaterial>().init_asset::<Image>();
        app.init_resource::<Lighting>().init_resource::<Overlays>().init_resource::<SwapState>();
        app.insert_resource(Materials::for_test(default(), default()));
        app.add_systems(Update, swap_materials);
        app.world_mut().resource_mut::<Overlays>().crime = true;
        let paint = app.world_mut().resource_mut::<Assets<CarPaintMaterial>>().add(CarPaintMaterial { base: default(), extension: super::super::car_paint::CarPaint { params: default(), street: None, walls: None, lit: None } });
        let lamp = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
        let mut vehicle = |unit: bool| {
            let w = app.world_mut();
            let body = w.spawn((MeshMaterial3d(paint.clone()), CarTag)).id();
            if unit {
                w.entity_mut(body).insert((focus::UnitTag, focus::PoliceTag));
            }
            let near = w.spawn((MeshMaterial3d(paint.clone()), CarDetail(0), ChildOf(body))).id();
            let light = w.spawn((MeshMaterial3d(lamp.clone()), switch_lamps::SwitchLamp { of: switch_lamps::LampOf::Shown, kind: switch_lamps::LampKind::Sign }, ChildOf(near))).id();
            (body, near, light)
        };
        let (police, other) = (vehicle(true), vehicle(false));
        let drawn = |app: &App, v: (Entity, Entity, Entity)| {
            let p = |e| app.world().get::<MeshMaterial3d<CarPaintMaterial>>(e).unwrap().0.clone();
            (p(v.0), p(v.1), app.world().get::<MeshMaterial3d<StandardMaterial>>(v.2).unwrap().0.clone())
        };
        app.update();
        app.update();
        let (a, b) = (drawn(&app, police), drawn(&app, other));
        assert_eq!(a.0, a.1, "a near model as its body");
        assert_eq!(b.0, b.1);
        assert_ne!(a.0, b.0, "a police car stands out in the Crime layer");
        assert_ne!(a.2, b.2, "and so do its lamps");
    }
}
