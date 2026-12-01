//! The whole conversion on the synthetic fixture, measured against its
//! known bare ground. `cargo test -p wi_convert --test fixture -- --nocapture`
//! prints the numbers.

use wi_convert::fixture::{self, coast_y, in_built, in_forest, lake, river_x, truth_ground, LAKE_LEVEL_M};
use wi_convert::{convert, ConvertOptions};
use wi_site::{Site, WaterKind};

const SIZE: f64 = 3600.0;

fn run(wbm: bool) -> Site {
    let f = fixture::build(SIZE, wbm);
    convert(&f.area, &f.data, &ConvertOptions::default()).unwrap()
}

fn stats(v: &[f32]) -> (f32, f32, f32) {
    let mut a: Vec<f32> = v.iter().map(|x| x.abs()).collect();
    a.sort_by(|x, y| x.total_cmp(y));
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    let mae = a.iter().sum::<f32>() / a.len() as f32;
    (mean, mae, a[(a.len() as f32 * 0.99) as usize - 1])
}

/// Is (x, y) away from every feature that changes the ground on purpose?
fn plain(x: f64, y: f64, half: f64) -> bool {
    let (lx, ly, lr) = lake(half);
    let near_trib = x > -0.4 * half && x < 0.2 * half && y > 0.1 * half;
    y > coast_y(x, half) + 150.0
        && (x - river_x(y, half)).abs() > 450.0
        && ((x - lx).powi(2) + (y - ly).powi(2)).sqrt() > lr + 300.0
        && !near_trib
        && [(0.0, 0.0), (150.0, 0.0), (-150.0, 0.0), (0.0, 150.0), (0.0, -150.0), (150.0, -150.0)]
            .iter()
            .all(|(dx, dy)| !in_built(x + dx, y + dy, half) && !in_forest(x + dx, y + dy, half))
        && ((x + 0.5 * half).powi(2) + (y - 0.55 * half).powi(2)).sqrt() > 200.0
        && ((x - 0.5 * half).powi(2) + (y - 0.6 * half).powi(2)).sqrt() > 200.0
}

#[test]
fn fixture_conversion_measures_up() {
    for wbm in [false, true] {
        let site = run(wbm);
        let half = SIZE / 2.0;
        let spec = site.height.spec;
        let (mut open, mut forest, mut built, mut garbage, mut void) = (vec![], vec![], vec![], vec![], vec![]);
        for j in 0..spec.ny {
            for i in 0..spec.nx {
                let (x, y) = spec.pos(i, j);
                let k = spec.index(i, j);
                if site.water.data[k] != WaterKind::Land as u8 {
                    continue;
                }
                let e = site.height.data[k] - truth_ground(x, y, half);
                if plain(x, y, half) {
                    open.push(e);
                }
                let interior =
                    in_forest(x, y, half) && in_forest(x - 120.0, y, half) && in_forest(x + 120.0, y, half) && in_forest(x, y - 120.0, half) && in_forest(x, y + 120.0, half);
                if interior && (x - river_x(y, half)).abs() > 450.0 && ((x + 0.5 * half).powi(2) + (y - 0.55 * half).powi(2)).sqrt() > 200.0 {
                    forest.push(e);
                }
                if in_built(x + 60.0, y + 60.0, half) && in_built(x - 60.0, y - 60.0, half) {
                    built.push(e);
                }
                if ((x + 0.5 * half).powi(2) + (y - 0.55 * half).powi(2)).sqrt() < 60.0 {
                    garbage.push(e);
                }
                if ((x - 0.5 * half).powi(2) + (y - 0.6 * half).powi(2)).sqrt() < 50.0 {
                    void.push(e);
                }
            }
        }
        let (om, oa, o99) = stats(&open);
        let (fm, fa, _) = stats(&forest);
        let (bm, ba, b99) = stats(&built);
        let (_, ga, g99) = stats(&garbage);
        let (_, va, _) = stats(&void);
        println!("wbm={wbm}: datum offset {:+.2} m", site.height_info.datum_offset_m);
        println!("  open ground  n={:6} bias {om:+.2} mean|e| {oa:.2} p99 {o99:.2} m", open.len());
        println!("  forest       n={:6} bias {fm:+.2} mean|e| {fa:.2} m (canopy {} m in the DEM)", forest.len(), fixture::CANOPY_M);
        println!("  built-up     n={:6} bias {bm:+.2} mean|e| {ba:.2} p99 {b99:.2} m (buildings 6-25 m)", built.len());
        println!("  error mask   n={:6} mean|e| {ga:.2} p99 {g99:.2} m (garbage +35 m)", garbage.len());
        println!("  void         n={:6} mean|e| {va:.2} m", void.len());
        assert!((site.height_info.datum_offset_m + fixture::GEOID_OFFSET_M).abs() < 0.15, "datum");
        assert!(oa < 0.8 && o99 < 3.0, "open ground");
        assert!(fm.abs() < 2.0 && fa < 2.5, "forest");
        assert!(ba < 3.0 && b99 < 10.0, "built");
        assert!(ga < 4.0, "error mask");
        assert!(va < 3.0, "void");

        // Lake.
        assert_eq!(site.lakes.len(), 1, "{:?}", site.lakes);
        let l = &site.lakes[0];
        let (_, _, lr) = lake(half);
        let true_area = std::f64::consts::PI * lr * lr;
        println!("  lake level {:.2} m (truth {LAKE_LEVEL_M}), area {:.0} m² (truth {true_area:.0}), max depth {:.1} m", l.level_m, l.area_m2, l.max_depth_m);
        assert!((l.level_m - LAKE_LEVEL_M).abs() < 0.5);
        assert!((l.area_m2 as f64 / true_area - 1.0).abs() < 0.1);
        for k in 0..spec.len() {
            if site.lake_id.data[k] == 1 {
                assert!(site.height.data[k] < l.level_m);
            }
        }

        // Rivers fall downstream, beds under surfaces, tributary meets main.
        println!("  rivers {:?}", site.rivers.iter().map(|r| (r.source_id, r.points.len())).collect::<Vec<_>>());
        assert_eq!(site.rivers.len(), 3);
        for r in &site.rivers {
            assert!(r.points.windows(2).all(|w| w[1].surface_m <= w[0].surface_m + 1e-4), "river {} rises", r.source_id);
            assert!(r.points.iter().all(|p| p.bed_m < p.surface_m && p.surface_m >= 0.0));
            let (a, b) = (r.points[0].surface_m, r.points.last().unwrap().surface_m);
            println!("  river {} ({:.0} m wide, {:.0} m³/s): {} points, surface {a:.2} -> {b:.2} m", r.source_id, r.points[0].width_m, r.mean_flow_m3s, r.points.len());
        }
        let main = site.rivers.iter().find(|r| r.source_id == 1002).unwrap();
        let trib = site.rivers.iter().find(|r| r.source_id == 1003).unwrap();
        assert!(trib.points.last().unwrap().surface_m >= main.points[0].surface_m - 0.01);
        let river_cells = site.water.data.iter().filter(|&&w| w == WaterKind::River as u8).count();
        assert!(river_cells > 500, "{river_cells}");

        // Sea: deeper further out, land dry.
        let mut near = vec![];
        let mut far = vec![];
        for j in 0..spec.ny {
            for i in 0..spec.nx {
                let (x, y) = spec.pos(i, j);
                let k = spec.index(i, j);
                if site.water.data[k] == WaterKind::Sea as u8 {
                    let d = coast_y(x, half) - y;
                    if d < 150.0 {
                        near.push(-site.height.data[k]);
                    } else if d > 500.0 {
                        far.push(-site.height.data[k]);
                    }
                } else if site.water.data[k] == WaterKind::Land as u8 {
                    assert!(site.height.data[k] >= 0.3);
                }
            }
        }
        let avg = |v: &Vec<f32>| v.iter().sum::<f32>() / v.len() as f32;
        println!("  sea depth: {:.1} m within 150 m of the shore, {:.1} m beyond 500 m", avg(&near), avg(&far));
        assert!(avg(&near) > 0.4 && avg(&far) > avg(&near) + 2.0);

        let r = wi_convert::checks::check(&site);
        println!("  dry land {:.0}%, dry centre {}, playable {}, raised water {:.2}%", r.dry_share * 100.0, r.dry_centre, r.playable(), r.raised_water_share * 100.0);
        assert!(r.dry_centre && r.dry_share > 0.5);
        assert!(site.far.is_some() && site.sea_floor.is_some());
        println!("  sunshine h/day {:?}", site.climate.sunshine_h.map(|v| (v * 10.0).round() / 10.0));
    }
}

#[test]
fn conversion_is_deterministic_and_round_trips() {
    let a = run(false).to_bytes().unwrap();
    let b = run(false).to_bytes().unwrap();
    assert_eq!(a, b);
    let back = Site::from_bytes(&a).unwrap();
    back.validate().unwrap();
}

#[test]
fn lowest_water_datum_is_ignored_with_sea() {
    // The fixture has sea, so the option must leave local sea level at 0 m.
    let f = fixture::build(SIZE, false);
    let opts = ConvertOptions { datum: wi_convert::Datum::LowestWater, ..Default::default() };
    let s = convert(&f.area, &f.data, &opts).unwrap();
    assert!((s.height_info.datum_offset_m + fixture::GEOID_OFFSET_M).abs() < 0.15);
}

#[test]
fn vertical_scale_scales_everything() {
    let f = fixture::build(SIZE, false);
    let one = convert(&f.area, &f.data, &ConvertOptions::default()).unwrap();
    let two = convert(&f.area, &f.data, &ConvertOptions { vertical_scale: 2.0, ..Default::default() }).unwrap();
    let k = one.height.spec.index(700, 300);
    assert!((two.height.data[k] - 2.0 * one.height.data[k]).abs() < 1e-3);
    assert_eq!(two.height_info.vertical_scale, 2.0);
    assert!((two.lakes[0].level_m - 2.0 * one.lakes[0].level_m).abs() < 1e-4);
}
