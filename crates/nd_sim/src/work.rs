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

    thread_local! {
        static COUNTS: RefCell<BTreeMap<&'static str, u64>> = const { RefCell::new(BTreeMap::new()) };
    }

    pub fn add(name: &'static str, n: u64) {
        COUNTS.with(|t| *t.borrow_mut().entry(name).or_insert(0) += n);
    }

    /// Everything counted on this thread since the last call, and reset.
    pub fn take() -> BTreeMap<&'static str, u64> {
        COUNTS.with(|t| std::mem::take(&mut *t.borrow_mut()))
    }
}

#[cfg(any(test, feature = "profile", feature = "work-counts"))]
pub use imp::{add, take};

/// Count `$n` units of work under `$name` (unit tests, `profile` and
/// `work-counts` only).
#[macro_export]
macro_rules! work {
    ($name:expr, $n:expr) => {{
        #[cfg(any(test, feature = "profile", feature = "work-counts"))]
        $crate::work::add($name, ($n) as u64);
    }};
}
