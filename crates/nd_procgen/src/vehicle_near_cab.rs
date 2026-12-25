//! [r45-cars] Vans, trucks' cabs, buses and the emergency services' trucks
//! near and up close: a box with rounded edges and a raked front
//! ([`Shell`]), drawn as coachwork ([`super::skin`]) like the cars.
//!
//! The box has five faces, each a flat drawing: the side with its doors and
//! windows, the front with windshield, grille and lamps, the roof, the
//! back. The rounded edges between them bend around lines that run inside
//! the box ([`Lines`]), so a face ends exactly where the bend begins. Close
//! up the windows are holes in the skin with clear panes over a cabin; in
//! the middle distance they are dark glass laid on it.

use super::cabin::{seat, steering, Seat, SteeringWheel, Trim};
use super::face::{badge, bowl, cover, inset, plate, projector, rail, tube, walls, Fill, Opening};
use super::near::*;
use super::skin::*;
use super::*;
use std::f32::consts::FRAC_PI_2;

/// A box on wheels with rounded edges.
#[derive(Clone)]
pub(super) struct Shell {
    /// `x` of the front and of the back by height, on the middle line.
    pub nose: Curve,
    pub tail: Curve,
    /// Half the width by height, and the roof's height by `x`.
    pub wide: Curve,
    pub roof: Curve,
    /// Half the width it is measured by.
    pub hw: f32,
    pub y0: f32,
    /// How far the front (the back) falls back toward the sides, and the
    /// roof drops toward them.
    pub bow: f32,
    pub bow_back: f32,
    pub crown: f32,
    /// Radii of the upright front edges, of those around the roof, and of
    /// the upright back edges.
    pub rf: f32,
    pub re: f32,
    pub rb: f32,
}

impl Shell {
    /// A plain box between `x` and `y`, its edges rounded to `r`.
    pub fn boxed(x: (f32, f32), y: (f32, f32), hw: f32, r: f32) -> Shell {
        let flat = |v: f32| Curve::new(&[(0.0, v), (9.0, v)]);
        Shell { nose: flat(x.1), tail: flat(x.0), wide: flat(hw), roof: Curve::new(&[(x.0, y.1), (x.1, y.1)]), hw, y0: y.0, bow: 0.0, bow_back: 0.0, crown: 0.0, rf: r, re: r, rb: r }
    }
}

fn slope(c: &Curve, v: f32) -> f32 {
    (c.at(v + 0.012) - c.at(v - 0.012)) / 0.024
}

/// How much longer a slope is than its rise.
fn run(k: f32) -> f32 {
    (1.0 + k * k).sqrt()
}

impl Shell {
    pub fn front(&self, y: f32, z: f32) -> f32 {
        self.nose.at(y) - self.bow * (z / self.hw).powi(2)
    }
    pub fn back(&self, y: f32, z: f32) -> f32 {
        self.tail.at(y) + self.bow_back * (z / self.hw).powi(2)
    }
    pub fn top(&self, x: f32, z: f32) -> f32 {
        self.roof.at(x) - self.crown * (z / self.hw).powi(2)
    }
    /// How far `p` lies outside.
    pub fn d(&self, p: Vec3) -> f32 {
        let z = p.z.abs();
        let front = (p.x - self.front(p.y, z)) / run(slope(&self.nose, p.y));
        let back = (self.back(p.y, z) - p.x) / run(slope(&self.tail, p.y));
        let side = (z - self.wide.at(p.y)) / run(slope(&self.wide, p.y));
        let top = (p.y - self.top(p.x, z)) / run(slope(&self.roof, p.x));
        // (Its underside a hair lower, so the lower edge of a face keeps
        // the face's own normal.)
        rmax(rmax(rmax(side, front, self.rf), back, self.rb), top, self.re).max(self.y0 - 0.002 - p.y)
    }
}

/// The lines the rounded edges bend around: `r` inside the sides, and as
/// far inside the front, the back and the roof as their own edges need.
pub(super) struct Lines {
    pub r: f32,
    ends: [f32; 2],
    over: f32,
    /// Up the front edge, back along the roof's, down the back's.
    fs: Vec<Vec3>,
    pub gut: Vec<Vec3>,
    bs: Vec<Vec3>,
    /// Over the front and over the back, from the middle to the corner.
    fr: Vec<Vec3>,
    br: Vec<Vec3>,
}

impl Lines {
    pub fn of(s: &Shell, close: bool) -> Lines {
        let r = s.rf.max(s.re).max(s.rb);
        let (ends, under) = ([s.rf.max(s.re), s.rb.max(s.re)], s.re);
        let z_at = |y: f32| s.wide.at(y) - r;
        // Inside the edge over the front (the back) at `z`; the corner
        // itself where `z` is left open.
        let over = |front: bool, z: Option<f32>| -> Vec3 {
            let c = if front { &s.nose } else { &s.tail };
            let mut y = s.roof.at(c.at(1e3)) - under;
            let mut p = Vec3::ZERO;
            for _ in 0..32 {
                let z = z.unwrap_or_else(|| z_at(y));
                let k = run(slope(c, y));
                let x = if front { s.front(y, z) - ends[0] * k } else { s.back(y, z) + ends[1] * k };
                p = Vec3::new(x, y, z);
                y = lerp(y, s.top(x, z) - under, 0.6);
            }
            p
        };
        let (cf, cb) = (over(true, None), over(false, None));
        let n = if close { 20 } else { 6 };
        let up = |front: bool, c: Vec3| -> Vec<Vec3> {
            let e = if front { &s.nose } else { &s.tail };
            let mut v: Vec<Vec3> = (0..=n)
                .map(|i| {
                    let y = lerp(s.y0, c.y, i as f32 / n as f32);
                    let (z, k) = (z_at(y), run(slope(e, y)));
                    Vec3::new(if front { s.front(y, z) - ends[0] * k } else { s.back(y, z) + ends[1] * k }, y, z)
                })
                .collect();
            v[n] = c;
            v
        };
        let (fs, mut bs) = (up(true, cf), up(false, cb));
        bs.reverse();
        // Even steps, and wherever the roof is folded.
        let ng = ((cf.x - cb.x) / if close { 0.30 } else { 1.2 }).ceil().max(3.0) as usize;
        let folds: Vec<f32> = s.roof.keys().filter(|x| *x < cf.x - 0.04 && *x > cb.x + 0.04).collect();
        let mut xs: Vec<f32> = (0..=ng).map(|i| lerp(cf.x, cb.x, i as f32 / ng as f32)).collect();
        xs.retain(|x| (*x == cf.x) || (*x == cb.x) || folds.iter().all(|f| (x - f).abs() > 0.05));
        xs.extend(folds);
        xs.sort_by(|a, b| b.total_cmp(a));
        let ng = xs.len() - 1;
        let mut gut: Vec<Vec3> = xs
            .into_iter()
            .map(|x| {
                let mut y = s.roof.at(x) - under;
                for _ in 0..6 {
                    y = s.top(x, z_at(y)) - under;
                }
                Vec3::new(x, y, z_at(y))
            })
            .collect();
        (gut[0], gut[ng]) = (cf, cb);
        let nz = if close { 7 } else { 3 };
        let across = |front: bool, c: Vec3| -> Vec<Vec3> {
            let mut v: Vec<Vec3> = (0..=nz).map(|i| over(front, Some(c.z * i as f32 / nz as f32))).collect();
            v[nz] = c;
            v
        };
        Lines { r, ends, over: under, fr: across(true, cf), br: across(false, cb), fs, gut, bs }
    }

    fn along(line: &[Vec3], at: f32, key: impl Fn(Vec3) -> f32) -> Vec3 {
        let up = key(line[line.len() - 1]) > key(line[0]);
        let i = line.partition_point(|p| if up { key(*p) < at } else { key(*p) > at }).clamp(1, line.len() - 1);
        let (a, b) = (line[i - 1], line[i]);
        a.lerp(b, ((at - key(a)) / (key(b) - key(a))).clamp(0.0, 1.0))
    }
    /// Where the side ends in front and behind at height `y`; how high it
    /// may be opened under the roof at `x` (as far off that edge as off the
    /// upright ones); how far the front reaches out at `y`.
    pub fn side_front(&self, y: f32) -> f32 {
        Lines::along(&self.fs, y, |p| p.y).x
    }
    pub fn side_back(&self, y: f32) -> f32 {
        Lines::along(&self.bs, y, |p| p.y).x
    }
    pub fn side_top(&self, x: f32) -> f32 {
        Lines::along(&self.gut, x, |p| p.x).y - (self.r - self.over)
    }
    /// How far the roof reaches out at `x`.
    pub fn top_side(&self, x: f32) -> f32 {
        Lines::along(&self.gut, x, |p| p.x).z
    }
    pub fn front_side(&self, y: f32) -> f32 {
        Lines::along(&self.fs, y, |p| p.y).z
    }
    /// How far the back reaches out where it is narrowest.
    pub fn back_side(&self) -> f32 {
        self.bs.iter().map(|p| p.z).fold(f32::MAX, f32::min)
    }
    pub fn front_top(&self, z: f32) -> f32 {
        Lines::along(&self.fr, z, |p| p.z).y - (self.r - self.over)
    }
    pub fn back_top(&self, z: f32) -> f32 {
        Lines::along(&self.br, z, |p| p.z).y - (self.r - self.over)
    }

    /// The outline of the side in `(x, y)`, its lower edge cut by wheel
    /// arches `(x, height of the middle, radius)`.
    pub fn side(&self, y0: f32, arches: &[(f32, f32, f32)], fine: bool) -> Vec<Pt> {
        let mut a = arches.to_vec();
        a.sort_by(|a, b| a.0.total_cmp(&b.0));
        // (Beside the ends' bends, however short the overhang.)
        let keep = |q: Vec2| Vec2::new(q.x.min(self.side_front(q.y) - 0.012).max(self.side_back(q.y) + 0.012), q.y);
        let cuts: Vec<Vec<Vec2>> = a.into_iter().map(|a| arch_line(a, y0, 0.0, fine).into_iter().rev().map(keep).collect()).collect();
        self.side_cut(y0, &cuts)
    }

    /// The same with its lower edge cut along `cuts`, from the rearmost
    /// one, each from its back end to its front one.
    pub fn side_cut(&self, y0: f32, cuts: &[Vec<Vec2>]) -> Vec<Pt> {
        let mut p: Vec<Pt> = vec![open(self.side_front(y0), y0)];
        p.extend(self.fs.iter().filter(|v| v.y > y0 + 1e-3).map(|v| open(v.x, v.y)));
        p.extend(self.gut[1..].iter().map(|v| open(v.x, v.y)));
        p.extend(self.bs[1..].iter().filter(|v| v.y > y0 + 1e-3).map(|v| open(v.x, v.y)));
        p.push(pt(self.side_back(y0), y0));
        p.extend(cuts.iter().flatten().map(|q| pt(q.x, q.y)));
        p
    }

    /// The outline of the front (the back) in `(z, y)`, right half.
    pub fn end(&self, y0: f32, front: bool) -> Vec<Pt> {
        let (up, over) = if front { (&self.fs, &self.fr) } else { (&self.bs, &self.br) };
        let mut e: Vec<Vec3> = up.clone();
        if !front {
            e.reverse();
        }
        let z0 = Lines::along(&e, y0, |p| p.y).z;
        let mut p = vec![pt(0.0, y0), open(z0, y0)];
        p.extend(e.iter().filter(|v| v.y > y0 + 1e-3).map(|v| open(v.z, v.y)));
        p.extend(over[..over.len() - 1].iter().rev().map(|v| open(v.z, v.y)));
        p
    }

    /// A stretch of the roof between `x0` and `x1` with an opening over the
    /// middle line cut in (`notch`: from its back end on that line around to
    /// its front end); the cuts across it are hemmed.
    pub fn roof_part(&self, x0: f32, x1: f32, notch: &[Pt]) -> Vec<Pt> {
        let g = &self.gut;
        let mut p: Vec<Pt> = if x1 >= g[0].x - 1e-3 { self.fr.iter().map(|v| open(v.x, v.z)).collect() } else { vec![pt(x1, 0.0), open(x1, self.top_side(x1))] };
        p.extend(g.iter().filter(|v| v.x < x1 - 2e-3 && v.x > x0 + 2e-3).map(|v| open(v.x, v.z)));
        if x0 <= g[g.len() - 1].x + 1e-3 {
            p.extend(self.br.iter().rev().map(|v| open(v.x, v.z)));
        } else {
            p.extend([pt(x0, self.top_side(x0)), open(x0, 0.0)]);
        }
        p.extend(notch);
        p
    }

    /// The outline of the roof in `(x, z)`, right half.
    pub fn roof(&self) -> Vec<Pt> {
        self.fr.iter().chain(&self.gut[1..]).chain(self.br[..self.br.len() - 1].iter().rev()).map(|v| open(v.x, v.z)).collect()
    }
}

/// What a face is drawn into: metal, glow, clear parts.
#[derive(Default)]
pub(super) struct Out {
    pub body: MeshData,
    pub lights: MeshData,
    pub glass: MeshData,
}

impl Out {
    fn to(&self, b: &mut B, right: bool) {
        for (to, from) in [(&mut b.body, &self.body), (&mut b.lights, &self.lights), (&mut b.glass, &self.glass)] {
            if right {
                to.append(from);
            } else {
                mirrored(to, from);
            }
        }
    }
    pub fn both(&self, b: &mut B) {
        self.to(b, true);
        self.to(b, false);
    }
    pub fn once(&self, b: &mut B) {
        self.to(b, true);
    }
}

/// A window: its opening, how much its glass holds back, the width of the
/// black print around it.
#[derive(Clone)]
pub(super) struct Window {
    pub ring: Vec<Pt>,
    pub dark: f32,
    pub print: f32,
}

/// A shell with its lines and its five drawings.
pub(super) struct Box5<'a> {
    pub s: &'a Shell,
    pub l: &'a Lines,
    pub close: bool,
    /// Longest edge of an outline.
    pub seg: f32,
    pub side: Sheet<'a>,
    pub front: Sheet<'a>,
    pub back: Sheet<'a>,
    pub top: Sheet<'a>,
}

/// How far the lining stands in from the skin.
pub(super) const LINING: f32 = 0.045;

impl<'a> Box5<'a> {
    pub fn new(s: &'a Shell, l: &'a Lines, skin: &'a Skin<'a>, close: bool) -> Box5<'a> {
        Box5::with_step(s, l, skin, close, if close { 0.17 } else { 0.7 })
    }

    /// The same on a grid of `step` (a flat box needs no fine one).
    pub fn with_step(s: &'a Shell, l: &'a Lines, skin: &'a Skin<'a>, close: bool, step: f32) -> Box5<'a> {
        let cf = l.gut[0];
        let cb = l.gut[l.gut.len() - 1];
        let (x0, x1) = (l.bs.iter().map(|p| p.x).fold(cb.x, f32::min), l.fs.iter().map(|p| p.x).fold(cf.x, f32::max));
        // Rows of the ends as far apart along the slope as elsewhere,
        // closer where the face bends.
        let rows = |c: &Curve| -> Vec<f32> {
            let (mut y, mut left) = (s.y0, step);
            let mut v = vec![s.y0];
            let bend = step / if close { 0.10 } else { 0.35 };
            while y < cf.y.max(cb.y) {
                y += 0.01;
                left -= 0.01 * run(slope(c, y)) + (slope(c, y).atan() - slope(c, y - 0.01).atan()).abs() * bend;
                if left <= 0.0 {
                    v.push(y);
                    left = step;
                }
            }
            v
        };
        let z1 = l.fs.iter().map(|p| p.z).fold(cf.z, f32::max);
        let zs = lines(0.0, z1, step);
        let far = |v: f32| v + 0.45;
        let (fx, rx) = (far(l.fs.iter().map(|p| p.x).fold(0.0, f32::max) + l.r), far(-x0 + l.r));
        let hw = s.hw;
        let ry = s.roof.at(0.0).max(cf.y).max(cb.y);
        Box5 {
            s,
            l,
            close,
            seg: if close { 0.09 } else { 0.4 },
            side: Sheet::side(skin, hw + 0.4, lines(x0, x1, step), flat_rows(lines(s.y0, cf.y.max(cb.y), step))),
            front: Sheet::new(skin, move |q| (Vec3::new(fx, q.y, q.x), -Vec3::X), zs.clone(), flat_rows(rows(&s.nose))),
            back: Sheet::new(skin, move |q| (Vec3::new(-rx, q.y, q.x), Vec3::X), zs.clone(), flat_rows(rows(&s.tail))),
            top: Sheet::top(skin, ry + 0.6, lines(cb.x, cf.x, step).into_iter().chain(s.roof.keys().filter(|x| *x < cf.x && *x > cb.x)).collect(), flat_rows(zs)),
        }
    }

    /// The bends between the faces on the right side, in the colors of the
    /// front edge, the roof's edge and the back edge; seen from inside with
    /// `lining`.
    pub fn bends(&self, m: &mut MeshData, front: [f32; 4], roof: [f32; 4], back: [f32; 4], lining: bool) {
        let r = self.l.r;
        let hit = |o: Vec3, d: Vec3, sunk: bool| -> (Vec3, Vec3) {
            let p = self.side.skin.hit(o + d * (r + 0.35), -d);
            let n = self.side.skin.normal(p);
            if lining { (p - n * LINING, -n) } else { (p - n * if sunk { 0.0015 } else { 0.0 }, n) }
        };
        // Where the rays go around an edge rounded by `edge`, from a line
        // `from` inside the one face and `to` inside the other: evenly over
        // the round itself, and to either end of the flats beside it. Up
        // close a hair more on both sides dips under the faces, so no light
        // shows through the seam.
        let turns = |edge: f32, from: f32, to: f32| -> Vec<(f32, bool)> {
            let flat = |a: f32, b: f32| ((b - edge).max(0.0) / a).atan();
            let sharp = edge < r * 0.94;
            let n = match (self.close, sharp) {
                (true, false) => 7,
                (true, true) => 5,
                (false, false) => 3,
                (false, true) => 1,
            };
            let mut v: Vec<(f32, bool)> = Vec::new();
            let under = (0.005 / r).min(0.12);
            if self.close && !lining {
                v.push((-under, true));
            }
            if sharp && to > edge + 1e-4 {
                v.push((0.0, false));
            }
            let (a, z) = if sharp { (flat(from, to), FRAC_PI_2 - flat(to, from)) } else { (0.0, FRAC_PI_2) };
            v.extend((0..=n).map(|i| (lerp(a, z, i as f32 / n as f32), false)));
            if sharp {
                v.push((FRAC_PI_2, false));
            }
            if self.close && !lining {
                v.push((FRAC_PI_2 + under, true));
            }
            v
        };
        let s = self.s;
        let ([ef, eb], up) = (self.l.ends, self.l.over);
        let (rf, re, rb) = (turns(s.rf, r, ef), turns(s.re, r, up), turns(s.rb, r, eb));
        let (over_f, over_b) = (turns(s.re, ef, up), turns(s.re, eb, up));
        let bend = |m: &mut MeshData, line: &[Vec3], a: Vec3, b: Vec3, turns: &[(f32, bool)], c: [f32; 4]| {
            let rows: Vec<Vec<(Vec3, Vec3)>> = line.iter().map(|&o| turns.iter().map(|&(t, sunk)| hit(o, a * t.cos() + b * t.sin(), sunk)).collect()).collect();
            grid(m, &rows, c);
        };
        let l = self.l;
        bend(m, &l.fs, Vec3::Z, Vec3::X, &rf, front);
        bend(m, &l.gut, Vec3::Z, Vec3::Y, &re, roof);
        bend(m, &l.bs, Vec3::Z, -Vec3::X, &rb, back);
        bend(m, &l.fr, Vec3::X, Vec3::Y, &over_f, roof);
        bend(m, &l.br, -Vec3::X, Vec3::Y, &over_b, roof);
        for (o, x, around, over) in [(l.gut[0], Vec3::X, &rf, &over_f), (l.gut[l.gut.len() - 1], -Vec3::X, &rb, &over_b)] {
            // (From the turns over the side to those over the end.)
            let rows: Vec<Vec<(Vec3, Vec3)>> = re
                .iter()
                .zip(over)
                .map(|(&(a, low), &(z, _))| {
                    let dir = |t: f32| {
                        let k = lerp(a, z, (t / FRAC_PI_2).clamp(0.0, 1.0));
                        ((Vec3::Z * t.cos() + x * t.sin()) * k.cos() + Vec3::Y * k.sin()).normalize()
                    };
                    around.iter().map(|&(t, sunk)| hit(o, dir(t), low || sunk)).collect()
                })
                .collect();
            grid(m, &rows, roof);
        }
    }

    /// A face: its outline in color `c` with `panels` (doors, hatches) cut
    /// out of it and drawn in their own colors, windows in either, and
    /// `holes` left open.
    #[allow(clippy::too_many_arguments)]
    pub fn face(&self, sheet: &Sheet, o: &mut Out, outline: &[Pt], panels: &[(Vec<Pt>, [f32; 4])], windows: &[Window], holes: &[Vec<Pt>], c: [f32; 4]) {
        if !self.close {
            sheet.panel(&mut o.body, &dense(outline, self.seg), c, 0.0, None, false);
            for (p, pc) in panels {
                let p = dense(p, self.seg);
                if *pc != c {
                    sheet.panel(&mut o.body, &p, *pc, 0.002, None, false);
                }
                sheet.band(&mut o.body, &p, 0.012, GAP, 0.004);
            }
            for w in windows {
                sheet.panel(&mut o.body, &dense(&w.ring, self.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
            }
            return;
        }
        let center = |r: &[Pt]| r.iter().map(|p| p.q).sum::<Vec2>() / r.len() as f32;
        let mut holes = holes.to_vec();
        holes.extend(panels.iter().map(|p| p.0.clone()));
        for (p, pc) in panels {
            let own: Vec<Vec<Pt>> = windows.iter().filter(|w| inside(p, center(&w.ring))).map(|w| w.ring.clone()).collect();
            for q in carve(p, &own) {
                sheet.panel(&mut o.body, &dense(&q, self.seg), *pc, 0.0, Some(Hem::CUT), false);
            }
        }
        for w in windows {
            if !panels.iter().any(|p| inside(&p.0, center(&w.ring))) {
                holes.push(w.ring.clone());
            }
            self.pane(sheet, o, w);
        }
        for q in carve(outline, &holes) {
            sheet.panel(&mut o.body, &dense(&q, self.seg), c, 0.0, Some(Hem::CUT), false);
        }
    }

    /// A panel in level bands of color, each up to its height.
    pub fn banded(&self, sheet: &Sheet, m: &mut MeshData, ring: &[Pt], bands: &[(f32, [f32; 4])], hem: Option<Hem>) {
        let mut rest = vec![ring.to_vec()];
        for &(top, c) in bands {
            let mut above = Vec::new();
            for q in rest {
                let hi = q.iter().map(|p| p.q.y).fold(f32::MIN, f32::max);
                let lo = q.iter().map(|p| p.q.y).fold(f32::MAX, f32::min);
                let (here, up) = if hi <= top {
                    (vec![q], vec![])
                } else if lo >= top {
                    (vec![], vec![q])
                } else {
                    cut_level(&q, top)
                };
                for p in here {
                    sheet.panel(m, &dense(&p, self.seg), c, 0.0, hem, false);
                }
                above.extend(up);
            }
            rest = above;
        }
    }

    /// The whole shell in plain panels: its faces in `c`, the bends between
    /// them in `edge`.
    pub fn hull(&self, o: &mut Out, c: [f32; 4], edge: [f32; 4]) {
        let y0 = self.s.y0;
        let l = self.l;
        for (sheet, ring) in [(&self.side, l.side(y0, &[], self.close)), (&self.front, l.end(y0, true)), (&self.back, l.end(y0, false)), (&self.top, l.roof())] {
            sheet.panel(&mut o.body, &dense(&ring, self.seg), c, 0.0, None, false);
        }
        self.bends(&mut o.body, edge, edge, edge, false);
    }

    /// A window's glass, its black print and rubber, and the walls of its
    /// opening in to the lining.
    pub fn pane(&self, sheet: &Sheet, o: &mut Out, w: &Window) {
        let ring = dense(&w.ring, self.seg);
        let c = cover([0.012, 0.016, 0.018], w.dark);
        sheet.panel(&mut o.glass, &ring, part([c[0], c[1], c[2]], kind::GLASS, w.dark), -0.007, None, false);
        if w.print > 0.0 {
            let from = o.body.indices.len();
            sheet.band(&mut o.body, &ring, w.print, part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0), -0.009);
            other_side(&mut o.body, from, part(GLOSS_BLACK, kind::GLOSS_BLACK, 0.5));
        }
        sheet.band(&mut o.body, &ring, 0.011, part(RUBBER, kind::TRIM, 0.8), -0.005);
        walls(sheet, &mut o.body, &ring, 0.008, LINING + 0.004, part(RUBBER, kind::TRIM, 0.4));
    }

    /// A face's lining, seen from inside: `low` up to `belt`, `high` above,
    /// open where the windows are.
    pub fn lining(&self, sheet: &Sheet, m: &mut MeshData, outline: &[Pt], windows: &[Window], belt: f32, low: [f32; 4], high: [f32; 4]) {
        let coarse = |p: &[Pt]| dense(&p.iter().map(|p| Pt { q: p.q, hem: false }).collect::<Vec<_>>(), 0.4);
        let (below, above) = cut_level(outline, belt);
        for (parts, c) in [(below, low), (above, high)] {
            for p in parts {
                let holes: Vec<Vec<Pt>> = windows.iter().map(|w| w.ring.clone()).filter(|r| r.iter().all(|q| inside(&p, q.q))).collect();
                for q in carve(&p, &holes) {
                    sheet.panel(m, &coarse(&q), c, -LINING, None, true);
                }
            }
        }
    }
}

/// Whether `p` lies in an outline.
pub(super) fn inside(ring: &[Pt], p: Vec2) -> bool {
    let n = ring.len();
    (0..n)
        .filter(|&i| {
            let (a, b) = (ring[i].q, ring[(i + 1) % n].q);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        })
        .count()
        % 2
        == 1
}

// ── the front of a cab ──────────────────────────────────────────────────────

/// What a headlamp has in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Eyes {
    /// Two reflector bowls side by side.
    Twin,
    /// A lens and a line of light around the outside.
    Slim,
    /// One big round bowl in a ring.
    Round,
}

/// A headlamp in the front's drawing (right half): inner and outer `z`,
/// lower and upper `y`, the outer end that much shorter.
#[derive(Clone, Copy)]
pub(super) struct Lamp {
    pub z: (f32, f32),
    pub y: (f32, f32),
    pub slant: f32,
    pub eyes: Eyes,
}

impl Lamp {
    fn corners(&self) -> [Pt; 4] {
        let ((z0, z1), (y0, y1)) = (self.z, self.y);
        [pt(z0, y0), pt(z1, y0 + self.slant * 0.4), pt(z1, y1), pt(z0, y1 - self.slant)]
    }
    pub fn ring(&self) -> Vec<Pt> {
        rounded(&self.corners(), &[0.028])
    }

    /// The lamp in its opening: housing, what is in it, the clear cover.
    pub fn draw(&self, bx: &Box5, sheet: &Sheet, o: &mut Out) {
        let ring = dense(&self.ring(), bx.seg);
        let flat: Vec<Vec2> = ring.iter().map(|p| p.q).collect();
        let ((z0, z1), (y0, y1)) = (self.z, self.y);
        let (zm, ym) = ((z0 + z1) * 0.5, (y0 + y1) * 0.5);
        if !bx.close {
            sheet.panel(&mut o.body, &dense(&self.ring(), 0.12), part([0.22, 0.23, 0.25], kind::CHROME, 0.7), 0.004, None, false);
            let lit: Vec<Pt> = inset(&self.corners().map(|p| p.q), (y1 - y0) * 0.2).iter().map(|q| open(q.x, q.y)).collect();
            sheet.panel(&mut o.lights, &dense(&lit, 0.12), c4(HEAD), 0.010, None, false);
            return;
        }
        let deep = 0.075;
        sheet.panel(&mut o.body, &ring, part([0.030, 0.031, 0.034], kind::GLOSS_BLACK, 0.45), -deep, None, false);
        walls(sheet, &mut o.body, &ring, 0.006, deep, part([0.055, 0.056, 0.060], kind::GLOSS_BLACK, 0.6));
        let at = |z: f32, y: f32, back: f32| {
            let (p, n) = sheet.at(Vec2::new(z, y));
            (p - n * back, (Vec3::X * 0.8 + n * 0.4).normalize())
        };
        let drl = [2.1, 2.25, 2.5];
        let h = y1 - y0;
        // The turn signal: upright ribs of amber.
        let amber = |o: &mut Out, z0: f32, z1: f32| {
            for i in 0..4 {
                let z = lerp(z0, z1, (i as f32 + 0.5) / 4.0);
                rail(sheet, &mut o.body, &[Vec2::new(z, y0 + h * 0.18), Vec2::new(z, y1 - h * 0.18)], (z1 - z0) * 0.20, -0.034, -0.026, part([0.36, 0.105, 0.010], kind::GLOSS_BLACK, 0.8));
            }
        };
        match self.eyes {
            Eyes::Twin => {
                let r = (h * 0.42).min((z1 - z0) * 0.19);
                for (z, k) in [(z0 + (z1 - z0) * 0.24, 1.0), (z0 + (z1 - z0) * 0.60, 0.8)] {
                    let (c, out) = at(z, ym, 0.028);
                    bowl(&mut o.body, &mut o.lights, c, out, r, mul(HEAD, k));
                }
                amber(o, z1 - (z1 - z0) * 0.17, z1 - 0.008);
            }
            Eyes::Slim => {
                let r = (h * 0.30).min(0.045);
                let (c, out) = at(zm - (z1 - z0) * 0.12, ym, 0.05);
                projector(&mut o.body, &mut o.lights, c, out, r, HEAD);
                let q = inset(&flat, 0.014);
                // Along the lower edge and up the outer end.
                let mut path: Vec<Vec2> = q.iter().copied().filter(|q| q.y < y0 + h * 0.3 || q.x > z1 - (z1 - z0) * 0.12).collect();
                path.sort_by(|a, b| (a.x + a.y * 0.6).total_cmp(&(b.x + b.y * 0.6)));
                tube(sheet, &mut o.lights, &path, 0.0055, 0.016, drl);
            }
            Eyes::Round => {
                let r = (h * 0.44).min((z1 - z0) * 0.30);
                let (c, out) = at(zm - (z1 - z0) * 0.10, ym, 0.026);
                bowl(&mut o.body, &mut o.lights, c, out, r, HEAD);
                let u = (Vec3::Y - out * out.y).normalize();
                let v = out.cross(u);
                let pts: Vec<(Vec3, f32)> = (0..=20).map(|i| i as f32 / 20.0 * std::f32::consts::TAU).map(|t| (c + (u * t.cos() + v * t.sin()) * r * 1.10, 0.0042)).collect();
                hose(&mut o.lights, &pts, 5, false, c4(drl));
                amber(o, z1 - (z1 - z0) * 0.16, z1 - 0.008);
            }
        }
        sheet.panel(&mut o.glass, &ring, cover([0.02, 0.022, 0.025], 0.05), -0.0015, None, false);
    }
}

/// A rounded rectangle.
pub(super) fn rect(x: (f32, f32), y: (f32, f32), r: f32) -> Vec<Pt> {
    rounded(&[pt(x.0, y.0), pt(x.1, y.0), pt(x.1, y.1), pt(x.0, y.1)], &[r])
}

/// The right half of a rounded rectangle across the middle line, its upper
/// half width `z1` and its lower one `z0`.
pub(super) fn half_rect(z0: f32, z1: f32, y: (f32, f32), r: f32) -> Vec<Pt> {
    let mut v = rounded(&[pt(0.0, y.0), pt(z0, y.0), pt(z1, y.1), open(0.0, y.1)], &[0.0, r, r, 0.0]);
    let l = v.len();
    v[l - 1].hem = false;
    v
}

/// What kind of cab: it says how high it stands, how its driver sits and
/// what its front is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cab {
    /// A van's nose: a short hood, lamps at its corners.
    Van,
    /// A light truck's (3.5 to 7.5 t).
    Light,
    /// A heavy truck's, over its engine.
    Heavy,
}

/// A door in the side: back and front edge, sill, and the lower edge of its
/// window behind and in front.
#[derive(Clone, Copy, Debug)]
pub(super) struct Door {
    pub x0: f32,
    pub x1: f32,
    pub y0: f32,
    pub belt: (f32, f32),
}

/// A cab to build ([`draw`]).
struct Plan {
    kind: Cab,
    shell: Shell,
    /// Wheel arches in its sides: `x`, height of the middle, radius.
    arches: Vec<(f32, f32, f32)>,
    door: Door,
    /// Lower edge of the windshield.
    screen: f32,
    /// The bumper's top.
    bumper: f32,
    /// The cab's floor, and the wall behind its seats.
    floor: f32,
    wall: f32,
    color: [f32; 3],
    /// A window in the back, half width and heights, if any.
    rear: Option<(f32, f32, f32)>,
    /// A crew cab's second door.
    crew: Option<(f32, f32)>,
    /// A van's load bay with its sliding doors (not a food truck's kitchen).
    bay: bool,
    /// The headlamps.
    lamps: ((f32, f32), (f32, f32)),
    /// An opening in the curb side.
    hatch: Vec<Vec<Pt>>,
}

impl Plan {
    fn of(s: &CabShape, color: [f32; 3]) -> Plan {
        let van = s.kind == Cab::Van;
        let nose: Vec<(f32, f32)> = s.nose.iter().map(|&(y, back)| (y, s.fx - back)).collect();
        let nose = Curve::new(&nose);
        let top = nose.at(s.roof);
        let arches: Vec<(f32, f32, f32)> = s.wheels.iter().map(|&(x, r)| (x, r + 0.012, r + 0.075)).collect();
        // A door over the wheel starts above its arch.
        let over = arches.iter().map(|a| a.1 + a.2 + 0.045).fold(0.0, f32::max);
        let (x0, x1, belt) = s.door;
        let y0 = if s.kind == Cab::Heavy { over } else { s.sill + 0.05 };
        Plan {
            kind: s.kind,
            shell: Shell {
                nose,
                tail: Curve::new(&[(s.sill, s.cr), (s.roof, s.cr + if van { 0.05 } else { 0.03 })]),
                wide: Curve::new(&[(s.sill, s.hw - 0.025), (s.sill + 0.20, s.hw), (s.roof, s.hw)]),
                roof: Curve::new(&[(s.cr, s.roof - 0.025), (lerp(s.cr, top, 0.45), s.roof), (top, s.roof - 0.045)]),
                hw: s.hw,
                y0: s.sill,
                bow: if van { 0.17 } else { 0.10 },
                bow_back: 0.012,
                crown: 0.045,
                rf: s.round(),
                re: 0.10,
                rb: 0.06,
            },
            arches,
            door: Door { x0, x1, y0, belt: (belt + 0.05, belt - 0.05) },
            screen: s.screen.0,
            bumper: s.bumper,
            floor: s.floor,
            wall: if van { x0 - 0.10 } else { s.cr + 0.06 },
            color,
            rear: s.rear,
            crew: s.crew,
            bay: van && s.bay,
            lamps: s.lamps(),
            hatch: s.hatch.iter().map(|&(x, y)| rect(x, y, 0.02)).collect(),
        }
    }
}

impl Lines {
    /// An opening between `x0` and `x1` in the side from `lo` up to `m`
    /// under the roof's bend, clear of the front's bend by `mf`.
    fn bay(&self, x: (f32, f32), lo: (f32, f32), m: f32, mf: f32, round: f32) -> Vec<Pt> {
        let front = |y: f32| x.1.min(self.side_front(y) - mf);
        let y1 = |x: f32| self.side_top(x) - m;
        let top = y1(front(self.gut[0].y));
        let mut p = vec![pt(x.0, lo.0), pt(front(lo.1), lo.1)];
        // Straight up, and along the front's bend wherever that is in the
        // way: corners on it and where the two meet.
        let bent = |y: f32| front(y) < x.1 - 1e-4;
        let n = 7;
        for i in 0..n {
            let (mut a, mut b) = (lerp(lo.1, top, i as f32 / n as f32), lerp(lo.1, top, (i + 1) as f32 / n as f32));
            if i > 0 && bent(a) {
                p.push(pt(front(a), a));
            }
            if bent(a) != bent(b) {
                let was = bent(a);
                for _ in 0..12 {
                    let y = (a + b) * 0.5;
                    if bent(y) == was { a = y } else { b = y }
                }
                p.push(pt(front(a), a));
            }
        }
        p.push(pt(front(top), y1(front(top))));
        p.push(pt(x.0, y1(x.0)));
        let l = p.len();
        let radii: Vec<f32> = (0..l).map(|i| if i == 0 || i == 1 || i + 2 >= l { round } else { 0.0 }).collect();
        rounded(&p, &radii)
    }

    /// The windshield's half outline from `y0` to `m` under the roof's
    /// bend, `side` in from the front edge's.
    pub fn screen(&self, y0: f32, m: f32, side: f32, round: f32) -> Vec<Pt> {
        let zc = self.front_side(self.gut[0].y) - side;
        let y1 = |z: f32| self.front_top(z) - m;
        let mut p = vec![pt(0.0, y0), pt(self.front_side(y0) - side, y0)];
        let n = 6;
        for i in 1..n {
            let y = lerp(y0, y1(zc), i as f32 / n as f32);
            p.push(pt(self.front_side(y) - side, y));
        }
        p.push(pt(zc, y1(zc)));
        for i in (0..4).rev() {
            let z = zc * i as f32 / 4.0;
            p.push(pt(z, y1(z)));
        }
        let l = p.len();
        p[l - 1].hem = false;
        let radii: Vec<f32> = (0..l).map(|i| if i == 1 || i == 1 + n { round } else { 0.0 }).collect();
        rounded(&p, &radii)
    }
}

/// The outline of a face's right half with openings that reach over the
/// middle line cut in from there. The outline must close along that line,
/// from its top down.
pub(super) fn notched(outline: &[Pt], halves: &[&[Pt]]) -> Vec<Pt> {
    let mut h: Vec<&[Pt]> = halves.to_vec();
    let mid = |r: &[Pt]| r.iter().map(|p| p.q.y).sum::<f32>() / r.len() as f32;
    h.sort_by(|a, b| mid(b).total_cmp(&mid(a)));
    let mut p = outline.to_vec();
    if let Some(l) = p.last_mut() {
        l.hem = false;
    }
    for r in h {
        let n = r.len();
        for (i, q) in r.iter().rev().enumerate() {
            p.push(if i + 1 == n { open(q.q.x, q.q.y) } else { pt(q.q.x, q.q.y) });
        }
    }
    p
}

/// How far a door stays off the opening over a wheel: the lip around it, and
/// two fingers of metal.
const FLANGE: f32 = 0.068;

/// `ring` with the circle at `(x, y)` of radius `r` cut out of it.
fn clear_of(ring: Vec<Pt>, (x, y, r): (f32, f32, f32)) -> Vec<Pt> {
    let c = Vec2::new(x, y);
    let n = ring.len();
    let Some(first) = (0..n).find(|&i| ring[i].q.distance(c) > r) else { return ring };
    let turn = if area(&ring.iter().map(|p| p.q).collect::<Vec<_>>()) > 0.0 { -1.0 } else { 1.0 };
    let (mut out, mut into) = (Vec::with_capacity(n), None);
    for i in (0..n).map(|i| (first + i) % n) {
        let (a, b) = (ring[i], ring[(i + 1) % n].q);
        if into.is_none() {
            out.push(a);
        }
        // Where this edge enters the circle and leaves it.
        let (d, f) = (b - a.q, a.q - c);
        let (k, h, g) = (d.length_squared(), f.dot(d), f.length_squared() - r * r);
        let s = h * h - k * g;
        if k < 1e-12 || s <= 0.0 {
            continue;
        }
        let (t0, t1) = ((-h - s.sqrt()) / k, (-h + s.sqrt()) / k);
        if into.is_none() && (0.0..1.0).contains(&t0) {
            into = Some(a.q + d * t0);
        }
        if let Some(from) = into.filter(|_| (0.0..1.0).contains(&t1)) {
            // Around it on the outside to where the outline comes out.
            let to = a.q + d * t1;
            let (u, v) = ((from - c).to_angle(), (to - c).to_angle());
            let sweep = ((v - u) * turn).rem_euclid(std::f32::consts::TAU);
            let m = (sweep / 0.16).ceil().max(1.0) as usize;
            out.extend((0..m).map(|j| u + turn * sweep * j as f32 / m as f32).map(|t| pt(c.x + r * t.cos(), c.y + r * t.sin())));
            out.push(Pt { q: to, hem: a.hem });
            into = None;
        }
    }
    out
}

/// How a cab is dressed, from its variant.
struct Dress {
    look: u64,
    cheap: bool,
    upscale: bool,
    paint: [f32; 4],
    black: [f32; 4],
    gloss: [f32; 4],
    chrome: [f32; 4],
}

/// Draws a cab, or a van from end to end.
pub(super) fn draw(b: &mut B, d: NearDetail, shape: &CabShape, color: [f32; 3]) {
    let p = &Plan::of(shape, color);
    let m = *b.m;
    let close = d.close();
    let s = &p.shell;
    let l = Lines::of(s, close);
    let dist = |q: Vec3| s.d(q);
    let skin = Skin { d: &dist };
    let bx = Box5::new(s, &l, &skin, close);
    let w = Dress {
        look: look_hash(&m),
        cheap: m.class == VehicleClass::Cheap,
        upscale: m.class == VehicleClass::Expensive,
        paint: part(p.color, kind::PAINT, 1.0),
        black: part(TRIM, kind::TRIM, 1.0),
        gloss: part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0),
        chrome: part(CHROME, kind::CHROME, 1.0),
    };
    let mut o = Out::default();
    let mut one = Out::default();
    // ── the side ──
    let (mut panels, mut windows) = (Vec::new(), Vec::new());
    let dr = &p.door;
    {
        let mut ring = l.bay((dr.x0, dr.x1), (dr.y0, dr.y0), 0.012, 0.014, 0.05);
        for a in &p.arches {
            ring = clear_of(ring, (a.0, a.1, a.2 + FLANGE));
        }
        panels.push((ring, w.paint));
        windows.push(Window { ring: l.bay((dr.x0 + 0.075, dr.x1 - 0.055), dr.belt, 0.080, 0.085, 0.045), dark: 0.20, print: 0.0 });
    }
    if let Some((x0, x1)) = p.crew {
        let mut ring = l.bay((x0, x1), (s.y0 + 0.05, s.y0 + 0.05), 0.012, 0.014, 0.05);
        for a in &p.arches {
            ring = clear_of(ring, (a.0, a.1, a.2 + FLANGE));
        }
        panels.push((ring, w.paint));
        windows.push(Window { ring: l.bay((x0 + 0.075, x1 - 0.075), (dr.belt.0, dr.belt.0), 0.080, 0.085, 0.045), dark: 0.55, print: 0.0 });
    }
    if p.bay {
        van_sides(&bx, &mut o, p, &w);
    }
    // The curb side is a drawing of its own where a hatch is open in it.
    let outline = l.side(s.y0, &p.arches, close);
    if p.hatch.is_empty() {
        bx.face(&bx.side, &mut o, &outline, &panels, &windows, &[], w.paint);
    } else {
        let mut road = Out::default();
        bx.face(&bx.side, &mut road, &outline, &panels, &windows, &[], w.paint);
        road.to(b, false);
        let mut curb = Out::default();
        bx.face(&bx.side, &mut curb, &outline, &panels, &windows, &p.hatch, w.paint);
        curb.to(b, true);
    }
    // Lips over the wheels, dark plastic on all but the expensive ones.
    for &a in &p.arches {
        rail(&bx.side, &mut o.body, &arch_line(a, s.y0, 0.022, close), 0.055, -0.012, if p.kind == Cab::Van { 0.012 } else { 0.028 }, if w.upscale { w.paint } else { w.black });
        well(&bx, &mut o.body, a);
    }
    // ── the front ──
    front(&bx, &mut o, &mut one, p, &w);
    // ── the back, the roof, the bends ──
    let end = l.end(s.y0, false);
    match (p.kind, p.rear) {
        (Cab::Van, _) => van_back(&bx, &mut o, &mut one, &end, &w),
        (_, Some((z, y0, y1))) => {
            let win = half_rect(z, z, (y0, y1), 0.05);
            let ring = notched(&end, &[&win]);
            if close {
                bx.back.panel(&mut o.body, &dense(&ring, bx.seg), w.paint, 0.0, Some(Hem::lip(0.004, 0.012, None)), false);
                bx.pane(&bx.back, &mut o, &Window { ring: win, dark: 0.45, print: 0.03 });
            } else {
                bx.back.panel(&mut o.body, &dense(&end, bx.seg), w.paint, 0.0, None, false);
            }
        }
        _ => bx.back.panel(&mut o.body, &dense(&end, bx.seg), w.paint, 0.0, None, false),
    }
    bx.top.panel(&mut o.body, &dense(&l.roof(), bx.seg), w.paint, 0.0, None, false);
    bx.bends(&mut o.body, if dark_posts(p.kind, w.look, m.class) { w.gloss } else { w.paint }, w.paint, w.paint, false);
    fittings(&bx, &mut o, &mut one, p, &w);
    under(&bx, &mut o.body, &p.arches.iter().map(|a| (a.0, a.2 + 0.05)).collect::<Vec<_>>());
    if close {
        let from = b.body.positions.len();
        cabin(b, &bx, &mut o, p, &windows);
        for &(ax, cy, ra) in &p.arches {
            clear_wells(&mut b.body, from, &[(Vec2::new(ax, cy), ra)], s.hw - well_depth(ax, ra));
        }
    }
    o.both(b);
    one.once(b);
}

/// The floor under a body, narrow where its wheels stand (`x`, half as
/// long as their opening).
pub(super) fn under(bx: &Box5, m: &mut MeshData, wheels: &[(f32, f32)]) {
    let (s, l) = (bx.s, bx.l);
    let c = part(UNDER, kind::ROUGH, 0.25);
    let (x0, x1) = (l.side_back(s.y0), l.side_front(s.y0) + l.ends[0] * 0.5);
    for xs in lines(x0, x1, 0.8).windows(2) {
        let near = |x: f32| wheels.iter().any(|a| (x - a.0).abs() < a.1);
        let z = if near(xs[0]) || near(xs[1]) || near((xs[0] + xs[1]) * 0.5) { s.hw - 0.45 } else { s.wide.at(s.y0) - 0.02 };
        let q = |x: f32, z: f32| (Vec3::new(x, s.y0 + 0.02, z), -Vec3::Y);
        strip4(m, [q(xs[0], 0.0), q(xs[1], 0.0), q(xs[1], z), q(xs[0], z)], c);
    }
}

/// How deep the well behind an arch of radius `ra` at `ax` is: room for a
/// front wheel to turn in.
fn well_depth(ax: f32, ra: f32) -> f32 {
    if ax > 0.0 { 0.25 + ra * 0.72 } else { 0.46 }
}

/// The wheel well behind an arch (`x` and height of its middle, radius): a
/// dark liner over the wheel and the wall behind it.
pub(super) fn well(bx: &Box5, m: &mut MeshData, (ax, cy, ra): (f32, f32, f32)) {
    let c = Vec2::new(ax, cy);
    liner(bx, m, &well_ring(c, ra, bx.s.y0, bx.close), c, well_depth(ax, ra));
}

/// The same behind an opening of any shape about `c`, `depth` deep.
pub(super) fn liner(bx: &Box5, m: &mut MeshData, ring: &[Vec2], c: Vec2, depth: f32) {
    let s = bx.s;
    let (dark, deep) = (part(UNDER, kind::ROUGH, 0.35), part(UNDER, kind::ROUGH, 0.12));
    let (zi, zm) = (s.hw - depth, s.hw - 0.18);
    for w in ring.windows(2) {
        let nn = |v: Vec2| (Vec3::new(c.x, c.y, 0.0) - Vec3::new(v.x, v.y, 0.0)).normalize_or(-Vec3::Y);
        let q = |v: Vec2, z: f32| (Vec3::new(v.x, v.y, z), nn(v));
        // From the skin inward, which curves along a straight edge: in steps.
        let steps: Vec<(Vec2, f32)> = lines(0.0, 1.0, 0.2 / w[0].distance(w[1]).max(0.05)).into_iter().map(|t| w[0].lerp(w[1], t)).map(|v| (v, bx.side.at(v).0.z.abs() - 0.008)).collect();
        for e in steps.windows(2) {
            strip4(m, [q(e[0].0, e[0].1), q(e[1].0, e[1].1), q(e[1].0, zm), q(e[0].0, zm)], dark);
        }
        strip4(m, [q(w[0], zm), q(w[1], zm), q(w[1], zi), q(w[0], zi)], deep);
    }
    // The wall, and what hangs behind the wheel under a high body (axle and
    // springs, one dark shape): a look down past the wheel ends there too.
    let mut wall: Vec<Vec3> = ring.iter().map(|v| Vec3::new(v.x, v.y, zi)).collect();
    let low = c.y * 0.6;
    for foot in [ring[ring.len() - 1], ring[0]] {
        if foot.y > low {
            wall.push(Vec3::new(foot.x, low, zi));
        }
    }
    fan(m, &wall, Vec3::Z, deep);
}

/// A heavy cab's windshield posts are black on one design in three.
pub(super) fn dark_posts(kind: Cab, look: u64, class: VehicleClass) -> bool {
    kind == Cab::Heavy && look % 3 == 0 && class != VehicleClass::Cheap
}

/// [r45-polish] What of a cab's front between bumper and windshield is dark
/// from afar: about the openings [`front`] gives the same `look`. Half its
/// width (the lamps reach to `lamps`), from where to where.
pub(super) fn dark_front(kind: Cab, look: u64, lamps: f32) -> (f32, (f32, f32)) {
    match (kind, look % 3) {
        (Cab::Heavy, 0) => (0.63, (0.08, 0.78)),
        (Cab::Heavy, 1) => (lamps - 0.05, (0.03, 0.90)),
        (Cab::Heavy, _) => (0.55, (0.06, 0.80)),
        (_, 2) => (0.36, (0.10, 0.58)),
        _ => (0.38, (0.10, 0.52)),
    }
}

/// The front: windshield, grille, lamps, bumper, badge, plate.
fn front(bx: &Box5, o: &mut Out, one: &mut Out, p: &Plan, w: &Dress) {
    let (s, l, close) = (bx.s, bx.l, bx.close);
    let sheet = &bx.front;
    let (ys, yb) = (p.screen, p.bumper);
    let zf = l.front_side((yb + ys) * 0.5);
    let screen = Window { ring: l.screen(ys, 0.030, 0.012, 0.07), dark: 0.12, print: 0.055 };
    // ── openings and lamps, by kind and by one of three designs ──
    let bright = if w.upscale { w.chrome } else { w.gloss };
    let no = (w.look % 3) as usize;
    let open_of = |ring: Vec<Pt>, fill: Fill, bars: [f32; 4], frame: Option<[f32; 4]>| Opening { ring, depth: 0.06, fill, bars, frame };
    let eyes = [Eyes::Slim, Eyes::Twin, Eyes::Round][no];
    // A van's grille ends short of the lamps, however narrow the front.
    let g = ((p.lamps.0 .0 - 0.03) / 0.43).min(1.0);
    let (grilles, pockets, lamps, black): (Vec<Opening>, Vec<Opening>, Vec<Lamp>, Option<(f32, f32)>) = match p.kind {
        Cab::Van => {
            let t = |k: f32| lerp(yb, ys, k);
            let y = (t(0.10), t(0.52));
            (
                match no {
                    0 => vec![open_of(half_rect(0.40 * g, 0.43 * g, y, 0.03), Fill::Bars(0.055), bright, Some(w.chrome))],
                    1 => vec![open_of(half_rect(0.36 * g, 0.42 * g, (y.0, t(0.34)), 0.03), Fill::Mesh(0.030), w.black, None), open_of(half_rect(0.42 * g, 0.42 * g, (t(0.40), t(0.50)), 0.02), Fill::Dark, w.black, None)],
                    _ => vec![open_of(half_rect(0.38 * g, 0.40 * g, y, 0.05), Fill::Upright(0.05), w.black, Some(w.gloss))],
                },
                vec![],
                vec![Lamp { z: p.lamps.0, y: p.lamps.1, slant: 0.03, eyes }],
                None,
            )
        }
        Cab::Light => {
            let t = |k: f32| lerp(yb, ys, k);
            (
                match no {
                    0 => vec![open_of(half_rect(0.36 * g, 0.40 * g, (t(0.10), t(0.52)), 0.03), Fill::Bars(0.050), bright, Some(bright))],
                    1 => vec![open_of(half_rect(0.40 * g, 0.40 * g, (t(0.34), t(0.52)), 0.02), Fill::Mesh(0.028), w.black, None), open_of(half_rect(0.32 * g, 0.36 * g, (t(0.08), t(0.24)), 0.02), Fill::Bars(0.04), w.black, None)],
                    _ => vec![open_of(half_rect(0.38 * g, 0.34 * g, (t(0.10), t(0.60)), 0.05), Fill::Upright(0.045), bright, Some(w.gloss))],
                },
                vec![],
                vec![Lamp { z: p.lamps.0, y: p.lamps.1, slant: 0.02, eyes }],
                None,
            )
        }
        Cab::Heavy => {
            let t = |k: f32| lerp(yb, ys, k);
            match no {
                0 => (vec![open_of(half_rect(0.60, 0.66, (t(0.08), t(0.78)), 0.04), Fill::Bars(0.085), bright, Some(bright))], vec![], vec![], None),
                1 => (
                    vec![open_of(half_rect(0.80, 0.82, (t(0.70), t(0.82)), 0.03), Fill::Mesh(0.034), w.black, None), open_of(half_rect(0.62, 0.72, (t(0.08), t(0.56)), 0.04), Fill::Mesh(0.040), w.black, None)],
                    vec![],
                    vec![],
                    Some((t(0.03), t(0.90))),
                ),
                _ => (
                    vec![open_of(half_rect(0.52, 0.58, (t(0.06), t(0.80)), 0.07), Fill::Upright(0.070), bright, Some(w.chrome))],
                    vec![open_of(rect((0.70, zf - 0.05), (t(0.30), t(0.40)), 0.02), Fill::Dark, w.black, None), open_of(rect((0.70, zf - 0.05), (t(0.48), t(0.58)), 0.02), Fill::Dark, w.black, None)],
                    vec![],
                    None,
                ),
            }
        }
    };
    let outline = l.end(s.y0, true);
    if close {
        let mut halves: Vec<&[Pt]> = grilles.iter().map(|g| g.ring.as_slice()).collect();
        halves.push(&screen.ring);
        let whole = notched(&outline, &halves);
        let mut holes: Vec<Vec<Pt>> = pockets.iter().map(|g| g.ring.clone()).collect();
        holes.extend(lamps.iter().map(Lamp::ring));
        for q in carve(&whole, &holes) {
            sheet.panel(&mut o.body, &dense(&q, bx.seg), w.paint, 0.0, Some(Hem::lip(0.004, 0.014, None)), false);
        }
        bx.pane(sheet, o, &screen);
        // The front flap's shut line, over the grille and down beside it.
        if p.kind != Cab::Van {
            let (z, y) = (zf - 0.05, ys - 0.055);
            groove(sheet, &mut o.body, &[Vec2::new(0.0, y), Vec2::new(z, y), Vec2::new(z, yb + 0.02)]);
        } else {
            // A van's hood: from the lamps back to the windshield.
            let zh = zf - 0.03;
            groove(sheet, &mut o.body, &[Vec2::new(0.0, lerp(yb, ys, 0.585)), Vec2::new(zh, lerp(yb, ys, 0.585)), Vec2::new(zh, ys - 0.035)]);
        }
    } else {
        sheet.panel(&mut o.body, &dense(&outline, bx.seg), w.paint, 0.0, None, false);
        sheet.panel(&mut o.body, &dense(&screen.ring, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
    }
    if let Some((y0, y1)) = black {
        // A black mask between the lamps, around the grilles.
        let half = half_rect(zf - 0.10, zf - 0.03, (y0, y1), 0.05);
        let rings: Vec<&[Pt]> = grilles.iter().map(|g| g.ring.as_slice()).collect();
        let q = notched(&half, if close { &rings } else { &[] });
        sheet.panel(&mut o.body, &dense(&q, bx.seg), w.gloss, 0.003, None, false);
    }
    for g in grilles.iter().chain(&pockets) {
        g.draw(sheet, &mut o.body, close, bx.seg);
    }
    for g in &lamps {
        g.draw(bx, sheet, o);
    }
    // ── bumper ──
    bumper(bx, o, one, p, w, eyes);
    if close {
        let y = lerp(yb, ys, if p.kind == Cab::Heavy { 0.88 } else { 0.62 });
        badge(sheet, &mut one.body, Vec2::new(0.0, y), if p.kind == Cab::Heavy { 0.055 } else { 0.038 }, w.look);
        // Wipers, resting along the foot of the windshield.
        let n = if p.kind == Cab::Heavy { 3 } else { 2 };
        let z1 = l.front_side(ys) - 0.10;
        for i in 0..n {
            let (a, c) = (lerp(-z1, z1, i as f32 / n as f32), lerp(-z1, z1, (i as f32 + 0.88) / n as f32));
            let at = |z: f32, y: f32, off: f32| {
                let (q, nn) = sheet.at(Vec2::new(z, ys + y));
                q + nn * off
            };
            let blade: Vec<(Vec3, f32)> = (0..=5).map(|i| i as f32 / 5.0).map(|t| (at(lerp(a, c, t), 0.035 + 0.03 * t, 0.006), 0.006)).collect();
            hose(&mut one.body, &blade, 4, true, w.black);
            hose(&mut one.body, &[(at(c + 0.03, -0.05, 0.016), 0.013), (at(c - 0.07, 0.01, 0.026), 0.009), (at((a + c) * 0.5, 0.05, 0.016), 0.006)], 5, true, w.black);
        }
    }
}

/// A shut line drawn as a dark groove along a path.
pub(super) fn groove(sheet: &Sheet, m: &mut MeshData, path: &[Vec2]) {
    let mut q: Vec<Vec2> = Vec::new();
    for w in path.windows(2) {
        let n = (w[0].distance(w[1]) / 0.05).ceil().max(1.0) as usize;
        q.extend((0..n).map(|i| w[0].lerp(w[1], i as f32 / n as f32)));
    }
    q.extend(path.last());
    rail(sheet, m, &q, 0.0075, -0.002, 0.0018, GAP);
}

/// The bumper: a rounded bar of its own around the front, with a truck's
/// headlamps, fog lamps, a step and the plate.
fn bumper(bx: &Box5, o: &mut Out, one: &mut Out, p: &Plan, w: &Dress, eyes: Eyes) {
    let s = bx.s;
    let heavy = p.kind == Cab::Heavy;
    let van = p.kind == Cab::Van;
    let (y0, y1) = (s.y0 - if heavy { 0.17 } else if van { 0.03 } else { 0.10 }, p.bumper);
    let (fx, out) = if van { (s.nose.at(p.bumper) + 0.022, 0.010) } else { (s.nose.at(p.bumper) + 0.045, 0.018) };
    // Back to the front wheel's arch, or as far as its own ends need: they
    // fall back under the bow and turn around a corner.
    let bow = s.bow + 0.02;
    let fall = 0.05 + bow + 0.05;
    let back = p.arches.iter().map(|a| a.0 + a.2 + 0.02).fold(fx - 0.6, f32::max).min(fx - fall - 0.07);
    let k = Shell {
        nose: Curve::new(&[(y0, fx - 0.05), (lerp(y0, y1, 0.35), fx), (y1, fx - 0.004)]),
        tail: Curve::new(&[(y0, back), (y1, back)]),
        wide: Curve::new(&[(y0, s.hw - 0.02), (lerp(y0, y1, 0.4), s.hw + out), (y1, s.hw + out - 0.003)]),
        roof: Curve::new(&[(back, y1), (fx, y1)]),
        hw: s.hw,
        y0,
        bow,
        bow_back: 0.0,
        crown: 0.0,
        rf: (fx - fall - back).min(if van { s.rf } else { 0.15 }),
        re: 0.030,
        rb: 0.02,
    };
    let l = Lines::of(&k, bx.close);
    let dist = |q: Vec3| k.d(q);
    let skin = Skin { d: &dist };
    let b5 = Box5::new(&k, &l, &skin, bx.close);
    let c = if w.cheap || w.look % 4 == 1 { w.black } else { w.paint };
    let low = w.black;
    let zf = l.front_side((y0 + y1) * 0.5);
    let t = |v: f32| lerp(y0, y1, v);
    let sheet = &b5.front;
    let outline = l.end(y0, true);
    let mut lamps = Vec::new();
    if heavy {
        // (As far out as the bumper's face goes.)
        let (z, y) = p.lamps;
        lamps.push(Lamp { z: (z.0, z.1.min(l.front_side(y.0).min(l.front_side(y.1)) - 0.02)), y, slant: 0.0, eyes });
    }
    // A slot across the middle, fog lamps beside it.
    let slot = Opening { ring: half_rect(if heavy { 0.50 } else { 0.44 }, if heavy { 0.50 } else { 0.44 }, (t(0.12), t(0.34)), 0.02), depth: 0.05, fill: Fill::Mesh(0.032), bars: w.black, frame: None };
    let fog = Opening { ring: rect((zf - 0.30, zf - 0.12), (t(0.12), t(0.36)), 0.025), depth: 0.05, fill: Fill::Dark, bars: w.black, frame: None };
    if bx.close {
        let whole = notched(&outline, &[&slot.ring]);
        let mut holes = vec![fog.ring.clone()];
        holes.extend(lamps.iter().map(Lamp::ring));
        // Black below, in the cab's color above.
        for q in carve(&whole, &holes) {
            let (below, above) = cut_level(&q, t(0.40));
            for (parts, c) in [(below, low), (above, c)] {
                for q in parts {
                    sheet.panel(&mut o.body, &dense(&q, bx.seg), c, 0.0, Some(Hem::lip(0.004, 0.012, None)), false);
                }
            }
        }
        let (z, y) = (zf - 0.21, t(0.24));
        let (q, n) = sheet.at(Vec2::new(z, y));
        bowl(&mut o.body, &mut o.lights, q - n * 0.022, (Vec3::X * 0.9 + n * 0.3).normalize(), 0.040, mul(HEAD, 0.55));
    } else {
        sheet.panel(&mut o.body, &dense(&outline, bx.seg), c, 0.0, None, false);
    }
    slot.draw(sheet, &mut o.body, bx.close, bx.seg);
    fog.draw(sheet, &mut o.body, bx.close, bx.seg);
    for v in &lamps {
        v.draw(&b5, sheet, o);
    }
    b5.side.panel(&mut o.body, &dense(&l.side(y0, &[], bx.close), bx.seg), c, 0.0, None, false);
    b5.top.panel(&mut o.body, &dense(&l.roof(), bx.seg), w.black, 0.0, None, false);
    b5.bends(&mut o.body, c, c, c, false);
    plate(sheet, &mut one.body, Vec2::new(0.0, t(0.60)), false, w.look);
}

/// A van's load bay outside: a sliding door behind the front one with its
/// rail, a rub strip, pressed fields where windows would be.
fn van_sides(bx: &Box5, o: &mut Out, p: &Plan, w: &Dress) {
    let l = bx.l;
    let front = &p.door;
    let (x1, y0) = (front.x0 - 0.10, front.y0);
    let x0 = x1 - 1.25;
    let back = l.side_back(1.2);
    let slide = l.bay((x0, x1), (y0, y0), 0.05, 0.05, 0.05);
    let ring = dense(&slide, bx.seg);
    let line: Vec<Vec2> = ring.iter().chain(ring.first()).map(|p| p.q).collect();
    if bx.close {
        rail(&bx.side, &mut o.body, &line, 0.0085, -0.003, 0.0012, GAP);
        // The rail the door runs back on, and its handle.
        let y = front.belt.0 - 0.02;
        rail(&bx.side, &mut o.body, &[Vec2::new(x0 - 0.04, y), Vec2::new((x0 + back) * 0.5, y), Vec2::new(back + 0.22, y)], 0.034, -0.004, 0.0015, GAP);
        handle(bx, o, Vec2::new(x0 + 0.16, y - 0.10), w);
        // Pressed fields: a raised bead around each.
        for (a, b) in [(x0 + 0.10, x1 - 0.10), (back + 0.16, x0 - 0.12)] {
            if b - a > 0.3 {
                let f = l.bay((a, b), (y + 0.10, y + 0.10), 0.16, 0.16, 0.06);
                let f = dense(&f, bx.seg);
                let q: Vec<Vec2> = f.iter().chain(f.first()).map(|p| p.q).collect();
                rail(&bx.side, &mut o.body, &q, 0.022, -0.004, 0.0045, w.paint);
            }
        }
    } else {
        rail(&bx.side, &mut o.body, &line, 0.010, -0.002, 0.002, GAP);
    }
    // A strip of black plastic along the flank, between the wheels.
    let y = 0.62;
    let clear = |x: f32| p.arches.iter().all(|a| (x - a.0).abs() > a.2 + 0.10);
    for r in lines(back + 0.05, l.side_front(y) - 0.10, 0.12).windows(2) {
        if clear(r[0]) && clear(r[1]) {
            rail(&bx.side, &mut o.body, &[Vec2::new(r[0], y), Vec2::new(r[1], y)], 0.085, -0.004, 0.012, w.black);
        }
    }
}

/// A van's back: two doors with their windows, hinges, handle, lamps
/// upright at the corners, a bumper with a step.
fn van_back(bx: &Box5, o: &mut Out, one: &mut Out, end: &[Pt], w: &Dress) {
    let (l, sheet) = (bx.l, &bx.back);
    let zw = l.back_side();
    let zl = zw - 0.115;
    let (y0, y1) = (0.56, l.back_top(zl).min(l.back_top(0.0)) - 0.02);
    let lamp = rect((zl + 0.012, zw - 0.004), (0.86, 1.34), 0.02);
    let win = van_window(bx);
    if bx.close {
        let mut door = rounded(&[pt(0.0, y0), pt(zl, y0), pt(zl, y1), pt(0.0, y1)], &[0.0, 0.03, 0.04, 0.0]);
        door.iter_mut().for_each(|p| p.hem = true);
        for q in carve(&door, &[win.clone()]) {
            sheet.panel(&mut o.body, &dense(&q, bx.seg), w.paint, 0.0, Some(Hem::CUT), false);
        }
        bx.pane(sheet, o, &Window { ring: win, dark: 0.55, print: 0.02 });
        for q in carve(&notched(end, &[&door]), &[lamp.clone()]) {
            sheet.panel(&mut o.body, &dense(&q, bx.seg), w.paint, 0.0, Some(Hem::CUT), false);
        }
        for y in [0.75, 1.30, y1 - 0.22] {
            let (p, n) = sheet.at(Vec2::new(zl - 0.02, y));
            puff(&mut o.body, p + n * 0.012, glam::Quat::IDENTITY, Vec3::new(0.014, 0.045, 0.05), 0.010, 1, w.black);
        }
        let (p, n) = sheet.at(Vec2::new(0.10, 1.16));
        puff(&mut one.body, p + n * 0.016, glam::Quat::IDENTITY, Vec3::new(0.014, 0.030, 0.085), 0.012, 1, w.black);
    } else {
        sheet.panel(&mut o.body, &dense(end, bx.seg), w.paint, 0.0, None, false);
        sheet.panel(&mut o.body, &dense(&win, bx.seg), part(GLASS, kind::GLASS, 1.0), 0.006, None, false);
        rail(sheet, &mut o.body, &[Vec2::new(0.0, y0), Vec2::new(0.0, y1)], 0.012, -0.002, 0.002, GAP);
    }
    tail_lamp(bx.close, bx.seg, sheet, o, &lamp);
    // The bumper: a dark bar with a step.
    let hw = bx.s.hw;
    let x = bx.s.tail.at(0.45);
    puff(&mut one.body, Vec3::new(x - 0.02, 0.44, 0.0), glam::Quat::IDENTITY, Vec3::new(0.075, 0.085, hw - 0.05), 0.030, 2, w.black);
    plate(sheet, &mut one.body, Vec2::new(0.0, 0.70), true, w.look);
}

/// A tail lamp in a hole of a sheet: a dark red tray with ribs and lines of
/// light under a red cover; red over amber over white.
pub(super) fn tail_lamp(close: bool, seg: f32, sheet: &Sheet, o: &mut Out, ring: &[Pt]) {
    let ring = dense(ring, seg);
    let (lo, hi) = ring.iter().fold((Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)), |r, p| (r.0.min(p.q), r.1.max(p.q)));
    let at = |u: f32, v: f32| Vec2::new(lerp(lo.x, hi.x, u), lerp(lo.y, hi.y, v));
    if !close {
        sheet.panel(&mut o.body, &ring, part([0.30, 0.010, 0.010], kind::GLOSS_BLACK, 0.8), 0.004, None, false);
        let lit = [at(0.2, 0.45), at(0.8, 0.45), at(0.8, 0.92), at(0.2, 0.92)].map(|q| open(q.x, q.y));
        sheet.panel(&mut o.lights, &dense(&lit, 0.4), c4(TAIL), 0.008, None, false);
        return;
    }
    let deep = 0.045;
    sheet.panel(&mut o.body, &ring, part([0.10, 0.008, 0.008], kind::GLOSS_BLACK, 0.6), -deep, None, false);
    walls(sheet, &mut o.body, &ring, 0.008, deep, part([0.07, 0.008, 0.008], kind::GLOSS_BLACK, 0.7));
    let tall = hi.y - lo.y > hi.x - lo.x;
    // Along its longer side: lines of light, then the turn signal and the
    // white reversing lamp.
    let q = |a: f32, c: f32| if tall { at(c, a) } else { at(a, c) };
    for c in [0.3, 0.7] {
        tube(sheet, &mut o.lights, &[q(0.44, c), q(0.68, c), q(0.94, c)], 0.0075, 0.018, TAIL);
    }
    for i in 0..7 {
        let a = 0.42 + 0.53 * i as f32 / 6.0;
        rail(sheet, &mut o.body, &[q(a, 0.08), q(a, 0.92)], 0.009, -deep + 0.002, -deep + 0.014, part([0.42, 0.30, 0.30], kind::CHROME, 0.7));
    }
    for (a0, a1, c) in [(0.05, 0.19, [0.55, 0.55, 0.56]), (0.21, 0.38, [0.55, 0.20, 0.02])] {
        let r = [q(a0, 0.08), q(a1, 0.08), q(a1, 0.92), q(a0, 0.92)].map(|q| open(q.x, q.y));
        sheet.panel(&mut o.body, &dense(&r, seg), part(c, kind::GLOSS_BLACK, 0.9), -0.012, None, false);
    }
    sheet.panel(&mut o.glass, &ring, cover([0.26, 0.006, 0.006], 0.42), -0.0015, None, false);
}

/// A pull handle on the side at `q`, its backing dish dark.
fn handle(bx: &Box5, o: &mut Out, q: Vec2, w: &Dress) {
    handle_bar(&bx.side, &mut o.body, q, 0.080, if w.upscale { w.chrome } else { w.black });
}

/// The same on any face, `half` as long either way, its bar in color `c`.
pub(super) fn handle_bar(sheet: &Sheet, m: &mut MeshData, q: Vec2, half: f32, c: [f32; 4]) {
    let dish = rect((q.x - half - 0.005, q.x + half + 0.005), (q.y - 0.026, q.y + 0.026), 0.018);
    sheet.panel(m, &dense(&dish, 0.09), part(UNDER, kind::TRIM, 0.4), 0.0008, None, false);
    let pts: Vec<(Vec3, f32)> = [(-half, 0.004), (-half * 0.7, 0.022), (half * 0.7, 0.022), (half, 0.004)]
        .iter()
        .map(|&(x, off)| {
            let (p, n) = sheet.at(q + Vec2::new(x, 0.0));
            (p + n * off, 0.011)
        })
        .collect();
    hose(m, &pts, 6, true, c);
}

/// Door handles, mirrors on their arms, the steps under the doors, marker
/// lamps and visor, horns.
fn fittings(bx: &Box5, o: &mut Out, one: &mut Out, p: &Plan, w: &Dress) {
    let (l, s, close) = (bx.l, bx.s, bx.close);
    let heavy = p.kind == Cab::Heavy;
    let d = &p.door;
    handle(bx, o, Vec2::new(d.x0 + 0.17, d.belt.0 - 0.13), w);
    // ── mirrors ──
    let id = glam::Quat::IDENTITY;
    let foot_y = lerp(d.belt.1, l.gut[0].y, 0.30);
    let foot = l.side_front(foot_y) - 0.10;
    let (pf, _) = bx.side.at(Vec2::new(foot, foot_y));
    let glass = part([0.62, 0.65, 0.68], kind::CHROME, 1.0);
    let mirror = |o: &mut Out, c: Vec3, h: Vec3| {
        let yaw = glam::Quat::from_rotation_y(-0.10);
        puff(&mut o.body, c, yaw, h, (h.x * 0.8).min(0.04), if close { 2 } else { 1 }, if w.upscale { w.paint } else { w.black });
        // The glass, facing back.
        let back = yaw * -Vec3::X;
        let (u, v) = (yaw * Vec3::Z, Vec3::Y);
        let m = c + back * (h.x + 0.0015);
        let (a, b) = (u * (h.z - 0.018), v * (h.y - 0.018));
        strip4(&mut o.body, [(m - a - b, back), (m + a - b, back), (m + a + b, back), (m - a + b, back)], glass);
    };
    if p.kind == Cab::Van {
        let c = pf + Vec3::new(0.02, 0.02, 0.17);
        mirror(o, c, Vec3::new(0.055, 0.155, 0.105));
        hose(&mut o.body, &[(pf - Vec3::new(0.0, 0.06, 0.02), 0.035), (c - Vec3::new(0.0, 0.10, 0.03), 0.030)], 6, true, w.black);
    } else {
        // (Small ones on a small cab.)
        let k = if heavy { 1.0 } else { ((l.gut[0].y - s.y0) / 1.8).powi(2).clamp(0.5, 1.0) };
        let (tall, low) = if heavy { (0.26, 0.115) } else { (0.19 * k, 0.0) };
        let c = pf + Vec3::new(0.17, 0.16, 0.18) * lerp(0.5, 1.0, k);
        mirror(o, c, Vec3::new(0.050 * k, tall, 0.115 * k.max(0.7)));
        if low > 0.0 {
            mirror(o, c - Vec3::Y * (tall + low + 0.025), Vec3::new(0.050, low, 0.115));
        }
        for y in [tall * 0.72, -tall * 0.72 - low] {
            hose(&mut o.body, &[(pf + Vec3::new(0.0, y + 0.10 * k, -0.01), 0.014 * k), (pf + Vec3::new(0.10, 0.14, 0.12) * k + Vec3::Y * y, 0.014 * k), (c + Vec3::new(0.0, y, 0.0), 0.014 * k)], if close { 6 } else { 4 }, true, w.black);
        }
        // Where the driver looks down at the curb and the bumper.
        if heavy && close {
            let q = pf + Vec3::new(0.05, 0.46, 0.17);
            mirror(o, q, Vec3::new(0.035, 0.085, 0.105));
        }
    }
    // ── steps ──
    if p.kind != Cab::Van {
        let (x0, x1) = (d.x0 + 0.05, d.x1 - 0.10);
        let n = if heavy { 2 } else { 1 };
        for i in 0..n {
            let y = s.y0 - 0.06 - 0.30 * i as f32;
            let clear = p.arches.iter().map(|a| a.0 - a.2 - 0.03).fold(x1, f32::min);
            if clear - x0 > 0.2 {
                puff(&mut o.body, Vec3::new((x0 + clear) * 0.5, y, s.hw - 0.14), id, Vec3::new((clear - x0) * 0.5, 0.030, 0.13), 0.012, 1, w.black);
            }
        }
    }
    if !close {
        return;
    }
    // ── over the windshield ──
    if heavy {
        let y = l.front_top(0.0) - 0.02;
        let row = |z: f32, off: f32, dy: f32| {
            let (q, n) = bx.front.at(Vec2::new(z, y + dy));
            q + n * off
        };
        let zc = l.gut[0].z - 0.05;
        let visor: Vec<(Vec3, Vec3)> = (0..=8).map(|i| lerp(-zc, zc, i as f32 / 8.0)).map(|z| (row(z, 0.01, 0.03), row(z, 0.20, -0.10))).collect();
        let c = cover([0.02, 0.025, 0.02], 0.80);
        for v in visor.windows(2) {
            let n = (v[0].1 - v[0].0).cross(v[1].0 - v[0].0).normalize_or(Vec3::Y);
            let n = if n.y < 0.0 { -n } else { n };
            for n in [n, -n] {
                strip4(&mut one.body, [(v[0].0, n), (v[1].0, n), (v[1].1, n), (v[0].1, n)], [c[0], c[1], c[2], part(GLOSS_BLACK, kind::GLOSS_BLACK, 1.0)[3]]);
            }
        }
        for z in [-0.75, -0.25, 0.25, 0.75] {
            let z = z * zc;
            let (q, _) = bx.top.at(Vec2::new(l.gut[0].x - 0.10, z.abs()));
            let c = Vec3::new(q.x, q.y + 0.012, z);
            puff(&mut one.body, c, id, Vec3::new(0.035, 0.018, 0.05), 0.012, 1, part([0.62, 0.20, 0.015], kind::GLOSS_BLACK, 1.0));
        }
        // Twin horns on the roof of some.
        if w.look % 5 < 2 {
            for z in [-0.12f32, 0.10] {
                let x = l.gut[0].x - 0.30;
                let y = bx.top.at(Vec2::new(x - 0.2, 0.1)).0.y + 0.06;
                hose(&mut one.body, &[(Vec3::new(x - 0.42, y, z), 0.014), (Vec3::new(x - 0.10, y, z), 0.020), (Vec3::new(x + 0.02, y, z), 0.050)], 8, true, w.chrome);
            }
        }
    }
    // The turn signal on the side, and the antenna.
    let (q, n) = bx.side.at(Vec2::new(d.x1 - 0.03, d.belt.0 - 0.24));
    puff(&mut o.body, q + n * 0.004, id, Vec3::new(0.040, 0.016, 0.008), 0.006, 1, part([0.62, 0.20, 0.015], kind::GLOSS_BLACK, 1.0));
    let r = bx.top.at(Vec2::new(l.gut[0].x - 0.16, l.gut[0].z * 0.55)).0;
    hose(&mut one.body, &[(Vec3::new(r.x, r.y, -r.z), 0.008), (Vec3::new(r.x - 0.30, r.y + 0.42, -r.z), 0.0035)], 4, true, w.black);
}

/// The window in each of a van's back doors.
fn van_window(bx: &Box5) -> Vec<Pt> {
    let l = bx.l;
    let zl = l.back_side() - 0.115;
    let y1 = l.back_top(zl).min(l.back_top(0.0)) - 0.02;
    rect((0.07, zl - 0.06), (1.42, y1 - 0.16), 0.05)
}

/// A van's hold, seen through the windows in its back: the inner side of its
/// doors, and in a delivery van the day's parcels against the bulkhead.
fn hold(b: &mut B, bx: &Box5, o: &mut Out, p: &Plan, t: &Trim) {
    let l = bx.l;
    bx.lining(&bx.back, &mut o.body, &l.end(p.floor - 0.10, false), &[Window { ring: van_window(bx), dark: 0.0, print: 0.0 }], 1.30, t.panel, t.liner);
    if !p.bay {
        return;
    }
    let look = look_hash(b.m);
    let card = |h: u64| part([[0.30, 0.20, 0.115], [0.36, 0.26, 0.16], [0.24, 0.155, 0.09], [0.42, 0.41, 0.39]][(h >> 40) as usize % 4], kind::ROUGH, 0.6);
    let mut x = p.wall - 0.04;
    let mut n = 0;
    while x > l.side_back(p.floor) + 0.75 {
        for side in [-1.0f32, 1.0] {
            let h = mix_hash(look, n);
            n += 1;
            let r = |k: u32| ((h >> k) % 100) as f32 / 100.0;
            let half = Vec3::new(0.15 + 0.07 * r(0), 0.13 + 0.10 * r(8), 0.16 + 0.07 * r(16));
            let turn = |k: u32| glam::Quat::from_rotation_y((r(k) - 0.5) * 0.16);
            let at = Vec3::new(x - half.x - 0.02, p.floor + half.y + 0.002, side * 0.265);
            puff(&mut b.body, at, turn(24), half, 0.010, 1, card(h));
            if r(32) > 0.35 {
                let top = half * Vec3::new(0.80, 0.55 + 0.4 * r(12), 0.85);
                puff(&mut b.body, at + Vec3::new(0.02, half.y + top.y + 0.001, side * 0.02), turn(28), top, 0.010, 1, card(h >> 7));
            }
        }
        x -= 0.50;
    }
}

/// Behind the glass: linings, floor, dashboard, wheel, two seats, the wall
/// behind them.
fn cabin(b: &mut B, bx: &Box5, o: &mut Out, p: &Plan, windows: &[Window]) {
    let (l, s) = (bx.l, bx.s);
    let t = Trim::of(b.m);
    let belt = (p.door.belt.0 + p.door.belt.1) * 0.5 - 0.02;
    // ── linings ──
    let x_wall = p.wall;
    // (A van is lined from end to end, its hold like its cab.)
    let van = p.kind == Cab::Van;
    let back = if van { f32::MIN } else { x_wall };
    let cut = |ring: Vec<Pt>| -> Vec<Pt> { ring.into_iter().map(|q| Pt { q: Vec2::new(q.q.x.max(back), q.q.y.max(p.floor - 0.10)), hem: false }).collect() };
    let side = cut(l.side(s.y0, &[], false));
    if p.hatch.is_empty() {
        bx.lining(&bx.side, &mut o.body, &side, windows, belt, t.panel, t.liner);
    } else {
        // The curb side's is open where the hatch is.
        let mut road = MeshData::default();
        bx.lining(&bx.side, &mut road, &side, windows, belt, t.panel, t.liner);
        mirrored(&mut b.body, &road);
        let mut holes = windows.to_vec();
        holes.extend(p.hatch.iter().map(|r| Window { ring: r.clone(), dark: 0.0, print: 0.0 }));
        let low = p.hatch.iter().flatten().map(|q| q.q.y).fold(belt, f32::min) - 0.05;
        bx.lining(&bx.side, &mut b.body, &side, &holes, low, t.panel, t.liner);
    }
    let roof: Vec<Pt> = l.roof().into_iter().map(|q| Pt { q: Vec2::new(q.q.x.max(back), q.q.y), hem: false }).collect();
    bx.top.panel(&mut o.body, &dense(&roof, 0.4), t.liner, -LINING, None, true);
    let screen = Window { ring: l.screen(p.screen, 0.030, 0.012, 0.07), dark: 0.0, print: 0.0 };
    // The front's inside, around the windshield and down past the floor.
    let head = notched(&l.end((p.floor - 0.40).max(s.y0), true), &[&screen.ring]);
    bx.front.panel(&mut o.body, &dense(&head.iter().map(|q| Pt { q: q.q, hem: false }).collect::<Vec<_>>(), 0.2), t.black, -LINING, None, true);
    bx.bends(&mut o.body, t.liner, t.liner, t.liner, true);
    // ── floor and back wall ──
    let zi = s.hw - LINING - 0.03;
    let x1 = l.side_front(p.floor.max(s.y0 + 0.02)) - 0.05;
    let up = Vec3::Y;
    // (The floor ends at the wheel wells that rise through it, each a box
    // of carpet to those in the cab.)
    let mut stretches = vec![(if van { l.side_back(p.floor) + 0.02 } else { x_wall }, x1, zi)];
    for &(ax, cy, ra) in &p.arches {
        let r = ra * 1.03 + 0.008;
        let (h, zw) = (p.floor - cy, s.hw - well_depth(ax, ra) - 0.006);
        if h >= r {
            continue;
        }
        let half = (r * r - h * h).sqrt();
        stretches = stretches.into_iter().flat_map(|(a, z, w)| [(a, z.min(ax - half), w), (a.max(ax - half), z.min(ax + half), w.min(zw)), (a.max(ax + half), z, w)]).filter(|v| v.1 - v.0 > 1e-3).collect();
        wheel_box(&mut o.body, Vec2::new(ax, cy), ra, p.floor, (zw, zi), true, t.carpet);
    }
    for (a, z, w) in stretches {
        let q = |x: f32, z: f32| (Vec3::new(x, p.floor, z), up);
        strip4(&mut o.body, [q(a, 0.0), q(z, 0.0), q(z, w), q(a, w)], t.carpet);
    }
    let (yt, zt) = (l.side_top(x_wall.max(l.gut[l.gut.len() - 1].x)) + l.r - 0.05, l.gut[l.gut.len() - 1].z);
    let w = |y: f32, z: f32| (Vec3::new(x_wall + 0.03, y, z), Vec3::X);
    // (On into the lining at both sides.)
    let zi_w = zi + 0.03;
    if p.rear.is_none() {
        let from = b.body.indices.len();
        strip4(&mut b.body, [w(p.floor, -zi_w), w(p.floor, zi_w), w(yt, zt), w(yt, -zt)], t.panel);
        if van {
            other_side(&mut b.body, from, t.panel);
            hold(b, bx, o, p, &t);
        }
    } else if let Some((z, y0, y1)) = p.rear {
        // Around the back window.
        strip4(&mut b.body, [w(p.floor, -zi_w), w(p.floor, zi_w), w(y0, zi_w), w(y0, -zi_w)], t.panel);
        strip4(&mut b.body, [w(y1, -zt), w(y1, zt), w(yt, zt), w(yt, -zt)], t.panel);
        for s in [-1.0f32, 1.0] {
            strip4(&mut b.body, [w(y0, s * z), w(y0, s * zi_w), w(y1, s * zt), w(y1, s * z)], t.panel);
        }
    }
    // ── seats ──
    let heavy = p.kind == Cab::Heavy;
    // (Upright in a cab too short to lean back in.)
    let (up_h, recline, feet) = if heavy {
        (0.46, 0.20, 0.62)
    } else if van {
        (0.40, 0.28, 0.70)
    } else if x1 - x_wall < 1.3 {
        (0.38, 0.06, 0.60)
    } else {
        (0.40, 0.22, 0.66)
    };
    // Two abreast, or one in the middle of a narrow cab.
    let one = s.hw < 0.8;
    let zs = if one { 0.0 } else { s.hw * 0.50 };
    let hx = (x_wall + 0.46).max(x1 - feet - 0.42).min((l.side_front(p.screen) - 0.55).max(x_wall + 0.34));
    let ceiling = l.side_top(hx).max(s.roof.at(hx) - s.crown) - 0.05;
    // Lower under a low roof, or the windshield ends at their chin.
    let up_h = (ceiling - p.floor - 0.98).clamp(0.28, up_h);
    // Closer to the wheel and the dashboard where the cab is short.
    let ahead = ((l.side_front(p.screen) - 0.06 - hx) / 0.76).min(1.0);
    let feet = feet * ahead.max(0.8);
    let wheel = if heavy { SteeringWheel { center: Vec3::new(hx + 0.44, p.floor + up_h + 0.24, -zs), radius: 0.215, tilt: 0.95 } } else { SteeringWheel { center: Vec3::new(hx + 0.43 * ahead, p.floor + up_h + 0.27, -zs), radius: 0.190, tilt: 0.62 } };
    let places = [-zs, zs];
    for &z in &places[..if one { 1 } else { 2 }] {
        let hip = Vec3::new(hx, p.floor + up_h, z);
        seat(&mut b.body, hip, 0.50, recline, &t, true);
        // On a pedestal.
        puff(&mut b.body, Vec3::new(hx + 0.10, p.floor + (up_h - 0.30) * 0.5, z), glam::Quat::IDENTITY, Vec3::new(0.18, ((up_h - 0.28) * 0.5).max(0.03), 0.17), 0.02, 1, t.black);
        b.seats.push(Seat { hip, recline, feet, floor: p.floor, ceiling, wheel: (z <= 0.0).then_some(wheel), aft: false });
    }
    if p.crew.is_some() {
        // The crew behind them, on a bench along the back wall.
        let hx = x_wall + 0.46;
        for z in [-zs * 1.15, 0.0, zs * 1.15] {
            let hip = Vec3::new(hx, p.floor + 0.44, z);
            seat(&mut b.body, hip, 0.46, 0.16, &t, true);
            b.seats.push(Seat { hip, recline: 0.16, feet: 0.60, floor: p.floor, ceiling, wheel: None, aft: false });
        }
        puff(&mut b.body, Vec3::new(hx + 0.08, p.floor + 0.12, 0.0), glam::Quat::IDENTITY, Vec3::new(0.24, 0.12, zi - 0.10), 0.02, 1, t.black);
    }
    // ── dashboard: a deep shelf under the windshield, a binnacle, the
    // middle panel turned to the driver ──
    let (yd, xd) = (p.screen - 0.03, hx + 0.62 * ahead);
    let far = l.side_front(p.screen) - 0.06;
    let mid = ((xd + far) * 0.5).max(xd + 0.08);
    let id = glam::Quat::IDENTITY;
    puff(&mut b.body, Vec3::new(mid, yd - 0.09, 0.0), id, Vec3::new((far - xd).max(0.2) * 0.5, 0.09, zi - 0.02), 0.04, 2, t.dash);
    puff(&mut b.body, Vec3::new(mid + 0.06, yd - 0.34, 0.0), id, Vec3::new(((far - xd) * 0.5 - 0.06).max(0.08), 0.20, zi - 0.03), 0.04, 1, t.panel);
    puff(&mut b.body, Vec3::new(xd + 0.06, yd + 0.035, -zs), id, Vec3::new(0.09, 0.055, 0.19), 0.035, 1, t.black);
    let face = Vec3::new(-0.92, 0.38, 0.0).normalize();
    let c = Vec3::new(xd - 0.034, yd + 0.030, -zs);
    let (u, v) = (Vec3::Z * 0.15, Vec3::new(0.38, 0.92, 0.0) * 0.040);
    strip4(&mut b.lights, [(c - u - v, face), (c + u - v, face), (c + u + v, face), (c - u + v, face)], c4([0.30, 0.42, 0.50]));
    // Radio, vents.
    for z in [-0.12f32, 0.12] {
        puff(&mut b.body, Vec3::new(xd - 0.004, yd - 0.06, z), id, Vec3::new(0.012, 0.030, 0.075), 0.006, 1, t.black);
    }
    steering(&mut b.body, &wheel, xd, &t);
    // The lever, and what lies about in there.
    hose(&mut b.body, &[(Vec3::new(hx + 0.42, p.floor + 0.02, -zs * 0.35), 0.014), (Vec3::new(hx + 0.36, p.floor + 0.42, -zs * 0.40), 0.012), (Vec3::new(hx + 0.355, p.floor + 0.47, -zs * 0.40), 0.026)], 6, true, t.black);
    if look_hash(b.m) % 3 != 0 {
        // A clipboard of papers against the windshield.
        let c = Vec3::new(far - 0.10, yd + 0.012, zs * 0.8);
        let paper = part([0.70, 0.69, 0.64], kind::ROUGH, 1.0);
        strip4(&mut b.body, [(c + Vec3::new(-0.14, 0.0, -0.10), up), (c + Vec3::new(0.10, 0.012, -0.12), up), (c + Vec3::new(0.12, 0.012, 0.09), up), (c + Vec3::new(-0.12, 0.0, 0.11), up)], paper);
    }
    for s in [-1.0f32, 1.0] {
        // Sun visors, folded up.
        let (q, n) = bx.front.at(Vec2::new(zs, l.front_top(zs) - 0.05));
        puff(&mut b.body, Vec3::new(q.x, q.y, q.z * s) - n * 0.10, glam::Quat::from_rotation_z(0.5), Vec3::new(0.075, 0.008, 0.19), 0.007, 1, t.liner);
    }
}
