//! [r38-edit] Work shared out over a few scoped threads, the answers taken
//! in the items' order: the same answers as one after another, so the
//! simulation stays deterministic whatever the machine. Only for work that
//! reads shared state and changes nothing.

use std::cell::Cell;
use std::sync::{Arc, Mutex};

thread_local! {
    static CAUGHT: Cell<bool> = const { Cell::new(false) };
}

/// [r39-crash] Somebody takes care of a panic on this thread: whoever waits
/// for its answer does without it, or catches the panic passed on to it. The
/// game's panic hook (`nd_app::crash`) logs such a panic but does not count
/// it as the game going down.
pub fn caught() -> bool {
    CAUGHT.with(Cell::get)
}

/// Say whether a panic on this thread is taken care of ([`caught`]); returns
/// what it was.
pub fn set_caught(on: bool) -> bool {
    CAUGHT.with(|c| c.replace(on))
}

/// `f` for a thread whose panic the one waiting for it handles ([`caught`]).
pub fn survivable<R>(f: impl FnOnce() -> R) -> impl FnOnce() -> R {
    move || {
        set_caught(true);
        f()
    }
}

/// [r39-crash] `f` as a helper thread of this one runs it: a panic there is
/// passed on to this thread ([`join`]), so it is taken care of if one here
/// would be; and the work it counts (`crate::work`) comes back with its
/// answer, to be added to this thread's.
pub(crate) fn helper<R>(f: impl FnOnce() -> R) -> impl FnOnce() -> (R, crate::work::Tally) {
    let caught = caught();
    move || {
        set_caught(caught);
        let r = f();
        (r, crate::work::tally())
    }
}

/// The answer of a [`helper`], its panic passed on, its work counted here.
fn join<R>(done: std::thread::Result<(R, crate::work::Tally)>) -> R {
    let (r, counted) = done.unwrap_or_else(|e| std::panic::resume_unwind(e));
    crate::work::add_tally(counted);
    r
}

/// Stack of a helper thread (the geometry code recurses), and of one that
/// does a whole step.
const STACK: usize = 16 << 20;
const BIG_STACK: usize = 64 << 20;

/// How many threads to use, at most `max`.
fn threads(max: usize) -> usize {
    std::thread::available_parallelism().map_or(1, |x| x.get()).clamp(1, max.max(1))
}

/// `f` of each of `items`, on up to `max` threads, each taking the next
/// item as it is done with one (for few items of very uneven cost); the
/// answers in the items' order.
pub fn each<T: Sync, R: Send>(items: &[T], max: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = threads(max).min(items.len());
    if n <= 1 {
        return items.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let take = |_: &[usize]| {
        let mut out = Vec::new();
        loop {
            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let Some(x) = items.get(k) else { return out };
            out.push((k, f(x)));
        }
    };
    let mut out = runs(&vec![0usize; n], n, 1, take);
    out.sort_by_key(|(k, _)| *k);
    out.into_iter().map(|(_, r)| r).collect()
}

/// `f` of runs of `items`, on up to `max` threads (this one included) with
/// at least `least` items a run, the answers joined in order. `f` answers a
/// run with any number of things (a filter, a map).
pub fn runs<T: Sync, R: Send>(items: &[T], max: usize, least: usize, f: impl Fn(&[T]) -> Vec<R> + Sync) -> Vec<R> {
    let n = threads(max).min(items.len() / least.max(1));
    if n <= 1 {
        return f(items);
    }
    let len = items.len().div_ceil(n);
    let f = &f;
    std::thread::scope(|s| {
        let mut parts = items.chunks(len);
        let here = parts.next().unwrap_or(&[]);
        let jobs: Vec<_> = parts.map(|p| (p, std::thread::Builder::new().name("nd-run".into()).stack_size(STACK).spawn_scoped(s, helper(move || f(p))))).collect();
        let mut out = f(here);
        for (p, job) in jobs {
            out.extend(match job {
                Ok(j) => join(j.join()),
                // No thread to be had: done here.
                Err(_) => f(p),
            });
        }
        out
    })
}

/// `a` on a thread beside `b` on this one.
pub fn beside<A: Send, B>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B) -> (A, B) {
    // (Held here too: with no thread to be had it is done on this one.)
    let a = Mutex::new(Some(a));
    let run = || a.lock().ok().and_then(|mut a| a.take()).map(|a| a());
    std::thread::scope(|s| {
        let job = std::thread::Builder::new().name("nd-beside".into()).stack_size(BIG_STACK).spawn_scoped(s, helper(run));
        let b = b();
        let done = match job {
            Ok(j) => join(j.join()),
            Err(_) => run(),
        };
        (done.expect("taken once"), b)
    })
}

/// Work started ahead on a thread of its own, its answer taken later.
pub struct Ahead<T>(Arc<dyn Fn() -> T + Send + Sync>, Option<std::thread::JoinHandle<(T, crate::work::Tally)>>);

/// Start `f` now, to `take` later (it holds all it reads).
pub fn ahead<T: Send + 'static>(f: impl Fn() -> T + Send + Sync + 'static) -> Ahead<T> {
    let f: Arc<dyn Fn() -> T + Send + Sync> = Arc::new(f);
    let run = Arc::clone(&f);
    Ahead(f, std::thread::Builder::new().name("nd-ahead".into()).stack_size(BIG_STACK).spawn(helper(move || run())).ok())
}

impl<T> Ahead<T> {
    /// The answer, waiting for it if need be.
    pub fn take(self) -> T {
        match self.1 {
            Some(job) => join(job.join()),
            None => (self.0)(),
        }
    }
}

/// Free a big value on a thread of its own: freeing a city takes tens of
/// ms.
pub fn drop_aside<T: Send + 'static>(v: T) {
    // (No thread to be had: the closure, and `v` with it, is dropped here.)
    let _ = std::thread::Builder::new().name("nd-drop".into()).spawn(move || drop(v));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r39-crash] What a helper's panic counts as follows the thread that
    /// waits for it, and the work a helper counts is counted there.
    #[test]
    fn a_helper_stands_for_the_thread_it_works_for() {
        let items = [0u8; 64];
        let seen = || runs(&items, 4, 1, |p| p.iter().map(|_| caught()).collect::<Vec<_>>()).into_iter().chain([beside(caught, || ()).0, ahead(caught).take()]).collect::<Vec<bool>>();
        assert!(seen().iter().all(|c| !c), "nobody catches here");
        let was = set_caught(true);
        assert!(seen().iter().all(|c| *c), "caught here, so caught there");
        set_caught(was);
        assert!(std::thread::spawn(survivable(caught)).join().unwrap());

        crate::work::enable(true);
        let _ = crate::work::take();
        let one = |p: &[u8]| {
            crate::work!("par_test", p.len());
            Vec::<u8>::new()
        };
        runs(&items, 4, 1, one);
        beside(|| one(&items), || one(&items));
        ahead(move || one(&items)).take();
        assert_eq!(crate::work::take().get("par_test"), Some(&256), "64 each: runs, both sides of beside, ahead");
    }

    #[test]
    fn runs_answers_in_order_whatever_the_threads() {
        let few: Vec<u32> = (0..23).collect();
        for max in [1, 3, 8, 64] {
            assert_eq!(super::each(&few, max, |x| x * 3), few.iter().map(|x| x * 3).collect::<Vec<_>>());
        }
        let v: Vec<u32> = (0..1000).collect();
        let odd = |p: &[u32]| p.iter().filter(|x| **x % 3 == 1).map(|x| x * 2).collect::<Vec<_>>();
        for max in [1, 2, 7, 64] {
            assert_eq!(super::runs(&v, max, 10, odd), odd(&v), "{max} threads");
        }
        assert!(super::runs(&[] as &[u32], 4, 1, odd).is_empty());
        assert_eq!(super::beside(|| 3, || 4), (3, 4));
        assert_eq!(super::ahead(|| 5).take(), 5);
    }
}
