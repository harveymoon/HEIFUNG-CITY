//! [r45-people] Writes people as the game draws them (posed by the same code
//! as the shader) to a file that `tools/people/sheet.py` makes a picture of,
//! without starting the game.
//!
//! `cargo run -p nd_procgen --features probes --example people_sheet -- <out> <what>`,
//! `what` one of: walk, doing, crowd, ages, faces, far, bike, motorbike,
//! motorbike-near, helmet; or `time`: how
//! long a look takes to put together at each level, and its triangles.

use glam::Vec3;
use nd_procgen::people::{person_key, person_mesh, tourist_key, Duty, PersonKey, Stance};
use nd_procgen::people_near::{face_of, near_extras, Carry, NearExtras, NearKey};
use nd_procgen::person::{self, Act, Doing, Level, Look, Wheel};
use nd_procgen::MeshData;
use nd_sim::buildings::Tier;
use nd_sim::looks::Appearance;
use std::io::Write;

struct Out {
    file: std::io::BufWriter<std::fs::File>,
}

impl Out {
    /// One figure: its row, a label, its mesh in the figure's space times
    /// `scale`.
    fn put(&mut self, row: u32, label: &str, m: &MeshData, scale: f32) {
        let w = &mut self.file;
        let mut u = |v: u32| w.write_all(&v.to_le_bytes()).unwrap();
        u(row);
        u(label.len() as u32);
        u(m.positions.len() as u32);
        u(m.indices.len() as u32);
        w.write_all(label.as_bytes()).unwrap();
        for p in &m.positions {
            for v in p {
                w.write_all(&(v * scale).to_le_bytes()).unwrap();
            }
        }
        for v in m.normals.iter().flatten().chain(m.colors.iter().flatten()) {
            w.write_all(&v.to_le_bytes()).unwrap();
        }
        for i in &m.indices {
            w.write_all(&i.to_le_bytes()).unwrap();
        }
    }
}

fn plain() -> NearExtras {
    NearExtras { carry: Carry::None, umbrella: false, hood_up: false, old: false }
}

fn someone(seed: u64, age: u8, class: Tier) -> (NearKey, f32) {
    let look = Appearance::of_seed(seed, age, class);
    let base = person_key(&look, age, class, false);
    (NearKey { base, extras: NearExtras { old: age >= nd_procgen::people_near::OLD_AGE, ..plain() }, face: face_of(seed) }, look.stature(age))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, what) = (&args[0], args.get(1).map_or("doing", |s| s.as_str()));
    let mut o = Out { file: std::io::BufWriter::new(std::fs::File::create(out).unwrap()) };
    let level = if args.iter().any(|a| a == "near") { Level::Near } else { Level::Closest };
    let find = |woman: bool, from: u64, age: u8| (from..).map(|s| (s, someone(s, age, Tier::Mid))).find(|(_, (k, _))| k.base.woman == woman && k.base.style != 4).unwrap();
    match what {
        "time" => {
            let keys: Vec<NearKey> = (0..400u64).map(|i| someone(i * 37 + 5, 6 + (i * 29 % 80) as u8, Tier::Mid).0).collect();
            // (Twice: what is worked out once and kept is not counted.)
            for level in [Level::Far, Level::Near, Level::Closest].repeat(2) {
                let t = std::time::Instant::now();
                let faces: usize = keys.iter().map(|k| if level == Level::Far { person_mesh(&k.base) } else { person::mesh(k, level) }.indices.len() / 3).sum();
                println!("{level:?}: {:.0} µs, {} triangles each", t.elapsed().as_secs_f64() * 1e6 / keys.len() as f64, faces / keys.len());
            }
        }
        "walk" => {
            for (row, (woman, age)) in [(true, 28), (false, 36), (false, 80), (true, 7)].into_iter().enumerate() {
                let (seed, (k, st)) = find(woman, 40, age);
                for i in 0..8 {
                    let act = Act { phase: i as f32 / 8.0, pace: 1.0, ..person::act_of(&k, seed as u32) };
                    o.put(row as u32, &format!("{}", i), &person::posed(&k, level, &act), st);
                }
            }
        }
        "doing" => {
            for (row, woman) in [(0u32, true), (1, false)] {
                let (seed, (k, st)) = find(woman, 7, 33);
                let with = |carry: Carry, umbrella: bool| NearKey { extras: NearExtras { carry, umbrella, ..plain() }, ..k };
                let act = |k: &NearKey, t: f32| Act { time: t, ..person::act_of(k, seed as u32) };
                let sat = |stance: Stance| NearKey { base: PersonKey { stance, ..k.base }, ..k };
                let ride = { let base = PersonKey { ride: true, bike: nd_procgen::people::bike_fit(1.7, 33, st), ..k.base }; NearKey { base, ..k } };
                let list: Vec<(&str, NearKey, Act)> = vec![
                    ("stand", k, act(&k, 3.0)),
                    ("stand 2", k, Act { seed: 77, ..act(&k, 21.0) }),
                    ("phone", with(Carry::Phone, false), act(&with(Carry::Phone, false), 4.0)),
                    ("talk", k, Act { doing: Doing::Talk, ..act(&k, 9.0) }),
                    ("umbrella", with(Carry::None, true), Act { pace: 1.0, phase: 0.1, ..act(&with(Carry::None, true), 2.0) }),
                    ("tote", with(Carry::Tote, false), Act { pace: 1.0, phase: 0.6, ..act(&with(Carry::Tote, false), 2.0) }),
                    ("briefcase", with(Carry::Briefcase, false), act(&with(Carry::Briefcase, false), 2.0)),
                    ("backpack", with(Carry::Backpack, false), act(&with(Carry::Backpack, false), 2.0)),
                    ("shoulder bag", with(Carry::ShoulderBag, false), act(&with(Carry::ShoulderBag, false), 2.0)),
                    ("bench", sat(Stance::Bench), act(&sat(Stance::Bench), 2.0)),
                    ("ground", sat(Stance::Ground), act(&sat(Stance::Ground), 2.0)),
                    ("ride", ride, Act { phase: 0.1, ..act(&ride, 2.0) }),
                    ("wheel", k, Act { doing: Doing::Drive(Wheel::default()), ..act(&k, 2.0) }),
                ];
                for (name, key, a) in list {
                    o.put(row, name, &person::posed(&key, level, &a), st);
                }
            }
        }
        "crowd" => {
            for i in 0..24u64 {
                let age = [24u8, 41, 33, 68, 9, 52, 29, 77, 15, 38, 46, 21][(i % 12) as usize];
                let class = Tier::ALL[(i % 3) as usize];
                let (mut k, st) = someone(900 + i * 37, age, class);
                k.extras = near_extras(&k.base, 900 + i * 37, age, false);
                o.put((i / 12) as u32, &format!("{age}"), &person::posed(&k, level, &Act { time: i as f32 * 13.0, ..person::act_of(&k, i as u32 * 7) }), st);
            }
        }
        "ages" => {
            for (row, woman) in [(0u32, true), (1, false)] {
                for age in [3u8, 6, 9, 12, 15, 18, 25, 35, 45, 55, 65, 75, 85] {
                    let (seed, (k, st)) = find(woman, 11, age);
                    o.put(row, &format!("{age}"), &person::posed(&k, level, &person::act_of(&k, seed as u32)), st);
                }
            }
        }
        "faces" => {
            for i in 0..24u64 {
                let age = [24u8, 41, 33, 68, 9, 52, 29, 77, 15, 38, 46, 21][(i % 12) as usize];
                let (k, _) = someone(900 + i * 37, age, Tier::Mid);
                let rig = Look::rig_of(&k.base, k.extras.hood_up);
                let mut m = person::mesh(&k, level);
                // Only the head's corner of the mesh is wanted: put the head
                // at the origin.
                let c = rig.joint[4] + Vec3::new(0.02, 0.06, 0.0);
                for p in &mut m.positions {
                    *p = (Vec3::from(*p) - c).into();
                }
                o.put((i / 8) as u32, &format!("{age}"), &m, 1.0);
            }
        }
        "far" => {
            for i in 0..24u64 {
                let age = [24u8, 41, 33, 68, 9, 52, 29, 77, 15, 38, 46, 21][(i % 12) as usize];
                let look = Appearance::of_seed(900 + i * 37, age, Tier::Mid);
                let mut k = if i % 9 == 8 { tourist_key(&look, age, Tier::Mid) } else { person_key(&look, age, Tier::Mid, i % 8 == 5) };
                if !k.ride {
                    k.stance = [Stance::Up, Stance::Up, Stance::Up, Stance::Bench, Stance::Up, Stance::Up, Stance::Ground, Stance::Up][(i % 8) as usize];
                }
                if i == 22 {
                    k.duty = Duty::Swim;
                }
                o.put((i / 12) as u32, &format!("{age}"), &person_mesh(&k), look.stature(age));
            }
        }
        // Every kind of motorcycle and scooter up close with somebody on it;
        // or as it is drawn further off, with its painted rider.
        "motorbike" | "motorbike-near" => {
            use nd_procgen::vehicles::{bike_model, vehicle_mesh_near, BikeKind, NearDetail};
            let pal = nd_procgen::Palette::default();
            for (i, kind) in BikeKind::ALL.into_iter().enumerate() {
                let (_, (who, st)) = find(i % 3 == 1, 60 + i as u64 * 211, [24u8, 33, 45, 29, 38, 52, 22, 27][i]);
                let v = vehicle_mesh_near(&bike_model(kind), &pal, if what == "motorbike" { NearDetail::Close } else { NearDetail::Near }).unwrap();
                let mut m = v.body_with_wheels();
                m.append(&v.lights);
                if let Some(on) = &v.astride {
                    let mut rider = person::astride(&who, st, on);
                    println!("{}: {} triangles on it, seat {:.3}, {on:?}", kind.label(), rider.indices.len() / 3, on.seat.y);
                    rider.aux.clear();
                    rider.tangents.clear();
                    m.append(&rider);
                }
                // (The alpha of paint is not how much sky there is.)
                m.colors.iter_mut().for_each(|c| c[3] = 1.0);
                o.put((i / 4) as u32, kind.label(), &m, 1.0);
            }
        }
        "helmet" => {
            use nd_procgen::vehicles::{bike_model, vehicle_mesh_near, BikeKind, NearDetail};
            let pal = nd_procgen::Palette::default();
            for i in 0..16u64 {
                let on = vehicle_mesh_near(&bike_model(BikeKind::ALL[(i % 8) as usize]), &pal, NearDetail::Close).unwrap().astride.unwrap();
                let (mut k, st) = someone(700 + i * 53, 18 + (i * 5) as u8, Tier::ALL[(i % 3) as usize]);
                k.face = (i as u32 % 4) * 7;
                let mut m = person::astride(&k, st, &on);
                let top = m.positions.iter().map(|p| Vec3::from(*p)).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
                for p in &mut m.positions {
                    *p = (Vec3::from(*p) - top + Vec3::Y * 0.13).into();
                }
                o.put((i / 8) as u32, "helmet", &m, 1.0);
            }
        }
        _ => {
            for (row, woman) in [(0u32, true), (1, false)] {
                for i in 0..6 {
                    let (_, (k, st)) = find(woman, 3 + i * 100, if i == 5 { 8 } else { 30 });
                    let base = PersonKey { ride: true, bike: nd_procgen::people::bike_fit(st * 1.76, if i == 5 { 8 } else { 30 }, st), ..k.base };
                    let key = NearKey { base, ..k };
                    o.put(row, &format!("{i}"), &person::posed(&key, level, &Act { phase: i as f32 / 6.0, ..person::act_of(&key, 5) }), st);
                }
            }
        }
    }
}
