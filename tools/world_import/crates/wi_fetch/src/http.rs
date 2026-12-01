//! The one HTTP client.
//! - User-Agent exactly [`USER_AGENT`]; no other identifying headers.
//! - Range requests (`Range: bytes=a-b`) for COGs and zip members. A server
//!   that ignores the range is refused (or cut off after the asked-for
//!   length), so a range read never turns into a whole-file download.
//! - Retry with backoff on 429/5xx and network errors; timeouts.
//! - A polite pace: at most [`MAX_PER_HOST`] requests in flight per host.
//! - Redirects followed by hand (up to 5), keeping the Range header.
//! - Counters ([`stats`]) for the bytes and requests a fetch cost.
//! - `WI_OFFLINE=1` forbids the network: cache misses fail clearly.
//!
//! Callers go through [`crate::cache::Cache`] (`Cache::range`, `Cache::whole`).

use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

/// The only User-Agent the tool sends.
pub const USER_AGENT: &str = "heifung-world-import/0.1";
/// Requests in flight per host.
pub const MAX_PER_HOST: usize = 4;
const RETRIES: u32 = 4;

/// A failure the caller may want to treat specially.
#[derive(Debug)]
pub enum HttpError {
    /// 404 or 410: the resource does not exist. (Not 403: a server that
    /// answers "forbidden" may only be throttling or having a bad day, and a
    /// tile marked missing would turn land into sea for good. The buckets
    /// read here are listable, so a missing tile is a real 404.)
    NotFound(String),
    /// Anything else, after the retries.
    Failed(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::NotFound(u) => write!(f, "not found: {u}"),
            HttpError::Failed(m) => write!(f, "{m}"),
        }
    }
}
impl std::error::Error for HttpError {}

/// True if `e` (anywhere in its chain) is a [`HttpError::NotFound`].
pub fn is_not_found(e: &anyhow::Error) -> bool {
    e.chain().any(|c| matches!(c.downcast_ref::<HttpError>(), Some(HttpError::NotFound(_))))
}

static BYTES: AtomicU64 = AtomicU64::new(0);
static REQUESTS: AtomicU64 = AtomicU64::new(0);
static CACHE_HITS: AtomicU64 = AtomicU64::new(0);

/// Network use since the program started (or the last [`reset_stats`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Body bytes received.
    pub bytes: u64,
    /// HTTP requests sent (each redirect hop counts).
    pub requests: u64,
    /// Reads answered from the cache.
    pub cache_hits: u64,
}

pub fn stats() -> Stats {
    Stats { bytes: BYTES.load(Ordering::Relaxed), requests: REQUESTS.load(Ordering::Relaxed), cache_hits: CACHE_HITS.load(Ordering::Relaxed) }
}

pub fn reset_stats() {
    BYTES.store(0, Ordering::Relaxed);
    REQUESTS.store(0, Ordering::Relaxed);
    CACHE_HITS.store(0, Ordering::Relaxed);
}

pub(crate) fn count_cache_hit() {
    CACHE_HITS.fetch_add(1, Ordering::Relaxed);
}

static FORBIDDEN: AtomicU64 = AtomicU64::new(0);

/// `WI_OFFLINE=1`: no network at all (tests, offline runs). Also while a
/// [`forbid_network`] guard is alive.
pub fn offline() -> bool {
    FORBIDDEN.load(Ordering::Relaxed) > 0 || std::env::var_os("WI_OFFLINE").is_some_and(|v| v != "0" && !v.is_empty())
}

/// While the returned guard lives, every request in this process fails as
/// if `WI_OFFLINE=1` were set: what the cache has is read, nothing is
/// downloaded. Used to ask what a fetch would cost (`ledger::probe`); do
/// not run a real fetch on another thread at the same time.
pub fn forbid_network() -> NetworkForbidden {
    FORBIDDEN.fetch_add(1, Ordering::Relaxed);
    NetworkForbidden(())
}

pub struct NetworkForbidden(());

impl Drop for NetworkForbidden {
    fn drop(&mut self) {
        FORBIDDEN.fetch_sub(1, Ordering::Relaxed);
    }
}

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| ureq::AgentBuilder::new().user_agent(USER_AGENT).timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(90)).redirects(0).build())
}

/// Per-host slots: a small counting semaphore per host.
struct Slots {
    busy: Mutex<HashMap<String, usize>>,
    cv: Condvar,
}

fn slots() -> &'static Slots {
    static S: OnceLock<Slots> = OnceLock::new();
    S.get_or_init(|| Slots { busy: Mutex::new(HashMap::new()), cv: Condvar::new() })
}

struct SlotGuard(String);

fn host_of(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_string()
}

fn take_slot(url: &str) -> SlotGuard {
    let host = host_of(url);
    let s = slots();
    let mut busy = s.busy.lock().unwrap_or_else(|e| e.into_inner());
    while *busy.get(&host).unwrap_or(&0) >= MAX_PER_HOST {
        busy = s.cv.wait(busy).unwrap_or_else(|e| e.into_inner());
    }
    *busy.entry(host.clone()).or_default() += 1;
    SlotGuard(host)
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        let s = slots();
        if let Ok(mut busy) = s.busy.lock() {
            if let Some(n) = busy.get_mut(&self.0) {
                *n = n.saturating_sub(1);
            }
        }
        s.cv.notify_all();
    }
}

/// One GET with retries and redirects. `range` is `[start, end)`; `limit`
/// caps the body bytes read.
fn request(url: &str, range: Option<(u64, u64)>, limit: u64) -> anyhow::Result<Vec<u8>> {
    request_with(url, range, limit, RETRIES, None)
}

/// [`request`] with its own number of retries and, when `pause` is given,
/// that wait before each retry instead of the short back-off.
fn request_with(url: &str, range: Option<(u64, u64)>, limit: u64, retries: u32, pause: Option<Duration>) -> anyhow::Result<Vec<u8>> {
    if offline() {
        anyhow::bail!("offline (WI_OFFLINE is set) and not in the cache: {url}");
    }
    let _slot = take_slot(url);
    let mut last_err = String::new();
    for attempt in 0..=retries {
        if attempt > 0 {
            std::thread::sleep(pause.unwrap_or(Duration::from_millis(500 << (attempt - 1))));
        }
        let mut target = url.to_string();
        let mut hops = 0;
        let result: Result<Vec<u8>, String> = loop {
            let mut req = agent().get(&target);
            if let Some((a, b)) = range {
                req = req.set("Range", &format!("bytes={}-{}", a, b - 1));
            }
            REQUESTS.fetch_add(1, Ordering::Relaxed);
            match req.call() {
                Ok(resp) if (300..400).contains(&resp.status()) => {
                    let Some(loc) = resp.header("location") else { break Err(format!("redirect without a Location from {target}")) };
                    target = if loc.starts_with("http") { loc.to_string() } else { join_url(&target, loc) };
                    hops += 1;
                    if hops > 5 {
                        break Err(format!("too many redirects for {url}"));
                    }
                }
                Ok(resp) => {
                    if let Some((a, _)) = range {
                        // A server that ignores the range sends the whole file:
                        // fine to read the head of it, never anything else.
                        if resp.status() != 206 && a != 0 {
                            return Err(HttpError::Failed(format!("server ignored the byte range for {url} (status {})", resp.status())).into());
                        }
                    }
                    let mut buf = Vec::new();
                    match resp.into_reader().take(limit).read_to_end(&mut buf) {
                        Ok(_) => {
                            BYTES.fetch_add(buf.len() as u64, Ordering::Relaxed);
                            break Ok(buf);
                        }
                        Err(e) => break Err(format!("reading {url}: {e}")),
                    }
                }
                Err(ureq::Error::Status(code, _)) if is_missing_status(code) => {
                    return Err(HttpError::NotFound(url.to_string()).into());
                }
                Err(ureq::Error::Status(code, _)) if is_retry_status(code) => break Err(format!("HTTP {code} from {}", host_of(&target))),
                Err(ureq::Error::Status(code, _)) => return Err(HttpError::Failed(format!("HTTP {code} from {url}")).into()),
                Err(e) => break Err(format!("network error for {url}: {e}")),
            }
        };
        match result {
            Ok(b) => return Ok(b),
            Err(e) => last_err = e,
        }
    }
    Err(HttpError::Failed(format!("{last_err} (gave up after {retries} retries)")).into())
}

/// Statuses that mean "this file does not exist" (cached as missing).
pub fn is_missing_status(code: u16) -> bool {
    code == 404 || code == 410
}

/// Statuses worth another try: throttling, server trouble, and 403 (often
/// temporary: rate limits, a clock skew, a proxy). After the retries the
/// fetch fails with an error; nothing is remembered.
pub fn is_retry_status(code: u16) -> bool {
    code == 403 || code == 408 || code == 429 || code >= 500
}

fn join_url(base: &str, loc: &str) -> String {
    if let Some(rest) = loc.strip_prefix('/') {
        let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
        let host_end = base[scheme_end..].find('/').map(|i| i + scheme_end).unwrap_or(base.len());
        format!("{}/{}", &base[..host_end], rest)
    } else {
        let dir = base.rfind('/').map(|i| &base[..=i]).unwrap_or(base);
        format!("{dir}{loc}")
    }
}

/// Fetch bytes `[start, end)` of a URL, uncached (use `Cache::range`).
/// Returns fewer bytes only when the file ends inside the range.
pub fn get_range(url: &str, start: u64, end: u64) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(end > start, "empty range");
    let b = request(url, Some((start, end)), end - start)?;
    // Shorter only when the file ends inside the range (the server clips it).
    anyhow::ensure!(!b.is_empty(), "empty read from {url} at {start}");
    Ok(b)
}

/// Fetch a whole resource, refusing anything over `max_bytes`, uncached
/// (use `Cache::whole`).
pub fn get(url: &str, max_bytes: u64) -> anyhow::Result<Vec<u8>> {
    let b = request(url, None, max_bytes + 1)?;
    anyhow::ensure!((b.len() as u64) <= max_bytes, "{url} is larger than the {max_bytes} bytes allowed");
    Ok(b)
}

/// Like [`get`] for a shared community server: one request, and after an
/// error such as "too many requests" one more try after `pause` (the
/// Overpass API asks for 30 s).
pub fn get_politely(url: &str, max_bytes: u64, pause: Duration) -> anyhow::Result<Vec<u8>> {
    let b = request_with(url, None, max_bytes + 1, 1, Some(pause))?;
    anyhow::ensure!((b.len() as u64) <= max_bytes, "{} sent more than the {max_bytes} bytes allowed", host_of(url));
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_relative_redirects() {
        assert_eq!(join_url("https://a.b/x/y?z", "/q/r"), "https://a.b/q/r");
        assert_eq!(join_url("https://a.b/x/y", "w"), "https://a.b/x/w");
    }

    #[test]
    fn only_404_and_410_mean_missing() {
        assert!(is_missing_status(404) && is_missing_status(410));
        // A 403 is retried and then fails; it never marks a tile missing.
        assert!(!is_missing_status(403) && is_retry_status(403));
        assert!(is_retry_status(429) && is_retry_status(503) && !is_retry_status(404) && !is_retry_status(400));
    }

    #[test]
    fn host_parse() {
        assert_eq!(host_of("https://copernicus-dem-30m.s3.amazonaws.com/a/b.tif"), "copernicus-dem-30m.s3.amazonaws.com");
    }
}
