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

    /// Every "this file does not exist" marker in the cache (optionally of
    /// one source), sorted. `wi cache missing` lists them.
    pub fn missing_markers(&self, source: Option<&str>) -> Vec<PathBuf> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.file_name().is_some_and(|n| n == "MISSING") {
                    out.push(p);
                }
            }
        }
        let mut out = Vec::new();
        walk(&source.map(|s| self.root.join(s)).unwrap_or_else(|| self.root.clone()), &mut out);
        out.sort();
        out
    }

    /// Forget the missing markers (so the next fetch asks the server
    /// again); returns how many were removed. `wi cache missing --clear`.
    pub fn clear_missing(&self, source: Option<&str>) -> anyhow::Result<usize> {
        let markers = self.missing_markers(source);
        for p in &markers {
            std::fs::remove_file(p)?;
        }
        Ok(markers.len())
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
    fn missing_markers_can_be_listed_and_cleared() {
        let dir = std::env::temp_dir().join(format!("wi_cache_missing_{}", std::process::id()));
        let c = Cache::at(&dir);
        c.mark_missing("a", "https://x.y/t1.tif").unwrap();
        c.mark_missing("b", "https://x.y/t2.tif").unwrap();
        c.put("a", "x.y/t1.tif/r0_10", b"data").unwrap();
        assert!(c.known_missing("a", "https://x.y/t1.tif"));
        assert_eq!(c.missing_markers(None).len(), 2);
        assert_eq!(c.clear_missing(Some("a")).unwrap(), 1);
        assert!(!c.known_missing("a", "https://x.y/t1.tif") && c.known_missing("b", "https://x.y/t2.tif"));
        // Data next to a marker is kept.
        assert!(c.get("a", "x.y/t1.tif/r0_10").is_some());
        assert_eq!(c.clear_missing(None).unwrap(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn url_keys_are_safe() {
        assert_eq!(url_key("https://a.b/c d/e.tif?x=1"), "a.b/c_d/e.tif_x_1");
        assert!(!url_key("https://a/../b").contains(".."));
    }
}
