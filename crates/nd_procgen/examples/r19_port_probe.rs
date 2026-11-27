//! [r19-port] Freight ports on a save: each shipping port's stock against
//! its room, the freighters for it (alongside, coming in, waiting at sea),
//! the freight waiting for a ship, the rail yards' links, then a run of
//! days with the city's population and treasury. Not part of the game.
//!
//! cargo run --profile fast -p nd_procgen --example r19_port_probe -- save.ron [days=1]
//! `BULLDOZE=idx:ver` bulldozes that building first (F17: rail yards).
use nd_sim::mind::IdleMind;
use nd_sim::ports::{PortKind, ShipKind};
use nd_sim::{BuildingId, World};
use slotmap::{Key, KeyData};

fn key(s: &str) -> BuildingId {
    let (i, v) = s.split_once(':').expect("idx:ver");
    let (i, v): (u64, u64) = (i.parse().unwrap(), v.parse().unwrap());
    BuildingId::from(KeyData::from_ffi((v << 32) | i))
}

fn id(b: BuildingId) -> String {
    let f = b.data().as_ffi();
    format!("{}:{}", f & 0xffff_ffff, f >> 32)
}

fn ports(w: &World, tag: &str) {
    let mut max_fill = 0.0f32;
    for (_, p) in w.ports.ports.iter().filter(|(_, p)| p.kind == PortKind::ShippingPort) {
        let Some(b) = p.building else { continue };
        let name = w.buildings.get(b).map(|x| x.name.clone()).unwrap_or_default();
        let kind = w.box_depot(b);
        let stock = w.depot_stock(b);
        let room = kind.map_or(0, |k| w.box_room(b, k));
        let cap = kind.map_or(0, |k| w.box_capacity(b, k));
        let layout = w.containers.layout_room.get(&b).copied();
        let ships: Vec<String> = w
            .ports
            .ships
            .values()
            .filter(|s| s.port == b && s.kind == ShipKind::Freighter)
            .map(|s| format!("{}{} s={:.0}/{:.0} dwell={} in={} out={}", if s.docked { "alongside" } else { "coming" }, if s.home { "/home" } else { "" }, s.s, s.berth_s, s.dwell, s.boxes_in, s.boxes_out))
            .collect();
        let waiting = w.ports.inbound.iter().filter(|(q, _)| *q == b).count();
        if room > 0 {
            max_fill = max_fill.max(stock as f32 / room as f32);
        }
        println!("  [{tag}] port {} {name}: stock {stock} / room {room} (capacity {cap}, layout {layout:?}); loads waiting for a ship {waiting}; ships {}: {:?}", id(b), ships.len(), ships);
    }
    println!("  [{tag}] max port fill {:.2}", max_fill);
}

fn yards(w: &World, tag: &str) {
    for (b, x) in w.buildings.iter().filter(|(_, x)| x.rail.is_some()) {
        let l = x.rail.as_ref().unwrap();
        println!("  [{tag}] rail {} {} {:?}: rail_connected {} road_connected {} works {} operating {} derelict {}; boxes {}", id(b), x.name, l.kind, l.rail_connected, l.road_connected, l.works(), x.operating(), x.is_derelict(), w.depot_stock(b));
    }
    println!("  [{tag}] facilities {} rail.stats.yards {} stations {}", w.facilities.len(), w.rail.stats.yards, w.rail.stats.stations);
}

fn summary(w: &World, tag: &str) {
    let c = w.box_counts();
    println!(
        "[{tag}] day {} pop {} treasury {:.0} boxes {} (trucks {} stored {} ships {}) freight waiting for ships {} ships out {}",
        w.clock.day(),
        w.citizens.len(),
        w.economy.treasury,
        c.total,
        c.on_trucks,
        c.stored,
        c.on_ships,
        w.ports.inbound.len(),
        w.ports.stats.ships_out
    );
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut w = World::read_save(&a[1]).expect("load");
    nd_procgen::install_sim_hooks();
    let days: u64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    summary(&w, "loaded");
    ports(&w, "loaded");
    yards(&w, "loaded");
    if let Ok(b) = std::env::var("BULLDOZE") {
        let t = std::time::Instant::now();
        println!("bulldoze {b}: {:?} ({:.0} ms)", w.bulldoze_building(key(&b)), t.elapsed().as_secs_f64() * 1000.0);
        yards(&w, "after bulldoze");
    }
    let mut minds = IdleMind;
    let mut worst = 0usize;
    for d in 0..days {
        for m in 0..1440 {
            w.tick(&mut minds);
            if m % 60 == 0 {
                for (_, p) in w.ports.ports.iter().filter(|(_, p)| p.kind == PortKind::ShippingPort) {
                    if let Some(b) = p.building {
                        worst = worst.max(w.depot_stock(b));
                    }
                }
            }
            if std::env::var("HOURLY").is_ok() && m % 120 == 0 {
                ports(&w, &format!("d{d} {:02}:00", m / 60));
            }
        }
        summary(&w, &format!("day+{}", d + 1));
        ports(&w, &format!("day+{}", d + 1));
        println!("  most boxes at a port at any hour so far: {worst}");
    }
    yards(&w, "end");
}
