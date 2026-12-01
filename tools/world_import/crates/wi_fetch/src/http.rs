//! The HTTP client (stub). Lane wi-fetch picks the crate (`ureq` keeps it
//! light) and implements these. Requirements:
//! - User-Agent exactly [`USER_AGENT`]; no other identifying headers.
//! - Range requests (`Range: bytes=a-b`) for COGs; whole-file GETs only for
//!   small or continent-sized files the plan allows.
//! - Retry with backoff on 429/5xx; at most a few requests in flight per host.
//! - Always through [`crate::cache::Cache`].

/// The only User-Agent the tool sends.
pub const USER_AGENT: &str = "heifung-world-import/0.1";

/// Fetch bytes `[start, end)` of a URL.
pub fn get_range(url: &str, start: u64, end: u64) -> anyhow::Result<Vec<u8>> {
    let _ = (url, start, end);
    anyhow::bail!("http::get_range is not written yet (lane wi-fetch)")
}

/// Fetch a whole (small) resource.
pub fn get(url: &str) -> anyhow::Result<Vec<u8>> {
    let _ = url;
    anyhow::bail!("http::get is not written yet (lane wi-fetch)")
}
