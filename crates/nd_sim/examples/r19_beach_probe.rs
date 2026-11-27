//! [r19-beach] Probe: load a save and list the parcels and lots on the water
//! near a point: frontage, beach paint, refusal, lot, building, site.
//!
//! cargo run --profile fast -p nd_sim --example r19_beach_probe -- <save.ron> x y [radius] [hours]

use nd_sim::{LandUse, Vec2, World};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&a[1]).expect("load");
    let at = Vec2::new(a[2].parse().unwrap(), a[3].parse().unwrap());
    let r: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(80.0);
    let hours: u32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut minds = nd_minds::RuleBasedMind::default();
    // ND_IDLE=1: watch people loitering near the point as the hours pass.
    let idle = std::env::var("ND_IDLE").is_ok();
    for t in 0..hours * 60 {
        let before: std::collections::HashMap<nd_sim::CitizenId, (String, Vec2)> = if idle { w.citizens.iter().filter(|(_, c)| c.pos.distance(at) < 15.0).map(|(id, c)| (id, (match &c.activity {
            nd_sim::Activity::Traveling { to, purpose, path, idx } => format!("Traveling to {to:?} {purpose:?} idx {idx}/{} mode {:?} first {:?} last3 {:?}", path.len(), c.mode, path.first(), &path[path.len().saturating_sub(3)..]),
            a => format!("{a:?}").chars().take(120).collect(),
        }, c.pos))).collect() } else { Default::default() };
        w.tick(&mut minds);
        if idle {
            for (id, c) in w.citizens.iter() {
                if matches!(c.activity, nd_sim::Activity::Idle) && c.pos.distance(at) < 15.0 {
                    let was = before.get(&id).map(|x| x.0.clone()).unwrap_or_else(|| "(away)".into());
                    if !was.starts_with("Idle") {
                        println!("t+{t} {id:?} idle at ({:.2},{:.2}) prev_pos ({:.2},{:.2}) was {was}", c.pos.x, c.pos.y, c.prev_pos.x, c.prev_pos.y);
                    }
                }
            }
        }
    }
    println!("day {} pop {} treasury {:.0}", w.clock.day(), w.citizens.len(), w.economy.treasury);
    let beaches = w.planned_beaches();
    for (i, p) in w.parcels.parcels.iter().enumerate() {
        if p.center.distance(at) > r {
            continue;
        }
        let poly: Vec<String> = p.polygon.iter().map(|v| format!("({:.0},{:.0})", v.x, v.y)).collect();
        println!(
            "parcel {i} c=({:.0},{:.0}) area {:.0} water {:.1} beach_paint {} lu {:?} lot {:?} street {} awkward {} refusal {:?} poly {}",
            p.center.x, p.center.y, p.area, p.water_frontage, beaches[i], p.land_use, p.lot, p.street_frontage, p.awkward, w.beach_refusal(i), poly.join(" ")
        );
    }
    for (id, l) in w.lots.iter() {
        if l.center.distance(at) > r {
            continue;
        }
        let b = l.building.and_then(|b| w.buildings.get(b).map(|x| (b, x)));
        let bs = b.map(|(b, x)| format!("{b:?} {:?} '{}' site {:?} anchor {:?}", x.land_use, x.name, x.construction.as_ref().map(|c| c.progress), w.shore.beach_anchor(b)));
        println!(
            "lot {id:?} c=({:.0},{:.0}) lu {:?} beach {} front {:.1} landlocked {} pad {:.2} bld {}",
            l.center.x, l.center.y, l.land_use, l.shore.beach, l.shore.frontage, l.landlocked, w.lot_pad(id), bs.unwrap_or_default()
        );
        let _ = LandUse::Park;
    }
}
