//! [r19-feat1] Airports and cable-car stations go up as city building
//! sites. On a copy of a city: the day as it is (population, treasury,
//! port fill, deals), then with an airfield and a gondola placed (when the
//! map has room): whether the airport flew or the cabins ran while a site,
//! and the same day's numbers.
//!
//! `r19_feat1_probe <save.ron> [hours]`; `ND_PLACE=0` runs the day without
//! placing anything. `ND_SAVE_OUT=<path>` writes the city just after
//! placing (for screenshots). Not part of the game.
use nd_minds::{HybridMind, MockBackend};
use nd_sim::airport::AirportSize;
use nd_sim::cable::CableKind;
use nd_sim::containers::Where;
use nd_sim::ports::PortKind;
use nd_sim::{CableStop, SiteWant, Vec2, World};

fn port_fill(w: &World) -> String {
    let mut out = Vec::new();
    for p in w.ports.ports.values().filter(|p| p.kind == PortKind::ShippingPort) {
        let Some(b) = p.building else { continue };
        let n = w.containers.boxes.values().filter(|x| x.at == Where::Stored(b)).count();
        let room = w.containers.layout_room.get(&b).copied().unwrap_or(60);
        out.push(format!("{n}/{room}"));
    }
    if out.is_empty() {
        "no shipping port".into()
    } else {
        out.join(", ")
    }
}

fn line(w: &World, label: &str) {
    println!("{label}: day {} pop {} treasury {:.0} port fill {} deals today {}", w.clock.day(), w.citizens.len(), w.economy.treasury, port_fill(w), w.economy.market.deals_today);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&args[1]).expect("load");
    let hours: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(24);
    let place = std::env::var("ND_PLACE").map_or(true, |v| v != "0");
    line(&w, "loaded");
    let mut airport = None;
    let mut cable = None;
    if place {
        w.grant_treasury(2_000_000.0);
        // An airfield: the first spot on a 150 m grid over the built area
        // that takes one (fewest buildings under it first).
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for l in w.lots.values() {
            lo = lo.min(l.center);
            hi = hi.max(l.center);
        }
        let mut best: Option<(usize, Vec2, f32)> = None;
        let mut y = lo.y - 600.0;
        while y <= hi.y + 600.0 {
            let mut x = lo.x - 600.0;
            while x <= hi.x + 600.0 {
                for h in [0.0f32, 90.0] {
                    if let Ok(a) = w.plan_airport(AirportSize::Airfield, Vec2::new(x, y), Some(h)) {
                        let n = w.buildings_under_footprint(&a.footprint()).len();
                        if best.is_none_or(|b| n < b.0) {
                            best = Some((n, Vec2::new(x, y), h));
                        }
                    }
                }
                x += 150.0;
            }
            y += 150.0;
        }
        match best {
            Some((n, p, h)) => match w.place_airport(AirportSize::Airfield, p, Some(h)) {
                Ok(b) => {
                    println!("airfield placed at ({:.0}, {:.0}) heading {h}, {n} buildings under it; site {}", p.x, p.y, w.is_civic_site(b));
                    airport = Some(b);
                }
                Err(e) => println!("airfield refused: {e}"),
            },
            None => println!("no room for an airfield"),
        }
        // A gondola between two lots about 600 m apart, west to east.
        let lots: Vec<Vec2> = w.lots.values().filter(|l| l.usable()).map(|l| l.center).collect();
        'outer: for (i, a) in lots.iter().enumerate().step_by(37) {
            for b in lots.iter().skip(i + 1).step_by(13) {
                let d = a.distance(*b);
                if !(500.0..800.0).contains(&d) {
                    continue;
                }
                if let Ok(id) = w.add_cable_line(CableKind::Gondola, &[CableStop::At(*a, SiteWant::Auto), CableStop::At(*b, SiteWant::Auto)]) {
                    println!("gondola placed ({:.0}, {:.0}) - ({:.0}, {:.0}); waits for a station site: {}", a.x, a.y, b.x, b.y, w.cable_line_sited(id));
                    cable = Some(id);
                    break 'outer;
                }
            }
        }
        if let Ok(p) = std::env::var("ND_SAVE_OUT") {
            std::fs::write(&p, w.to_save_ron().expect("ron")).expect("save");
        }
    }
    let t0 = w.economy.treasury;
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let (mut planes_on_site, mut cabin_hours_on_site, mut riders_on_site) = (0usize, 0u32, 0u32);
    for h in 0..hours {
        for _ in 0..60 {
            w.tick(&mut minds);
            if let Some(b) = airport.filter(|b| w.is_civic_site(*b)) {
                planes_on_site += w.airports.by_building(b).map_or(0, |(_, a)| a.planes.len());
            }
        }
        if let Some(l) = cable {
            if w.cable_line_sited(l) {
                let line = &w.cable.lines[l];
                cabin_hours_on_site += line.running as u32;
                riders_on_site += line.riders_today;
            }
        }
        if h % 6 == 5 {
            let ap = airport.map_or("-".to_string(), |b| match &w.buildings[b].construction {
                Some(c) if w.buildings[b].demolition.is_none() => format!("site {:.0}%", c.progress * 100.0),
                Some(_) => "clearing".into(),
                None => "open".into(),
            });
            let cb = cable.map_or("-".to_string(), |l| format!("sited {} running {} riders {}", w.cable_line_sited(l), w.cable.lines[l].running, w.cable.lines[l].riders_today));
            println!("+{}h: airport {ap}; gondola {cb}", h + 1);
        }
    }
    line(&w, "end");
    println!("treasury change over the run {:.0}", w.economy.treasury - t0);
    println!("plane-ticks on the airport site {planes_on_site}; hours the gondola ran while sited {cabin_hours_on_site}; riders while sited {riders_on_site}");
}
