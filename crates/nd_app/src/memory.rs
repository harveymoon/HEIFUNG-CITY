//! [memory] The process's own memory counters, for the remote `memory`
//! command: (working set, peak working set, commit charge) in bytes.

#[cfg(windows)]
pub fn process_memory() -> (usize, usize, usize) {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged: usize,
        quota_paged: usize,
        quota_peak_non_paged: usize,
        quota_non_paged: usize,
        pagefile: usize,
        peak_pagefile: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    // SAFETY: a pseudo-handle for this process and a buffer of the size we say.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    if ok == 0 {
        return (0, 0, 0);
    }
    (c.working_set, c.peak_working_set, c.pagefile)
}

#[cfg(not(windows))]
pub fn process_memory() -> (usize, usize, usize) {
    (0, 0, 0)
}

/// [r39-crash] How much more memory this process may commit, in bytes: the
/// machine's commit limit less what every program has taken (the least of
/// the machine's and the process's own). None where it is not known.
#[cfg(windows)]
pub fn commit_left() -> Option<u64> {
    #[repr(C)]
    #[derive(Default)]
    struct Status {
        length: u32,
        load: u32,
        total_physical: u64,
        free_physical: u64,
        total_commit: u64,
        free_commit: u64,
        total_virtual: u64,
        free_virtual: u64,
        free_extended: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut Status) -> i32;
    }
    let mut s = Status { length: std::mem::size_of::<Status>() as u32, ..Default::default() };
    // SAFETY: a buffer of the size we say.
    (unsafe { GlobalMemoryStatusEx(&mut s) } != 0).then_some(s.free_commit)
}

#[cfg(not(windows))]
pub fn commit_left() -> Option<u64> {
    None
}

const GB: f64 = (1u64 << 30) as f64;
/// What a new city on a real place takes beside the one running (measured
/// 2026-12-16: about 1 GB for a 10.8 km place).
pub const NEW_PLACE: u64 = 3 << 29;

/// [r39-crash] Refuse to bring in a city there is no memory for: running out
/// half way ends the game (a failed allocation cannot be caught, and the
/// graphics driver loses the device), and the running city with it.
pub fn room_for(what: &str, need: u64) -> Result<(), String> {
    match commit_left() {
        Some(left) => enough(what, need, left),
        None => Ok(()),
    }
}

fn enough(what: &str, need: u64, left: u64) -> Result<(), String> {
    if left >= need {
        return Ok(());
    }
    Err(format!("not enough memory for {what}: about {:.1} GB more is needed and the computer has {:.1} GB left. Close other programs and try again; the running city goes on", need as f64 / GB, left as f64 / GB))
}

/// [r39-crash] What loading the save at `path` takes beside what the game
/// has now, judged low (a refusal should be sure). Measured 2026-12-16: the
/// game with an 88 MB city in it (440 MB of RON) holds 10 GB, with an empty
/// one 2.7 GB; a city taking the place of one as big takes little more.
pub fn need_of_save(path: &std::path::Path) -> u64 {
    use std::io::Read;
    let Ok(size) = std::fs::metadata(path).map(|m| m.len()) else { return 0 };
    let mut head = [0u8; 2];
    let packed = std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && nd_sim::world::is_compressed(&head);
    need_of(if packed { size } else { size / 5 }, process_memory().2 as u64)
}

/// [`need_of_save`] for a save of `packed` bytes with `used` in use.
fn need_of(packed: u64, used: u64) -> u64 {
    ((2 << 30) + packed * 70).saturating_sub(used).max(1 << 29)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r39-crash] A load is refused when the memory cannot hold it, and
    /// only then.
    #[test]
    fn a_city_too_big_for_the_memory_left_is_refused() {
        let gb = 1u64 << 30;
        let (dc2, small) = (88 << 20, 5 << 20);
        let need = need_of(dc2, 27 * gb / 10);
        assert!((5 * gb..8 * gb).contains(&need), "{need}");
        assert!(need_of(dc2, 10 * gb) < gb, "one as big is in already");
        assert!(need_of(small, 27 * gb / 10) < gb);
        assert!(enough("DC2", need, 20 * gb).is_ok());
        let e = enough("DC2", need, 3 * gb).unwrap_err();
        assert!(e.contains("DC2") && e.contains("3.0 GB left"), "{e}");
        #[cfg(windows)]
        assert!(commit_left().is_some_and(|b| b > 0));
    }
}

/// [memory] Heap counters with the `heap-count` feature: bytes live, the
/// peak and the biggest single block asked for (all zero without it).
pub fn heap() -> (usize, usize, usize) {
    #[cfg(feature = "heap-count")]
    {
        use std::sync::atomic::Ordering::Relaxed;
        (counting::LIVE.load(Relaxed), counting::PEAK.load(Relaxed), counting::BIGGEST.load(Relaxed))
    }
    #[cfg(not(feature = "heap-count"))]
    {
        (0, 0, 0)
    }
}

/// [memory] The counters behind `heap()`. There is one global allocator
/// (`crash::CrashAlloc`); with the feature on it calls these after each
/// successful allocation, free and reallocation.
#[cfg(feature = "heap-count")]
pub(crate) mod counting {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    pub static LIVE: AtomicUsize = AtomicUsize::new(0);
    pub static PEAK: AtomicUsize = AtomicUsize::new(0);
    pub static BIGGEST: AtomicUsize = AtomicUsize::new(0);

    /// `n` bytes were handed out.
    pub fn alloc(n: usize) {
        let live = LIVE.fetch_add(n, Relaxed) + n;
        PEAK.fetch_max(live, Relaxed);
        BIGGEST.fetch_max(n, Relaxed);
    }

    /// `n` bytes were given back.
    pub fn free(n: usize) {
        LIVE.fetch_sub(n, Relaxed);
    }
}
