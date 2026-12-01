//! [r25-art] The colour of a lit window, from the lamps real rooms have
//! (Harvey's flag PT30-7, 2026-11-30: "why are these windows so colorful??
//! it feels a bit fake").
//!
//! Every lit pane goes through `parts::window_light`, which hands its glow
//! to [`RoomLight::tint`]: the style's own brightness is kept, the colour is
//! replaced by a lamp of the room's use. Offices are lit by rows of the same
//! neutral to cool white tubes (about 4000 K), so a block reads as one
//! colour with a few warmer or cooler floors; homes by warm white lamps
//! (2700 to 3000 K) with the odd kitchen tube, a television's blue now and
//! then and a rare coloured curtain; shop windows brighter and whiter;
//! works under cool tubes or sodium. Coloured light stays where it belongs:
//! on venues, landmarks and in the district stories that have their own
//! night light (Capsule, Neo Tokyo Heights, Foundry Row; on the Afterglow
//! Mile's neon strip the offices and flats keep it as an accent, one pane
//! in eight: [`NEON_STRIP_ACCENT`]).
//!
//! Colours are as a camera balanced for night streets (about 4000 K) shows
//! them, in the glow material's units (1.0 is a full window, above it
//! blooms). The pick is a hash of the building's seed and the pane's
//! place: no draw from any random stream, so nothing else about a building
//! changes.

use nd_sim::LandUse;

/// Warm white, an old filament lamp or a 2700 K LED.
pub const K2700: [f32; 3] = [1.26, 0.93, 0.56];
/// Warm white, 3000 K.
pub const K3000: [f32; 3] = [1.24, 0.99, 0.67];
/// 3500 K: between warm and neutral.
pub const K3500: [f32; 3] = [1.20, 1.05, 0.82];
/// Neutral white, 4000 K: office tubes and panels.
pub const K4000: [f32; 3] = [1.15, 1.10, 0.98];
/// Cool white, 5000 K.
pub const K5000: [f32; 3] = [1.06, 1.10, 1.12];
/// Daylight tubes, 6500 K.
pub const K6500: [f32; 3] = [0.96, 1.08, 1.24];
/// High-pressure sodium, as over a works floor or a yard.
pub const SODIUM: [f32; 3] = [1.30, 0.86, 0.42];
/// A television on in a dark room.
pub const TV: [f32; 3] = [0.55, 0.74, 1.15];
/// Light through a coloured curtain or blind.
pub const CURTAINS: [[f32; 3]; 4] = [[1.20, 0.62, 0.45], [1.10, 0.80, 0.90], [0.80, 1.02, 0.66], [0.72, 0.86, 1.10]];

/// What lights a building's rooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RoomLight {
    /// The style's own colours, untouched: venues, landmarks, plants, the
    /// stories with their own night light, and anything drawn without a
    /// city behind it that asks for none.
    #[default]
    Own,
    /// Flats and houses (and hotel rooms).
    Home,
    /// A tall commercial block: offices over a shop floor.
    Office,
    /// A low commercial building: a shop floor with flats and small
    /// offices over it.
    Mixed,
    /// Factories, depots, workshops.
    Works,
    /// Schools, clinics, halls, offices of the city.
    Civic,
}

/// Share of an office's or a flat's panes on a neon strip (the Afterglow
/// Mile story) that keep the strip's colours: a karaoke room upstairs, a
/// bar's back room, a sign's glow through a blind. The strip's night light
/// is its signs, screens and venues, which keep every colour; an office
/// tower over them in magenta and cyan from top to bottom was the fake
/// look of Harvey's flag.
pub const NEON_STRIP_ACCENT: f32 = 0.125;

/// Height (m over the pad) under which a commercial building's panes are
/// its shop windows.
const SHOP_FLOOR_TOP: f32 = 3.6;
/// Floors from which a commercial building is an office block.
const OFFICE_FLOORS: u8 = 7;

impl RoomLight {
    /// The light of a building of `land_use` with `floors` floors.
    /// `own` keeps the style's colours (a venue, a landmark, a story with
    /// its own night light); `hotel` is lit like homes.
    pub fn of(land_use: LandUse, floors: u8, own: bool, hotel: bool) -> RoomLight {
        if own {
            return RoomLight::Own;
        }
        match land_use {
            LandUse::Residential => RoomLight::Home,
            LandUse::Commercial if hotel => RoomLight::Home,
            LandUse::Commercial if floors >= OFFICE_FLOORS => RoomLight::Office,
            LandUse::Commercial => RoomLight::Mixed,
            LandUse::Industrial => RoomLight::Works,
            LandUse::Civic => RoomLight::Civic,
            LandUse::Entertainment | LandUse::Park => RoomLight::Own,
        }
    }

    /// The lamp behind the pane whose first corner is at `at` (world; `y`
    /// over the pad) in the building with `seed`, and how bright it is
    /// against the style's own (1.0: as the style drew it). `None` keeps
    /// the style's colour.
    pub fn lamp(self, seed: u64, at: [f32; 3], low_y: f32) -> Option<([f32; 3], f32)> {
        if self == RoomLight::Own {
            return None;
        }
        // The pane's own number, and the floor's (3 m bands are close
        // enough to floors for a lamp colour to run along one).
        let q = |v: f32| (v * 4.0).round() as i64 as u64;
        let pane = nd_sim::hash::mix(nd_sim::hash::mix(seed ^ 0x52_4C49_4748, q(at[0]) ^ q(at[2]).rotate_left(21)), q(at[1]));
        let u = nd_sim::hash::unit(pane);
        let v = nd_sim::hash::unit(nd_sim::hash::mix(pane, 0x9E37));
        let floor = nd_sim::hash::unit(nd_sim::hash::mix(seed ^ 0x464C_4F4F, (at[1] / 3.0).floor() as i64 as u64));
        let house = nd_sim::hash::unit(nd_sim::hash::mix(seed, 0x4C41_4D50));
        let shop = low_y < SHOP_FLOOR_TOP;
        Some(match self {
            RoomLight::Own => unreachable!(),
            RoomLight::Home => home(u, v),
            RoomLight::Office if shop => shop_window(u),
            RoomLight::Mixed if shop => shop_window(u),
            RoomLight::Office => office(house, floor, u),
            // Over a low shop: flats and small offices, half and half by
            // the floor.
            RoomLight::Mixed => {
                if floor < 0.5 {
                    home(u, v)
                } else {
                    office(house, floor, u)
                }
            }
            RoomLight::Works => {
                // One kind of lamp through a works, the odd office apart.
                if u < 0.12 {
                    (K3000, 0.9)
                } else if house < 0.5 {
                    (K5000, 1.0)
                } else if house < 0.8 {
                    (K4000, 1.0)
                } else {
                    (SODIUM, 0.95)
                }
            }
            RoomLight::Civic => {
                if u < 0.6 {
                    (K4000, 1.0)
                } else if u < 0.85 {
                    (K3500, 1.0)
                } else {
                    (K3000, 0.95)
                }
            }
        })
    }

    /// `color` (a glow colour a style picked) as this light shows it: the
    /// lamp's colour at the style's brightness. `accent` of the panes (by
    /// their place) keep the style's colour: a story's own night light.
    pub fn tint(self, seed: u64, at: [f32; 3], low_y: f32, accent: f32, color: [f32; 3]) -> [f32; 3] {
        let Some((lamp, gain)) = self.lamp(seed, at, low_y) else { return color };
        if accent > 0.0 {
            let q = |v: f32| (v * 4.0).round() as i64 as u64;
            let h = nd_sim::hash::mix(nd_sim::hash::mix(seed ^ 0x4143_4345, q(at[0]) ^ q(at[2]).rotate_left(17)), q(at[1]));
            if nd_sim::hash::unit(h) < accent {
                return color;
            }
        }
        let k = (luma(color) / luma(lamp)).clamp(0.3, 1.25) * gain;
        [lamp[0] * k, lamp[1] * k, lamp[2] * k]
    }
}

/// A flat's window: warm white for most, a kitchen or bathroom tube for
/// some, a television's blue in one of twenty, a coloured curtain in one
/// of forty.
fn home(u: f32, v: f32) -> ([f32; 3], f32) {
    if u < 0.46 {
        (K2700, 1.0)
    } else if u < 0.78 {
        (K3000, 1.0)
    } else if u < 0.87 {
        (K3500, 1.0)
    } else if u < 0.92 {
        (K4000, 1.0)
    } else if u < 0.97 {
        (TV, 0.6)
    } else if u < 0.995 {
        (CURTAINS[((v * CURTAINS.len() as f32) as usize).min(CURTAINS.len() - 1)], 0.7)
    } else {
        (K5000, 1.0)
    }
}

/// An office floor: the building's lamp (neutral white for most blocks,
/// cool white for some, a warmer fit-out for a few), a floor in six let to
/// a tenant with its own, and the odd desk lamp.
fn office(house: f32, floor: f32, u: f32) -> ([f32; 3], f32) {
    let building = if house < 0.6 {
        K4000
    } else if house < 0.85 {
        K5000
    } else {
        K3500
    };
    if u < 0.05 {
        (K3000, 0.85)
    } else if floor < 0.06 {
        (K6500, 1.0)
    } else if floor < 0.17 {
        (K3500, 1.0)
    } else {
        (building, 1.0)
    }
}

/// A shop window: brighter and whiter than the rooms over it.
fn shop_window(u: f32) -> ([f32; 3], f32) {
    if u < 0.5 {
        (K4000, 1.2)
    } else if u < 0.85 {
        (K5000, 1.2)
    } else {
        (K3000, 1.15)
    }
}

fn luma(c: [f32; 3]) -> f32 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).max(1e-3)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far a colour is from grey: 0 for white, about 1 for a pure hue.
    fn saturation(c: [f32; 3]) -> f32 {
        let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
        (hi - lo) / hi.max(1e-3)
    }

    fn sample(light: RoomLight, y: f32, floor: f32) -> Vec<[f32; 3]> {
        let mut out = Vec::new();
        for seed in 0..40u64 {
            for k in 0..60 {
                let at = [k as f32 * 2.2, y + (k / 10) as f32 * floor, seed as f32 * 0.7];
                // The neon strip's magenta, as the old picks gave it.
                out.push(light.tint(seed, at, at[1] - 0.9, 0.0, [1.4 * 0.75, 0.5 * 0.75, 1.2 * 0.75]));
            }
        }
        out
    }

    /// PT30-7: an office block is white light, never the neon strip's
    /// magenta and cyan; most of it neutral or cool, a little warm.
    #[test]
    fn offices_are_white_light() {
        let s = sample(RoomLight::Office, 12.0, 3.2);
        assert!(s.iter().all(|c| saturation(*c) < 0.5), "an office pane kept a strong colour");
        let cool = s.iter().filter(|c| c[2] > c[0] * 0.8).count() as f32 / s.len() as f32;
        assert!(cool > 0.55, "offices mostly neutral to cool white: {cool}");
        let warm = s.iter().filter(|c| c[2] < c[0] * 0.6).count() as f32 / s.len() as f32;
        assert!(warm > 0.01 && warm < 0.2, "some warm desks, not many: {warm}");
    }

    /// Homes are warm white for the most part; a television's blue and a
    /// coloured curtain turn up, rarely.
    #[test]
    fn homes_are_warm_with_the_odd_television() {
        let s = sample(RoomLight::Home, 9.0, 3.2);
        let warm = s.iter().filter(|c| c[0] > c[2] * 1.4).count() as f32 / s.len() as f32;
        assert!(warm > 0.72, "homes mostly warm white: {warm}");
        let blue = s.iter().filter(|c| c[2] > c[0] * 1.5).count() as f32 / s.len() as f32;
        assert!(blue > 0.01 && blue < 0.1, "a television now and then: {blue}");
    }

    /// Shop windows are brighter than the offices over them; the style's
    /// own brightness carries through; a venue keeps its colours.
    #[test]
    fn shops_are_brighter_and_venues_keep_their_colours() {
        let mean = |s: &[[f32; 3]]| s.iter().map(|c| luma(*c)).sum::<f32>() / s.len() as f32;
        let shop = mean(&sample(RoomLight::Office, 1.5, 0.0));
        let office = mean(&sample(RoomLight::Office, 12.0, 3.2));
        assert!(shop > office * 1.1, "shop {shop} office {office}");
        let dim = RoomLight::Home.tint(3, [1.0, 9.0, 2.0], 8.0, 0.0, [0.5, 0.4, 0.3]);
        let bright = RoomLight::Home.tint(3, [1.0, 9.0, 2.0], 8.0, 0.0, [1.2, 1.0, 0.8]);
        assert!(luma(bright) > luma(dim) * 1.8);
        let neon = [1.4, 0.5, 1.2];
        assert_eq!(RoomLight::Own.tint(3, [1.0, 9.0, 2.0], 8.0, 0.0, neon), neon);
        // A neon strip's office: about one pane in eight keeps the neon.
        let mut kept = 0;
        for k in 0..800 {
            let at = [k as f32 * 2.2, 12.0 + (k / 20) as f32 * 3.5, 4.0];
            if RoomLight::Office.tint(9, at, 11.0, NEON_STRIP_ACCENT, neon) == neon {
                kept += 1;
            }
        }
        assert!((60..=140).contains(&kept), "accent panes: {kept} of 800");
        assert_eq!(RoomLight::of(LandUse::Entertainment, 12, false, false), RoomLight::Own);
        assert_eq!(RoomLight::of(LandUse::Commercial, 14, false, false), RoomLight::Office);
        assert_eq!(RoomLight::of(LandUse::Commercial, 14, true, false), RoomLight::Own);
        assert_eq!(RoomLight::of(LandUse::Commercial, 3, false, false), RoomLight::Mixed);
        assert_eq!(RoomLight::of(LandUse::Commercial, 20, false, true), RoomLight::Home);
    }
}
