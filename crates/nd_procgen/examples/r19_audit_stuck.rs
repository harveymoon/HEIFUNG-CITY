//! [r19-audit] Lorries standing still in a saved city: every car with cargo
//! at rest (v = 0), where it stands, where it is going and why it may wait.
//!
//! `r19_audit_stuck <save.ron>`. Not part of the game.
use nd_sim::World;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w = World::read_save(&args[1]).expect("load");
    println!("day {} {} cars {}", w.clock.day() + 1, w.clock.format_hhmm(), w.traffic.cars.len());
    let mut n = 0;
    for (id, c) in w.traffic.cars.iter() {
        let Some(cargo) = c.cargo.as_ref() else { continue };
        if c.v > 0.05 {
            continue;
        }
        n += 1;
        if n > 40 {
            continue;
        }
        let b = |id| w.buildings.get(id).map(|b| format!("{} [{:?} {:?} op {} ent {:?}]", b.name, b.land_use, b.business.as_ref().map(|x| x.kind), b.operating(), b.construction.is_some())).unwrap_or_else(|| "GONE".into());
        let lane = c.route.get(c.idx).copied();
        println!(
            "{id:?} at ({:.0},{:.0}) idx {}/{} s {:.1}/{:.1} wait {:?} stalled {:.0} blocked_by {:?} replans {} entering {} | {:?} {:.1} from {} to {} | lane {:?}",
            c.pos.x, c.pos.y, c.idx, c.route.len(), c.s, c.s_end, c.wait, c.stalled, c.blocked_by, c.replans, c.entering,
            cargo.resource, cargo.amount, b(cargo.from), b(cargo.to), lane
        );
    }
    println!("{n} laden cars at rest");
    // Homeless households against the free homes: could they afford one?
    use nd_sim::zoning::LandUse;
    let mut free: Vec<(f32, u32, String, bool)> = w
        .buildings
        .values()
        .filter(|b| b.land_use == LandUse::Residential && b.free_homes() > 0)
        .map(|b| (b.rent, b.free_homes() as u32, format!("{:?}", b.tier), b.operating() && b.annex.is_none()))
        .collect();
    free.sort_by(|a, b| a.0.total_cmp(&b.0));
    let usable: u32 = free.iter().filter(|f| f.3).map(|f| f.1).sum();
    let unusable: u32 = free.iter().filter(|f| !f.3).map(|f| f.1).sum();
    println!("free homes: {usable} in operating buildings, {unusable} not operating/annex; cheapest rents: {:?}", free.iter().filter(|f| f.3).take(12).map(|f| (f.0 as i32, f.1, f.2.as_str())).collect::<Vec<_>>());
    let mut incomes: Vec<(f32, usize, f32)> = w
        .households
        .values()
        .filter(|h| h.home.is_none() && !h.members.is_empty())
        .map(|h| (h.members.iter().filter_map(|m| w.citizens.get(*m)).map(|c| c.income).sum::<f32>(), h.members.len(), h.money))
        .collect();
    incomes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let cheapest = free.iter().find(|f| f.3).map_or(f32::MAX, |f| f.0);
    let could = incomes.iter().filter(|i| cheapest <= i.0 * 0.5).count();
    println!("homeless households {} (people {}), could afford the cheapest free home at 50% of income: {could}", incomes.len(), incomes.iter().map(|i| i.1).sum::<usize>());
    let q = |f: f32| incomes.get(((incomes.len() as f32 - 1.0) * f) as usize).map_or(0.0, |i| i.0);
    println!("homeless income quantiles 10/50/90%: {:.0} {:.0} {:.0}; zero-income households {}", q(0.1), q(0.5), q(0.9), incomes.iter().filter(|i| i.0 <= 0.0).count());
    // Households in debt: who are they?
    let debt: Vec<_> = w.households.values().filter(|h| h.money < 0.0 && !h.members.is_empty()).collect();
    let mut money: Vec<f32> = debt.iter().map(|h| h.money).collect();
    money.sort_by(|a, b| a.total_cmp(b));
    let housed = debt.iter().filter(|h| h.home.is_some()).count();
    let mut no_earner = 0;
    let mut rent_over_income = 0;
    let mut gig_only = 0;
    let mut kids = 0;
    let mut retirees_only = 0;
    for h in &debt {
        let ms: Vec<_> = h.members.iter().filter_map(|m| w.citizens.get(*m)).collect();
        let income: f32 = ms.iter().map(|c| c.income).sum();
        if income <= 0.0 {
            no_earner += 1;
        }
        if ms.iter().all(|c| c.work.is_none()) {
            gig_only += 1;
        }
        if ms.iter().any(|c| c.age < 18) {
            kids += 1;
        }
        if ms.iter().all(|c| c.age >= 67) {
            retirees_only += 1;
        }
        let rent = h.home.and_then(|b| w.buildings.get(b)).map_or(0.0, |b| b.rent);
        if rent > income {
            rent_over_income += 1;
        }
    }
    let q = |f: f32| money.get(((money.len() as f32 - 1.0) * f) as usize).copied().unwrap_or(0.0);
    println!(
        "households in debt {} of {}: housed {housed}, no income {no_earner}, nobody employed {gig_only}, with children {kids}, retirees only {retirees_only}, rent > income {rent_over_income}; money 10/50/90%: {:.0} {:.0} {:.0}; min {:.0}",
        debt.len(), w.households.len(), q(0.0 + 0.1), q(0.5), q(0.9), money.first().copied().unwrap_or(0.0)
    );
    let mut sample = 0;
    for h in &debt {
        if sample >= 8 { break; }
        sample += 1;
        let ms: Vec<_> = h.members.iter().filter_map(|m| w.citizens.get(*m)).collect();
        let rent = h.home.and_then(|b| w.buildings.get(b)).map(|b| (b.rent, format!("{:?}", b.tier)));
        println!("  money {:.0} rent {:?} stress_days {} members {:?}", h.money, rent, h.rent_stress_days, ms.iter().map(|c| (c.age, c.income as i32, c.work.is_some(), c.savings as i32)).collect::<Vec<_>>());
    }
    // Households with no grown-up at all.
    let kids_only: Vec<_> = w.households.values().filter(|h| !h.members.is_empty() && h.members.iter().filter_map(|m| w.citizens.get(*m)).all(|c| c.age < 18)).collect();
    println!(
        "children-only households {} (children {}), in debt {}, housed {}, money sum {:.0}",
        kids_only.len(),
        kids_only.iter().map(|h| h.members.len()).sum::<usize>(),
        kids_only.iter().filter(|h| h.money < 0.0).count(),
        kids_only.iter().filter(|h| h.home.is_some()).count(),
        kids_only.iter().map(|h| h.money).sum::<f32>()
    );
    for h in kids_only.iter().take(5) {
        let ms: Vec<_> = h.members.iter().filter_map(|m| w.citizens.get(*m)).collect();
        println!("  money {:.0} moved_day {} ages {:?} last memories {:?}", h.money, h.moved_day, ms.iter().map(|c| c.age).collect::<Vec<_>>(), ms.first().map(|c| c.memories.iter().rev().take(4).map(|m| m.text.to_string()).collect::<Vec<_>>()));
    }
}
