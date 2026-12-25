//! [r46-boats] The look a district gives the public vehicles that belong to
//! it: the one place that says which family of vehicles a district's
//! [`Look`] builds, and in what colors. A hub (a ferry terminal, a fishing
//! port, one day a tram depot) asks for the livery of the ground it stands
//! on ([`Districts::livery_at`]); what a boat or a tram of that family looks
//! like is drawn elsewhere, and nothing here knows what kind of vehicle asks.
//!
//! There are fewer liveries than looks: a look without vehicles of its own
//! takes the nearest one's ([`Livery::of_look`]).

use crate::districts::{District, Districts, Look, CELL};
use crate::zoning::LandUse;
use glam::Vec2;
use serde::{Deserialize, Serialize};

/// A family of vehicles built and painted alike.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Livery {
    /// No district's: a plain working vehicle.
    #[default]
    Plain,
    /// Dark green under white, timber benches, open sides (Hong Kong).
    Kowloon,
    /// Painted planks in sea-front pastels under a striped awning.
    Harbor,
    /// Riveted black iron, cream and oxblood, brass and a tall funnel.
    Steam,
    /// Broad and workaday, black and buff with a red band (New York).
    Empire,
    /// Smooth white shells and tinted glass.
    Glass,
    /// Weathered timber, a roof of solar cells, planters.
    Solar,
    /// Dark paint, tubes of light, bulbs and signs.
    Neon,
    /// Mended with whatever was at hand.
    Patchwork,
}

/// The colors of a livery, linear RGB as every palette's. `lamp` and
/// `signs` are light (over 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// The body: a hull, the lower half of a car.
    pub body: [f32; 3],
    /// What stands on it: a deckhouse, the upper half.
    pub upper: [f32; 3],
    /// Posts, frames, rails and moldings.
    pub trim: [f32; 3],
    /// The one strong color: a stripe, a funnel's band, a door.
    pub accent: [f32; 3],
    /// Seats and decks.
    pub wood: [f32; 3],
    /// Awnings, blinds and covers.
    pub canvas: [f32; 3],
    /// The light over the seats after dark.
    pub lamp: [f32; 3],
    /// Signs and tubes, if it wears any.
    pub signs: &'static [[f32; 3]],
}

/// How far (m) from a district's paint a hub still counts as standing in
/// it: a dock stands at the water's edge, which the paint often stops
/// short of.
pub const REACH: f32 = 100.0;

impl Livery {
    pub const ALL: [Livery; 9] = [Livery::Plain, Livery::Kowloon, Livery::Harbor, Livery::Steam, Livery::Empire, Livery::Glass, Livery::Solar, Livery::Neon, Livery::Patchwork];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The name the remote API reads and writes.
    pub fn key(self) -> &'static str {
        match self {
            Livery::Plain => "plain",
            Livery::Kowloon => "kowloon",
            Livery::Harbor => "harbor",
            Livery::Steam => "steam",
            Livery::Empire => "empire",
            Livery::Glass => "glass",
            Livery::Solar => "solar",
            Livery::Neon => "neon",
            Livery::Patchwork => "patchwork",
        }
    }

    /// The name on a card.
    pub fn label(self) -> &'static str {
        match self {
            Livery::Plain => "Plain",
            Livery::Kowloon => "Kowloon",
            Livery::Harbor => "Harbor pastel",
            Livery::Steam => "Brick and steam",
            Livery::Empire => "Empire",
            Livery::Glass => "Glass",
            Livery::Solar => "Solar green",
            Livery::Neon => "Neon night",
            Livery::Patchwork => "Patchwork",
        }
    }

    pub fn parse(s: &str) -> Option<Livery> {
        Livery::ALL.into_iter().find(|l| l.key().eq_ignore_ascii_case(s))
    }

    /// The family a district's look builds its vehicles in.
    pub fn of_look(look: Look) -> Livery {
        match look {
            Look::Kowloon | Look::Lantern => Livery::Kowloon,
            // The suburb and the garden suburb have none of their own: the
            // small painted wooden kind is the nearest.
            Look::HarbourPastel | Look::Tourist | Look::Suburban | Look::Garden => Livery::Harbor,
            Look::Historic | Look::BrickSteel => Livery::Steam,
            Look::Empire => Livery::Empire,
            Look::TechCampus | Look::GlassCampus | Look::Capsule | Look::SkylineLuxe => Livery::Glass,
            Look::SolarpunkGreen | Look::Eco => Livery::Solar,
            Look::NightMarket | Look::NeonStrip => Livery::Neon,
            Look::Patchwork => Livery::Patchwork,
        }
    }

    pub fn paint(self) -> Paint {
        match self {
            Livery::Plain => Paint {
                body: [0.045, 0.085, 0.150],
                upper: [0.74, 0.74, 0.71],
                trim: [0.60, 0.61, 0.60],
                accent: [0.52, 0.10, 0.06],
                wood: [0.36, 0.24, 0.14],
                canvas: [0.20, 0.27, 0.34],
                lamp: [2.0, 1.55, 0.95],
                signs: &[],
            },
            Livery::Kowloon => Paint {
                body: [0.018, 0.105, 0.058],
                upper: [0.76, 0.76, 0.69],
                trim: [0.70, 0.71, 0.65],
                accent: [0.50, 0.07, 0.045],
                wood: [0.40, 0.205, 0.090],
                canvas: [0.105, 0.225, 0.150],
                lamp: [2.2, 1.55, 0.85],
                signs: &[[2.2, 0.35, 0.30], [2.2, 1.7, 0.3]],
            },
            Livery::Harbor => Paint {
                body: [0.40, 0.66, 0.66],
                upper: [0.88, 0.85, 0.76],
                trim: [0.86, 0.85, 0.80],
                accent: [0.74, 0.20, 0.14],
                wood: [0.46, 0.235, 0.090],
                canvas: [0.66, 0.14, 0.12],
                lamp: [2.2, 1.6, 0.90],
                signs: &[[2.4, 1.9, 0.5], [0.3, 1.8, 1.7]],
            },
            Livery::Steam => Paint {
                body: [0.026, 0.026, 0.030],
                upper: [0.70, 0.60, 0.42],
                trim: [0.30, 0.055, 0.040],
                accent: [0.40, 0.065, 0.045],
                wood: [0.33, 0.165, 0.075],
                canvas: [0.44, 0.38, 0.27],
                lamp: [2.2, 1.35, 0.62],
                signs: &[[2.4, 1.1, 0.25]],
            },
            Livery::Empire => Paint {
                body: [0.030, 0.034, 0.042],
                upper: [0.66, 0.47, 0.20],
                trim: [0.74, 0.70, 0.60],
                accent: [0.56, 0.075, 0.045],
                wood: [0.30, 0.170, 0.095],
                canvas: [0.050, 0.120, 0.300],
                lamp: [2.1, 1.65, 1.05],
                signs: &[[2.4, 2.4, 2.3], [2.8, 0.3, 0.25]],
            },
            Livery::Glass => Paint {
                body: [0.82, 0.84, 0.86],
                upper: [0.88, 0.89, 0.90],
                trim: [0.32, 0.34, 0.37],
                accent: [0.030, 0.360, 0.520],
                wood: [0.46, 0.48, 0.52],
                canvas: [0.60, 0.62, 0.64],
                lamp: [1.55, 1.75, 2.0],
                signs: &[[0.3, 1.7, 2.4], [2.0, 2.1, 2.3]],
            },
            Livery::Solar => Paint {
                body: [0.42, 0.285, 0.165],
                upper: [0.70, 0.66, 0.55],
                trim: [0.30, 0.36, 0.24],
                accent: [0.20, 0.40, 0.14],
                wood: [0.50, 0.340, 0.195],
                canvas: [0.30, 0.40, 0.24],
                lamp: [2.1, 1.6, 0.85],
                signs: &[[0.6, 1.8, 0.5]],
            },
            Livery::Neon => Paint {
                body: [0.050, 0.040, 0.075],
                upper: [0.150, 0.130, 0.190],
                trim: [0.24, 0.22, 0.28],
                accent: [0.56, 0.050, 0.290],
                wood: [0.27, 0.135, 0.085],
                canvas: [0.50, 0.075, 0.055],
                lamp: [2.4, 1.35, 0.70],
                signs: &[[2.8, 0.3, 1.6], [0.3, 2.4, 2.8], [2.6, 1.2, 0.2], [1.4, 0.4, 2.8]],
            },
            Livery::Patchwork => Paint {
                body: [0.150, 0.265, 0.365],
                upper: [0.55, 0.51, 0.43],
                trim: [0.40, 0.25, 0.15],
                accent: [0.62, 0.255, 0.070],
                wood: [0.31, 0.225, 0.150],
                canvas: [0.090, 0.215, 0.470],
                lamp: [2.2, 1.45, 0.70],
                signs: &[[2.1, 1.7, 0.3]],
            },
        }
    }
}

impl District {
    /// The livery its policy gives, if it builds in a look at all: its
    /// homes' look speaks for it, else its shops', its nights out's, its
    /// works'.
    pub fn livery(&self) -> Option<Livery> {
        [LandUse::Residential, LandUse::Commercial, LandUse::Entertainment, LandUse::Industrial].into_iter().find_map(|lu| self.look_for(lu)).map(Livery::of_look)
    }
}

impl Districts {
    /// The livery of what belongs to a hub at `p`: that of the district
    /// painted there; outside the paint, of the nearest district within
    /// [`REACH`]; else of the city's story; else plain.
    pub fn livery_at(&self, p: Vec2) -> Livery {
        let own = match self.at(p) {
            Some(d) => Some(d),
            None => self.nearest(p, REACH).or(self.city.as_ref()),
        };
        own.and_then(District::livery).unwrap_or_default()
    }

    /// The painted district nearest to `p` within `reach` meters, measured
    /// to its cells' middles (of two as near, the one with the lower id).
    pub fn nearest(&self, p: Vec2, reach: f32) -> Option<&District> {
        let n = (reach / CELL).ceil() as i32;
        let mut best: Option<(f32, u16)> = None;
        for y in -n..=n {
            for x in -n..=n {
                let q = p + Vec2::new(x as f32, y as f32) * CELL;
                let id = self.grid.at(q);
                let Some((c, r)) = self.grid.cell_of(q).filter(|_| id != 0) else { continue };
                let d = self.grid.center(c, r).distance(p);
                if d <= reach && best.is_none_or(|b| (d, id) < b) {
                    best = Some((d, id));
                }
            }
        }
        best.and_then(|(_, id)| self.get(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::districts::{CommercialSpec, ResidentialSpec};

    fn district(id: u16, homes: Option<ResidentialSpec>, shops: Option<CommercialSpec>) -> District {
        let mut d = District::new(id, format!("D{id}"), 0, 0);
        d.residential = homes;
        d.commercial = shops;
        d
    }

    fn painted(list: &[(District, Vec2, f32)]) -> Districts {
        let mut all = Districts::default();
        for (d, at, r) in list {
            all.grid.paint_circle(*at, *r, d.id);
            all.list.push(d.clone());
        }
        all
    }

    #[test]
    fn every_livery_has_a_look_a_name_and_colors_of_its_own() {
        for l in Livery::ALL {
            assert_eq!(Livery::ALL[l.index()], l);
            assert_eq!(Livery::parse(l.key()), Some(l));
            assert!(l == Livery::Plain || Look::ALL.into_iter().any(|k| Livery::of_look(k) == l), "{l:?} is no district's");
            for m in Livery::ALL.into_iter().filter(|m| *m != l) {
                assert_ne!(l.label(), m.label());
                let apart = |a: [f32; 3], b: [f32; 3]| (0..3).map(|k| (a[k] - b[k]).abs()).sum::<f32>();
                let (a, b) = (l.paint(), m.paint());
                assert!(apart(a.body, b.body) + apart(a.upper, b.upper) > 0.08, "{l:?} and {m:?} are painted alike");
            }
        }
        // A district with a look never sends out plain vehicles.
        assert!(Look::ALL.into_iter().all(|k| Livery::of_look(k) != Livery::Plain));
    }

    #[test]
    fn a_districts_homes_speak_for_it_then_its_shops() {
        let d = |h, s| district(1, h, s).livery();
        assert_eq!(d(Some(ResidentialSpec::Kowloon), Some(CommercialSpec::NightMarket)), Some(Livery::Kowloon));
        assert_eq!(d(None, Some(CommercialSpec::NightMarket)), Some(Livery::Neon));
        assert_eq!(d(None, Some(CommercialSpec::Tourist)), Some(Livery::Harbor));
        assert_eq!(d(None, None), None);
        let mut old = district(1, Some(ResidentialSpec::Kowloon), None);
        old.historic = true;
        assert_eq!(old.livery(), Some(Livery::Steam));
    }

    #[test]
    fn a_hub_takes_the_livery_of_the_ground_it_stands_on() {
        let kowloon = district(1, Some(ResidentialSpec::Kowloon), None);
        let empire = district(2, Some(ResidentialSpec::Empire), None);
        let mut all = painted(&[(kowloon, Vec2::new(0.0, 0.0), 120.0), (empire, Vec2::new(500.0, 0.0), 120.0)]);
        // In the paint, just outside it (a pier), between two (the nearer),
        // and out of anyone's reach.
        assert_eq!(all.livery_at(Vec2::new(10.0, 10.0)), Livery::Kowloon);
        assert_eq!(all.livery_at(Vec2::new(0.0, 190.0)), Livery::Kowloon);
        assert_eq!(all.livery_at(Vec2::new(200.0, 0.0)), Livery::Kowloon);
        assert_eq!(all.livery_at(Vec2::new(310.0, 0.0)), Livery::Empire);
        assert_eq!(all.livery_at(Vec2::new(0.0, 260.0)), Livery::Plain);
        // The city's story speaks where no district does, not over one.
        all.city = Some(district(0, Some(ResidentialSpec::HarbourPastel), None));
        assert_eq!(all.livery_at(Vec2::new(0.0, 260.0)), Livery::Harbor);
        assert_eq!(all.livery_at(Vec2::new(0.0, 190.0)), Livery::Kowloon);
        // A painted district that builds in no look has plain vehicles.
        all.list[0].residential = None;
        assert_eq!(all.livery_at(Vec2::new(10.0, 10.0)), Livery::Plain);
    }
}
