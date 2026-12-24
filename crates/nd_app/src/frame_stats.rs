//! [r6-perf] Frame times and the sim's share of them, kept for the remote
//! `frame_stats` command: how smooth the game runs (mean, percentiles and
//! the spikes), not just the smoothed FPS the status reports.
//!
//! [r7-sim-thread] A frame's time is the main loop's period, First to First,
//! on the wall clock. Under pipelined rendering the main thread hands each
//! frame to the render thread and waits for the one before, so that is the
//! rate frames reach the screen. `Time<Real>` mixes the render thread's clock
//! (the instant it sends after presenting) with the main thread's when the
//! render has not finished yet, and then reads a steady 15 ms frame as 0 ms
//! followed by 150 ms; r6's numbers were taken while the sim filled the
//! frame (the render always finished first), so they were not affected.

use bevy::prelude::*;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::sim::Sim;

/// Frames kept: half a minute at 60 FPS.
const KEPT: usize = 2048;

/// A slow frame, for the list `frame_stats` gives with the summary.
#[derive(Clone)]
struct Slow {
    ms: f32,
    /// The main thread's schedules, First to Last.
    main_ms: f32,
    ticks: u32,
    events: usize,
    /// `sim_thread::PHASE` bits seen during the frame.
    phases: u32,
    /// The render thread's slowest prepare and draw meanwhile.
    prep_ms: f32,
    draw_ms: f32,
    /// From the end of the last frame's schedules to the extract (waiting
    /// for the render thread to hand its world back), and to this frame.
    wait_ms: f32,
    gap_ms: f32,
    /// The named systems over 2 ms.
    spans: Vec<(&'static str, f32)>,
}

/// The last [`KEPT`] frames: (frame ms, sim ms, ticks run).
#[derive(Resource, Default)]
pub struct FrameStats {
    frames: std::collections::VecDeque<(f32, f32, u32)>,
    /// [r7-sim-thread] The slow frames (over 50 ms), newest last.
    slow: std::collections::VecDeque<Slow>,
    began: Option<std::time::Instant>,
    /// The frame that just ran, filed when the next begins.
    last: Option<(Slow, f32)>,
    /// [r11-adopt-frames] Each named system's time over the window, kept
    /// apart for the frames that took in a batch from the sim thread
    /// (`ticks` > 0) and the rest: frames seen, total ms and the slowest.
    systems: std::collections::HashMap<&'static str, [SysTime; 2]>,
    /// Frames of each kind (batch taken in, not) in the window.
    kinds: [u32; 2],
    /// [r20-photo] GPU (and render-thread CPU) time per render pass over the
    /// window, from Bevy's render diagnostics (`ND_GPU_TIMING=1`).
    gpu: GpuWindow,
}

/// [r20-photo] Each render pass's samples since the window began: path ->
/// (sum ms, samples, max ms); `frames` the per-frame totals of the top-level
/// passes' GPU time (for percentiles).
#[derive(Default)]
struct GpuWindow {
    passes: std::collections::BTreeMap<String, (f64, u32, f32)>,
    frames: Vec<f32>,
    /// The last measurement's time per path, so a value is counted once.
    seen: std::collections::HashMap<String, std::time::Instant>,
}

/// [r11-adopt-frames] A named system's time over the `frame_stats` window.
#[derive(Clone, Copy, Default)]
struct SysTime {
    frames: u32,
    total: f32,
    max: f32,
}

impl FrameStats {
    pub fn reset(&mut self) {
        self.frames.clear();
        self.slow.clear();
        self.systems.clear();
        self.kinds = [0; 2];
        self.gpu.passes.clear();
        self.gpu.frames.clear();
    }

    /// [r11-adopt-frames] File one frame's named systems: `adopted` when it
    /// took in a batch.
    fn add_systems(&mut self, spans: &[(&'static str, f32)], adopted: bool) {
        let k = adopted as usize;
        self.kinds[k] += 1;
        for &(name, ms) in spans {
            let t = &mut self.systems.entry(name).or_default()[k];
            t.frames += 1;
            t.total += ms;
            t.max = t.max.max(ms);
        }
    }

    /// [r11-adopt-frames] The named systems, costliest first: per frame of
    /// each kind (mean over all frames of that kind, whether the system did
    /// anything or not) and the slowest single run.
    fn systems_json(&self) -> Value {
        let mut v: Vec<(&&str, &[SysTime; 2])> = self.systems.iter().collect();
        let per = |t: &SysTime, n: u32| if n == 0 { 0.0 } else { t.total / n as f32 };
        v.sort_by(|a, b| (per(&b.1[1], self.kinds[1]) + per(&b.1[0], self.kinds[0])).total_cmp(&(per(&a.1[1], self.kinds[1]) + per(&a.1[0], self.kinds[0]))));
        let rows: Vec<Value> = v
            .into_iter()
            .map(|(n, t)| json!({ "name": n, "adopt_mean": round(per(&t[1], self.kinds[1])), "adopt_max": round(t[1].max), "other_mean": round(per(&t[0], self.kinds[0])), "other_max": round(t[0].max) }))
            .collect();
        json!({ "adopt_frames": self.kinds[1], "other_frames": self.kinds[0], "by_system": rows })
    }

    /// [r20-photo] The render passes' GPU time: `total_ms` {mean, p50, p95,
    /// p99, max} of each frame's top-level passes summed (nested spans left
    /// out of the sum), and `passes` [{pass, gpu_ms, gpu_max, cpu_ms}] by GPU
    /// time. `enabled` false unless the game was started with
    /// `ND_GPU_TIMING=1` (timestamp queries need DX12 or Vulkan).
    fn gpu_json(&self) -> Value {
        let g = &self.gpu;
        if g.passes.is_empty() {
            return json!({ "enabled": gpu_timing_on(), "frames": 0 });
        }
        let mut rows: Vec<(&String, f32, f32, f32)> = g
            .passes
            .iter()
            .filter(|(k, _)| k.ends_with("/elapsed_gpu"))
            .map(|(k, &(sum, n, max))| {
                let base = k.trim_end_matches("/elapsed_gpu");
                let cpu = g.passes.get(&format!("{base}/elapsed_cpu")).map(|&(s, n, _)| (s / n.max(1) as f64) as f32).unwrap_or(0.0);
                (k, (sum / n.max(1) as f64) as f32, max, cpu)
            })
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut f = g.frames.clone();
        f.sort_by(f32::total_cmp);
        let total = if f.is_empty() {
            json!(null)
        } else {
            let pct = |q: f32| f[((f.len() - 1) as f32 * q) as usize];
            json!({ "frames": f.len(), "mean": round(f.iter().sum::<f32>() / f.len() as f32), "p50": round(pct(0.5)), "p95": round(pct(0.95)), "p99": round(pct(0.99)), "max": round(pct(1.0)) })
        };
        json!({
            "enabled": true,
            "total_ms": total,
            "passes": rows.iter().map(|(k, ms, max, cpu)| json!({ "pass": k.trim_end_matches("/elapsed_gpu"), "gpu_ms": round(*ms), "gpu_max": round(*max), "cpu_ms": round(*cpu) })).collect::<Vec<_>>(),
        })
    }

    /// Mean, percentiles and spike counts of the frames kept.
    pub fn json(&self) -> Value {
        let n = self.frames.len();
        if n == 0 {
            return json!({ "frames": 0 });
        }
        let stats = |mut v: Vec<f32>| {
            v.sort_by(f32::total_cmp);
            let pct = |q: f32| v[((v.len() - 1) as f32 * q) as usize];
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            json!({ "mean": round(mean), "p50": round(pct(0.5)), "p95": round(pct(0.95)), "p99": round(pct(0.99)), "max": round(pct(1.0)) })
        };
        let frame: Vec<f32> = self.frames.iter().map(|f| f.0).collect();
        let sim: Vec<f32> = self.frames.iter().map(|f| f.1).collect();
        let over = |ms: f32| frame.iter().filter(|&&f| f > ms).count();
        let total_s: f32 = frame.iter().sum::<f32>() / 1000.0;
        let ticks: u32 = self.frames.iter().map(|f| f.2).sum();
        json!({
            "frames": n,
            "seconds": round(total_s),
            "fps": round(n as f32 / total_s.max(1e-3)),
            "frame_ms": stats(frame.clone()),
            "sim_ms": stats(sim),
            "over_33ms": over(33.3), "over_50ms": over(50.0), "over_100ms": over(100.0),
            "ticks": ticks, "ticks_per_second": round(ticks as f32 / total_s.max(1e-3)),
            "systems": self.systems_json(),
            "gpu": self.gpu_json(),
            // [r23-fix] Pipelines still to build (the load card waits for none),
            // [r46-trees] and all asked for since the start.
            "pipelines_waiting": crate::load_card::pipelines_waiting(),
            "pipelines": crate::load_card::pipelines(),
            "load_card": load_card_json(),
            "slow": self.slow.iter().map(|l| {
                let phases: Vec<&str> = [(1, "ticking"), (2, "copying"), (4, "freeing")].into_iter().filter(|(b, _)| l.phases & b != 0).map(|(_, n)| n).collect();
                json!({ "ms": round(l.ms), "main_ms": round(l.main_ms), "ticks": l.ticks, "events": l.events, "sim_thread": phases, "render_prep_ms": round(l.prep_ms), "render_draw_ms": round(l.draw_ms), "wait_ms": round(l.wait_ms), "gap_ms": round(l.gap_ms), "systems": l.spans.iter().map(|(n, ms)| format!("{n} {ms:.0}")).collect::<Vec<_>>() })
            }).collect::<Vec<_>>(),
        })
    }
}

/// [r23-fix] The load card: up now, and how long it was up last (s).
fn load_card_json() -> Value {
    let (up, last) = crate::load_card::card_state();
    json!({ "up": up, "last_up_s": round(last) })
}

fn round(x: f32) -> f32 {
    (x * 100.0).round() / 100.0
}

static ENDED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
static WAIT: AtomicU32 = AtomicU32::new(0);
static GAP: AtomicU32 = AtomicU32::new(0);

fn frame_end() {
    if let Ok(mut m) = ENDED.lock() {
        *m = Some(std::time::Instant::now());
    }
}

fn extract_mark() {
    if let Some(t) = ENDED.lock().ok().and_then(|m| *m) {
        put_max(&WAIT, t.elapsed().as_secs_f32() * 1000.0);
    }
}

/// [r7-sim-thread] Time in a few named systems this frame (the costly
/// ones), for the slow-frame list: `let _t = span("name");` at the top.
static SPANS: std::sync::Mutex<Vec<(&'static str, f32)>> = std::sync::Mutex::new(Vec::new());

pub struct Span(&'static str, std::time::Instant);

pub fn span(name: &'static str) -> Span {
    Span(name, std::time::Instant::now())
}

impl Drop for Span {
    fn drop(&mut self) {
        let ms = self.1.elapsed().as_secs_f32() * 1000.0;
        if let Ok(mut v) = SPANS.lock() {
            match v.iter_mut().find(|(n, _)| *n == self.0) {
                Some(e) => e.1 += ms,
                None => v.push((self.0, ms)),
            }
        }
    }
}

/// A frame is filed when the next begins: its time runs First to First.
fn frame_start(mut stats: ResMut<FrameStats>) {
    let now = std::time::Instant::now();
    if let Some(t) = ENDED.lock().ok().and_then(|m| *m) {
        put_max(&GAP, (now - t).as_secs_f32() * 1000.0);
    }
    let dt = stats.began.map_or(0.0, |t| (now - t).as_secs_f32() * 1000.0);
    stats.began = Some(now);
    let Some((mut slow, sim_ms)) = stats.last.take() else { return };
    if dt <= 0.0 {
        return;
    }
    slow.ms = dt;
    slow.gap_ms = take_max(&GAP);
    if dt > 50.0 {
        if stats.slow.len() >= 40 {
            stats.slow.pop_front();
        }
        stats.slow.push_back(slow.clone());
    }
    if stats.frames.len() >= KEPT {
        stats.frames.pop_front();
    }
    stats.frames.push_back((dt, sim_ms, slow.ticks));
}

/// The frame's own figures, at its end.
fn record(sim: Res<Sim>, mut stats: ResMut<FrameStats>) {
    let phases = crate::sim_thread::phases_seen();
    let (prep_ms, draw_ms) = (take_max(&RENDER_PREP), take_max(&RENDER_DRAW));
    let wait_ms = take_max(&WAIT);
    let main_ms = stats.began.map_or(0.0, |t| t.elapsed().as_secs_f32() * 1000.0);
    let mut spans: Vec<(&'static str, f32)> = SPANS.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default();
    stats.add_systems(&spans, sim.ticks_last_frame > 0);
    spans.retain(|s| s.1 > 2.0);
    spans.sort_by(|a, b| b.1.total_cmp(&a.1));
    stats.last = Some((Slow { spans, ms: 0.0, main_ms, ticks: sim.ticks_last_frame, events: sim.events.len(), phases, prep_ms, draw_ms, wait_ms, gap_ms: 0.0 }, sim.tick_ms));
}

/// [r7-sim-thread] The render thread's slowest prepare (extract commands to
/// the draw) and draw (the `Render` set: encoding and submitting) since the
/// main thread last looked, in ms as f32 bits.
static RENDER_PREP: AtomicU32 = AtomicU32::new(0);
static RENDER_DRAW: AtomicU32 = AtomicU32::new(0);
static RENDER_MARK: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

fn take_max(a: &AtomicU32) -> f32 {
    f32::from_bits(a.swap(0, Ordering::Relaxed))
}

fn put_max(a: &AtomicU32, ms: f32) {
    let _ = a.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |old| (ms > f32::from_bits(old)).then_some(ms.to_bits()));
}

fn render_begin() {
    if let Ok(mut m) = RENDER_MARK.lock() {
        *m = Some(std::time::Instant::now());
    }
}

fn render_drawing() {
    if let Ok(mut m) = RENDER_MARK.lock() {
        if let Some(t) = *m {
            put_max(&RENDER_PREP, t.elapsed().as_secs_f32() * 1000.0);
        }
        *m = Some(std::time::Instant::now());
    }
}

fn render_done() {
    if let Ok(m) = RENDER_MARK.lock() {
        if let Some(t) = *m {
            put_max(&RENDER_DRAW, t.elapsed().as_secs_f32() * 1000.0);
        }
    }
}

pub struct FrameStatsPlugin;

impl Plugin for FrameStatsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FrameStats>().add_systems(First, frame_start).add_systems(Last, (record, frame_end.after(record)));
        use bevy::render::{Render, RenderApp, RenderSystems};
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.add_systems(bevy::render::ExtractSchedule, extract_mark);
            r.add_systems(Render, (render_begin.in_set(RenderSystems::ExtractCommands), render_drawing.after(RenderSystems::PrepareBindGroups).before(RenderSystems::Render), render_done.in_set(RenderSystems::Cleanup)));
        }
    }
}

/// [r20-photo] `ND_GPU_TIMING=1` turns on Bevy's render diagnostics.
pub fn gpu_timing_on() -> bool {
    std::env::var("ND_GPU_TIMING").is_ok_and(|v| v == "1")
}

/// [r20-photo] GPU frame time: with `ND_GPU_TIMING=1`, Bevy's
/// `RenderDiagnosticsPlugin` (timestamp queries around each render pass,
/// read back a few frames late) and a system that files each new value into
/// the `frame_stats` window.
pub struct GpuTimingPlugin;

impl Plugin for GpuTimingPlugin {
    fn build(&self, app: &mut App) {
        if !gpu_timing_on() {
            return;
        }
        app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin).add_systems(Last, record_gpu);
    }
}

fn record_gpu(store: Res<bevy::diagnostic::DiagnosticsStore>, mut stats: ResMut<FrameStats>) {
    let g = &mut stats.gpu;
    let mut frame_total = 0.0f32;
    let mut any = false;
    for d in store.iter() {
        let path = d.path().as_str();
        if !path.starts_with("render/") || !(path.ends_with("/elapsed_gpu") || path.ends_with("/elapsed_cpu")) {
            continue;
        }
        let Some(m) = d.measurement() else { continue };
        if g.seen.get(path) == Some(&m.time) {
            continue;
        }
        g.seen.insert(path.to_string(), m.time);
        let v = m.value as f32;
        let e = g.passes.entry(path.to_string()).or_insert((0.0, 0, 0.0));
        e.0 += v as f64;
        e.1 += 1;
        e.2 = e.2.max(v);
        // Top-level passes only ("render/<pass>/elapsed_gpu"): nested spans
        // are inside their parent's time.
        if path.ends_with("/elapsed_gpu") && path.matches('/').count() == 2 {
            frame_total += v;
            any = true;
        }
    }
    if any {
        g.frames.push(frame_total);
        if g.frames.len() > KEPT {
            g.frames.remove(0);
        }
    }
}
