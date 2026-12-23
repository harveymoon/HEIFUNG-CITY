//! [r44-tick] A sampling profiler for the tick (Windows only): where the
//! thread that ticks a saved city is, about a thousand times a second.
//! `-- <save.ron> <skip ticks> <ticks> <out file>`: the stacks, counted.
#![allow(non_snake_case, clippy::all)]
use nd_minds::{HybridMind, MockBackend};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

type H = *mut c_void;
#[link(name = "kernel32")]
extern "system" {
    fn OpenThread(a: u32, i: i32, id: u32) -> H;
    fn GetCurrentThreadId() -> u32;
    fn GetCurrentProcess() -> H;
    fn SuspendThread(h: H) -> u32;
    fn ResumeThread(h: H) -> u32;
    fn GetThreadContext(h: H, c: *mut Ctx) -> i32;
    fn RtlLookupFunctionEntry(pc: u64, base: *mut u64, hist: *mut c_void) -> *mut c_void;
    fn RtlVirtualUnwind(t: u32, base: u64, pc: u64, f: *mut c_void, c: *mut Ctx, hd: *mut *mut c_void, ef: *mut u64, p: *mut c_void) -> *mut c_void;
}
#[link(name = "dbghelp")]
extern "system" {
    fn SymInitialize(p: H, path: *const u8, inv: i32) -> i32;
    fn SymSetOptions(o: u32) -> u32;
    fn SymFromAddr(p: H, a: u64, d: *mut u64, s: *mut Sym) -> i32;
    fn SymGetLineFromAddr64(p: H, a: u64, d: *mut u32, l: *mut Line) -> i32;
}
#[repr(C, align(16))]
#[derive(Clone)]
struct Ctx([u8; 1232]);
#[repr(C)]
struct Sym { size: u32, ty: u32, res: [u64; 2], index: u32, sz: u32, base: u64, flags: u32, _p: u32, value: u64, addr: u64, reg: u32, scope: u32, tag: u32, len: u32, max: u32, name: [u8; 1024] }
#[repr(C)]
struct Line { size: u32, key: *mut c_void, line: u32, file: *const i8, addr: u64 }

const DEPTH: usize = 60;
static ON: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

fn rd(c: &Ctx, off: usize) -> u64 { u64::from_le_bytes(c.0[off..off + 8].try_into().unwrap()) }

fn sampler(tid: u32) -> Vec<[u64; DEPTH]> {
    let mut out: Vec<[u64; DEPTH]> = Vec::with_capacity(400_000);
    unsafe {
        let h = OpenThread(0x0002 | 0x0008 | 0x0040, 0, tid);
        while !STOP.load(Ordering::Relaxed) {
            let t = std::time::Instant::now();
            while t.elapsed().as_micros() < 900 { std::thread::yield_now(); }
            if !ON.load(Ordering::Relaxed) || out.len() == out.capacity() { continue; }
            let mut c = Ctx([0; 1232]);
            c.0[48..52].copy_from_slice(&0x0010_000Bu32.to_le_bytes());
            let mut st = [0u64; DEPTH];
            SuspendThread(h);
            if GetThreadContext(h, &mut c) != 0 {
                for k in 0..DEPTH {
                    let pc = rd(&c, 248);
                    if pc == 0 { break; }
                    st[k] = pc;
                    let mut base = 0u64;
                    let f = RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut());
                    if f.is_null() {
                        let rsp = rd(&c, 152);
                        let ret = *(rsp as *const u64);
                        c.0[248..256].copy_from_slice(&ret.to_le_bytes());
                        c.0[152..160].copy_from_slice(&(rsp + 8).to_le_bytes());
                    } else {
                        let (mut hd, mut ef) = (std::ptr::null_mut(), 0u64);
                        RtlVirtualUnwind(0, base, pc, f, &mut c, &mut hd, &mut ef, std::ptr::null_mut());
                    }
                }
            }
            ResumeThread(h);
            out.push(st);
        }
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (skip, ticks): (u64, u64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let mut minds = HybridMind::new(Box::new(MockBackend::default()));
    let mut w = nd_sim::World::read_save(&a[1]).expect("load");
    for _ in 0..skip { w.tick(&mut minds); w.drain_events(); }
    let tid = unsafe { GetCurrentThreadId() };
    let s = std::thread::spawn(move || sampler(tid));
    let t = std::time::Instant::now();
    ON.store(true, Ordering::Relaxed);
    for _ in 0..ticks { w.tick(&mut minds); w.drain_events(); }
    ON.store(false, Ordering::Relaxed);
    let secs = t.elapsed().as_secs_f64();
    STOP.store(true, Ordering::Relaxed);
    let samples = s.join().unwrap();
    let p = unsafe { GetCurrentProcess() };
    unsafe { SymSetOptions(0x2 | 0x10); assert!(SymInitialize(p, std::ptr::null(), 1) != 0); }
    let mut names: HashMap<u64, (String, String)> = HashMap::new();
    let mut look = |pc: u64| -> (String, String) {
        names.entry(pc).or_insert_with(|| unsafe {
            let mut s: Sym = std::mem::zeroed();
            (s.size, s.max) = (88, 1000);
            let mut d = 0u64;
            let n = if SymFromAddr(p, pc, &mut d, &mut s) != 0 { std::ffi::CStr::from_ptr(s.name.as_ptr() as *const _).to_string_lossy().into_owned() } else { format!("?{pc:x}") };
            let mut l: Line = std::mem::zeroed();
            l.size = std::mem::size_of::<Line>() as u32;
            let mut d = 0u32;
            let at = if SymGetLineFromAddr64(p, pc, &mut d, &mut l) != 0 { let f = std::ffi::CStr::from_ptr(l.file).to_string_lossy().replace('\\', "/"); format!("{}:{}", f.rsplit("/src/").next().unwrap_or(""), l.line) } else { String::new() };
            (n, at)
        }).clone()
    };
    // One line a stack, innermost first: `name@file:line;name@...`.
    let mut n: HashMap<String, u32> = HashMap::new();
    for st in &samples {
        let l: Vec<String> = st.iter().take_while(|x| **x != 0).enumerate().map(|(k, &pc)| { let f = look(if k == 0 { pc } else { pc - 1 }); format!("{}@{}", f.0, f.1) }).collect();
        *n.entry(l.join(";")).or_default() += 1;
    }
    let mut out = format!("# {ticks} {} {}\n", secs, samples.len());
    for (k, c) in n { out.push_str(&format!("{c} {k}\n")); }
    std::fs::write(&a[4], out).unwrap();
    println!("{ticks} ticks, {:.2} ms each, {} samples", secs * 1000.0 / ticks as f64, samples.len());
}
