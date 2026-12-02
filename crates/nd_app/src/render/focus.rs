//! [layers] Focus views: the Traffic load and Crime layers dim the city and
//! light up what the layer is about. With Traffic load on every vehicle on
//! the road turns one flat light blue over a darkened city (and the ones in
//! tunnels are drawn through the ground, `layers::layer_gizmos`); with Crime on the
//! police cars light up instead, over a city dimmed a little less so the
//! heat map's streets still read.
//!
//! The mechanism is heat vision's, and shared with it (`render/swap.rs`):
//! every mesh's material is swapped for a stand-in derived once per
//! original and cached, the original kept on the entity and put back when
//! the view ends. The layer's own meshes (the shared overlay material, anything
//! tagged [`FocusKeep`]) keep theirs. Heat vision wins: while it is on the
//! focus view stands down, so the two never stack their stand-ins.

use bevy::prelude::*;

use super::{Lighting, Overlays};

/// Which focus view is showing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Focus {
    Traffic,
    Crime,
    /// [metro-ux] The Metro layer: everything dimmed under the lines.
    Metro,
    /// [pt-ux] The Pedestrian network layer: the city dimmed, every person
    /// glowing, the walkways lit.
    Walk,
    /// [pt-ux] The Trails layer: the city nearly black under the streaks.
    Trails,
    /// [pt-ux] The Land density layer: the city dimmed under the plot outlines.
    Density,
    /// [w1] The Construction layer: the city dimmed under the sites.
    Sites,
    /// [r25-quickfix] Land density, the home maps or Construction at night:
    /// a lit model of the city goes dark with the night (and a glow added
    /// to it flattens it to fog), so after dark these layers show the city
    /// flat and unlit, as all of them did before, but lighter.
    DataNight,
}

impl Focus {
    /// The view the layers ask for. Crime first: with both on, the police
    /// are what the player turned on last-most likely to look for.
    pub(super) fn wanted(o: &Overlays, l: &Lighting) -> Option<Focus> {
        if l.heat || o.map {
            None
        } else if o.crime {
            Some(Focus::Crime)
        } else if o.traffic {
            Some(Focus::Traffic)
        } else if o.metro {
            Some(Focus::Metro)
        } else if o.trails {
            Some(Focus::Trails)
        } else if o.density || o.living_density || o.park_access || o.trash || o.foot_wear || o.hunger || o.power || o.mood || o.commute || o.jobless || o.sickness || o.stress || o.route_view {
            Some(Focus::Density)
        } else if o.construction {
            Some(Focus::Sites)
        } else if o.paths || o.walk_networks {
            Some(Focus::Walk)
        } else {
            None
        }
    }

    /// Brightness of the dimmed city: lit surfaces, glow, window lights.
    /// [r25-quickfix] Harvey 2026-12-02: "the construction layer dims down
    /// the buildings too much. I like the outlines but we should still see
    /// the city beneath it", and yes to lightening every data layer. A
    /// [`clay`](Focus::clay) view's surfaces stay lit by the sun or the
    /// night (`lit` is a share of their own colour, not a flat grey); the
    /// others are flat and unlit, as before.
    pub(super) fn dim(self) -> (f32, f32, f32) {
        match self {
            Focus::Traffic => (0.08, 0.05, 0.07),
            Focus::Crime => (0.11, 0.07, 0.1),
            Focus::Metro => (0.1, 0.065, 0.09),
            Focus::Walk => (0.13, 0.085, 0.11),
            Focus::Trails => (0.03, 0.02, 0.03),
            Focus::Density => (0.55, 0.16, 0.35),
            Focus::Sites => (0.55, 0.16, 0.35),
            Focus::DataNight => (0.24, 0.14, 0.3),
        }
    }

    /// [r25-quickfix] The view as drawn at `hour` (0..24): a clay view
    /// turns to [`Focus::DataNight`] from dusk to dawn.
    pub(super) fn at_hour(self, hour: f32) -> Focus {
        if self.clay() && !(DAWN..DUSK).contains(&hour) {
            Focus::DataNight
        } else {
            self
        }
    }

    /// [r25-quickfix] The city drawn as a lit model in muted colour (its
    /// shape and shading read; its signs, glow and colour quiet) under the
    /// layer, rather than flat grey: the data layers (Land density and the
    /// home maps that share its view) and Construction. The views that
    /// light up what moves (Traffic, Crime, Metro, Pedestrians, Trails)
    /// stay flat and dark, a little lighter than before: their glowing
    /// vehicles and people need the dark (by day a lit city drowned them).
    pub(super) fn clay(self) -> bool {
        matches!(self, Focus::Density | Focus::Sites)
    }
}

/// [r25-quickfix] The hours a clay view is drawn lit (by day).
const DAWN: f32 = 6.0;
const DUSK: f32 = 19.0;

/// [r25-quickfix] How much a clay view keeps of a surface's own hue (the
/// rest goes to its grey): enough to tell grass, water and roof from
/// each other, little enough that the layer's colours stand out.
const CLAY_HUE: f32 = 0.35;

/// The light blue every vehicle turns in the Traffic load view (linear,
/// over 1 so it blooms a little against the dark).
pub const TRAFFIC_BLUE: [f32; 3] = [0.55, 1.3, 2.9];
/// Police cars in the Crime view: a hot blue-white.
pub const POLICE_GLOW: [f32; 3] = [0.6, 0.95, 2.6];
/// [pt-ux] People in the Pedestrian network view: a bright cyan.
pub const WALKER_GLOW: [f32; 3] = [0.5, 2.4, 3.2];

/// A police unit's body and light bar (set by `emergency`).
#[derive(Component)]
pub(super) struct PoliceTag;
/// An emergency unit's body or light bar (not its fires or rubble).
#[derive(Component)]
pub(super) struct UnitTag;
/// Keeps its own material in a focus view (a layer's meshes).
#[derive(Component)]
pub(super) struct FocusKeep;

/// How a focus stand-in is derived from its original.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Class {
    Dim(Focus),
    Glow([u32; 3]),
}

pub(super) fn stand_in(o: &StandardMaterial, class: Class) -> StandardMaterial {
    let alpha = o.base_color.alpha();
    let base = StandardMaterial { alpha_mode: o.alpha_mode, double_sided: o.double_sided, cull_mode: o.cull_mode, fog_enabled: o.fog_enabled, ..default() };
    match class {
        Class::Dim(f) if f.clay() => {
            let (lit, glow, _) = f.dim();
            let c = o.base_color.to_linear();
            let grey = 0.2126 * c.red + 0.7152 * c.green + 0.0722 * c.blue;
            let mix = |x: f32| (grey + (x - grey) * CLAY_HUE) * if o.unlit { glow } else { lit };
            StandardMaterial {
                base_color: Color::linear_rgba(mix(c.red), mix(c.green), mix(c.blue), alpha),
                base_color_texture: o.base_color_texture.clone(),
                uv_transform: o.uv_transform,
                normal_map_texture: o.normal_map_texture.clone(),
                perceptual_roughness: o.perceptual_roughness.max(0.7),
                metallic: 0.0,
                reflectance: 0.3,
                unlit: o.unlit,
                ..base
            }
        }
        Class::Dim(f) => {
            let (lit, glow, _) = f.dim();
            let opaque = matches!(o.alpha_mode, AlphaMode::Opaque | AlphaMode::Mask(_));
            let k = if o.unlit { glow } else { lit } * if opaque { 1.0 } else { 0.6 };
            StandardMaterial { base_color: Color::linear_rgba(k, k, k, alpha), base_color_texture: o.base_color_texture.clone(), uv_transform: o.uv_transform, unlit: true, ..base }
        }
        Class::Glow(c) => {
            let c = [c[0] as f32 / 1000.0, c[1] as f32 / 1000.0, c[2] as f32 / 1000.0];
            // Emitted, not lit: the paint lives in the vertex colours, which
            // multiply the base colour but not the emission, so a red car and
            // a yellow cab come out the same blue. Emissive alpha 0: not
            // scaled by the camera's exposure (as heat vision does).
            StandardMaterial { base_color: Color::linear_rgba(0.0, 0.0, 0.0, alpha), emissive: LinearRgba::new(c[0], c[1], c[2], 0.0), perceptual_roughness: 1.0, metallic: 0.0, reflectance: 0.0, ..base }
        }
    }
}

fn glow(c: [f32; 3]) -> Class {
    Class::Glow([(c[0] * 1000.0) as u32, (c[1] * 1000.0) as u32, (c[2] * 1000.0) as u32])
}

/// How a mesh is drawn in a focus view: `None` keeps its own material (the
/// layer's own meshes, fires and smoke, a police light bar in the Crime
/// view).
pub(super) fn classify(focus: Focus, tags: (bool, bool, bool, bool, bool), citizen: bool, overlay: bool, o: &StandardMaterial) -> Option<Class> {
    let (car, unit, police, keep, emergency) = tags;
    if overlay || keep {
        return None;
    }
    let class = match focus {
        // [pt-ux] Everyone on foot lights up.
        Focus::Walk if citizen => glow(WALKER_GLOW),
        Focus::Walk if emergency => return None,
        Focus::Traffic if car || unit => glow(TRAFFIC_BLUE),
        // Fires and smoke stay as they are: they are part of the story.
        Focus::Traffic if emergency => return None,
        Focus::Crime if police => glow(POLICE_GLOW),
        Focus::Crime if emergency => return None,
        _ => Class::Dim(focus),
    };
    // A police light bar keeps its red and blue; only the body glows.
    if police && o.unlit && focus == Focus::Crime {
        return None;
    }
    Some(class)
}

/// The fog would lift the dimmed city back up with distance: darken it
/// while a view is on; the daylight pass puts it back after.
pub(super) fn focus_fog(lighting: Res<Lighting>, overlays: Res<Overlays>, mut was_on: Local<bool>, mut fog: Query<&mut bevy::pbr::DistanceFog>, mut render: ResMut<super::RenderState>) {
    let on = Focus::wanted(&overlays, &lighting).is_some();
    if on {
        for mut f in &mut fog {
            f.color = Color::linear_rgb(0.008, 0.008, 0.014);
        }
    } else if *was_on {
        render.daylight_key = None;
        render.glow_key = None;
    }
    *was_on = on;
}

/// [r25-quickfix] Width of the layers' lines (`layers::LoadGizmos`, px):
/// as before over a dark view, wider over a [clay](Focus::clay) one, where
/// the lit city behind them takes some of their glow (the lines are
/// added, not painted over).
const LINE_W: f32 = 5.0;
const CLAY_LINE_W: f32 = 7.0;

/// [r25-quickfix] Widens the layers' lines while a clay view is on.
pub(super) fn focus_lines(lighting: Res<Lighting>, overlays: Res<Overlays>, store: Option<ResMut<bevy::gizmos::config::GizmoConfigStore>>) {
    let Some(mut store) = store else { return };
    let w = if Focus::wanted(&overlays, &lighting).is_some_and(Focus::clay) { CLAY_LINE_W } else { LINE_W };
    let (config, _) = store.config_mut::<super::layers::LoadGizmos>();
    if config.line.width != w {
        config.line.width = w;
    }
}
