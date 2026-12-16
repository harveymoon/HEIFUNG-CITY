//! [r38-edit] Work shared out over a few scoped threads, the answers taken
//! in the items' order: the same answers as one after another, so the
//! simulation stays deterministic whatever the machine. Only for work that
//! reads shared state and changes nothing.

/// Stack of a helper thread (the geometry code recurses).
const STACK: usize = 16 << 20;

/// How many threads to use, at most `max`.
fn threads(max: usize) -> usize {
    std::thread::available_parallelism().map_or(1, |x| x.get()).clamp(1, max.max(1))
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
        let jobs: Vec<_> = parts.map(|p| (p, std::thread::Builder::new().name("nd-run".into()).stack_size(STACK).spawn_scoped(s, move || f(p)))).collect();
        let mut out = f(here);
        for (p, job) in jobs {
            out.extend(match job {
                Ok(j) => j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                // No thread to be had: done here.
                Err(_) => f(p),
            });
        }
        out
    })
}

/// `a` on a thread beside `b` on this one.
pub fn beside<A: Send, B>(a: impl Fn() -> A + Sync, b: impl FnOnce() -> B) -> (A, B) {
    let a = &a;
    std::thread::scope(|s| {
        let job = std::thread::Builder::new().name("nd-beside".into()).stack_size(64 << 20).spawn_scoped(s, a);
        let b = b();
        let a = match job {
            Ok(j) => j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
            Err(_) => a(),
        };
        (a, b)
    })
}

/// Free a big value on a thread of its own: freeing a city takes tens of
/// ms.
pub fn drop_aside<T: Send + 'static>(v: T) {
    // (No thread to be had: the closure, and `v` with it, is dropped here.)
    let _ = std::thread::Builder::new().name("nd-drop".into()).spawn(move || drop(v));
}

#[cfg(test)]
mod tests {
    #[test]
    fn runs_answers_in_order_whatever_the_threads() {
        let v: Vec<u32> = (0..1000).collect();
        let odd = |p: &[u32]| p.iter().filter(|x| **x % 3 == 1).map(|x| x * 2).collect::<Vec<_>>();
        for max in [1, 2, 7, 64] {
            assert_eq!(super::runs(&v, max, 10, odd), odd(&v), "{max} threads");
        }
        assert!(super::runs(&[] as &[u32], 4, 1, odd).is_empty());
        assert_eq!(super::beside(|| 3, || 4), (3, 4));
    }
}
