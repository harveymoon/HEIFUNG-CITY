//! [r39-roads] What each depth view shows, in one rule: everything drawn is
//! on the SURFACE unless it says otherwise, and the Underground view does
//! not show the surface. What lies below ground carries [`below`]; the few
//! things that belong to both views (the information layers, the trains and
//! aircraft that go see-through there) carry [`both`]. What a tool or the
//! selection draws into the city for the player carries [`mark`]: photo mode
//! looks at none of it. A new kind of thing on the surface needs nothing.
//!
//! It is done with render layers: the camera (and the sun, for the shadows)
//! looks at one layer or the other. Nothing's `Visibility` is touched, so
//! each owner's own word on whether a thing shows stands in both views. It
//! used to be two lists of what to hide, and whatever nobody had added to a
//! list (trees, parked cars, yachts, containers, stains) stood over the
//! tunnels.

use bevy::app::{HierarchyPropagatePlugin, Propagate, PropagateSet};
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::gizmos::config::GizmoConfigStore;
use bevy::light::DirectionalLight;

use super::*;
use crate::camera::OrbitCamera;
use crate::tools::{Depth, ToolState};

/// The layer the Underground view looks at (the surface is layer 0).
pub(crate) const UNDER_LAYER: usize = 9;

/// [r45-cars] The layer only the sun looks at, besides the surface.
const SUN_LAYER: usize = 10;

/// [r45-cars] The layers of marks: over the surface, and below ground.
const MARKS: [usize; 2] = [11, 12];

/// The marker: on an entity and everything under it.
pub(crate) type Shown = Propagate<RenderLayers>;

/// [r45-cars] Seen by the sun alone: a simple shape that throws the shadow
/// of something drawn in more detail than a shadow map can show (and which
/// casts none itself).
pub(crate) fn sun_only() -> Shown {
    Propagate(RenderLayers::layer(SUN_LAYER))
}

/// Below ground: seen in the Underground view only.
pub(crate) fn below() -> Shown {
    Propagate(RenderLayers::layer(UNDER_LAYER))
}

/// Seen in both views.
pub(crate) fn both() -> Shown {
    Propagate(RenderLayers::from_layers(&[0, UNDER_LAYER]))
}

/// [r45-cars] A mark in the city for the player (a tool's hologram, an outline
/// of what is selected), seen in both views; not in photo mode.
pub(crate) fn mark() -> Shown {
    Propagate(RenderLayers::from_layers(&MARKS))
}

/// [r45-cars] One seen over the surface only.
pub(crate) fn surface_mark() -> Shown {
    Propagate(RenderLayers::layer(MARKS[0]))
}

pub(super) struct DepthPlugin;

impl Plugin for DepthPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate));
        app.configure_sets(PostUpdate, PropagateSet::<RenderLayers>::default().before(VisibilitySystems::CheckVisibility));
        app.add_systems(PostUpdate, ((go_with_cars, mark_movers).chain(), look_at_depth).before(PropagateSet::<RenderLayers>::default()));
        app.add_systems(Last, count_seen);
    }
}

/// What goes along with a car as an entity of its own (its smoke, the car on
/// a tow truck's lift, a light trail): in the tunnel when the car is.
#[derive(Component)]
#[require(InTunnel)]
pub(crate) struct OfCar(pub CarId);

fn go_with_cars(sim: Option<Res<Sim>>, mut things: Query<(&OfCar, &mut InTunnel)>) {
    let Some(sim) = sim else { return };
    for (of, mut tunnel) in &mut things {
        let now = sim.world.traffic.cars.get(of.0).is_some_and(|c| sim.world.car_in_tunnel(c));
        if tunnel.0 != now {
            tunnel.0 = now;
        }
    }
}

/// Cars and units in a tunnel, and people down on a platform or walking a
/// tunnel: below while they are there.
#[allow(clippy::type_complexity)]
fn mark_movers(
    mut commands: Commands,
    cars: Query<(Entity, &InTunnel, Has<Shown>), Changed<InTunnel>>,
    people: Query<Entity, Added<PlatformTag>>,
    mut back_up: RemovedComponents<PlatformTag>,
    still: Query<(), With<PlatformTag>>,
) {
    for (e, tunnel, marked) in &cars {
        if tunnel.0 && !marked {
            commands.entity(e).try_insert(below());
        } else if !tunnel.0 && marked {
            commands.entity(e).try_remove::<Shown>();
        }
    }
    for e in back_up.read() {
        if !still.contains(e) {
            if let Ok(mut e) = commands.get_entity(e) {
                e.try_remove::<Shown>();
            }
        }
    }
    for e in &people {
        commands.entity(e).try_insert(below());
    }
}

/// Point the camera and the city's sun at the view's layer (the camera also at
/// its marks, but for a photograph; the sun at what is there for its shadows
/// alone, [`sun_only`]), and draw the tools' lines in both.
#[allow(clippy::type_complexity)]
fn look_at_depth(
    mut commands: Commands,
    tools: Option<Res<ToolState>>,
    flags: Option<Res<crate::ui::UiFlags>>,
    looking: Query<(Entity, Option<&RenderLayers>, Has<DirectionalLight>), Or<(With<OrbitCamera>, (With<SunTag>, With<DirectionalLight>))>>,
    gizmos: Option<ResMut<GizmoConfigStore>>,
) {
    let under = tools.is_some_and(|t| t.depth == Depth::Underground);
    let marks = (!flags.is_some_and(|f| f.photo_mode)).then_some(MARKS[under as usize]);
    for (e, now, sun) in &looking {
        let view = RenderLayers::layer(if under { UNDER_LAYER } else { 0 });
        let want = match (sun, marks) {
            (true, _) if under => view,
            (true, _) => view.with(SUN_LAYER),
            (false, Some(m)) => view.with(m),
            (false, None) => view,
        };
        if now.cloned().unwrap_or_default() != want {
            commands.entity(e).insert(want);
        }
    }
    let Some(mut gizmos) = gizmos else { return };
    let lines = both().0;
    if gizmos.iter().any(|(_, c, _)| c.render_layers != lines) {
        for (_, c, _) in gizmos.iter_mut() {
            c.render_layers = lines.clone();
        }
    }
}

/// What the Underground view is drawing: by kind (its marker types), how
/// many, and how many of them are on the surface's layer only (none, or
/// something gets around the rule). Counted about once a second while the
/// view is up; `status` shows it (`render.underground`).
#[derive(Default, Clone)]
pub struct SeenBelow {
    pub kinds: std::collections::BTreeMap<String, usize>,
    pub on_surface: std::collections::BTreeMap<String, usize>,
}

fn count_seen(world: &mut bevy::prelude::World, mut frame: Local<u32>) {
    if world.get_resource::<ToolState>().is_none_or(|t| t.depth != Depth::Underground) {
        if *frame > 0 {
            *frame = 0;
            world.resource_mut::<RenderStats>().underground = None;
        }
        return;
    }
    *frame += 1;
    if *frame % 60 != 5 {
        return;
    }
    let mut seen = SeenBelow::default();
    let mut q = world.query_filtered::<(Entity, &ViewVisibility, Option<&RenderLayers>), With<Mesh3d>>();
    let drawn: Vec<(Entity, RenderLayers)> = q.iter(world).filter(|(_, v, _)| v.get()).map(|(e, _, l)| (e, l.cloned().unwrap_or_default())).collect();
    let (under, surface) = (RenderLayers::from_layers(&[UNDER_LAYER, MARKS[1]]), RenderLayers::default());
    for (e, layers) in drawn {
        let (u, s) = (layers.intersects(&under), layers.intersects(&surface));
        // The thumbnail and turntable stages have layers of their own.
        if !u && !s {
            continue;
        }
        let list = if u { &mut seen.kinds } else { &mut seen.on_surface };
        *list.entry(kind_of(world, e)).or_default() += 1;
    }
    world.resource_mut::<RenderStats>().underground = Some(seen);
}

/// The marker types of an entity (or of what it hangs on), by name.
fn kind_of(world: &bevy::prelude::World, e: Entity) -> String {
    let mut at = Some(e);
    while let Some(e) = at {
        let mut names: Vec<String> = world
            .inspect_entity(e)
            .into_iter()
            .flatten()
            .map(|c| c.name().shortname().to_string())
            .filter(|n| ["Tag", "Piece", "Figure", "Dome", "Marker"].iter().any(|s| n.ends_with(s)))
            .collect();
        if !names.is_empty() {
            names.sort();
            return names.join("+");
        }
        at = world.get::<ChildOf>(e).map(|c| c.parent());
    }
    "unnamed".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::primitives::{Aabb, Frustum};
    use bevy::camera::visibility::VisibilityPlugin;

    /// Bevy's own visibility pass with the depth rule over it, a camera
    /// that sees everything, and what of `things` it draws in a view.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default(), TransformPlugin)).init_asset::<Mesh>().init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>().add_plugins((VisibilityPlugin, DepthPlugin));
        app.insert_resource(ToolState::default()).init_resource::<RenderStats>();
        app.world_mut().spawn((Camera3d::default(), Camera::default(), Frustum::default(), OrbitCamera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.5, distance: 10.0, lift: 0.0 }));
        app
    }

    fn thing(app: &mut App) -> Entity {
        let m = app.world_mut().resource_mut::<Assets<Mesh>>().add(Cuboid::default());
        app.world_mut().spawn((Mesh3d(m), Transform::IDENTITY, bevy::camera::visibility::NoFrustumCulling, Aabb::default())).id()
    }

    fn seen(app: &mut App, depth: Depth, e: Entity) -> bool {
        app.world_mut().resource_mut::<ToolState>().depth = depth;
        app.update();
        app.update();
        app.world().get::<ViewVisibility>(e).unwrap().get()
    }

    #[test]
    fn the_underground_view_shows_only_what_says_it_is_below() {
        let mut app = app();
        // Nobody's list knows this one: on the surface by default.
        let plain = thing(&mut app);
        let tunnel = thing(&mut app);
        app.world_mut().entity_mut(tunnel).insert(holo::TunnelTag);
        let hologram = thing(&mut app);
        app.world_mut().entity_mut(hologram).insert(holo::DrawHoloTag);
        assert!(seen(&mut app, Depth::Ground, plain) && !seen(&mut app, Depth::Underground, plain), "surface only");
        assert!(!seen(&mut app, Depth::Ground, tunnel) && seen(&mut app, Depth::Underground, tunnel), "below only");
        assert!(seen(&mut app, Depth::Ground, hologram) && seen(&mut app, Depth::Underground, hologram), "both");
        // And the owner's own word stands.
        app.world_mut().entity_mut(plain).insert(Visibility::Hidden);
        assert!(!seen(&mut app, Depth::Underground, plain) && !seen(&mut app, Depth::Ground, plain), "hidden by its owner");
    }

    /// [r45-cars] What a tool or the selection draws into the city is seen in
    /// its view, and in photo mode in none; the city and a map layer stay.
    #[test]
    fn photo_mode_looks_at_no_mark() {
        let mut app = app();
        app.init_resource::<crate::ui::UiFlags>();
        let marks = [thing(&mut app), thing(&mut app), thing(&mut app), thing(&mut app)];
        app.world_mut().entity_mut(marks[0]).insert(holo::DrawHoloTag);
        app.world_mut().entity_mut(marks[1]).insert(RingPreviewTag);
        app.world_mut().entity_mut(marks[2]).insert(PreviewTag);
        app.world_mut().entity_mut(marks[3]).insert(surface_mark());
        // Its parts with it.
        let part = thing(&mut app);
        app.world_mut().entity_mut(part).insert(ChildOf(marks[0]));
        let street = thing(&mut app);
        let layer = thing(&mut app);
        app.world_mut().entity_mut(layer).insert(OverlayTag);
        for (photo, depth, want) in [
            (false, Depth::Ground, [true, true, true, true, true, true, true]),
            (true, Depth::Ground, [false, false, false, false, false, true, true]),
            (false, Depth::Underground, [true, true, false, false, true, false, true]),
            (true, Depth::Underground, [false, false, false, false, false, false, true]),
            (false, Depth::Ground, [true, true, true, true, true, true, true]),
        ] {
            app.world_mut().resource_mut::<crate::ui::UiFlags>().photo_mode = photo;
            let got = [marks[0], marks[1], marks[2], marks[3], part, street, layer].map(|e| seen(&mut app, depth, e));
            assert_eq!(got, want, "photo mode {photo}, {depth:?}");
        }
    }

    /// [r45-cars] What is selected is lifted off the street, but not in a
    /// photograph of it.
    #[test]
    fn a_photograph_lifts_nothing_off_the_street() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = App::new();
        let car = nd_sim::CarId::default();
        app.init_resource::<crate::ui::UiFlags>().insert_resource(Selection::Car(car));
        let lifted = |app: &mut App| app.world_mut().run_system_once(|l: super::super::LiftedNow| l.get().car).unwrap();
        assert_eq!(lifted(&mut app), Some(car));
        app.world_mut().resource_mut::<crate::ui::UiFlags>().photo_mode = true;
        assert_eq!(lifted(&mut app), None);
    }

    /// What is there for its shadow alone (a closest car's light stand-in)
    /// is on the sun's list and on no camera's, on a body that is itself
    /// seen; underground there is no sun for it.
    #[test]
    fn what_only_throws_a_shadow_is_seen_by_the_sun_alone() {
        let mut app = app();
        let sun = app.world_mut().spawn((SunTag, DirectionalLight::default())).id();
        let car = thing(&mut app);
        let shade = thing(&mut app);
        app.world_mut().entity_mut(shade).insert((sun_only(), ChildOf(car)));
        let on_the_suns_list = |app: &App, e: Entity| {
            let of = |e: Entity| app.world().get::<RenderLayers>(e).cloned().unwrap_or_default();
            of(sun).intersects(&of(e))
        };
        assert!(seen(&mut app, Depth::Ground, car) && !seen(&mut app, Depth::Ground, shade));
        assert!(on_the_suns_list(&app, car) && on_the_suns_list(&app, shade));
        assert!(!seen(&mut app, Depth::Underground, shade) && !on_the_suns_list(&app, shade));
    }

    #[test]
    fn a_car_and_its_parts_go_below_with_its_tunnel() {
        let mut app = app();
        let car = thing(&mut app);
        app.world_mut().entity_mut(car).insert((CarTag, InTunnel(false)));
        let wheel = thing(&mut app);
        app.world_mut().entity_mut(wheel).insert(ChildOf(car));
        assert!(!seen(&mut app, Depth::Underground, car) && !seen(&mut app, Depth::Underground, wheel));
        app.world_mut().get_mut::<InTunnel>(car).unwrap().0 = true;
        assert!(seen(&mut app, Depth::Underground, car) && seen(&mut app, Depth::Underground, wheel));
        assert!(!seen(&mut app, Depth::Ground, car) && !seen(&mut app, Depth::Ground, wheel));
        app.world_mut().get_mut::<InTunnel>(car).unwrap().0 = false;
        assert!(seen(&mut app, Depth::Ground, car) && seen(&mut app, Depth::Ground, wheel));
    }

    /// A wreck's smoke, the car on a tow truck's lift and a bike's light
    /// trail are seen where their car is: in the Underground
    /// view while it is in a tunnel, above ground when it is not.
    #[test]
    fn what_goes_along_with_a_car_goes_below_with_it() {
        use nd_sim::{roads::TUNNEL_DEPTH as T, Vec2 as SVec2};
        let mut sim = Sim::new();
        *sim.world = nd_sim::World::new(nd_sim::WorldConfig { landscape: nd_sim::landscape::LandscapeParams::flat(), ..default() });
        let w = &mut sim.world;
        w.add_road(&[SVec2::new(-400.0, 0.0), SVec2::new(400.0, 0.0)], 1, 1);
        w.add_road(&[SVec2::new(-400.0, 400.0), SVec2::new(400.0, 400.0)], 1, 1);
        let points = [(-300.0, 0.0), (-300.0, -130.0), (0.0, -130.0), (0.0, 530.0), (150.0, 530.0), (150.0, 400.0)].map(|(x, y)| SVec2::new(x, y)).to_vec();
        w.add_gesture(nd_sim::Gesture::Road { points, lanes_fwd: 1, lanes_bwd: 1, curved: false, kind: nd_sim::roads::RoadKind::Street, elevation: vec![0.0, T, T, T, T, 0.0], car_only: None });
        w.implement();
        // Two lanes' middles: in the bore and on the street.
        let lane = |w: &nd_sim::World, tunnel: bool| {
            let l = w.traffic.net.lanes.iter().position(|l| matches!(l.kind, nd_sim::traffic::LaneKind::Road { segment, .. } if w.roads.segment(segment).tunnel == tunnel) && l.length > 60.0);
            let l = l.expect("a lane");
            (l as nd_sim::LaneId, w.traffic.net.lanes[l].length)
        };
        let ways = [lane(w, true), lane(w, false)];
        let [wreck, truck] = [0.3f32, 0.7].map(|share| w.traffic.spawn_car(default(), None, vec![ways[0].0], ways[0].1 * share, ways[0].1, 0));
        w.traffic.cars[wreck].drive.crash = Some(nd_sim::traffic::CrashState { id: 1, hold: 0.0, wrecked: true });
        w.driving.tows.push(nd_sim::world::Tow { truck, model: default(), yard: None });
        assert!(w.car_in_tunnel(&w.traffic.cars[wreck]) && w.car_in_tunnel(&w.traffic.cars[truck]));

        let mut app = app();
        app.init_asset::<StandardMaterial>().init_asset::<Image>().init_asset::<super::super::car_paint::CarPaintMaterial>();
        app.insert_resource(sim).insert_resource(Materials::for_test(default(), default())).insert_resource(GameAssets::for_tests());
        app.init_resource::<RenderState>().init_resource::<VehicleRender>().init_resource::<near_cars::NearCars>().init_resource::<Lighting>();
        app.add_systems(Update, stunts::sync_stunts);
        let trail = thing(&mut app);
        app.world_mut().entity_mut(trail).insert(OfCar(wreck));
        app.update();
        app.update();
        let layers = |app: &mut App| -> Vec<RenderLayers> {
            let mut q = app.world_mut().query_filtered::<Option<&RenderLayers>, With<OfCar>>();
            q.iter(app.world()).map(|l| l.cloned().unwrap_or_default()).collect()
        };
        // Smoke, the towed car and the trail.
        assert_eq!(layers(&mut app), vec![RenderLayers::layer(UNDER_LAYER); 3], "below with their cars");
        // The same cars out on the street.
        let mut sim = app.world_mut().resource_mut::<Sim>();
        for id in [wreck, truck] {
            let c = &mut sim.world.traffic.cars[id];
            (c.route, c.s) = (vec![ways[1].0], ways[1].1 * 0.5);
        }
        app.update();
        app.update();
        assert_eq!(layers(&mut app), vec![RenderLayers::default(); 3], "up on the street with them");
    }

    #[test]
    fn the_count_names_what_is_seen_below() {
        let mut app = app();
        let tunnel = thing(&mut app);
        app.world_mut().entity_mut(tunnel).insert(holo::TunnelTag);
        thing(&mut app);
        app.world_mut().resource_mut::<ToolState>().depth = Depth::Underground;
        for _ in 0..8 {
            app.update();
        }
        let s = app.world().resource::<RenderStats>().underground.as_ref().unwrap();
        assert_eq!(s.kinds.get("TunnelTag"), Some(&1), "{:?}", s.kinds);
        assert!(s.on_surface.is_empty(), "{:?}", s.on_surface);
    }
}
