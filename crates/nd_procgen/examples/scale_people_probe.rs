//! [sc-people] Scale probe: builds the people meshes (far and near figure,
//! standing, sitting, riding, child) and prints their size in metres, then
//! the shown height by age over a spread of citizen seeds (mesh height x
//! `Appearance::stature`). `cargo run -p nd_procgen --example scale_people_probe`.

use nd_procgen::mesh::MeshData;
use nd_procgen::people::{person_mesh, PersonKey, Stance};
use nd_procgen::people_near::{Carry, NearExtras, NearKey};
use nd_procgen::person::{act_of, posed, Level};
use nd_sim::looks::Appearance;
use nd_sim::Tier;

fn bbox(m: &MeshData) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in &m.positions {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

/// Width (z) of the vertices in a height band (shoulders, hips).
fn band_width(m: &MeshData, y0: f32, y1: f32) -> f32 {
    let zs: Vec<f32> = m.positions.iter().filter(|p| p[1] >= y0 && p[1] <= y1).map(|p| p[2]).collect();
    zs.iter().cloned().fold(f32::MIN, f32::max) - zs.iter().cloned().fold(f32::MAX, f32::min)
}

fn key(build: u8, child: bool, ride: bool, stance: Stance, style: u8) -> PersonKey {
    PersonKey { style, outfit: 0, build, child, skin: 3, hair: 0, fav: [0, 9], wear: 1, ride, stance, ..PersonKey::default() }
}

fn main() {
    println!("== meshes (unscaled; stature 1.0) ==");
    println!("{:<34} {:>6} {:>6} {:>6} {:>7} {:>7}", "figure", "top", "len_x", "wid_z", "shldr", "hip");
    for (name, k) in [
        ("far adult slim", key(0, false, false, Stance::Up, 0)),
        ("far adult avg", key(1, false, false, Stance::Up, 0)),
        ("far adult broad", key(2, false, false, Stance::Up, 0)),
        ("far adult avg bald", key(1, false, false, Stance::Up, 4)),
        ("far child bald", key(1, true, false, Stance::Up, 4)),
        ("far child avg", key(1, true, false, Stance::Up, 0)),
        ("far bench sitter", key(1, false, false, Stance::Bench, 0)),
        ("far ground sitter", key(1, false, false, Stance::Ground, 0)),
        ("far rider", key(1, false, true, Stance::Up, 0)),
    ] {
        let m = person_mesh(&k);
        let (lo, hi) = bbox(&m);
        println!("{:<34} {:>6.3} {:>6.3} {:>6.3} {:>7.3} {:>7.3}", name, hi[1], hi[0] - lo[0], hi[2] - lo[2], band_width(&m, 1.30, 1.42), band_width(&m, 0.80, 0.92));
        let none = NearExtras { carry: Carry::None, umbrella: false, hood_up: false, old: false };
        let near = NearKey { base: k, extras: none, face: 0 };
        let nm = posed(&near, Level::Near, &act_of(&near, 0));
        let (lo, hi) = bbox(&nm);
        println!("{:<34} {:>6.3} {:>6.3} {:>6.3} {:>7.3} {:>7.3}", format!("  near {name}"), hi[1], hi[0] - lo[0], hi[2] - lo[2], band_width(&nm, 1.30, 1.42), band_width(&nm, 0.80, 0.92));
    }
    // Bike parts (far rider): wheels and bars come from the code constants;
    // the lowest/highest points of the bike are the bbox.
    let base_top = bbox(&person_mesh(&key(1, false, false, Stance::Up, 4))).1[1];
    let child_top = bbox(&person_mesh(&key(1, true, false, Stance::Up, 4))).1[1];
    println!("\n== shown standing height by age (m), over 4000 seeds ==");
    println!("{:>4} {:>6} {:>6} {:>6} {:>6} {:>6}", "age", "min", "p5", "mean", "p95", "max");
    for age in [0u8, 1, 2, 3, 4, 5, 6, 8, 10, 11, 12, 14, 15, 16, 17, 18, 25, 40, 60, 70, 75, 80, 90] {
        let mut v: Vec<f32> = (0..4000u64)
            .map(|s| {
                let a = Appearance::of_seed(s.wrapping_mul(0x9E37_79B9_7F4A_7C15), age, Tier::Mid);
                let top = if nd_sim::looks::child_figure(age) { child_top } else { base_top };
                top * a.stature(age)
            })
            .collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        println!("{:>4} {:>6.3} {:>6.3} {:>6.3} {:>6.3} {:>6.3}", age, v[0], v[v.len() / 20], mean, v[v.len() * 19 / 20], v[v.len() - 1]);
    }
}
