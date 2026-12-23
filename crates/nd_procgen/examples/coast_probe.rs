use glam::Vec2;
fn main() {
    for f in std::env::args().skip(1) {
        let w = nd_sim::World::read_save(&f).expect("load");
        let c = nd_procgen::terrain::coast::Coast::of(&w);
        let t = std::time::Instant::now();
        let mut k = c.clone();
        for _ in 0..10 { k.update(&w); }
        println!("{f} half {} {:?} update {:.2} ms", w.landscape.land_half(), c.size(), t.elapsed().as_secs_f32() * 100.0);
        let (n, half) = c.size();
        let mut h = [0u32; 11];
        let mut top = vec![];
        for j in 0..n { for i in 0..n {
            let p = Vec2::new(-half + i as f32 * 10.0, -half + j as f32 * 10.0);
            if p.abs().max_element() > w.landscape.land_half() - 30.0 { continue; }
            let Some(s) = c.at(p) else { continue };
            if s.d < 0.0 && s.d > -14.0 { h[(s.surf * 10.0) as usize] += 1; if s.surf > 0.1 && top.len() < 4000 { top.push((s.surf, p)); } }
        } }
        println!("  surf histogram {h:?}");
        for k in (0..top.len()).step_by((top.len() / 25).max(1)) { print!("{:.0},{:.0}:{:.2}  ", top[k].1.x, top[k].1.y, top[k].0); }
        println!();
    }
}
