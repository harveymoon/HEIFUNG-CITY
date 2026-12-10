use serde::{Deserialize, Serialize};

/// Rust tone used by the building grammar for units and stains. These are
/// the defaults for `Palette::rust` and `Palette::rust_stain`; generators
/// read the palette so a hot-reloaded file can retune them.
pub const RUST: [f32; 3] = [0.42, 0.22, 0.12];
pub const RUST_STAIN: [f32; 3] = [0.30, 0.16, 0.09];

/// World colours. Loaded from `assets/palette.ron` and hot-reloaded. Values are
/// linear RGB; glow colours are meant to exceed 1.0 so bloom picks them up.
/// Surfaces are textured in greys, so these colours set the hue of brick,
/// render, cladding and so on.
///
/// Lists (`concrete`, `glass`, ...) are read through the accessors below
/// rather than indexed, so a palette file with an emptied list cannot panic
/// the renderer: an empty list falls back to a neutral grey.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    /// Night sky, fog and moonlight. [r36-light] The day's sky, sun and
    /// haze are computed (`nd_app` `render/sky.rs`); old files' `sky_day`,
    /// `fog_day`, `sun`, `sun_low` and `sky_dusk` are ignored.
    pub sky: [f32; 3],
    pub fog: [f32; 3],
    pub moon: [f32; 3],
    pub ground: [f32; 3],
    pub ground_variation: [f32; 3],
    pub hills: [f32; 3],
    pub asphalt: [f32; 3],
    pub lane_marker: [f32; 3],
    pub curb: [f32; 3],
    pub paving: [f32; 3],
    pub lot_vacant: [f32; 3],
    pub zone_colors: [[f32; 3]; 6],
    pub glow_colors: Vec<[f32; 3]>,
    pub window_warm: [f32; 3],
    pub window_cold: [f32; 3],
    pub citizen: [f32; 3],
    pub citizen_spotlight: [f32; 3],
    pub preview: [f32; 3],
    pub preview_remove: [f32; 3],
    pub car_colors: Vec<[f32; 3]>,
    pub headlight: [f32; 3],
    pub taillight: [f32; 3],
    pub signal_green: [f32; 3],
    pub signal_red: [f32; 3],
    pub lane_divider: [f32; 3],
    pub centre_line: [f32; 3],
    pub street_lamp: [f32; 3],
    pub lamp: [f32; 3],
    pub sign_colors: Vec<[f32; 3]>,
    pub aviation_light: [f32; 3],
    pub rust: [f32; 3],
    /// Darker rust for streaks and leak stains under pipes and sills.
    pub rust_stain: [f32; 3],
    pub foliage: [f32; 3],
    pub foliage_dry: [f32; 3],
    pub bark: [f32; 3],
    pub overlay_low: [f32; 3],
    pub overlay_high: [f32; 3],
    pub container_colors: Vec<[f32; 3]>,
    /// Shipping-line liveries painted on containers: bands and logo blocks.
    pub container_marks: Vec<[f32; 3]>,
    pub tarp_colors: Vec<[f32; 3]>,
    pub led_colors: Vec<[f32; 3]>,
    pub concrete: Vec<[f32; 3]>,
    pub glass: Vec<[f32; 3]>,
    pub glass_dark: [f32; 3],
    /// Tinted car and bus glazing.
    pub car_glass: [f32; 3],
    pub stone: [f32; 3],
    pub steel: [f32; 3],
    pub brick: Vec<[f32; 3]>,
    pub plaster: Vec<[f32; 3]>,
    pub panel: Vec<[f32; 3]>,
    pub metal_paint: Vec<[f32; 3]>,
    pub wood: [f32; 3],
    pub plywood: [f32; 3],
    pub awning_colors: Vec<[f32; 3]>,
    pub water: [f32; 3],
    pub dirt: [f32; 3],
    pub gravel: [f32; 3],
    /// Brand and safety colours the grammar used to hard-code.
    /// Chalk-white spray paint and sign lettering.
    pub chalk: [f32; 3],
    /// Chain-link mesh seen as a grey sheet.
    pub fence_mesh: [f32; 3],
    /// Site hi-vis orange: barriers, vests, hoarding stripes.
    pub hi_vis: [f32; 3],
    /// Hard hats.
    pub helmet: [f32; 3],
    /// Tower-crane yellow.
    pub crane: [f32; 3],
    /// Statue bronze.
    pub bronze: [f32; 3],
    /// Red hazard lamps: level crossings, tank-farm signs, flare tips.
    pub warning_light: [f32; 3],
    /// Blue car-park "P" and police lamps.
    pub parking_sign: [f32; 3],
    pub police_light: [f32; 3],
    /// Yellow safety line along a platform edge.
    pub platform_line: [f32; 3],
    /// Tactile paving at a dropped kerb: the classic warning yellow, lit
    /// like the slabs round it (not a glow).
    pub tactile: [f32; 3],
    // [refactor/procgen-streets] street furniture colours
    /// Amber beacons on the posts of a mid-block crossing.
    pub beacon: [f32; 3],
    /// Red paper lanterns hung on cables across a street.
    pub lantern: [f32; 3],
    /// A street food cart's lamp.
    pub cart_lamp: [f32; 3],
    /// Red plastic stools by a food cart.
    pub stool: [f32; 3],
    /// Steam wisps over carts and manholes (unlit, faint).
    pub steam: [f32; 3],
    /// Bin bags heaped on the pavement.
    pub bin_bag: [f32; 3],
    /// A bin bag blown against the kerb of a neglected street.
    pub litter_bag: [f32; 3],
    /// A fire burning in a rusted drum.
    pub fire: [f32; 3],
    /// Traffic cones.
    pub cone: [f32; 3],
    /// The neon strip under a footbridge's walkway.
    pub footbridge_neon: [f32; 3],
    /// A footbridge's glass balustrade.
    pub footbridge_glass: [f32; 3],
    /// Hazard yellow on a toll island's nose.
    pub hazard: [f32; 3],
    /// A toll or barrier arm's red.
    pub barrier_red: [f32; 3],
    /// The black of a level crossing's lamp hoods and backboards.
    pub signal_black: [f32; 3],
    /// [r23-roads] Stop and give-way signs: the red, the white, and the
    /// green of the street-name blades on their posts.
    pub sign_red: [f32; 3],
    pub sign_white: [f32; 3],
    pub name_blade: [f32; 3],
    /// [climate] What grows in streets, parks and on open ground; set from
    /// the map's climate by `climate::palette_for`, never from the file.
    #[serde(skip)]
    pub flora: crate::climate::Flora,
    /// [climate] 0..1 snow on roofs and up-facing surfaces (from the climate).
    #[serde(skip)]
    pub snow: f32,
    // -- [refactor/procgen] colour tables that were constants in their
    // generators: now part of the palette (themes and hot reload reach
    // them), with the old values as defaults. --
    /// Murals: the street paint of strokes and tags (`social`).
    pub mural_paint: Vec<[f32; 3]>,
    /// Murals: a crew's bright neon paints and deep grounds (`social`).
    pub mural_neon: Vec<[f32; 3]>,
    pub mural_deep: Vec<[f32; 3]>,
    /// Vehicle body paints and their neon accents, by
    /// `VehicleModel::paint` (`vehicles`).
    pub vehicle_paint: Vec<[f32; 3]>,
    pub vehicle_neon: Vec<[f32; 3]>,
    /// Metro line colours, by `MetroLine::color` (`metro`).
    pub metro_lines: Vec<[f32; 3]>,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            sky: [0.020, 0.018, 0.028],
            fog: [0.05, 0.045, 0.06],
            moon: [0.5, 0.55, 0.75],
            ground: [0.075, 0.072, 0.064],
            ground_variation: [0.03, 0.027, 0.022],
            hills: [0.085, 0.09, 0.085],
            asphalt: [0.042, 0.042, 0.045],
            lane_marker: [0.38, 0.39, 0.36],
            curb: [0.30, 0.30, 0.29],
            paving: [0.26, 0.255, 0.245],
            lot_vacant: [0.09, 0.085, 0.072],
            zone_colors: [
                [0.95, 0.50, 0.35], // residential terracotta
                [0.95, 0.75, 0.25], // commercial amber
                [0.60, 0.65, 0.30], // industrial olive
                [0.75, 0.40, 0.80], // entertainment mauve
                [0.40, 0.60, 0.90], // civic steel blue
                [0.35, 0.80, 0.45], // park green
            ],
            glow_colors: vec![[1.3, 0.85, 0.45], [1.0, 1.05, 1.2], [1.2, 0.5, 0.35], [0.6, 0.9, 1.1]],
            window_warm: [1.2, 0.85, 0.5],
            window_cold: [0.8, 0.95, 1.15],
            citizen: [0.55, 0.62, 0.72],
            citizen_spotlight: [2.5, 1.2, 0.6],
            preview: [0.5, 1.4, 1.8],
            preview_remove: [2.0, 0.3, 0.3],
            car_colors: vec![
                [0.06, 0.06, 0.07],
                [0.14, 0.15, 0.17],
                [0.70, 0.72, 0.75],
                [0.80, 0.60, 0.10],
                [0.20, 0.30, 0.45],
                [0.50, 0.12, 0.12],
                [0.35, 0.38, 0.32],
                [0.55, 0.55, 0.58],
            ],
            headlight: [2.8, 2.8, 2.5],
            taillight: [2.2, 0.15, 0.15],
            signal_green: [0.2, 2.2, 0.5],
            signal_red: [2.4, 0.2, 0.2],
            lane_divider: [0.30, 0.31, 0.28],
            centre_line: [0.55, 0.45, 0.15],
            street_lamp: [1.6, 1.2, 0.7],
            lamp: [1.4, 1.1, 0.7],
            sign_colors: vec![[1.4, 0.9, 0.4], [1.1, 1.15, 1.3], [1.3, 0.45, 0.35], [0.6, 1.0, 1.2], [1.2, 0.5, 0.9]],
            aviation_light: [2.0, 0.2, 0.15],
            rust: RUST,
            rust_stain: RUST_STAIN,
            foliage: [0.22, 0.34, 0.18],
            foliage_dry: [0.30, 0.30, 0.14],
            bark: [0.20, 0.16, 0.12],
            overlay_low: [0.1, 0.25, 0.7],
            overlay_high: [1.0, 0.6, 0.1],
            // Shipping-line paints: reds, blues, greens, greys, oranges.
            // Faded and sun-bleached versions are derived per unit.
            container_colors: vec![
                [0.46, 0.1, 0.07], // carmine
                [0.36, 0.09, 0.07], // oxide red
                [0.52, 0.17, 0.08], // brick red
                [0.06, 0.16, 0.36], // navy
                [0.12, 0.3, 0.52], // line blue
                [0.24, 0.42, 0.56], // steel blue
                [0.1, 0.26, 0.14], // green
                [0.22, 0.34, 0.2], // sage
                [0.06, 0.22, 0.22], // teal
                [0.34, 0.35, 0.36], // grey
                [0.56, 0.57, 0.56], // light grey
                [0.66, 0.64, 0.58], // cream
                [0.7, 0.28, 0.05], // orange
                [0.62, 0.44, 0.07], // mustard
                [0.42, 0.25, 0.12], // brown
            ],
            container_marks: vec![
                [0.8, 0.8, 0.78], // white
                [0.72, 0.66, 0.5], // cream
                [0.05, 0.08, 0.18], // navy
                [0.75, 0.55, 0.08], // yellow
                [0.5, 0.08, 0.06], // red
                [0.04, 0.04, 0.05], // black
                [0.08, 0.35, 0.38], // teal
            ],
            tarp_colors: vec![[0.12, 0.34, 0.72], [0.45, 0.45, 0.43], [0.62, 0.34, 0.12], [0.55, 0.12, 0.10]],
            led_colors: vec![[2.4, 0.3, 0.9], [0.3, 1.8, 2.6], [2.6, 1.8, 0.3], [0.5, 2.4, 0.8], [2.4, 0.5, 0.4], [1.8, 1.9, 2.4]],
            concrete: vec![[0.50, 0.49, 0.47], [0.44, 0.44, 0.45], [0.56, 0.54, 0.50], [0.38, 0.39, 0.40]],
            glass: vec![[0.26, 0.38, 0.52], [0.34, 0.46, 0.58], [0.20, 0.30, 0.42], [0.40, 0.48, 0.56], [0.30, 0.44, 0.48]],
            glass_dark: [0.10, 0.13, 0.16],
            car_glass: [0.12, 0.15, 0.18],
            stone: [0.30, 0.29, 0.27],
            steel: [0.60, 0.62, 0.65],
            brick: vec![[0.56, 0.30, 0.22], [0.48, 0.26, 0.20], [0.62, 0.40, 0.30], [0.36, 0.22, 0.18], [0.60, 0.52, 0.42]],
            plaster: vec![[0.70, 0.64, 0.54], [0.62, 0.60, 0.56], [0.74, 0.58, 0.44], [0.56, 0.58, 0.54]],
            panel: vec![[0.72, 0.72, 0.70], [0.55, 0.58, 0.62], [0.40, 0.42, 0.46], [0.80, 0.78, 0.72]],
            metal_paint: vec![[0.26, 0.34, 0.30], [0.42, 0.40, 0.36], [0.22, 0.26, 0.34], [0.50, 0.48, 0.44], [0.36, 0.20, 0.16]],
            wood: [0.46, 0.34, 0.22],
            plywood: [0.52, 0.40, 0.24],
            awning_colors: vec![[0.60, 0.16, 0.12], [0.14, 0.30, 0.52], [0.56, 0.44, 0.12], [0.20, 0.38, 0.26], [0.50, 0.50, 0.48]],
            water: [0.3, 0.7, 0.9],
            dirt: [0.34, 0.29, 0.22],
            gravel: [0.40, 0.39, 0.36],
            chalk: [0.82, 0.82, 0.76],
            fence_mesh: [0.28, 0.29, 0.30],
            hi_vis: [0.95, 0.42, 0.04],
            helmet: [0.95, 0.80, 0.10],
            crane: [0.92, 0.70, 0.08],
            bronze: [0.35, 0.3, 0.2],
            warning_light: [2.2, 0.3, 0.2],
            parking_sign: [0.3, 0.6, 2.4],
            police_light: [0.3, 0.6, 2.6],
            platform_line: [1.4, 1.2, 0.2],
            tactile: [0.78, 0.52, 0.04],
            beacon: [1.0, 0.62, 0.15],
            lantern: [2.0, 0.35, 0.18],
            cart_lamp: [2.0, 0.4, 0.2],
            stool: [0.75, 0.16, 0.12],
            steam: [0.16, 0.17, 0.19],
            bin_bag: [0.06, 0.06, 0.07],
            litter_bag: [0.07, 0.07, 0.08],
            fire: [2.0, 0.9, 0.3],
            cone: [1.0, 0.35, 0.05],
            footbridge_neon: [0.25, 1.4, 1.8],
            footbridge_glass: [0.55, 0.75, 0.85],
            hazard: [0.95, 0.75, 0.1],
            barrier_red: [0.9, 0.15, 0.12],
            signal_black: [0.02, 0.02, 0.025],
            sign_red: [0.62, 0.05, 0.05],
            sign_white: [0.86, 0.86, 0.84],
            name_blade: [0.02, 0.27, 0.13],
            flora: crate::climate::Flora::Dry,
            snow: 0.0,
            mural_paint: crate::social::PAINT.to_vec(),
            mural_neon: crate::social::NEON.to_vec(),
            mural_deep: crate::social::DEEP.to_vec(),
            vehicle_paint: crate::vehicles::PAINT.to_vec(),
            vehicle_neon: crate::vehicles::NEON.to_vec(),
            metro_lines: crate::metro::LINE_COLOURS.to_vec(),
        }
    }
}

pub use crate::color::{at, FALLBACK};

/// The built-in palette, built once: for callers with no palette of their
/// own at hand (the metro line swatches in the UI, `vehicle_mesh`).
pub fn default_palette() -> &'static Palette {
    static P: std::sync::OnceLock<Palette> = std::sync::OnceLock::new();
    P.get_or_init(Palette::default)
}

impl Palette {
    /// Refill any list a palette file left empty, so `pick` and the
    /// accessors always have something to choose from. Call after loading.
    pub fn validate(&mut self) {
        let d = Palette::default();
        let lists: [(&mut Vec<[f32; 3]>, Vec<[f32; 3]>); 12] = [
            (&mut self.glow_colors, d.glow_colors),
            (&mut self.car_colors, d.car_colors),
            (&mut self.sign_colors, d.sign_colors),
            (&mut self.container_colors, d.container_colors),
            (&mut self.container_marks, d.container_marks),
            (&mut self.tarp_colors, d.tarp_colors),
            (&mut self.led_colors, d.led_colors),
            (&mut self.concrete, d.concrete),
            (&mut self.glass, d.glass),
            (&mut self.brick, d.brick),
            (&mut self.plaster, d.plaster),
            (&mut self.panel, d.panel),
        ];
        for (list, default) in lists {
            if list.is_empty() {
                *list = default;
            }
        }
        if self.metal_paint.is_empty() {
            self.metal_paint = d.metal_paint;
        }
        if self.awning_colors.is_empty() {
            self.awning_colors = d.awning_colors;
        }
        for (list, default) in [(&mut self.mural_paint, d.mural_paint), (&mut self.mural_neon, d.mural_neon), (&mut self.mural_deep, d.mural_deep), (&mut self.vehicle_paint, d.vehicle_paint), (&mut self.vehicle_neon, d.vehicle_neon), (&mut self.metro_lines, d.metro_lines)] {
            if list.is_empty() {
                *list = default;
            }
        }
    }

    pub fn concrete(&self, i: usize) -> [f32; 3] {
        at(&self.concrete, i)
    }
    pub fn glass(&self, i: usize) -> [f32; 3] {
        at(&self.glass, i)
    }
    pub fn brick(&self, i: usize) -> [f32; 3] {
        at(&self.brick, i)
    }
    pub fn plaster(&self, i: usize) -> [f32; 3] {
        at(&self.plaster, i)
    }
    pub fn panel(&self, i: usize) -> [f32; 3] {
        at(&self.panel, i)
    }
    pub fn metal_paint(&self, i: usize) -> [f32; 3] {
        at(&self.metal_paint, i)
    }
    pub fn led(&self, i: usize) -> [f32; 3] {
        at(&self.led_colors, i)
    }
    pub fn awning(&self, i: usize) -> [f32; 3] {
        at(&self.awning_colors, i)
    }
    pub fn tarp(&self, i: usize) -> [f32; 3] {
        at(&self.tarp_colors, i)
    }
    pub fn car(&self, i: usize) -> [f32; 3] {
        at(&self.car_colors, i)
    }
    pub fn sign(&self, i: usize) -> [f32; 3] {
        at(&self.sign_colors, i)
    }
    pub fn glow(&self, i: usize) -> [f32; 3] {
        at(&self.glow_colors, i)
    }
    pub fn container(&self, i: usize) -> [f32; 3] {
        at(&self.container_colors, i)
    }
    /// Metro line `i`'s colour (wrapping).
    pub fn metro_line(&self, i: u8) -> [f32; 3] {
        at(&self.metro_lines, i as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emptied_lists_fall_back_instead_of_panicking() {
        let mut p = Palette::default();
        p.concrete.clear();
        p.metal_paint.clear();
        assert_eq!(p.concrete(0), FALLBACK);
        assert_eq!(p.metal_paint(2), FALLBACK);
        assert_eq!(p.glass(7), p.glass[7 % p.glass.len()]);
        p.validate();
        assert_eq!(p.concrete, Palette::default().concrete);
        assert_eq!(p.metal_paint, Palette::default().metal_paint);
    }

    /// [r36-light] A palette file written before the day sky was computed
    /// (with `sky_day`, `sun_low`, ...) still loads.
    #[test]
    fn old_files_with_the_retired_day_colours_load() {
        let p: Palette = ron::from_str("(sky: (0.02, 0.018, 0.028), sky_day: (0.42, 0.44, 0.46), fog_day: (0.48, 0.47, 0.45), sun: (1.0, 0.93, 0.82), sun_low: (1.0, 0.55, 0.3), sky_dusk: (0.38, 0.22, 0.18))").unwrap();
        assert_eq!(p.sky, [0.02, 0.018, 0.028]);
    }
}
