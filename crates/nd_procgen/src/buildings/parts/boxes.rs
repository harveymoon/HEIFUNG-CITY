//! [K34] Real boxes: a shipping container drawn from its record
//! (`nd_sim::containers::BoxFace`), in its line's livery, as worn as it
//! is (faded, rusting, dented, patched), with its number stencilled on
//! both sides and the door: owner code, serial and the boxed check digit.

use super::*;
use nd_sim::containers::BoxFace;
use nd_sim::rail::BoxKind;

/// [K34] A place in a depot's stacks for one real box: the middle of its
/// floor (world, metres), the way it lies (world yaw of its length), the
/// tier, and whether a forty-footer fits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxSlot {
    pub at: Vec3,
    pub yaw: f32,
    pub tier: u8,
    pub forty: bool,
}

/// [K34] Hand the renderer a slot at lot-local `(u, v)`, `yaw` along it
/// (lot frame), tier `tier` (its floor `tier` boxes up from `y0`).
#[allow(clippy::too_many_arguments)]
pub fn box_slot(g: &mut Geometry, c: &Ctx, u: f32, v: f32, yaw: f32, y0: f32, tier: u8, forty: bool) {
    let f = &c.frame;
    let d = f.dir3(Vec2::new(yaw.cos(), yaw.sin()));
    g.box_slots.push(BoxSlot { at: f.at2(Vec2::new(u, v), y0 + tier as f32 * CONTAINER_H), yaw: d.z.atan2(d.x), tier, forty });
}


/// Which slot each box takes (`forty` per box, in order): ground tiers
/// first; a twenty-footer in a forty-foot slot takes one half (the next one
/// the other), a forty-footer a forty-foot slot. Boxes past the last slot
/// are not drawn. [r25-flagsb] (PT30-15) Stacked by the real rule
/// (`stand_legal`): corner castings on corner castings, no forty-footer on
/// one twenty-footer. Returns (box index, floor centre, yaw).
pub fn lay_out_boxes(forty: &[bool], slots: &[BoxSlot]) -> Vec<(usize, Vec3, f32)> {
    let mut order: Vec<usize> = (0..slots.len()).collect();
    order.sort_by_key(|&i| (slots[i].tier, i));
    if slots.iter().any(|s| s.forty) {
        order.retain(|&i| slots[i].forty);
        let mut cell: Vec<[Option<usize>; 2]> = vec![[None; 2]; slots.len()];
        for (k, &f) in forty.iter().enumerate() {
            if f {
                if let Some(&i) = order.iter().find(|&&i| cell[i] == [None, None]) {
                    cell[i] = [Some(k); 2];
                }
            } else if let Some((i, h)) = order.iter().find_map(|&i| (0..2).find(|&h| cell[i][h].is_none()).map(|h| (i, h))) {
                cell[i][h] = Some(k);
            }
        }
        let boxes: Vec<(bool, Option<u16>)> = forty.iter().map(|&f| (f, None)).collect();
        return stand_legal(&boxes, slots, &order, &cell);
    }
    // Twenty-foot slots only: one box each, from the ground up.
    let mut used = vec![false; slots.len()];
    let mut out = Vec::new();
    let below: Vec<Option<usize>> = slots.iter().map(|a| if a.tier == 0 { None } else { slots.iter().position(|b| b.tier + 1 == a.tier && Vec2::new(b.at.x - a.at.x, b.at.z - a.at.z).length() < 0.5) }).collect();
    for (k, &f) in forty.iter().enumerate() {
        if f {
            continue;
        }
        let Some(&i) = order.iter().find(|&&i| !used[i] && below[i].is_none_or(|j| used[j])) else { continue };
        used[i] = true;
        out.push((k, slots[i].at, slots[i].yaw));
    }
    out
}

/// [r25-flagsb] (PT30-15) How far each of two twenty-footers standing end to
/// end lies from the middle of the forty-foot place they share: their outer
/// corner castings over the corners of a forty-footer (two 20 ft boxes and
/// the 76 mm gap between them are one 40 ft box long).
pub const TWENTY_SHIFT: f32 = (CONTAINER_40 - CONTAINER_20) * 0.5;

/// [r25-flagsb] One tier of a bay (a forty-foot place and all that stands on
/// it): a forty-footer, two twenty-footers end to end, or one twenty-footer
/// in one half.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tier {
    Forty(usize),
    Pair(usize, usize),
    Single(usize, usize),
}

/// [r25-flagsb] (PT30-15, Harvey: "you cant put a big one on top of a
/// single little one, there needs to be two small ones") Stand the boxes
/// in `cell` (who has each half of each slot, as the sim placed them) by
/// the rule of a real yard: every box's corner castings rest on the corner
/// castings of what is under it. In each bay the twenty-footers go two by
/// two at the bottom, the forty-footers on them (a forty on a forty or on
/// two twenties, never on one; no twenty on a forty, whose roof carries
/// nothing between its ends), and an odd twenty-footer only on twenties or
/// the ground. An odd one in a bay with forty-footers is rehandled: beside
/// another bay's odd one, with another homeless one under a bay's forties,
/// onto an empty place or a bay of twenties, or (the yard nearly full) onto
/// a bay cleared of its forty-footers for it. Returns (box, floor, yaw).
fn stand_legal(boxes: &[(bool, Option<u16>)], slots: &[BoxSlot], order: &[usize], cell: &[[Option<usize>; 2]]) -> Vec<(usize, Vec3, f32)> {
    // The bays: each ground place in `order` and the places over it.
    let near = |a: &BoxSlot, b: &BoxSlot| Vec2::new(b.at.x - a.at.x, b.at.z - a.at.z).length() < 0.5;
    let mut bays: Vec<Vec<usize>> = Vec::new();
    for &i in order {
        match bays.iter_mut().find(|bay| near(&slots[bay[0]], &slots[i])) {
            Some(bay) => bay.push(i),
            None => bays.push(vec![i]),
        }
    }
    for bay in &mut bays {
        bay.sort_by_key(|&i| slots[i].tier);
    }
    let mut stacks: Vec<Vec<Tier>> = Vec::with_capacity(bays.len());
    let mut homeless: Vec<(usize, usize)> = Vec::new();
    for (n, bay) in bays.iter().enumerate() {
        let (mut fs, mut a, mut b) = (Vec::new(), Vec::new(), Vec::new());
        for (t, &i) in bay.iter().enumerate() {
            match cell[i] {
                [Some(x), Some(y)] if x == y => fs.push((t, x)),
                c => {
                    if let Some(x) = c[0] {
                        a.push((t, x));
                    }
                    if let Some(y) = c[1] {
                        b.push((t, y));
                    }
                }
            }
        }
        while a.len() > b.len() + 1 {
            b.push(a.pop().expect("longer"));
        }
        while b.len() > a.len() + 1 {
            a.push(b.pop().expect("longer"));
        }
        let pairs = a.len().min(b.len());
        let mut stack: Vec<Tier> = (0..pairs).map(|p| Tier::Pair(a[p].1, b[p].1)).collect();
        stack.extend(fs.iter().map(|&(_, k)| Tier::Forty(k)));
        let odd = if a.len() > pairs { Some((a[pairs].1, 0)) } else if b.len() > pairs { Some((b[pairs].1, 1)) } else { None };
        if let Some((k, half)) = odd {
            if fs.is_empty() {
                stack.push(Tier::Single(k, half));
            } else {
                homeless.push((k, n));
            }
        }
        stacks.push(stack);
    }
    let has_forty = |s: &[Tier]| s.iter().any(|t| matches!(t, Tier::Forty(_)));
    let pairs_in = |s: &[Tier]| s.iter().filter(|t| matches!(t, Tier::Pair(..))).count();
    // An odd one beside another bay's odd one.
    homeless.retain(|&(k, _)| {
        let Some(s) = stacks.iter_mut().find(|s| matches!(s.last(), Some(Tier::Single(..)))) else { return true };
        let Some(Tier::Single(o, half)) = s.pop() else { unreachable!() };
        s.push(if half == 0 { Tier::Pair(o, k) } else { Tier::Pair(k, o) });
        false
    });
    // Two homeless ones together, under the forties of the first one's bay
    // (it has the room the two of them left).
    while homeless.len() >= 2 {
        let (x, n) = homeless.remove(0);
        let (y, _) = homeless.remove(0);
        let n = if stacks[n].len() < bays[n].len() { n } else { (0..stacks.len()).find(|&m| stacks[m].len() < bays[m].len() && !matches!(stacks[m].last(), Some(Tier::Single(..)))).unwrap_or(n) };
        let at = pairs_in(&stacks[n]);
        stacks[n].insert(at, Tier::Pair(x, y));
    }
    if let Some((k, own)) = homeless.pop() {
        let room = |n: usize, s: &[Tier]| bays[n].len().saturating_sub(s.len());
        let spot = stacks.iter().position(|s| s.is_empty()).or_else(|| stacks.iter().enumerate().position(|(n, s)| !has_forty(s) && room(n, s) > 0));
        if let Some(n) = spot {
            stacks[n].push(Tier::Single(k, 0));
        } else {
            // Clear a bay of its forty-footers for it: the one with the
            // fewest, where the other bays have the room for them.
            let mut by_forties: Vec<(usize, usize)> = stacks.iter().enumerate().map(|(n, s)| (s.iter().filter(|t| matches!(t, Tier::Forty(_))).count(), n)).collect();
            by_forties.sort();
            let takes = |n: usize, s: &[Tier]| if matches!(s.last(), Some(Tier::Single(..))) { 0 } else { room(n, s) };
            let cleared = by_forties.into_iter().find(|&(f, c)| stacks.iter().enumerate().filter(|(n, _)| *n != c).map(|(n, s)| takes(n, s)).sum::<usize>() >= f);
            match cleared {
                Some((_, c)) => {
                    let moved: Vec<Tier> = stacks[c].iter().copied().filter(|t| matches!(t, Tier::Forty(_))).collect();
                    stacks[c].retain(|t| !matches!(t, Tier::Forty(_)));
                    for t in moved {
                        let n = (0..stacks.len()).find(|&n| n != c && takes(n, &stacks[n]) > 0).expect("counted: there is room");
                        stacks[n].push(t);
                    }
                    stacks[c].push(Tier::Single(k, 0));
                }
                // (No room to rehandle: the yard is full to its last bay.)
                None => stacks[own].push(Tier::Single(k, 0)),
            }
        }
    }
    let shift = |s: &BoxSlot, d: f32| s.at + Vec3::new(s.yaw.cos(), 0.0, s.yaw.sin()) * d;
    let mut out = Vec::new();
    for (bay, stack) in bays.iter().zip(&stacks) {
        for (t, tier) in stack.iter().enumerate() {
            let Some(&i) = bay.get(t) else { break };
            let s = &slots[i];
            match *tier {
                Tier::Forty(k) => out.push((k, s.at, s.yaw)),
                Tier::Pair(x, y) => {
                    out.push((x, shift(s, -TWENTY_SHIFT), s.yaw));
                    out.push((y, shift(s, TWENTY_SHIFT), s.yaw));
                }
                Tier::Single(k, half) => out.push((k, shift(s, if half == 0 { -TWENTY_SHIFT } else { TWENTY_SHIFT }), s.yaw)),
            }
        }
    }
    let _ = boxes;
    out.sort_by_key(|x| x.0);
    out
}

/// [r11-box-stock] Tiers a full depot stacks above the top of each of its
/// drawn stacks, as a busy terminal's do.
pub const EXTRA_TIERS: u8 = 2;
/// [r15-freight] (photo 2026-11-20 F2) The most boxes a stack stands,
/// overflow and all: four high (10.4 m), under every yard's crane (the
/// straddle carrier's 12.6 m frame, the yards' gantries, the freight
/// yard's runway). The overflow tiers stacked four-high yards six high,
/// through their gantries.
pub const MAX_STACK_TIERS: u8 = 4;

/// [r11-box-stock] A depot's slots and the overflow tiers above each stack's
/// top slot (appended after the drawn ones, the lower extra tier first).
fn with_overflow(slots: &[BoxSlot]) -> Vec<BoxSlot> {
    let near = |a: &BoxSlot, b: &BoxSlot| Vec2::new(b.at.x - a.at.x, b.at.z - a.at.z).length() < 0.5;
    let tops: Vec<BoxSlot> = slots.iter().filter(|a| !slots.iter().any(|b| b.tier == a.tier + 1 && near(a, b))).copied().collect();
    let mut v = slots.to_vec();
    for k in 1..=EXTRA_TIERS {
        v.extend(tops.iter().filter(|t| t.tier + k < MAX_STACK_TIERS).map(|t| BoxSlot { at: t.at + Vec3::Y * CONTAINER_H * k as f32, tier: t.tier + k, ..*t }));
    }
    v
}

/// [r11-box-stock] The places a stack takes boxes in, in order: its
/// forty-foot slots (ground tiers first), then the overflow tiers; where
/// every slot is a twenty-footer's, those. A twenty-foot slot among
/// forty-foot ones is left empty (a forty-footer would not fit it).
fn stack_order(slots: &[BoxSlot], real: usize) -> Vec<usize> {
    let any_forty = slots.iter().any(|s| s.forty);
    let usable = |i: &usize| !any_forty || slots[*i].forty;
    let mut order: Vec<usize> = (0..real).filter(usable).collect();
    order.sort_by_key(|&i| (slots[i].tier, i));
    order.extend((real..slots.len()).filter(usable));
    order
}

/// [r11-box-stock] How many boxes depot stacks `slots` hold, so that every
/// one is drawn: one per forty-foot place (two twenty-footers share one),
/// the overflow tiers counted. The sim keeps a depot's stock within it
/// (`nd_sim::containers::Containers::layout_room`).
pub fn stack_room(slots: &[BoxSlot]) -> usize {
    let all = with_overflow(slots);
    stack_order(&all, slots.len()).len()
}

/// [r10-port-boxes] Stand a depot's boxes in its slots by the places the
/// sim gave them (`(forty, place)` per box; `nd_sim::containers::BoxRec::
/// slot`, in twenty-foot cells): the places in order (`stack_order`),
/// each two cells (one half of a forty-foot slot each), or one cell each
/// where every slot is a twenty-footer's. A forty-footer stands only on an
/// even cell, a box in a cell already taken is not drawn there, so no two
/// boxes ever share space; and a box whose slot below is empty (the box
/// under it lifted out) is drawn sitting on what is there, never in the
/// air. Each box keeps its place while it stays, so nothing in a stack
/// moves when another box comes or goes, [r25-flagsb] but for the boxes a
/// real yard would rehandle to keep the stack sound (`stand_legal`). [r11-box-stock] Past the drawn
/// stacks a full yard stacks [`EXTRA_TIERS`] higher; a box whose place
/// it cannot stand in (past them all) takes the first free one,
/// so a depot holding no more than [`stack_room`] draws every box.
/// Returns (box index, floor centre, yaw).
pub fn stand_boxes(boxes: &[(bool, Option<u16>)], slots: &[BoxSlot]) -> Vec<(usize, Vec3, f32)> {
    let real = slots.len();
    let slots = with_overflow(slots);
    let order = stack_order(&slots, real);
    let per: usize = if slots.iter().any(|s| s.forty) { 2 } else { 1 };
    // Who stands in each half of each slot (by slot index).
    let mut cell: Vec<[Option<usize>; 2]> = vec![[None; 2]; slots.len()];
    let mut later = Vec::new();
    for (k, &(forty, place)) in boxes.iter().enumerate() {
        // (No place at all: not in the stack, not drawn.)
        let Some(p) = place.map(|p| p as usize) else { continue };
        let (n, half) = (p / per, p % per);
        let Some(&i) = order.get(n) else {
            later.push(k);
            continue;
        };
        if forty {
            if half != 0 || !slots[i].forty || cell[i].iter().any(|c| c.is_some()) {
                later.push(k);
                continue;
            }
            cell[i] = [Some(k); 2];
        } else {
            if (half == 1 && !slots[i].forty) || cell[i][half].is_some() {
                later.push(k);
                continue;
            }
            cell[i][half] = Some(k);
        }
    }
    // [r11-box-stock] The rest into the first free place that fits.
    for k in later {
        let forty = boxes[k].0;
        let spot = order.iter().find_map(|&i| {
            if forty {
                (slots[i].forty && cell[i] == [None, None]).then_some((i, 0))
            } else if cell[i][0].is_none() {
                Some((i, 0))
            } else {
                (slots[i].forty && cell[i][1].is_none()).then_some((i, 1))
            }
        });
        match spot {
            Some((i, _)) if forty => cell[i] = [Some(k); 2],
            Some((i, half)) => cell[i][half] = Some(k),
            None => {}
        }
    }
    // [r25-flagsb] (PT30-15) Forty-foot places: stacked by the real rule.
    if per == 2 {
        return stand_legal(boxes, &slots, &order, &cell);
    }
    // The slot under each (same spot, one tier down).
    let below: Vec<Option<usize>> = slots.iter().map(|a| if a.tier == 0 { None } else { slots.iter().position(|b| b.tier + 1 == a.tier && Vec2::new(b.at.x - a.at.x, b.at.z - a.at.z).length() < 0.5) }).collect();
    // Settle the stacks from the ground up: a box drops while the halves it
    // needs in the slot under it are free (and that slot fits it).
    for &i in &order {
        for half in 0..2 {
            let Some(k) = cell[i][half] else { continue };
            let forty = boxes[k].0;
            if forty && half == 1 {
                continue;
            }
            let mut at = i;
            while let Some(j) = below[at] {
                let free = if forty { slots[j].forty && cell[j] == [None, None] } else { cell[j][half].is_none() && (half == 0 || slots[j].forty) };
                if !free {
                    break;
                }
                at = j;
            }
            if at != i {
                if forty {
                    cell[i] = [None, None];
                    cell[at] = [Some(k); 2];
                } else {
                    cell[i][half] = None;
                    cell[at][half] = Some(k);
                }
            }
        }
    }
    let shift = |s: &BoxSlot, d: f32| s.at + Vec3::new(s.yaw.cos(), 0.0, s.yaw.sin()) * d;
    let mut out = Vec::new();
    for (i, c) in cell.iter().enumerate() {
        let s = &slots[i];
        match *c {
            [Some(a), Some(b)] if a == b => out.push((a, s.at, s.yaw)),
            _ => {
                for (half, k) in c.iter().enumerate() {
                    let Some(k) = *k else { continue };
                    let at = if !s.forty { s.at } else { shift(s, if half == 0 { -1.0 } else { 1.0 } * (TWENTY_SHIFT)) };
                    out.push((k, at, s.yaw));
                }
            }
        }
    }
    out.sort_by_key(|x| x.0);
    out
}

/// [r8] A box slot with this tier is a lorry bay at a depot, not a place in
/// its stacks: `at` the middle of the bay on the ground, `yaw` the way a
/// lorry standing in it faces (world), `forty` whether a forty-foot rig fits.
pub const BAY_TIER: u8 = 250;
/// [r19-port2] (Harvey F15) A box slot with this tier is a depot bay where
/// one of the depot's own lorries parks (white lines, no stop bar). Every
/// tier from [`BAY_TIER`] up is a bay or a marker, never a stack place.
pub const PARK_TIER: u8 = 251;

/// [r19-port2] (Harvey F10/F11) A marker, not a place: a point of the
/// port's one-way truck road, in order (in-gate, up to the quay, under the
/// crane, along the quay, out-gate).
pub const QUAY_TIER: u8 = 252;

/// [r19-port2] Is this slot tier a stack place (not a bay or a marker)?
pub fn is_stack_tier(tier: u8) -> bool {
    tier < BAY_TIER
}
/// [r8] A lorry bay: wide enough to walk round a rig, long enough for a
/// tractor and a forty-foot chassis.
pub const BAY_W: f32 = 4.4;
pub const BAY_LEN: f32 = 18.5;

/// [r8] Lay out up to `n` lorry bays in the lot-local rectangle `lo`..`hi`
/// on the ground at `y0`: side by side, a lorry's length across the lot
/// (nose to the front) where the rectangle is deep enough, else along it in
/// rows. Each is painted (two side lines and a stop bar, worn yellow) and
/// handed to the renderer as a slot of tier [`BAY_TIER`]. Returns how many.
pub fn lorry_bays(g: &mut Geometry, c: &Ctx, lo: Vec2, hi: Vec2, n: usize, y0: f32) -> usize {
    bay_row(g, c, lo, hi, n, 0, y0).0
}

/// [r19-port2] (Harvey F15) As [`lorry_bays`]: the first `n` places are
/// loading bays ([`BAY_TIER`]), the next up to `parks` depot bays for the
/// depot's own parked fleet ([`PARK_TIER`], painted white). Returns how
/// many of each it laid out.
pub fn bay_row(g: &mut Geometry, c: &Ctx, lo: Vec2, hi: Vec2, n: usize, parks: usize, y0: f32) -> (usize, usize) {
    bays(g, c, lo, hi, n, parks, y0, 0.0)
}

/// [r47-small] As [`lorry_bays`], the lorries' noses the other way where they stand along the
/// lot: at the port they drive in from the lane on the right, and back out into it.
pub fn quay_bays(g: &mut Geometry, c: &Ctx, lo: Vec2, hi: Vec2, n: usize, y0: f32) -> usize {
    bays(g, c, lo, hi, n, 0, y0, std::f32::consts::PI).0
}

/// [`bay_row`], those that stand along the lot heading `along`.
#[allow(clippy::too_many_arguments)]
fn bays(g: &mut Geometry, c: &Ctx, lo: Vec2, hi: Vec2, n: usize, parks: usize, y0: f32, along: f32) -> (usize, usize) {
    let (w, d) = (hi.x - lo.x, hi.y - lo.y);
    if w <= 0.0 || d <= 0.0 || n + parks == 0 {
        return (0, 0);
    }
    let deep = d >= BAY_LEN;
    // Bay centres, and the lorry's heading in lot terms.
    let mut spots: Vec<(Vec2, f32)> = Vec::new();
    if deep {
        let per = (w / BAY_W).floor() as usize;
        for k in 0..per {
            spots.push((Vec2::new(lo.x + BAY_W * (k as f32 + 0.5), lo.y + BAY_LEN * 0.5), -std::f32::consts::FRAC_PI_2));
        }
    } else {
        let rows = (d / BAY_W).floor() as usize;
        let per = (w / BAY_LEN).floor() as usize;
        for r in 0..rows {
            for k in 0..per {
                spots.push((Vec2::new(lo.x + BAY_LEN * (k as f32 + 0.5), lo.y + BAY_W * (r as f32 + 0.5)), along));
            }
        }
    }
    let f = &c.frame;
    let mut made = 0;
    let mut parked = 0;
    for (p, yaw) in spots {
        if made >= n && parked >= parks {
            break;
        }
        let park = made >= n;
        let paint = if park { [0.62, 0.62, 0.58] } else { [0.5, 0.43, 0.16] };
        let (s, co) = yaw.sin_cos();
        let along = Vec2::new(co, s);
        let across = Vec2::new(-s, co);
        let corners = [p + along * BAY_LEN * 0.5 + across * BAY_W * 0.5, p + along * BAY_LEN * 0.5 - across * BAY_W * 0.5, p - along * BAY_LEN * 0.5 + across * BAY_W * 0.5, p - along * BAY_LEN * 0.5 - across * BAY_W * 0.5];
        if !corners.iter().all(|q| c.inside_local(*q)) {
            continue;
        }
        let y = y0 + 0.02;
        let line = |g: &mut Geometry, a: Vec2, b: Vec2, wid: f32, col: [f32; 3]| {
            let dir = (b - a).normalize_or_zero();
            let side = Vec2::new(-dir.y, dir.x) * wid * 0.5;
            let q = [f.at2(a - side, y), f.at2(b - side, y), f.at2(b + side, y), f.at2(a + side, y)];
            g.part(Matte).quad_facing(q, Vec3::Y, rgba(col));
        };
        for sgn in [-1.0f32, 1.0] {
            let o = across * BAY_W * 0.5 * sgn;
            line(g, p - along * BAY_LEN * 0.5 + o, p + along * BAY_LEN * 0.5 + o, 0.14, paint);
        }
        // The stop bar where the cab pulls up (a loading bay), and a worn
        // patch of oil where the rigs stand.
        if !park {
            line(g, p + along * (BAY_LEN * 0.5 - 0.3) - across * BAY_W * 0.4, p + along * (BAY_LEN * 0.5 - 0.3) + across * BAY_W * 0.4, 0.3, mul(paint, 1.1));
        }
        line(g, p - along * 3.0, p + along * 4.0, 1.6, [0.05, 0.05, 0.05]);
        let d3 = f.dir3(along);
        g.box_slots.push(BoxSlot { at: f.at2(p, y0), yaw: d3.z.atan2(d3.x), tier: if park { PARK_TIER } else { BAY_TIER }, forty: true });
        if park {
            parked += 1;
        } else {
            made += 1;
        }
    }
    (made, parked)
}

/// Rows of a 3 x 5 stencil glyph, top first; bit 2 is the left column.
fn glyph(c: u8) -> [u8; 5] {
    match c {
        b'0' => [7, 5, 5, 5, 7],
        b'1' => [2, 6, 2, 2, 7],
        b'2' => [7, 1, 7, 4, 7],
        b'3' => [7, 1, 3, 1, 7],
        b'4' => [5, 5, 7, 1, 1],
        b'5' => [7, 4, 7, 1, 7],
        b'6' => [7, 4, 7, 5, 7],
        b'7' => [7, 1, 2, 2, 2],
        b'8' => [7, 5, 7, 5, 7],
        b'9' => [7, 5, 7, 1, 7],
        b'A' => [2, 5, 7, 5, 5],
        b'B' => [6, 5, 6, 5, 6],
        b'C' => [3, 4, 4, 4, 3],
        b'D' => [6, 5, 5, 5, 6],
        b'E' => [7, 4, 6, 4, 7],
        b'F' => [7, 4, 6, 4, 4],
        b'G' => [3, 4, 5, 5, 3],
        b'H' => [5, 5, 7, 5, 5],
        b'I' => [7, 2, 2, 2, 7],
        b'J' => [1, 1, 1, 5, 2],
        b'K' => [5, 5, 6, 5, 5],
        b'L' => [4, 4, 4, 4, 7],
        b'M' => [5, 7, 7, 5, 5],
        b'N' => [6, 5, 5, 5, 5],
        b'O' => [2, 5, 5, 5, 2],
        b'P' => [6, 5, 6, 4, 4],
        b'Q' => [2, 5, 5, 6, 3],
        b'R' => [6, 5, 6, 5, 5],
        b'S' => [3, 4, 2, 1, 6],
        b'T' => [7, 2, 2, 2, 2],
        b'U' => [5, 5, 5, 5, 7],
        b'V' => [5, 5, 5, 5, 2],
        b'W' => [5, 5, 7, 7, 5],
        b'X' => [5, 5, 2, 5, 5],
        b'Y' => [5, 5, 2, 2, 2],
        b'Z' => [7, 1, 2, 4, 7],
        _ => [0; 5],
    }
}

/// A glyph as few rectangles as the stencil allows: runs along each row,
/// joined down the rows where they line up. (x0, y0, x1, y1) in cells,
/// y down from the top.
pub fn glyph_rects(c: u8) -> Vec<(u8, u8, u8, u8)> {
    let rows = glyph(c);
    let mut runs: Vec<(u8, u8, u8, u8)> = Vec::new();
    for (y, bits) in rows.iter().enumerate() {
        let mut x = 0u8;
        while x < 3 {
            if bits & (4 >> x) != 0 {
                let x0 = x;
                while x < 3 && bits & (4 >> x) != 0 {
                    x += 1;
                }
                // Extend the run above when it spans the same cells.
                let y = y as u8;
                match runs.iter_mut().find(|r| r.0 == x0 && r.2 == x && r.3 == y) {
                    Some(r) => r.3 = y + 1,
                    None => runs.push((x0, y, x, y + 1)),
                }
            } else {
                x += 1;
            }
        }
    }
    runs
}

/// Stencil `text` (ASCII; a space is a gap) as decals: centred on
/// `centre`, reading along `along`, `h` tall, on a face looking out along
/// `facing`. `drop` leaves a stroke out where it says so (a scuffed
/// number); returns the text's width.
#[allow(clippy::too_many_arguments)]
pub fn stencil(m: &mut MeshData, centre: Vec3, along: Vec3, facing: Vec3, h: f32, text: &[u8], color: [f32; 4], drop: impl Fn(usize) -> bool) -> f32 {
    let cell = h / 5.0;
    let advance = cell * 4.0;
    let width = advance * text.len() as f32 - cell;
    let mut k = 0usize;
    for (i, &ch) in text.iter().enumerate() {
        let x0 = -width * 0.5 + advance * i as f32;
        for (a, b, c2, d) in glyph_rects(ch) {
            k += 1;
            if drop(k) {
                continue;
            }
            let cx = x0 + (a as f32 + c2 as f32) * 0.5 * cell;
            let cy = h * 0.5 - (b as f32 + d as f32) * 0.5 * cell;
            m.decal(centre + along * cx + Vec3::Y * cy, along, Vec3::Y, (c2 - a) as f32 * cell, (d - b) as f32 * cell, facing, color);
        }
    }
    width
}

/// A thin frame round a cell of the stencil: the box round the check digit.
fn frame_box(m: &mut MeshData, centre: Vec3, along: Vec3, facing: Vec3, w: f32, h: f32, t: f32, color: [f32; 4]) {
    m.decal(centre + Vec3::Y * (h * 0.5), along, Vec3::Y, w + t, t, facing, color);
    m.decal(centre - Vec3::Y * (h * 0.5), along, Vec3::Y, w + t, t, facing, color);
    m.decal(centre + along * (w * 0.5), along, Vec3::Y, t, h, facing, color);
    m.decal(centre - along * (w * 0.5), along, Vec3::Y, t, h, facing, color);
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.55 * c[1] + 0.15 * c[2]
}

/// [K34] The colour a box's number is stencilled in: its line's mark when
/// that reads on the paint, else white or black, faded with the paint.
pub fn number_colour(face: &BoxFace) -> [f32; 3] {
    let line = &SHIPPING_LINES[face.line as usize % SHIPPING_LINES.len()];
    let body = line.body;
    let base = if face.marks.repainted {
        if lum(body) > 0.4 { [0.05, 0.05, 0.06] } else { [0.85, 0.85, 0.8] }
    } else if (lum(line.mark) - lum(body)).abs() > 0.25 {
        line.mark
    } else if lum(body) > 0.4 {
        [0.06, 0.06, 0.07]
    } else {
        [0.82, 0.82, 0.78]
    };
    mix(base, body, 0.35 * face.wear)
}

/// [K34] The number on a box drawn at `(u, v)` on its frame, `yaw` along
/// it, floor at `y0`: on both long sides (top right as you face it, the
/// check digit boxed, the size and type code under it) and in two lines
/// on the right-hand door leaf. A scuffed number loses strokes; one
/// painted over sits on a fresh patch of paint.
#[allow(clippy::too_many_arguments)]
pub fn box_number(m: &mut MeshData, f: &Frame, u: f32, v: f32, yaw: f32, y0: f32, face: &BoxFace, door: f32) {
    let len = if face.forty { CONTAINER_40 } else { CONTAINER_20 };
    let (hl, hw) = (len * 0.5, CONTAINER_W * 0.5);
    let (s, co) = yaw.sin_cos();
    let at = |lu: f32, y: f32, lv: f32| f.at2(Vec2::new(u + lu * co - lv * s, v + lu * s + lv * co), y);
    let long = f.dir3(Vec2::new(co, s));
    let across = f.dir3(Vec2::new(-s, co));
    let col = rgba(number_colour(face));
    let scuffed = face.marks.scuffed;
    let seed = face.seed;
    let drop = move |k: usize| scuffed && nd_sim::hash::unit(nd_sim::hash::mix(seed, k as u64)) < 0.3;
    let text = face.number;
    let line = &SHIPPING_LINES[face.line as usize % SHIPPING_LINES.len()];
    let patch = mul(line.body, 0.82);
    let iso: &[u8] = match (face.forty, face.kind) {
        (true, BoxKind::Reefer) => b"45R1",
        (false, BoxKind::Reefer) => b"22R1",
        (_, BoxKind::Tank) => b"22T6",
        (true, BoxKind::OpenTop) => b"42U1",
        (false, BoxKind::OpenTop) => b"22U1",
        (true, BoxKind::FlatRack) => b"45P3",
        (false, BoxKind::FlatRack) => b"22P3",
        (true, BoxKind::Bulk) => b"42B0",
        (false, BoxKind::Bulk) => b"22B0",
        (true, _) => b"45G1",
        (false, _) => b"22G1",
    };
    // One line: owner code, serial, check digit.
    let mut full: Vec<u8> = text[..4].to_vec();
    full.push(b' ');
    full.extend_from_slice(&text[4..10]);
    full.push(b' ');
    full.push(text[10]);
    let h = 0.24;
    let cell = h / 5.0;
    let adv = cell * 4.0;
    let width = adv * full.len() as f32 - cell;
    let top = y0 + CONTAINER_H - 0.42;
    for side in [-1.0f32, 1.0] {
        let out = across * side;
        // Facing the side, its right is the reading direction: looking
        // along -out with y up, right is (-out) x y.
        let read = (-out).cross(Vec3::Y).normalize_or_zero();
        let sgn = read.dot(long).signum();
        let mid = sgn * (hl - 0.4 - width * 0.5);
        let c = at(mid, top, side * (hw + 0.035));
        if face.marks.repainted {
            m.decal(at(mid, top - h * 0.5, side * (hw + 0.031)), read, Vec3::Y, width + 0.35, h * 2.9, out, rgba(patch));
        }
        stencil(m, c, read, out, h, &full, col, drop);
        // The check digit in its box.
        let cd = c + read * (width * 0.5 - cell * 1.5);
        frame_box(m, cd, read, out, cell * 4.6, h * 1.4, 0.022, col);
        // The size and type code under the owner code.
        let iw = adv * 0.7 * iso.len() as f32;
        stencil(m, c - read * (width * 0.5 - iw * 0.5) - Vec3::Y * (h * 1.7), read, out, h * 0.7, iso, col, |k| drop(k + 80));
    }
    // The door end: two lines on the right-hand leaf.
    let out = long * door;
    let read = (-out).cross(Vec3::Y).normalize_or_zero();
    let sgn = read.dot(across).signum();
    let dh = 0.17;
    let c = at(door * (hl + 0.05), top - 0.05, sgn * hw * 0.48);
    if face.marks.repainted {
        m.decal(at(door * (hl + 0.045), top - 0.2, sgn * hw * 0.48), read, Vec3::Y, 1.05, 0.62, out, rgba(patch));
    }
    stencil(m, c, read, out, dh, &text[..4], col, |k| drop(k + 120));
    let mut second: Vec<u8> = text[4..10].to_vec();
    second.push(b' ');
    second.push(text[10]);
    stencil(m, c - Vec3::Y * (dh * 1.6), read, out, dh, &second, col, |k| drop(k + 160));
}

/// [K34] The marks a box's wear and luck put on its paint, for drawing.
pub fn box_life(face: &BoxFace) -> BoxLife {
    BoxLife { wear: face.wear, patches: face.marks.patches, dents: face.marks.dents, door: if face.seed & 1 == 0 { 1.0 } else { -1.0 } }
}

/// [K34] A real box at `(u, v)` on the lot (`yaw` along it, floor at
/// `y0`), as its record says, its number on when `numbered`.
#[allow(clippy::too_many_arguments)]
pub fn real_box(g: &mut Geometry, c: &Ctx, u: f32, v: f32, yaw: f32, y0: f32, face: &BoxFace, numbered: bool) {
    let mut rng = nd_sim::rng_for(face.seed, 0xB0C5);
    let line = &SHIPPING_LINES[face.line as usize % SHIPPING_LINES.len()];
    let look = BoxLook::of(face.kind);
    let len = if face.forty && face.kind != BoxKind::Tank { CONTAINER_40 } else { CONTAINER_20 };
    let life = box_life(face);
    container_core(g, c, &mut rng, u, v, yaw, len, CONTAINER_W, CONTAINER_H, y0, Livery::Line(line), look, Some(life));
    if numbered && !matches!(face.kind, BoxKind::Tank | BoxKind::FlatRack) {
        box_number(g.part(Matte), &c.frame, u, v, yaw, y0, face, life.door);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stencil_glyph_is_a_few_rectangles_covering_its_cells() {
        for c in b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ" {
            let rects = glyph_rects(*c);
            assert!(!rects.is_empty() && rects.len() <= 7, "{} in {} rects", *c as char, rects.len());
            let cells: usize = rects.iter().map(|r| ((r.2 - r.0) * (r.3 - r.1)) as usize).sum();
            let lit: usize = glyph(*c).iter().map(|b| b.count_ones() as usize).sum();
            assert_eq!(cells, lit, "{} covers its lit cells once", *c as char);
        }
    }
}
