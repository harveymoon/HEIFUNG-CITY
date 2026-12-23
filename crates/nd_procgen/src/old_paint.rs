//! [r43-color] Paint, plastic and canvas out of doors: what a few summers,
//! rain and soot leave of a color. The generators pick crate, awning, door,
//! bin and shutter colors off paint cards (a hundred small lists), and a
//! street of card colors is a toy town, every piece as loud as the signs.
//! One rule for all of it, laid over a finished mesh: muted colors stay as
//! they are, stronger ones keep only part of what they have over
//! [`QUIET`], and one thing in seven is newer than the rest and keeps
//! most of it. Light (signs, neon, windows), road paint, glass, plants and
//! the ground are left alone.

use crate::buildings::coat::lab;
use crate::color::mix;
use crate::hash::hash2;
use crate::surface::{Geometry, Surface};

/// Lab chroma up to which a color is left as it is.
pub const QUIET: f32 = 20.0;
/// Of the chroma over [`QUIET`], what a thing out of doors for years keeps.
pub const OLD: f32 = 0.38;
/// And in a district known for its colors (the harbor, the markets, the
/// capsules, the solarpunk quarter).
pub const CARED_FOR: f32 = 0.72;
/// And a new one anywhere.
const NEW: f32 = 0.85;

/// What is painted, dyed or molded.
fn painted(s: Surface) -> bool {
    use Surface::*;
    matches!(s.base(), Tarp | Net | Matte | Metal | Panel | Wood | Trim | Siding | Plaster | Stucco | Concrete | Tile | Brick)
}

/// `c` (linear) with its chroma over [`QUIET`] cut to `keep` of it, as light
/// as it was.
pub fn faded(c: [f32; 3], keep: f32) -> [f32; 3] {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    if hi - lo < 0.02 || hi > 1.0 {
        return c;
    }
    let [_, a, b] = lab(c);
    let chroma = a.hypot(b);
    if chroma <= QUIET {
        return c;
    }
    let want = (QUIET + (chroma - QUIET) * keep) / chroma;
    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    // (Chroma falls slower than the mix at first: a cube root lies between.)
    mix([l; 3], c, want.powf(1.35))
}

/// Fade what is painted of `g`; `keep` as [`OLD`], `seed` decides which
/// colors are the new ones.
pub fn fade(g: &mut Geometry, keep: f32, seed: u64) {
    for (_, m) in g.meshes_mut().filter(|(s, m)| painted(*s) && !m.is_empty()) {
        // A mesh is runs of vertices of one color.
        let mut last = ([f32::NAN; 3], [0.0; 3]);
        for c in &mut m.colors {
            let old = [c[0], c[1], c[2]];
            if old != last.0 {
                let id = old.iter().fold(seed, |h, x| hash2(h, x.to_bits() as u64));
                last = (old, faded(old, if id % 7 == 0 { NEW.max(keep) } else { keep }));
            }
            *c = [last.1[0], last.1[1], last.1[2], c[3]];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    fn chroma(c: [f32; 3]) -> f32 {
        let [_, a, b] = lab(c);
        a.hypot(b)
    }

    /// Card colors come down to weathered paint, as light as they were;
    /// grays, browns and light stay.
    #[test]
    fn strong_paint_fades_and_quiet_colors_and_light_do_not() {
        for c in [[0.9, 0.1, 0.06], [0.95, 0.8, 0.16], [0.12, 0.28, 0.66], [0.94, 0.46, 0.12], [0.1, 0.6, 0.3]] {
            let f = faded(c, OLD);
            assert!(chroma(f) < 20.0 + (chroma(c) - 20.0) * 0.6 && chroma(f) > 18.0, "{c:?}: {} to {}", chroma(c), chroma(f));
            assert!((lab(f)[0] - lab(c)[0]).abs() < 1.0, "as light as it was");
            assert!(chroma(faded(c, CARED_FOR)) > chroma(f) + 4.0);
        }
        for c in [[0.5, 0.5, 0.48], [0.30, 0.26, 0.22], [2.4, 0.3, 0.9]] {
            assert_eq!(faded(c, OLD), c);
        }
        let mut g = Geometry::default();
        let red = [0.8, 0.1, 0.08, 0.7];
        for s in [Surface::Glow, Surface::Paint, Surface::Tarp, Surface::Foliage] {
            g.part(s).quad_facing([Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y], Vec3::Z, red);
        }
        let news = (0..700).filter(|seed| {
            let mut g = g.clone();
            fade(&mut g, OLD, *seed);
            for s in [Surface::Glow, Surface::Paint, Surface::Foliage] {
                assert_eq!(g.get(s).colors, vec![red; 4]);
            }
            let c = g.get(Surface::Tarp).colors[0];
            assert_eq!(c[3], 0.7, "as dense as it was");
            chroma([c[0], c[1], c[2]]) > 50.0
        });
        let n = news.count();
        assert!((50..160).contains(&n), "{n} of 700 still new");
    }
}
