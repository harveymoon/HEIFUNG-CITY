//! [r19-flags] Flag 28: placing a dock over standing buildings. On a copy
//! of a city, put a ferry terminal (or `ND_DOCK=port|marina|...`) at the
//! first waterfront lot with buildings under the dock's footprint, then
//! report what happened to them: gone at once, coming down, or still up;
//! the dock's own state (clearing, site, open) and, hour by hour, whether
//! the dock was up (site past its groundworks, or open) while anything it
//! bought out still stood.
//!
//! `r19_dock_probe <save.ron> [hours]`. `ND_SAVE_OUT=<path>` writes the city
//! just after placing. Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::ports::PortKind;
use nd_sim::{BuildingId, Vec2, World};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(48);
    let kind = match std::env::var("ND_DOCK").as_deref() {
        Ok("port") => PortKind::ShippingPort,
        Ok("marina") => PortKind::MarinaSmall,
        Ok("large") => PortKind::FerryTerminalLarge,
        _ => PortKind::FerryTerminal,
    };
    w.grant_treasury(2_000_000.0);
    println!("day {} pop {} buildings {}", w.clock.day(), w.citizens.len(), w.buildings.len());
    // Waterfront lots with a building, in id order; the click at the lot.
    let mut spots: Vec<Vec2> = w.lots.iter().filter(|(_, l)| l.building.is_some() && l.shore.frontage > 8.0).map(|(_, l)| l.center + l.shore.seaward * 10.0).collect();
    if let Ok(at) = std::env::var("ND_AT") {
        let v: Vec<f32> = at.split(',').filter_map(|s| s.trim().parse().ok()).collect();
        spots.insert(0, Vec2::new(v[0], v[1]));
    }
    let mut placed = None;
    for p in spots {
        let Ok(plan) = w.plan_port(kind, p) else { continue };
        let under = w.buildings_under_footprint(&plan.footprint());
        if under.is_empty() {
            continue;
        }
        let before: Vec<(BuildingId, String)> = under.iter().map(|&id| (id, w.buildings[id].name.clone())).collect();
        match w.place_port(kind, p) {
            Ok(id) => {
                placed = Some((id, before, plan.footprint()));
                println!("placed {} at ({:.0}, {:.0})", kind.label(), p.x, p.y);
                break;
            }
            Err(e) => println!("  refused at ({:.0}, {:.0}): {e}", p.x, p.y),
        }
    }
    let Some((dock, before, fp)) = placed else {
        println!("no spot took a dock over buildings");
        return;
    };
    if let Ok(p) = std::env::var("ND_SAVE_OUT") {
        std::fs::write(&p, w.to_save_ron().expect("ron")).expect("save");
    }
    let report = |w: &World, label: &str| {
        let gone = before.iter().filter(|(id, _)| !w.buildings.contains_key(*id)).count();
        let down = before.iter().filter(|(id, _)| w.buildings.get(*id).is_some_and(|b| b.demolition.is_some())).count();
        let up = before.len() - gone - down;
        let d = &w.buildings[dock];
        let state = match (&d.demolition, &d.construction) {
            (Some(x), _) => format!("clearing {:.0}% ({} floors)", x.progress * 100.0, x.floors),
            (None, Some(c)) => format!("site {:.0}%", c.progress * 100.0),
            (None, None) => "open".to_string(),
        };
        let overlapping = w.buildings_under_footprint(&fp).into_iter().filter(|&id| id != dock).count();
        println!("{label}: under the footprint before {} -> gone {gone}, coming down {down}, still up {up}; buildings on the footprint now {overlapping}; dock {state}; ferries/ships work: {}", before.len(), w.port_works(dock));
    };
    report(&w, "just placed");
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let mut up_while_old_stood = 0;
    for h in 0..hours {
        for _ in 0..60 {
            w.tick(&mut minds);
        }
        let d = &w.buildings[dock];
        let dock_up = d.demolition.is_none() && d.construction.as_ref().is_none_or(|c| c.progress > 0.16);
        let old_standing = w.buildings_under_footprint(&fp).into_iter().any(|id| id != dock);
        if dock_up && old_standing {
            up_while_old_stood += 1;
        }
        if h % 6 == 5 {
            report(&w, &format!("+{}h", h + 1));
        }
    }
    println!("hours the dock stood up while an old building still stood on its footprint: {up_while_old_stood}");
}
