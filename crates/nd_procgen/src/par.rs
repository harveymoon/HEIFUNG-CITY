//! [r44-ground] Work shared out over a few threads, the result as if it had
//! been done in order on one.

/// [r38-load] `f` of each of `items`, in order, on up to 8 threads (here when
/// there are fewer than `min`). The threads take the next item as they get
/// free: one big item does not hold up a slice.
pub fn par_map<T: Sync, R: Send>(items: &[T], min: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()).clamp(1, 8).min(items.len());
    if items.len() < min.max(2) || threads <= 1 {
        return items.iter().map(f).collect();
    }
    let (f, next) = (&f, &std::sync::atomic::AtomicUsize::new(0));
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let parts: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(move || {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(t) = items.get(i) else { return mine };
                        mine.push((i, f(t)));
                    }
                })
            })
            .collect();
        parts.into_iter().flat_map(|h| h.join().expect("a drawing thread")).collect()
    });
    out.sort_unstable_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}
