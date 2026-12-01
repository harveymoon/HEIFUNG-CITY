//! The download cache. Everything fetched is stored under the cache root,
//! keyed by source id and a path that names the exact request (tile name
//! and byte range, or query), so re-runs never download again.

use std::path::{Path, PathBuf};

/// Default cache root (Harvey approved downloads here).
pub const DEFAULT_ROOT: &str = "Q:/BUILD_CACHE/Heifung_District/worlddata";

#[derive(Clone, Debug)]
pub struct Cache {
    pub root: PathBuf,
}

impl Cache {
    /// `WI_CACHE` if set, else [`DEFAULT_ROOT`].
    pub fn from_env() -> Self {
        let root = std::env::var_os("WI_CACHE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(DEFAULT_ROOT));
        Cache { root }
    }

    pub fn at(root: impl AsRef<Path>) -> Self {
        Cache { root: root.as_ref().to_path_buf() }
    }

    /// Where a cached item lives: `<root>/<source>/<key>`. Keys use `/` and
    /// file-name-safe characters only.
    pub fn path(&self, source: &str, key: &str) -> PathBuf {
        debug_assert!(!key.contains(".."), "cache keys must not climb out");
        self.root.join(source).join(key)
    }

    pub fn get(&self, source: &str, key: &str) -> Option<Vec<u8>> {
        std::fs::read(self.path(source, key)).ok()
    }

    /// Store atomically (write a temp file, then rename).
    pub fn put(&self, source: &str, key: &str, bytes: &[u8]) -> anyhow::Result<PathBuf> {
        let p = self.path(source, key);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = p.with_extension("part");
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &p)?;
        Ok(p)
    }

    /// Bytes `[start, end)` of `url`, from the cache or downloaded once.
    /// Remote files here are immutable releases, so URL + range is the key.
    pub fn range(&self, source: &str, url: &str, start: u64, end: u64) -> anyhow::Result<Vec<u8>> {
        let key = format!("{}/r{}_{}", url_key(url), start, end);
        if let Some(b) = self.get(source, &key) {
            crate::http::count_cache_hit();
            return Ok(b);
        }
        let b = crate::http::get_range(url, start, end)?;
        self.put(source, &key, &b)?;
        Ok(b)
    }

    /// A whole resource (at most `max_bytes`), from the cache or downloaded
    /// once. `key` names it in the cache.
    pub fn whole(&self, source: &str, url: &str, key: &str, max_bytes: u64) -> anyhow::Result<Vec<u8>> {
        if let Some(b) = self.get(source, key) {
            crate::http::count_cache_hit();
            return Ok(b);
        }
        let b = crate::http::get(url, max_bytes)?;
        self.put(source, key, &b)?;
        Ok(b)
    }

    /// Remember that `url` does not exist (e.g. an all-sea Copernicus tile),
    /// so re-runs do not ask again.
    pub fn mark_missing(&self, source: &str, url: &str) -> anyhow::Result<()> {
        self.put(source, &format!("{}/MISSING", url_key(url)), b"")?;
        Ok(())
    }

    pub fn known_missing(&self, source: &str, url: &str) -> bool {
        self.path(source, &format!("{}/MISSING", url_key(url))).exists()
    }
}

/// A cache path for a URL: host and path with unsafe characters replaced.
pub fn url_key(url: &str) -> String {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '/') { c } else { '_' }).collect::<String>().replace("..", "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_then_get() {
        let dir = std::env::temp_dir().join(format!("wi_cache_test_{}", std::process::id()));
        let c = Cache::at(&dir);
        c.put("test", "a/b.bin", b"hello").unwrap();
        assert_eq!(c.get("test", "a/b.bin").as_deref(), Some(&b"hello"[..]));
        assert!(c.get("test", "missing").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn url_keys_are_safe() {
        assert_eq!(url_key("https://a.b/c d/e.tif?x=1"), "a.b/c_d/e.tif_x_1");
        assert!(!url_key("https://a/../b").contains(".."));
    }
}
