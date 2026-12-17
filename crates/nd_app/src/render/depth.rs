//! [r39-roads] What each depth view shows, in one rule: everything drawn is
//! on the SURFACE unless it says otherwise, and the Underground view does
//! not show the surface. What lies below ground carries [`below`]; the few
//! things that belong to both views (the tools' holograms, the selection,
//! the information layers, the trains and aircraft that go see-through
//! there) carry [`both`]. A new kind of thing on the surface needs nothing.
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

/// The marker: on an entity and everything under it.
pub(crate) type Shown = Propagate<RenderLayers>;

/// Below ground: seen in the Underground view only.
pub(crate) fn below() -> Shown {
    Propagate(RenderLayers::layer(UNDER_LAYER))
}

/// Seen in both views.
pub(crate) fn both() -> Shown {
    Propagate(RenderLayers::from_layers(&[0, UNDER_LAYER]))
}

pub(super) struct DepthPlugin;

impl Plugin for DepthPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(HierarchyPropagatePlugin::<RenderLayers>::new(PostUpdate));
        app.configure_sets(PostUpdate, PropagateSet::<RenderLayers>::default().before(VisibilitySystems::CheckVisibility));
        app.add_systems(PostUpdate, (mark_movers, look_at_depth).before(PropagateSet::<RenderLayers>::default()));
        app.add_systems(Last, count_seen);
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

/// Point the camera and the city's sun at the view's layer, and draw the
/// tools' lines in both.
#[allow(clippy::type_complexity)]
fn look_at_depth(
    mut commands: Commands,
    tools: Option<Res<ToolState>>,
    looking: Query<(Entity, Option<&RenderLayers>), Or<(With<OrbitCamera>, (With<SunTag>, With<DirectionalLight>))>>,
    gizmos: Option<ResMut<GizmoConfigStore>>,
) {
    let under = tools.is_some_and(|t| t.depth == Depth::Underground);
    let want = RenderLayers::layer(if under { UNDER_LAYER } else { 0 });
    for (e, now) in &looking {
        if now.cloned().unwrap_or_default() != want {
            commands.entity(e).insert(want.clone());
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
    let (under, surface) = (RenderLayers::layer(UNDER_LAYER), RenderLayers::default());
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
