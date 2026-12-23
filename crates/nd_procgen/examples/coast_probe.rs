use glam::Vec2;
fn main() {
    let w = nd_sim::World::read_save(&std::env::args().nth(1).unwrap()).expect("load");
    let c = nd_procgen::terrain::coast::Coast::of(&w);
    println!("land half {} coast {:?}", w.landscape.land_half(), c.size());
    for x in [300.0f32, 500.0] {
        for k in 0..40 {
            let p = Vec2::new(x, -1100.0 - k as f32 * 15.0);
            if let Some(s) = c.at(p) { print!("[{} d{:.0} s{:.1}] ", p.y, s.d, s.surf); }
        }
        println!();
    }
    let (n, half) = c.size();
    let (mut sand, mut rock, mut m) = (0, 0, 0);
    for j in 0..n { for i in 0..n {
        let p = Vec2::new(-half + i as f32 * 10.0, -half + j as f32 * 10.0);
        let Some(s) = c.at(p) else { continue };
        if s.d < 0.0 && s.d > -10.0 && s.surf > 0.4 && s.hard > 45.0 {
            if s.sand() < 0.25 { rock += 1; if m % 6 == 0 { print!("rock({:.0},{:.0}) ", p.x, p.y); } m += 1; } else { sand += 1; }
        }
    } }
    println!("\nsand {sand} rock {rock}");
}
