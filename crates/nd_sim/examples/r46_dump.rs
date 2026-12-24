//! [r46-estates] Dumps a city's plots, parcels and streets as JSON lines
//! for drawing plans of blocks. Not part of the game.
use nd_sim::World;

fn poly(p: &[nd_sim::Vec2]) -> String {
    let v: Vec<String> = p.iter().map(|q| format!("[{:.2},{:.2}]", q.x, q.y)).collect();
    format!("[{}]", v.join(","))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = World::read_save(&a[1]).expect("load");
    let mut out = String::new();
    for (id, l) in w.lots.iter() {
        let b = l.building.and_then(|b| w.buildings.get(b));
        let d = w.districts.at(l.center).map_or(0, |d| d.id);
        let look = w.districts.at(l.center).and_then(|d| d.look_for(nd_sim::LandUse::Residential)).map_or("none".to_string(), |x| format!("{x:?}"));
        out += &format!(
            "{{\"t\":\"lot\",\"id\":\"{id:?}\",\"p\":{},\"lu\":\"{:?}\",\"front\":[{:.3},{:.3}],\"landlocked\":{},\"b\":{},\"site\":{},\"floors\":{},\"form\":\"{:?}\",\"used\":{},\"homes\":{},\"extra\":{},\"d\":{d},\"look\":\"{look}\",\"v\":{:.2},\"tall\":{}}}\n",
            poly(&l.polygon),
            l.land_use,
            l.front_dir.x,
            l.front_dir.y,
            l.landlocked,
            b.is_some(),
            b.is_some_and(|b| b.construction.is_some()),
            b.map_or(0, |b| b.floors),
            b.and_then(|b| b.plot.form),
            b.map_or(0, |b| b.homes.saturating_sub(b.free_homes())),
            b.map_or(0, |b| b.homes),
            b.map_or(0, |b| b.plot.extra_lots.len()),
            w.land_value.at(l.center),
            0,
        );
    }
    for p in w.parcels.parcels.iter().filter(|p| p.lot.is_none()) {
        out += &format!("{{\"t\":\"parcel\",\"p\":{},\"rough\":{},\"path\":{}}}\n", poly(&p.polygon), p.rough, p.path_frontage);
    }
    for (sid, s) in w.roads.alive_segments() {
        let (p, q) = w.roads.segment_points(sid);
        out += &format!("{{\"t\":\"road\",\"p\":{},\"hw\":{:.2},\"kind\":\"{:?}\"}}\n", poly(&[p, q]), s.half_width(), s.kind);
    }
    std::fs::write(&a[2], out).expect("write");
    let e = &w.economy;
    println!("{}: day {} pop {} homes {} free {} building {} waiting {} growth {:.1}", a[1], w.clock.day(), e.population, e.homes_total, e.homes_free, e.homes_building, e.waiting_immigrants, 0.0);
}
