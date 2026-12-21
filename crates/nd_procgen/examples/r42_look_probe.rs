//! [r42-look] How alike neighbors look, per saved city, without and with coats.
use nd_procgen::buildings::{coat, generate_building, style_extras, BuildingRules, Extras, StyleBook};
use nd_procgen::Palette;
use nd_sim::World;
fn main() {
    for path in std::env::args().skip(1) {
        let w = World::from_save_bytes(&std::fs::read(&path).unwrap()).expect("load");
        let rules = BuildingRules::default();
        let mut pal = Palette::default();
        pal = nd_procgen::climate::palette_for(&pal, w.landscape.params.climate);
        let mut book = StyleBook::default();
        let t = std::time::Instant::now();
        book.refresh(&w, &rules);
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        for with in [false, true] {
            let t = std::time::Instant::now();
            let mut all = Vec::new();
            for (id, b) in w.buildings.iter() {
                if b.is_tenant() || b.construction.is_some() || b.demolition.is_some() || b.service.is_some() || b.plant.is_some() { continue; }
                let Some(lot) = w.footprint(id) else { continue };
                let e = Extras { coat: book.coat(id).filter(|_| with), ..style_extras(&w, id, book.neighbours(id)) };
                let g = generate_building(&lot, b.land_use, b.floors, b.tier, b.condition, b.seed, &rules, &pal, &e);
                if let Some((c, a)) = coat::main_wall(&g) { if a > 60.0 { all.push((book.style(id).unwrap(), lot.center, c)); } }
            }
            let gen = t.elapsed().as_secs_f32() * 1000.0;
            let (mut next, mut same, mut n, mut copies) = (0, 0, 0, 0usize);
            for (i, a) in all.iter().enumerate() {
                let mut near: Vec<_> = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, b)| (a.1.distance(b.1), b)).filter(|x| x.0 < 200.0).collect();
                near.sort_by(|x, y| x.0.total_cmp(&y.0));
                if near.is_empty() { continue; }
                n += 1;
                if near[0].0 < 60.0 && coat::difference(a.2, near[0].1 .2) < coat::LOOKS_SAME { next += 1; }
                let k = near.iter().filter(|x| x.1 .0 == a.0 && coat::difference(a.2, x.1 .2) < coat::LOOKS_SAME).count();
                if k >= 4 { same += 1; }
                copies += k;
            }
            println!("{path} coats {with}: {n} buildings, looks like the next one {:.0}%, 4+ copies of its style and color within 200 m {:.0}%, mean copies {:.1}; book {ms:.0} ms, generated in {gen:.0} ms", 100.0 * next as f32 / n as f32, 100.0 * same as f32 / n as f32, copies as f32 / n as f32);
        }
    }
}
