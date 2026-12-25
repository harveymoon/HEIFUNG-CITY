//! [r23-roads] (GAP-6) Priority at junctions without signals, drawn from
//! the lane network's approach controls (`nd_sim::traffic::Control`): a
//! stop sign or a give-way sign at the kerb of every side-road approach,
//! the matching road markings across its lanes (a solid stop line; a
//! double broken give-way line with the triangle before it), nothing
//! across the main road, and street-name blades on top of the sign post.
//!
//! Real sizes (UK TSRGD 2016 and the US MUTCD agree closely):
//! - stop sign: octagon 750 mm across the flats (TSRGD diagram 601.1,
//!   750 mm size; MUTCD R1-1 30 in, 762 mm);
//! - give-way sign: triangle point down, 750 mm sides (TSRGD diagram 602;
//!   MUTCD R1-2 30 in);
//! - mounting: 2.1 m clear under the plate over a footway (TSRGD; MUTCD
//!   7 ft, 2.13 m, in town), on a 76 mm post;
//! - street-name blades: 200 mm tall plates about 900 mm long (MUTCD
//!   D3-1, 8 in plates for 6 in letters), crossed one per street, on top of
//!   the post at about 2.6-2.8 m;
//! - stop line: solid, 300 mm wide (TSRGD diagram 1002.1; MUTCD 12-24 in);
//! - give-way line: two broken lines 200 mm wide, 600 mm marks and 300 mm
//!   gaps, 200 mm apart (TSRGD diagram 1003);
//! - give-way triangle on the road: 3.75 m long by 1.25 m wide, its tip
//!   towards the driver, a few metres before the line (TSRGD diagram 1023).
//!
//! Its own file so the street-furniture scale pass (sc-street) and this
//! work do not collide.

use super::*;
use nd_sim::traffic::Control;
use super::draw::{at_height, StreetCtx};

/// Post: 76 mm diameter.
pub const SIGN_POST_R: f32 = 0.038;
/// Clear height under a sign plate.
pub const SIGN_CLEAR: f32 = 2.1;
/// Stop sign, across the flats.
pub const STOP_SIGN_W: f32 = 0.75;
/// Give-way sign, side of the triangle.
pub const GIVE_WAY_SIDE: f32 = 0.75;
/// Street-name blade: height, length, thickness, and the height of the
/// lower blade's middle.
pub const BLADE_H: f32 = 0.2;
pub const BLADE_L: f32 = 0.9;
pub const BLADE_T: f32 = 0.02;
pub const BLADE_Y: f32 = 2.75;
/// Stop line width.
pub const STOP_LINE_W: f32 = 0.3;
/// Give-way line: each of the two broken lines' width, mark, gap, and the
/// space between them.
pub const GIVE_WAY_LINE_W: f32 = 0.2;
pub const GIVE_WAY_MARK: f32 = 0.6;
pub const GIVE_WAY_GAP: f32 = 0.3;
pub const GIVE_WAY_BETWEEN: f32 = 0.2;
/// Give-way triangle on the road: length along the lane, width across.
pub const TRIANGLE_LEN: f32 = 3.75;
pub const TRIANGLE_W: f32 = 1.25;
/// From the give-way line back to the triangle's base.
pub const TRIANGLE_BACK: f32 = 2.0;

/// The colours, from the palette (`sign_red`, `sign_white`, `name_blade`;
/// the post and the plate's back are dull `steel`).
#[derive(Clone, Copy)]
struct SignColours {
    red: [f32; 4],
    white: [f32; 4],
    /// The markings on the road.
    paint: [f32; 4],
    blade: [f32; 3],
    back: [f32; 4],
}

impl SignColours {
    fn of(pal: &Palette) -> Self {
        Self { red: rgba(pal.sign_red), white: rgba(pal.sign_white), paint: rgba(mul(pal.lane_marker, 1.2)), blade: pal.name_blade, back: rgba(mul(pal.steel, 0.7)) }
    }
}

/// One side-road approach's sign and markings.
#[derive(Debug, Clone)]
pub struct PrioritySign {
    pub node: NodeId,
    pub seg: SegmentId,
    pub control: Control,
    /// Foot of the post, on the pavement to the driver's right.
    pub pole: Vec2,
    /// Unit direction the driver travels in (the plate faces against it).
    pub dir: Vec2,
    /// Where the line crosses the arriving lanes: their middle at the line,
    /// and their total width.
    pub line_mid: Vec2,
    pub line_w: f32,
    /// The main road's direction at the junction (for the second blade).
    pub cross_dir: Vec2,
}

/// Every give-way and stop approach of a junction without signals (not on
/// a roundabout: its arms have their own give-way lines), in approach
/// order.
pub fn priority_signs(roads: &RoadNetwork, net: &LaneNetwork) -> Vec<PrioritySign> {
    priority_signs_at(roads, net, &junction_corners(roads, net, &build_runs(roads)))
}

pub(super) fn priority_signs_at(roads: &RoadNetwork, net: &LaneNetwork, corners: &Corners) -> Vec<PrioritySign> {
    let mut out = Vec::new();
    let mut arms: HashMap<u32, Vec<Mouth>> = HashMap::new();
    // The main-road approaches of each node, found once (not a scan of
    // every approach per side road).
    let mut majors: HashMap<u32, Vec<SegmentId>> = HashMap::new();
    for ap in net.approaches.iter().filter(|a| a.control == Control::Major) {
        majors.entry(ap.node.0).or_default().push(ap.segment);
    }
    for ap in &net.approaches {
        if !matches!(ap.control, Control::GiveWay | Control::Stop) || roads.nodes.len() <= ap.node.0 as usize {
            continue;
        }
        let Some(inter) = net.node_intersection.get(ap.node.0 as usize).and_then(|&i| net.intersections.get(i)) else { continue };
        if inter.signalized || inter.approaches < 3 || roads.ring_of_node(ap.node).is_some() {
            continue;
        }
        let (Some(&first), Some(&last)) = (ap.lanes.first(), ap.lanes.last()) else { continue };
        let back = junction::extra_stop_back(roads, net, ap.node, ap.segment);
        let end = |l: LaneId| {
            let lane = &net.lanes[l as usize];
            lane.point_at((lane.length - 0.6 - back).max(0.0))
        };
        let (pr, d) = end(last);
        let (pl, _) = end(first);
        let right = Vec2::new(-d.y, d.x);
        let pole = behind_kerb(pr + right * (LANE_WIDTH * 0.5 + SHOULDER + 0.45), corners.by_node.get(&ap.node.0), 0.45);
        let pole = if pad_node(roads, ap.node) { junction::place_pole(roads.node(ap.node).pos, arms.entry(ap.node.0).or_insert_with(|| mouths(roads, net, ap.node)), ap.segment, pole, 0.45) } else { pole };
        // The main road: the other approach most square to this one.
        let cross_dir = majors
            .get(&ap.node.0)
            .into_iter()
            .flatten()
            .map(|&s| roads.away_dir(s, ap.node))
            .max_by(|a, b| a.perp_dot(d).abs().total_cmp(&b.perp_dot(d).abs()))
            .unwrap_or(right);
        out.push(PrioritySign {
            node: ap.node,
            seg: ap.segment,
            control: ap.control,
            pole,
            dir: d,
            line_mid: (pl + pr) * 0.5,
            line_w: pl.distance(pr) + LANE_WIDTH,
            cross_dir,
        });
    }
    out
}

/// The sign post with its plate and blades, and the markings, for every
/// priority approach.
pub(super) fn draw_priority_signs(cx: &StreetCtx, it: &super::draw::CellItems, g: &mut Geometry) {
    let roads = cx.roads;
    let col = SignColours::of(cx.pal);
    for s in &it.signs {
        if !cx.inp.layer.keeps(tunnel_node(roads, s.node)) {
            continue;
        }
        at_height(g, cx.node_z(s.node), |g| {
            draw_markings(g, s, col);
            draw_post(g, s, col);
        });
    }
}

fn draw_markings(g: &mut Geometry, s: &PrioritySign, col: SignColours) {
    let right = Vec2::new(-s.dir.y, s.dir.x);
    let half = s.line_w * 0.5;
    let y = MARK_Y + 0.003;
    let white = col.paint;
    match s.control {
        Control::Stop => {
            g.part(Paint).ground_strip(&[s.line_mid - right * half, s.line_mid + right * half], STOP_LINE_W, y, white);
        }
        _ => {
            // Two broken lines, the nearer one at the line.
            for k in 0..2 {
                let c = s.line_mid - s.dir * (GIVE_WAY_LINE_W * 0.5 + k as f32 * (GIVE_WAY_LINE_W + GIVE_WAY_BETWEEN));
                let mut t = -half;
                while t < half {
                    let t1 = (t + GIVE_WAY_MARK).min(half);
                    g.part(Paint).ground_strip(&[c + right * t, c + right * t1], GIVE_WAY_LINE_W, y, white);
                    t = t1 + GIVE_WAY_GAP;
                }
            }
            // The triangle in each arriving lane, its tip towards the driver.
            let lanes = (s.line_w / LANE_WIDTH).round().max(1.0) as i32;
            for k in 0..lanes {
                let across = -half + LANE_WIDTH * (k as f32 + 0.5);
                let base = s.line_mid + right * across - s.dir * (2.0 * GIVE_WAY_LINE_W + GIVE_WAY_BETWEEN + TRIANGLE_BACK);
                let tip = base - s.dir * TRIANGLE_LEN;
                let (a, b) = (base - right * (TRIANGLE_W * 0.5), base + right * (TRIANGLE_W * 0.5));
                // An outline 150 mm wide, as painted.
                for (p, q) in [(a, b), (b, tip), (tip, a)] {
                    g.part(Paint).ground_strip(&[p, q], 0.15, y, white);
                }
            }
        }
    }
}

fn draw_post(g: &mut Geometry, s: &PrioritySign, col: SignColours) {
    let face = -s.dir;
    let side = Vec2::new(-face.y, face.x);
    let top = BLADE_Y + BLADE_H * 1.5;
    g.part(Matte).cylinder(s.pole, SIGN_POST_R, SIGN_POST_R, 0.0, top, 6, col.back);
    // The plate, a hair in front of the post.
    let c = s.pole + face * (SIGN_POST_R + 0.012);
    let (front, back) = (Vec3::new(face.x, 0.0, face.y), Vec3::new(-face.x, 0.0, -face.y));
    let at = |u: f32, v: f32, off: f32| Vec3::new(c.x + side.x * u + face.x * off, v, c.y + side.y * u + face.y * off);
    match s.control {
        Control::Stop => {
            // Octagon: across the flats `STOP_SIGN_W`; circumradius from it.
            let r = STOP_SIGN_W * 0.5 / (std::f32::consts::PI / 8.0).cos();
            let mid = SIGN_CLEAR + STOP_SIGN_W * 0.5;
            let ring = |r: f32, off: f32| (0..8).map(|k| {
                let a = std::f32::consts::PI / 8.0 + k as f32 * std::f32::consts::FRAC_PI_4;
                at(r * a.cos(), mid + r * a.sin(), off)
            }).collect::<Vec<_>>();
            g.part(Matte).cap(&ring(r, 0.0), back, col.back);
            g.part(Matte).cap(&ring(r, 0.004), front, col.white);
            g.part(Matte).cap(&ring(r * 0.92, 0.008), front, col.red);
            // The word as a white bar (no lettering in the street mesh).
            g.part(Matte).quad_facing([at(-r * 0.6, mid - 0.06, 0.012), at(r * 0.6, mid - 0.06, 0.012), at(r * 0.6, mid + 0.06, 0.012), at(-r * 0.6, mid + 0.06, 0.012)], front, col.white);
        }
        _ => {
            // Triangle, point down: its top edge `GIVE_WAY_SIDE` long.
            let h = GIVE_WAY_SIDE * 3f32.sqrt() * 0.5;
            let tri = |k: f32, off: f32| {
                let cy = SIGN_CLEAR + h * 2.0 / 3.0;
                [at(-GIVE_WAY_SIDE * 0.5 * k, cy + h / 3.0 * k, off), at(GIVE_WAY_SIDE * 0.5 * k, cy + h / 3.0 * k, off), at(0.0, cy - h * 2.0 / 3.0 * k, off)]
            };
            let [a, b, c0] = tri(1.0, 0.0);
            g.part(Matte).tri_facing(a, b, c0, back, col.back);
            let [a, b, c0] = tri(1.0, 0.004);
            g.part(Matte).tri_facing(a, b, c0, front, col.red);
            let [a, b, c0] = tri(0.62, 0.008);
            g.part(Matte).tri_facing(a, b, c0, front, col.white);
        }
    }
    // Street-name blades on top: one along the side road, one along the
    // main road above it.
    for (k, along) in [s.dir, s.cross_dir].into_iter().enumerate() {
        let y = BLADE_Y + k as f32 * (BLADE_H + 0.03);
        let yaw = along.y.atan2(along.x);
        let mid = Vec3::new(s.pole.x, y, s.pole.y);
        g.part(Matte).boxed(mid, Vec3::new(BLADE_L, BLADE_H, BLADE_T), yaw, rgba(col.blade));
        // The white border line along each face, as a lighter inset.
        g.part(Matte).boxed(mid, Vec3::new(BLADE_L - 0.04, BLADE_H - 0.04, BLADE_T + 0.004), yaw, rgba(mul(col.blade, 1.25)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nd_sim::junctions::{JunctionSettings, SignalMode};
    use nd_sim::traffic::Traffic;

    /// A 2+2 avenue crossing a 1+1 street, without signals: the street's
    /// two approaches get a give-way sign each at the kerb on the right,
    /// the avenue none; all-way stop puts a stop sign on all four.
    #[test]
    fn side_roads_get_signs_the_main_road_none() {
        let mut roads = RoadNetwork::default();
        roads.add_polyline(&[Vec2::new(-200.0, 0.0), Vec2::new(200.0, 0.0)], 2, 2);
        roads.add_polyline(&[Vec2::new(0.0, -200.0), Vec2::new(0.0, 200.0)], 1, 1);
        let mut t = Traffic::default();
        t.rebuild(&roads);
        t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Unsignalised, ..JunctionSettings::new(Vec2::ZERO) });
        let signs = priority_signs(&roads, &t.net);
        assert_eq!(signs.len(), 2, "{signs:?}");
        for s in &signs {
            assert_eq!(s.control, Control::GiveWay);
            assert!(s.dir.x.abs() < 0.1, "on the street");
            // To the driver's right, off the carriageway, near the line.
            let right = Vec2::new(-s.dir.y, s.dir.x);
            assert!((s.pole - s.line_mid).dot(right) > roads.segment(s.seg).half_width() - LANE_WIDTH);
            assert!(s.pole.length() < 20.0 && s.cross_dir.x.abs() > 0.9);
        }
        t.set_junction_rule(&roads, JunctionSettings { signal: SignalMode::Unsignalised, all_way_stop: true, ..JunctionSettings::new(Vec2::ZERO) });
        let signs = priority_signs(&roads, &t.net);
        assert_eq!(signs.len(), 4);
        assert!(signs.iter().all(|s| s.control == Control::Stop));
        // Drawn: real sizes, finite.
        let (lv, pal) = (LandValue::new(400.0, 50.0), Palette::default());
        let g = generate_street(&StreetInput { roads: &roads, net: &t.net, land_value: &lv, palette: &pal, seed: 3, heights: &[], inner: &[], layer: StreetLayer::All, closed: &[], joined_ramps: &[], keep_clear: &[], midblock: &[], floors: None });
        assert!(g.get(Paint).positions.iter().all(|p| p.iter().all(|v| v.is_finite())));
        assert!((STOP_SIGN_W - 0.75).abs() < 1e-6 && SIGN_CLEAR >= 2.1);
    }
}
