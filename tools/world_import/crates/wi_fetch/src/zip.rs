//! Read single members of a zip archive through a [`ByteSource`], so a
//! remote zip (the Koppen maps) costs only its directory and the member we
//! need. Stored and deflated members, zip64 included.

use crate::cog::ByteSource;
use std::io::Read;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub compressed: u64,
    pub size: u64,
    pub local_offset: u64,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

/// The central directory of a zip of `len` bytes.
pub fn entries(src: &dyn ByteSource, len: u64) -> anyhow::Result<Vec<Entry>> {
    let tail_len = len.min(65_557 + 20);
    let tail_start = len - tail_len;
    let tail = src.read(tail_start, tail_len)?;
    let eocd = (0..tail.len().saturating_sub(21)).rev().find(|&i| u32le(&tail, i) == 0x0605_4b50).ok_or_else(|| anyhow::anyhow!("{}: no zip end record", src.name()))?;
    let mut cd_size = u32le(&tail, eocd + 12) as u64;
    let mut cd_off = u32le(&tail, eocd + 16) as u64;
    if (cd_off == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF) && eocd >= 20 && u32le(&tail, eocd - 20) == 0x0706_4b50 {
        let z64 = u64le(&tail, eocd - 20 + 8);
        let rec = src.read(z64, 56)?;
        anyhow::ensure!(u32le(&rec, 0) == 0x0606_4b50, "bad zip64 end record");
        cd_size = u64le(&rec, 40);
        cd_off = u64le(&rec, 48);
    }
    let cd = src.read(cd_off, cd_size)?;
    let mut out = Vec::new();
    let mut p = 0usize;
    while p + 46 <= cd.len() && u32le(&cd, p) == 0x0201_4b50 {
        let method = u16le(&cd, p + 10);
        let mut compressed = u32le(&cd, p + 20) as u64;
        let mut size = u32le(&cd, p + 24) as u64;
        let nlen = u16le(&cd, p + 28) as usize;
        let elen = u16le(&cd, p + 30) as usize;
        let clen = u16le(&cd, p + 32) as usize;
        let mut local_offset = u32le(&cd, p + 42) as u64;
        let name = String::from_utf8_lossy(&cd[p + 46..p + 46 + nlen]).into_owned();
        // Zip64 extra field: the 0xFFFFFFFF fields, in order.
        let mut e = p + 46 + nlen;
        let e_end = e + elen;
        while e + 4 <= e_end {
            let (id, sz) = (u16le(&cd, e), u16le(&cd, e + 2) as usize);
            if id == 1 {
                let mut q = e + 4;
                if size == 0xFFFF_FFFF {
                    size = u64le(&cd, q);
                    q += 8;
                }
                if compressed == 0xFFFF_FFFF {
                    compressed = u64le(&cd, q);
                    q += 8;
                }
                if local_offset == 0xFFFF_FFFF {
                    local_offset = u64le(&cd, q);
                }
            }
            e += 4 + sz;
        }
        out.push(Entry { name, method, compressed, size, local_offset });
        p += 46 + nlen + elen + clen;
    }
    Ok(out)
}

/// The uncompressed bytes of one member.
pub fn read_member(src: &dyn ByteSource, e: &Entry) -> anyhow::Result<Vec<u8>> {
    let lh = src.read(e.local_offset, 30)?;
    anyhow::ensure!(u32le(&lh, 0) == 0x0403_4b50, "{}: bad local header for {}", src.name(), e.name);
    let data_at = e.local_offset + 30 + u16le(&lh, 26) as u64 + u16le(&lh, 28) as u64;
    let raw = src.read(data_at, e.compressed)?;
    match e.method {
        0 => Ok(raw),
        8 => {
            let mut out = Vec::with_capacity(e.size as usize);
            flate2::read::DeflateDecoder::new(&raw[..]).read_to_end(&mut out)?;
            anyhow::ensure!(out.len() as u64 == e.size, "{}: {} inflated to {} of {} bytes", src.name(), e.name, out.len(), e.size);
            Ok(out)
        }
        m => anyhow::bail!("{}: zip method {m} not supported ({})", src.name(), e.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cog::MemSource;
    use std::io::Write;

    /// A minimal zip with one deflated and one stored member.
    fn make_zip() -> Vec<u8> {
        let files: [(&str, &[u8], bool); 2] = [("a/one.txt", b"hello hello hello hello", true), ("two.bin", b"\x00\x01\x02", false)];
        let mut z = Vec::new();
        let mut cd = Vec::new();
        for (name, data, deflate) in files {
            let comp = if deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let off = z.len() as u32;
            let method: u16 = if deflate { 8 } else { 0 };
            z.extend(0x0403_4b50u32.to_le_bytes());
            z.extend([20, 0, 0, 0]);
            z.extend(method.to_le_bytes());
            z.extend([0; 8]); // time, date, crc (not checked)
            z.extend((comp.len() as u32).to_le_bytes());
            z.extend((data.len() as u32).to_le_bytes());
            z.extend((name.len() as u16).to_le_bytes());
            z.extend(0u16.to_le_bytes());
            z.extend(name.as_bytes());
            z.extend(&comp);
            cd.extend(0x0201_4b50u32.to_le_bytes());
            cd.extend([20, 0, 20, 0, 0, 0]);
            cd.extend(method.to_le_bytes());
            cd.extend([0; 8]);
            cd.extend((comp.len() as u32).to_le_bytes());
            cd.extend((data.len() as u32).to_le_bytes());
            cd.extend((name.len() as u16).to_le_bytes());
            cd.extend([0; 12]); // extra, comment, disk, int attr, ext attr (4)
            cd.extend(off.to_le_bytes());
            cd.extend(name.as_bytes());
        }
        let cd_off = z.len() as u32;
        z.extend(&cd);
        z.extend(0x0605_4b50u32.to_le_bytes());
        z.extend([0; 4]);
        z.extend(2u16.to_le_bytes());
        z.extend(2u16.to_le_bytes());
        z.extend((cd.len() as u32).to_le_bytes());
        z.extend(cd_off.to_le_bytes());
        z.extend(0u16.to_le_bytes());
        z
    }

    #[test]
    fn reads_members() {
        let z = make_zip();
        let len = z.len() as u64;
        let src = MemSource(z);
        let es = entries(&src, len).unwrap();
        assert_eq!(es.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["a/one.txt", "two.bin"]);
        assert_eq!(read_member(&src, &es[0]).unwrap(), b"hello hello hello hello");
        assert_eq!(read_member(&src, &es[1]).unwrap(), b"\x00\x01\x02");
    }
}
