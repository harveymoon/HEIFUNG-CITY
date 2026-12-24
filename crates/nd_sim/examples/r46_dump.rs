//! [r46-estates] Dumps a city's plots, parcels and streets as JSON lines
//! for drawing plans of blocks. Not part of the game.
use nd_sim::World;

fn poly(p: &[nd_sim::Vec2]) -> String {
    let v: Vec<String> = p.iter().map(|q| format!("[{:.2},{:.2}]", q.x, q.y)).collect();
    format!("[{}]", v.join(","))
}

/// The town of the sim's own tests (`world/housing/tests.rs`).
fn grid() -> World {
    use nd_sim::{LandUse, Vec2, WorldConfig};
    let mut w = World::new(WorldConfig { emergencies: false, society: false, landscape: nd_sim::landscape::LandscapeParams::flat(), ..WorldConfig::default() });
    let (bw, bh, nx, ny) = (134.0, 94.0, 3, 3);
    let (x0, y0) = (-(nx as f32) * bw * 0.5, -(ny as f32) * bh * 0.5);
    for i in 0..=nx {
        let x = x0 + i as f32 * bw;
        w.add_road(&[Vec2::new(x, y0), Vec2::new(x, y0 + ny as f32 * bh)], 1, 1);
    }
    for j in 0..=ny {
        let y = y0 + j as f32 * bh;
        w.add_road(&[Vec2::new(x0, y), Vec2::new(x0 + nx as f32 * bw, y)], 1, 1);
    }
    let rect = |x: f32, y: f32, w: f32, h: f32| vec![Vec2::new(x, y), Vec2::new(x + w, y), Vec2::new(x + w, y + h), Vec2::new(x, y + h)];
    for i in 0..nx {
        for j in 0..ny {
            w.add_zone(rect(x0 + i as f32 * bw + 7.0, y0 + j as f32 * bh + 7.0, bw - 14.0, bh - 14.0), LandUse::Residential);
        }
    }
    let d = w.create_district(Some("Jade Bay".into())).unwrap();
    w.paint_district_polygon(&rect(x0, y0, nx as f32 * bw, ny as f32 * bh), d).unwrap();
    let spec = match std::env::var("SPEC").as_deref() {
        Ok("lantern") => nd_sim::districts::ResidentialSpec::Lantern,
        Ok("luxe") => nd_sim::districts::ResidentialSpec::SkylineLuxe,
        Ok("suburban") => nd_sim::districts::ResidentialSpec::Suburban,
        _ => nd_sim::districts::ResidentialSpec::Kowloon,
    };
    w.set_district_policy(d, nd_sim::world::PolicyChange { residential: Some(Some(spec)), ..Default::default() }).unwrap();
    w.skyline.always = true;
    w.land_value.fill(0.45);
    w
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w = if a[1] == "grid" { grid() } else { World::read_save(&a[1]).expect("load") };
    if a[2] == "sites" {
        // The ground of every way to lay an estate out: `r46_dump <save> sites`.
        for plan in nd_sim::housing::BlockPlan::ALL.into_iter().filter(|p| !p.is_house()) {
            print!("{}", w.r46_sites(plan));
        }
        return;
    }
    if a[2] == "price" {
        // What stands where estates would go: `r46_dump <save> price`.
        for bar in [nd_sim::world::HousingBar::Old, nd_sim::world::HousingBar::Any] {
            println!("== {bar:?}\n{}", w.r46_prices(bar));
        }
        return;
    }
    if a[2] == "life" {
        // How life is at home in the estates and elsewhere: `r46_dump <save> life`.
        use nd_sim::world::LiveFactor;
        let e = &w.economy;
        println!("left {}: by {:?}, unhappy {}, no work {}; unhappy by {:?}", e.emigrated_total, e.emigrated_by, e.emigrated_unhappy, e.emigrated_no_work, LiveFactor::ALL.iter().map(|f| (f.key(), w.liveability.left_by.get(f.index()).copied().unwrap_or(0))).collect::<Vec<_>>());
        for tier in nd_sim::Tier::ALL {
            for own in [true, false] {
                let (mut n, mut parts, mut have, mut mood, mut people) = (0, [0.0f32; LiveFactor::COUNT], [0u32; LiveFactor::COUNT], 0.0, 0);
                for (id, b) in w.buildings.iter().filter(|(id, b)| b.tier == tier && b.homes > 0 && b.operating() && w.housing_of(*id).is_some() == own) {
                    for h in &b.households {
                        for (k, p) in w.household_live_parts(*h, id).into_iter().enumerate() {
                            if let Some(p) = p {
                                parts[k] += p;
                                have[k] += 1;
                            }
                        }
                        n += 1;
                    }
                    for c in w.citizens.values().filter(|c| c.home == Some(id)) {
                        mood += c.mood;
                        people += 1;
                    }
                }
                if n > 0 {
                    let each: Vec<String> = LiveFactor::ALL.iter().map(|f| format!("{} {:.2}", f.key(), parts[f.index()] / have[f.index()].max(1) as f32)).collect();
                    println!("{tier:?} {}: {n} households, {people} people, mood {:.3}; {}", if own { "estates" } else { "others " }, mood / people.max(1) as f32, each.join(", "));
                }
            }
        }
        return;
    }
    if a[2] == "time" {
        // What one look for ground costs: `r46_dump <save> time`.
        for bar in [nd_sim::world::HousingBar::Empty, nd_sim::world::HousingBar::Old, nd_sim::world::HousingBar::Any] {
            let mut ms: Vec<f32> = Vec::new();
            let mut found = 0;
            for seed in 0..9 {
                let t = std::time::Instant::now();
                found += w.housing_site(&nd_sim::world::HousingOrder { bar, seed, ..Default::default() }, None).is_some() as u32;
                ms.push(t.elapsed().as_secs_f32() * 1000.0);
            }
            ms.sort_by(f32::total_cmp);
            println!("{bar:?}: median {:.2} ms, worst {:.2} ms, {found} of 9 found one", ms[4], ms[8]);
        }
        return;
    }
    if a[2] == "ground" {
        // Where estates would fit: `r46_dump <save> ground`.
        for plan in nd_sim::housing::BlockPlan::ALL {
            for bar in [nd_sim::world::HousingBar::Any, nd_sim::world::HousingBar::Old, nd_sim::world::HousingBar::Empty] {
                let (why, qs) = w.housing_ground_report(nd_sim::Vec2::ZERO, 1.0e5, plan, bar);
                println!("{plan:?} {bar:?}: {why:?}");
                let mut wrong: std::collections::BTreeMap<&str, usize> = Default::default();
                for q in &qs {
                    for x in &q.4 {
                        *wrong.entry(x).or_default() += 1;
                    }
                }
                let ok = qs.iter().filter(|q| q.3 > 0).count();
                println!("  {} groups, {ok} hold one; wrong with layouts: {wrong:?}", qs.len());
                let mut big: Vec<_> = qs.iter().filter(|q| q.2 > 3000.0).collect();
                big.sort_by(|a, b| b.2.total_cmp(&a.2));
                if bar == nd_sim::world::HousingBar::Any {
                    for q in big.iter().take(16) {
                        println!("    ({:.0},{:.0}) {} plots {:.0} m2: {} ways {:?}", q.0.x, q.0.y, q.1, q.2, q.3, q.4);
                    }
                }
            }
        }
        return;
    }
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
