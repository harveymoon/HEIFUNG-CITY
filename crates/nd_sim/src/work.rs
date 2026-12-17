//! [r32-play] Counts of the work the hot passes do (riders looked at for
//! the following gap, venues scored, walk-search steps), for the perf
//! budget test (`tests/perf_budget.rs`) and `examples/perf_probe`.
//! Compiled in only for this crate's unit tests and with the `profile` or
//! `work-counts` feature (the integration tests turn the latter on): in the
//! game [`work!`](crate::work) expands to nothing. Counts
//! of work, not wall time, so a budget on them is not flaky.

#[cfg(any(test, feature = "profile", feature = "work-counts"))]
mod imp {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// [r33-play] Off until a reader turns it on ([`enable`]): the other
    /// integration tests build with the feature (Cargo turns a dev
    /// dependency's features on for them all) but count nothing.
    static ON: AtomicBool = AtomicBool::new(false);

    thread_local! {
        /// [r33-play] A handful of names: a short list looked through by
        /// pointer first (each `work!` site passes the same literal), not
        /// a map updated in the hot loops.
        static COUNTS: RefCell<Vec<(&'static str, u64)>> = const { RefCell::new(Vec::new()) };
    }

    /// Start (or stop) counting, on every thread.
    pub fn enable(on: bool) {
        ON.store(on, Ordering::Relaxed);
    }

    #[inline]
    pub fn add(name: &'static str, n: u64) {
        if !ON.load(Ordering::Relaxed) {
            return;
        }
        COUNTS.with(|t| {
            let mut t = t.borrow_mut();
            match t.iter_mut().find(|(k, _)| std::ptr::eq(*k, name) || *k == name) {
                Some((_, v)) => *v += n,
                None => t.push((name, n)),
            }
        });
    }

    /// Everything counted on this thread since the last call, and reset.
    pub fn take() -> BTreeMap<&'static str, u64> {
        COUNTS.with(|t| {
            let mut out = BTreeMap::new();
            for (k, v) in std::mem::take(&mut *t.borrow_mut()) {
                *out.entry(k).or_insert(0) += v;
            }
            out
        })
    }

    /// [r39-crash] What a helper thread counted ([`tally`]), for the thread
    /// it worked for to add to its own ([`add_tally`]; `crate::par`).
    pub type Tally = Vec<(&'static str, u64)>;

    pub fn tally() -> Tally {
        COUNTS.with(|t| std::mem::take(&mut *t.borrow_mut()))
    }

    pub fn add_tally(t: Tally) {
        for (name, n) in t {
            add(name, n);
        }
    }
}

#[cfg(any(test, feature = "profile", feature = "work-counts"))]
pub use imp::{add, add_tally, enable, take, tally, Tally};

/// Nothing is counted in the game.
#[cfg(not(any(test, feature = "profile", feature = "work-counts")))]
mod none {
    pub type Tally = ();
    pub fn tally() {}
    pub fn add_tally(_: Tally) {}
}

#[cfg(not(any(test, feature = "profile", feature = "work-counts")))]
pub use none::{add_tally, tally, Tally};

/// Count `$n` units of work under `$name` (unit tests, `profile` and
/// `work-counts` only).
#[macro_export]
macro_rules! work {
    ($name:expr, $n:expr) => {{
        #[cfg(any(test, feature = "profile", feature = "work-counts"))]
        $crate::work::add($name, ($n) as u64);
    }};
}
