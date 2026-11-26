//! [r18-water] The residents' private boats (`world.boats`) as things to
//! select, like cars: the click on one (at its berth or out on the water),
//! the outline, its title, what it is doing, its speed and heading.

use bevy::prelude::*;
use nd_sim::boats::{BoatId, Leg, Mooring, KNOT};
use nd_sim::{Vec2 as SVec2, World};

use crate::overlay::shapes::{vehicle_box, GOLD};

/// The boat under `p` (its hull and a little round it), nearest first.
pub fn pick(w: &World, p: SVec2, f: f32) -> Option<BoatId> {
    w.boats
        .boats
        .iter()
        .filter_map(|(id, b)| {
            let (c, d) = b.pose(f);
            let (len, beam) = b.kind.size();
            let rel = p - c;
            let (along, across) = (rel.dot(d).abs(), rel.perp_dot(d).abs());
            (along <= len * 0.5 + 1.5 && across <= beam * 0.5 + 1.5).then_some((rel.length(), id))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id)
}

/// Where it is and its heading (radians), at the fraction `f` of the tick.
pub fn pose(w: &World, id: BoatId, f: f32) -> Option<(SVec2, f32)> {
    w.boats.boats.get(id).map(|b| {
        let (p, d) = b.pose(f);
        (p, d.y.atan2(d.x))
    })
}

/// The owning household's name for it: its eldest member's.
pub fn owner_name(w: &World, id: BoatId) -> Option<String> {
    let b = w.boats.boats.get(id)?;
    let hh = w.households.get(b.owner)?;
    hh.members.iter().filter_map(|m| w.citizens.get(*m)).max_by_key(|c| c.age).map(|c| c.name.clone())
}

/// "Sea Breeze  ·  runabout".
pub fn title(w: &World, id: BoatId) -> String {
    w.boats.boats.get(id).map_or_else(|| "a boat".into(), |b| format!("{}  ·  {}", b.name, b.kind.label()))
}

/// Where it is kept, in words.
pub fn home_berth(w: &World, id: BoatId) -> String {
    let Some(b) = w.boats.boats.get(id) else { return String::new() };
    let place = w.buildings.get(b.dock).map_or("a dock".to_string(), |x| x.name.clone());
    match b.mooring {
        Mooring::Marina => format!("berth {} at {place}", b.slot + 1),
        Mooring::Home => format!("its owner's own dock at {place}"),
    }
}

/// What it is doing, in a few words.
pub fn doing(w: &World, id: BoatId) -> String {
    let Some(b) = w.boats.boats.get(id) else { return String::new() };
    match &b.trip {
        None => {
            if b.last_home / 1440 == w.clock.day() && b.last_home > 0 {
                "tied up at its berth, back from a trip today".into()
            } else {
                "tied up at its berth".into()
            }
        }
        Some(t) => match t.leg {
            Leg::Out => format!("heading out for {}: {}", t.purpose.label(), t.to),
            Leg::Stay => match t.purpose {
                nd_sim::boats::Purpose::Lunch => format!("tied up for lunch at {}", t.to),
                nd_sim::boats::Purpose::Swim => format!("at anchor {}, a swim", t.to),
                nd_sim::boats::Purpose::Fishing => "drifting over the fishing grounds, lines out".into(),
                nd_sim::boats::Purpose::Visit => format!("visiting {}", t.to),
                _ => format!("idling on {}", t.to),
            },
            Leg::Back => "heading home".into(),
        },
    }
}

/// Speed now in knots, and the compass heading (degrees, and N/NE/...).
pub fn speed_heading(w: &World, id: BoatId, f: f32) -> (f32, f32, &'static str) {
    let Some(b) = w.boats.boats.get(id) else { return (0.0, 0.0, "") };
    let mps = b.speed_per_tick() / w.config.traffic_seconds_per_tick.max(1e-3);
    let (_, d) = b.pose(f);
    let deg = crate::drive::bearing(d.y.atan2(d.x));
    (mps / KNOT, deg, crate::drive::compass_point(deg))
}

pub fn draw(gizmos: &mut Gizmos, w: &World, id: BoatId, f: f32) {
    let Some(b) = w.boats.boats.get(id) else { return };
    let (p, d) = b.pose(f);
    let (len, beam) = b.kind.size();
    vehicle_box(gizmos, p, d.y.atan2(d.x), len + 1.2, beam + 1.0, nd_sim::landscape::WATER_LEVEL + 0.8, GOLD);
    // Where it is going: a dim line along the rest of its way out, a post
    // at the far end.
    if let Some(t) = &b.trip {
        if t.leg == Leg::Out {
            let len_path = t.length();
            let mut pts = vec![p];
            let mut acc = 0.0;
            for wq in t.path.windows(2) {
                let seg = wq[0].distance(wq[1]);
                if acc + seg > t.s {
                    pts.push(wq[1]);
                }
                acc += seg;
            }
            let y = nd_sim::landscape::WATER_LEVEL + 0.6;
            let col = Color::linear_rgba(1.0, 0.8, 0.3, 0.5);
            gizmos.linestrip(pts.iter().map(|q| Vec3::new(q.x, y, q.y)), col);
            if let Some(end) = t.path.last().filter(|_| len_path > 1.0) {
                gizmos.line(Vec3::new(end.x, y, end.y), Vec3::new(end.x, y + 14.0, end.y), col);
            }
        }
    }
}
