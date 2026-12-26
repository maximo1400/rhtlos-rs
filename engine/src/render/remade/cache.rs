//! Disposable disk cache for unpacked/relit town grounds (`.rhg`) and town facings (`.rhf`) **[eng]**.
//! Every entry is keyed by art CRCs and format/code version, validated per band or frame on read,
//! published atomically, and pruned oldest-first to stay within [`CACHE_MAX_BYTES`].

use super::Image;
use crate::formats::backdrop::Image565;
use anyhow::{Context, Result, ensure};
use memmap2::Mmap;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

const GROUND_MAGIC: &[u8; 8] = b"RHGRND01";
const FACING_MAGIC: &[u8; 8] = b"RHFAC001";
/// Bump whenever `relight.rs` or `ground.rs` changes pixel output.
const GROUND_VERSION: u32 = 1;
/// Bump whenever `facing.rs` changes pixel output.
const FACING_VERSION: u32 = 1;
/// Total disk budget for cached grounds and facings (1 GiB).
const CACHE_MAX_BYTES: u64 = 1024 * 1024 * 1024;
const TMP_STALE_SECS: u64 = 60;

pub(super) type CacheKey = [u8; 16];

/// Deterministic 128-bit key builder (two independent 64-bit mixers).
pub(super) struct KeyBuilder {
    h0: u64,
    h1: u64,
}

impl KeyBuilder {
    pub(super) fn new(version: u32) -> Self {
        let mut k = Self {
            h0: 0xcbf2_9ce4_8422_2325,
            h1: 0x8422_2325_cbf2_9ce4,
        };
        k.u32(version);
        k.u32(u32::from(cfg!(target_endian = "little")));
        k
    }

    pub(super) fn u32(&mut self, v: u32) {
        self.u64(u64::from(v));
    }

    pub(super) fn i32(&mut self, v: i32) {
        self.u64(v as u32 as u64);
    }

    pub(super) fn u64(&mut self, v: u64) {
        self.h0 = (self.h0 ^ v).wrapping_mul(0x1000_0000_01b3);
        self.h1 = (self.h1.rotate_left(13) ^ v.wrapping_mul(0x9e37_79b9_7f4a_7c15)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }

    pub(super) fn bytes(&mut self, data: &[u8]) {
        self.u64(data.len() as u64);
        self.u32(crc32fast::hash(data));
    }

    /// Hash length plus head, tail, and evenly-spaced 4 KB samples (~192 KB) so compiled-in 20 MB JPEGs
    /// are not faulted wholly into RAM on a warm cache hit, while any re-encode still changes the key.
    pub(super) fn sampled(&mut self, data: &[u8]) {
        const END: usize = 32 * 1024;
        const STEP_LEN: usize = 4096;
        const SAMPLES: usize = 32;
        self.u64(data.len() as u64);
        if data.len() <= 2 * END + SAMPLES * STEP_LEN {
            self.u32(crc32fast::hash(data));
            return;
        }
        let mut h = crc32fast::Hasher::new();
        h.update(&data[..END]);
        h.update(&data[data.len() - END..]);
        let span = data.len() - 2 * END - STEP_LEN;
        for i in 0..SAMPLES {
            let off = END + (span * i) / SAMPLES.max(1);
            h.update(&data[off..off + STEP_LEN]);
        }
        self.u32(h.finalize());
    }

    pub(super) fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    pub(super) fn finish(self) -> CacheKey {
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&self.h0.to_le_bytes());
        out[8..].copy_from_slice(&self.h1.to_le_bytes());
        out
    }
}

fn hex_key(key: &CacheKey) -> String {
    let mut s = String::with_capacity(32);
    for b in key {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Platform cache folder (`$XDG_CACHE_HOME/robinhood/remade-v1`). Disabled in unit tests unless given explicitly.
pub(super) fn root() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    #[cfg(target_os = "windows")]
    let base = absolute("LOCALAPPDATA")?;
    #[cfg(target_os = "macos")]
    let base = absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|p| p.join("Library").join("Caches")))?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|p| p.join(".cache")))?;
    Some(base.join("robinhood").join("remade-v1"))
}

/// Key for a town ground picture: art bytes, overlays, target backdrop, and day `.map` file bytes.
pub(super) fn ground_key(
    name: &str,
    size: (u32, u32),
    jpeg: &[u8],
    things: &[(&str, (usize, usize), &[u8])],
    backdrop: &Image565,
    day_path: Option<&Path>,
) -> Option<CacheKey> {
    let mut k = KeyBuilder::new(GROUND_VERSION);
    k.str(name);
    k.u32(size.0);
    k.u32(size.1);
    k.sampled(jpeg);
    k.u32(things.len() as u32);
    for &(tname, (x, y), tjpeg) in things {
        k.str(tname);
        k.u64(x as u64);
        k.u64(y as u64);
        k.sampled(tjpeg);
    }
    if let Some(day_path) = day_path {
        k.bytes(bytemuck::cast_slice(&backdrop.pixels));
        let day_bytes = fs::read(day_path).ok()?;
        k.bytes(&day_bytes);
    }
    Some(k.finish())
}

/// Key for a mission's town facings; returns `None` when an HD character pack is present so pack edits stay live.
pub(super) fn facing_key(
    ground_key: CacheKey,
    entries: &[(u32, i32, i32, u16, u16, u32, u32, u16, u8)],
) -> Option<CacheKey> {
    if crate::hdpack::default_root().is_some_and(|r| r.join("Characters").is_dir()) {
        return None;
    }
    let mut k = KeyBuilder::new(FACING_VERSION);
    k.bytes(&ground_key);
    k.u32(entries.len() as u32);
    for &(frame, x, y, w, h, off, sz, pal, flags) in entries {
        k.u32(frame);
        k.i32(x);
        k.i32(y);
        k.u32((u32::from(w) << 16) | u32::from(h));
        k.u32(off);
        k.u32(sz);
        k.u32((u32::from(pal) << 8) | u32::from(flags));
    }
    Some(k.finish())
}

fn align64(n: usize) -> usize {
    (n + 63) & !63
}

/// Remove stale temp files and evict oldest cache files until the folder fits within `limit`.
fn enforce_limit(dir: &Path, limit: u64, keep: Option<&Path>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    let mut files: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if path.extension().is_some_and(|e| e == "tmp") {
            if now.duration_since(mtime).unwrap_or_default() > Duration::from_secs(TMP_STALE_SECS) {
                let _ = fs::remove_file(&path);
            }
            continue;
        }
        if path.extension().is_some_and(|e| e == "rhg" || e == "rhf") {
            let len = meta.len();
            total += len;
            files.push((mtime, len, path));
        }
    }
    if total <= limit {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, path) in files {
        if total <= limit {
            break;
        }
        if keep.is_some_and(|k| k == path) {
            continue;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn touch(path: &Path) {
    if let Ok(f) = File::options().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// Memory-mapped cached town ground (1× `half` and 2× `full` RGBA32), validated lazily per band.
pub(super) struct GroundCache {
    mmap: Mmap,
    w: usize,
    h: usize,
    band_rows: usize,
    num_bands: usize,
    half_off: usize,
    full_off: usize,
    half_crcs: Vec<u32>,
    full_crcs: Vec<u32>,
    half_ok: Vec<AtomicBool>,
    full_ok: Vec<AtomicBool>,
}

impl GroundCache {
    pub(super) fn open(key: CacheKey, w: usize, h: usize, band_rows: usize) -> Option<Self> {
        let dir = root()?;
        Self::open_in(&dir, key, w, h, band_rows).ok()
    }

    pub(super) fn open_in(dir: &Path, key: CacheKey, w: usize, h: usize, band_rows: usize) -> Result<Self> {
        let path = dir.join(format!("{}.rhg", hex_key(&key)));
        let file = File::open(&path)?;
        // SAFETY: cache files are published atomically via rename and never modified in place.
        let mmap = unsafe { Mmap::map(&file) }?;
        let num_bands = h.div_ceil(band_rows);
        let half_off = align64(40 + 8 * num_bands);
        let half_bytes = (w / 2) * (h / 2) * 4;
        let full_bytes = w * h * 4;
        let full_off = half_off + half_bytes;
        ensure!(mmap.len() == full_off + full_bytes, "bad cache length");
        ensure!(&mmap[0..8] == GROUND_MAGIC, "bad cache magic");
        ensure!(&mmap[8..24] == &key, "stale cache key");
        let r32 = |off: usize| u32::from_le_bytes(mmap[off..off + 4].try_into().unwrap());
        ensure!(
            r32(24) as usize == w && r32(28) as usize == h && r32(32) as usize == band_rows && r32(36) as usize == num_bands,
            "cache geometry mismatch"
        );
        let mut half_crcs = Vec::with_capacity(num_bands);
        let mut full_crcs = Vec::with_capacity(num_bands);
        for i in 0..num_bands {
            half_crcs.push(r32(40 + 4 * i));
            full_crcs.push(r32(40 + 4 * num_bands + 4 * i));
        }
        touch(&path);
        Ok(Self {
            mmap,
            w,
            h,
            band_rows,
            num_bands,
            half_off,
            full_off,
            half_crcs,
            full_crcs,
            half_ok: (0..num_bands).map(|_| AtomicBool::new(false)).collect(),
            full_ok: (0..num_bands).map(|_| AtomicBool::new(false)).collect(),
        })
    }

    fn band_row_range(&self, b: usize) -> (usize, usize) {
        let y0 = b * self.band_rows;
        let y1 = (y0 + self.band_rows).min(self.h);
        (y0, y1)
    }

    pub(super) fn band_full(&self, b: usize) -> Result<&[[u8; 4]]> {
        ensure!(b < self.num_bands, "band out of range");
        let (y0, y1) = self.band_row_range(b);
        let start = self.full_off + y0 * self.w * 4;
        let end = self.full_off + y1 * self.w * 4;
        let bytes = &self.mmap[start..end];
        if !self.full_ok[b].load(Ordering::Acquire) {
            ensure!(crc32fast::hash(bytes) == self.full_crcs[b], "corrupt cached full band {b}");
            self.full_ok[b].store(true, Ordering::Release);
        }
        Ok(bytemuck::cast_slice(bytes))
    }

    pub(super) fn band_half(&self, b: usize) -> Result<&[[u8; 4]]> {
        ensure!(b < self.num_bands, "band out of range");
        let (y0, y1) = self.band_row_range(b);
        let hw = self.w / 2;
        let start = self.half_off + (y0 / 2) * hw * 4;
        let end = self.half_off + (y1 / 2) * hw * 4;
        let bytes = &self.mmap[start..end];
        if !self.half_ok[b].load(Ordering::Acquire) {
            ensure!(crc32fast::hash(bytes) == self.half_crcs[b], "corrupt cached half band {b}");
            self.half_ok[b].store(true, Ordering::Release);
        }
        Ok(bytemuck::cast_slice(bytes))
    }

    pub(super) fn write(
        key: CacheKey,
        w: usize,
        h: usize,
        band_rows: usize,
        half_bands: &[&[[u8; 4]]],
        full_bands: &[&[[u8; 4]]],
    ) -> Result<()> {
        let Some(dir) = root() else { return Ok(()) };
        Self::write_in(&dir, key, w, h, band_rows, half_bands, full_bands, CACHE_MAX_BYTES)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn write_in(
        dir: &Path,
        key: CacheKey,
        w: usize,
        h: usize,
        band_rows: usize,
        half_bands: &[&[[u8; 4]]],
        full_bands: &[&[[u8; 4]]],
        limit: u64,
    ) -> Result<()> {
        let num_bands = h.div_ceil(band_rows);
        ensure!(half_bands.len() == num_bands && full_bands.len() == num_bands, "incomplete bands");
        fs::create_dir_all(dir)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir.join(format!("{}.rhg", hex_key(&key)));
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("{}-{id}.tmp", std::process::id()));
        let res = (|| -> Result<()> {
            let file = File::create_new(&temp)?;
            let mut out = BufWriter::with_capacity(1 << 20, file);
            let half_off = align64(40 + 8 * num_bands);
            let mut header = vec![0u8; half_off];
            header[0..8].copy_from_slice(GROUND_MAGIC);
            header[8..24].copy_from_slice(&key);
            header[24..28].copy_from_slice(&(w as u32).to_le_bytes());
            header[28..32].copy_from_slice(&(h as u32).to_le_bytes());
            header[32..36].copy_from_slice(&(band_rows as u32).to_le_bytes());
            header[36..40].copy_from_slice(&(num_bands as u32).to_le_bytes());
            for (i, b) in half_bands.iter().enumerate() {
                let crc = crc32fast::hash(bytemuck::cast_slice(b));
                header[40 + 4 * i..44 + 4 * i].copy_from_slice(&crc.to_le_bytes());
            }
            for (i, b) in full_bands.iter().enumerate() {
                let crc = crc32fast::hash(bytemuck::cast_slice(b));
                let off = 40 + 4 * num_bands + 4 * i;
                header[off..off + 4].copy_from_slice(&crc.to_le_bytes());
            }
            out.write_all(&header)?;
            for b in half_bands {
                out.write_all(bytemuck::cast_slice(b))?;
            }
            for b in full_bands {
                out.write_all(bytemuck::cast_slice(b))?;
            }
            out.flush()?;
            drop(out);
            fs::rename(&temp, &path)?;
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&temp);
        } else {
            enforce_limit(dir, limit, Some(&path));
        }
        res
    }
}

#[derive(Clone, Copy)]
struct FacingMeta {
    present: bool,
    levels: [(u32, u32, usize, u32); 2],
}

/// Memory-mapped cache of a town's pre-computed facing images (2× and 1× RGBA).
pub(super) struct FacingCache {
    mmap: Mmap,
    entries: HashMap<(u32, i32, i32), FacingMeta>,
}

const FACING_RECORD: usize = 56;

impl FacingCache {
    pub(super) fn open(key: CacheKey) -> Option<Self> {
        let dir = root()?;
        Self::open_in(&dir, key).ok()
    }

    pub(super) fn open_in(dir: &Path, key: CacheKey) -> Result<Self> {
        let path = dir.join(format!("{}.rhf", hex_key(&key)));
        let file = File::open(&path)?;
        // SAFETY: cache files are published atomically via rename and never modified in place.
        let mmap = unsafe { Mmap::map(&file) }?;
        ensure!(mmap.len() >= 28 && &mmap[0..8] == FACING_MAGIC && &mmap[8..24] == &key, "bad facing cache");
        let r32 = |off: usize| u32::from_le_bytes(mmap[off..off + 4].try_into().unwrap());
        let r64 = |off: usize| u64::from_le_bytes(mmap[off..off + 8].try_into().unwrap());
        let count = r32(24) as usize;
        let table_end = 28 + count.checked_mul(FACING_RECORD).context("overflow")?;
        ensure!(mmap.len() >= table_end, "truncated facing table");
        let mut entries = HashMap::with_capacity(count);
        for i in 0..count {
            let o = 28 + i * FACING_RECORD;
            let frame = r32(o);
            let x = r32(o + 4) as i32;
            let y = r32(o + 8) as i32;
            let present = r32(o + 12) != 0;
            let l0 = (r32(o + 16), r32(o + 20), r64(o + 24) as usize, r32(o + 32));
            let l1 = (r32(o + 36), r32(o + 40), r64(o + 44) as usize, r32(o + 52));
            if present {
                for &(w, h, off, _) in &[l0, l1] {
                    let len = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)).context("overflow")?;
                    ensure!(off >= table_end && off.checked_add(len).is_some_and(|e| e <= mmap.len()), "bad facing slice");
                }
            }
            entries.insert((frame, x, y), FacingMeta { present, levels: [l0, l1] });
        }
        touch(&path);
        Ok(Self { mmap, entries })
    }

    pub(super) fn has(&self, key: (u32, i32, i32)) -> bool {
        self.entries.contains_key(&key)
    }

    /// `None` if this key is not in the cache; `Some(Ok(None))` if cached as original; `Some(Ok(Some(img)))` if cached.
    pub(super) fn get(&self, key: (u32, i32, i32), level: usize) -> Option<Result<Option<Image>>> {
        let meta = self.entries.get(&key)?;
        if !meta.present {
            return Some(Ok(None));
        }
        let (w, h, off, crc) = meta.levels[level];
        let len = (w as usize) * (h as usize) * 4;
        let bytes = &self.mmap[off..off + len];
        if crc32fast::hash(bytes) != crc {
            return Some(Err(anyhow::anyhow!("corrupt cached facing {key:?} level {level}")));
        }
        Some(Ok(Some(Image { w, h, rgba: bytes.to_vec() })))
    }

    pub(super) fn write(key: CacheKey, items: &[((u32, i32, i32), Option<&[Image; 2]>)]) -> Result<()> {
        let Some(dir) = root() else { return Ok(()) };
        Self::write_in(&dir, key, items, CACHE_MAX_BYTES)
    }

    pub(super) fn write_in(
        dir: &Path,
        key: CacheKey,
        items: &[((u32, i32, i32), Option<&[Image; 2]>)],
        limit: u64,
    ) -> Result<()> {
        fs::create_dir_all(dir)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir.join(format!("{}.rhf", hex_key(&key)));
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("{}-{id}.tmp", std::process::id()));
        let res = (|| -> Result<()> {
            let file = File::create_new(&temp)?;
            let mut out = BufWriter::with_capacity(1 << 20, file);
            let mut data_off = (28 + items.len() * FACING_RECORD) as u64;
            out.write_all(FACING_MAGIC)?;
            out.write_all(&key)?;
            out.write_all(&(items.len() as u32).to_le_bytes())?;
            for &((frame, x, y), imgs) in items {
                out.write_all(&frame.to_le_bytes())?;
                out.write_all(&x.to_le_bytes())?;
                out.write_all(&y.to_le_bytes())?;
                if let Some([a, b]) = imgs {
                    out.write_all(&1u32.to_le_bytes())?;
                    for img in [a, b] {
                        let crc = crc32fast::hash(&img.rgba);
                        out.write_all(&img.w.to_le_bytes())?;
                        out.write_all(&img.h.to_le_bytes())?;
                        out.write_all(&data_off.to_le_bytes())?;
                        out.write_all(&crc.to_le_bytes())?;
                        data_off += img.rgba.len() as u64;
                    }
                } else {
                    out.write_all(&[0u8; 44])?;
                }
            }
            for &(_, imgs) in items {
                if let Some([a, b]) = imgs {
                    out.write_all(&a.rgba)?;
                    out.write_all(&b.rgba)?;
                }
            }
            out.flush()?;
            drop(out);
            fs::rename(&temp, &path)?;
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&temp);
        } else {
            enforce_limit(dir, limit, Some(&path));
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rh-remade-cache-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ground_cache_validates_key_crc_and_evicts_oldest() {
        let dir = temp_dir("ground");
        let k1 = KeyBuilder::new(1).finish();
        let mut kb2 = KeyBuilder::new(1);
        kb2.u32(42);
        let k2 = kb2.finish();
        let half0 = vec![[10u8, 20, 30, 255]; 4 * 2];
        let half1 = vec![[40u8, 50, 60, 255]; 4 * 2];
        let full0 = vec![[1u8, 2, 3, 255]; 8 * 4];
        let full1 = vec![[4u8, 5, 6, 255]; 8 * 4];
        GroundCache::write_in(&dir, k1, 8, 8, 4, &[&half0, &half1], &[&full0, &full1], 1024 * 1024).unwrap();
        let c = GroundCache::open_in(&dir, k1, 8, 8, 4).unwrap();
        assert_eq!(c.band_half(0).unwrap(), &half0[..]);
        assert_eq!(c.band_half(1).unwrap(), &half1[..]);
        assert_eq!(c.band_full(0).unwrap(), &full0[..]);
        assert_eq!(c.band_full(1).unwrap(), &full1[..]);
        drop(c);

        // Wrong key misses.
        assert!(GroundCache::open_in(&dir, k2, 8, 8, 4).is_err());

        // Corrupting a byte fails that band's CRC.
        let p1 = dir.join(format!("{}.rhg", hex_key(&k1)));
        let mut bytes = fs::read(&p1).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&p1, &bytes).unwrap();
        let c = GroundCache::open_in(&dir, k1, 8, 8, 4).unwrap();
        assert!(c.band_full(0).is_ok());
        assert!(c.band_full(1).is_err());
        drop(c);

        // Writing k2 with a tight size limit evicts older k1.
        File::options().write(true).open(&p1).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
        GroundCache::write_in(&dir, k2, 8, 8, 4, &[&half0, &half1], &[&full0, &full1], 500).unwrap();
        assert!(!p1.exists());
        assert!(dir.join(format!("{}.rhg", hex_key(&k2))).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn facing_cache_round_trips_and_detects_corruption() {
        let dir = temp_dir("facing");
        let key = KeyBuilder::new(2).finish();
        let pair = [
            Image { w: 4, h: 2, rgba: vec![7; 32] },
            Image { w: 2, h: 1, rgba: vec![9; 8] },
        ];
        FacingCache::write_in(&dir, key, &[((10, 1, 2), Some(&pair)), ((11, 3, 4), None)], 1024 * 1024).unwrap();
        let c = FacingCache::open_in(&dir, key).unwrap();
        assert!(c.get((99, 0, 0), 0).is_none());
        assert!(c.get((11, 3, 4), 0).unwrap().unwrap().is_none());
        let img0 = c.get((10, 1, 2), 0).unwrap().unwrap().unwrap();
        let img1 = c.get((10, 1, 2), 1).unwrap().unwrap().unwrap();
        assert_eq!((img0.w, img0.h, img0.rgba), (4, 2, vec![7; 32]));
        assert_eq!((img1.w, img1.h, img1.rgba), (2, 1, vec![9; 8]));
        drop(c);

        let p = dir.join(format!("{}.rhf", hex_key(&key)));
        let mut bytes = fs::read(&p).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&p, &bytes).unwrap();
        let c = FacingCache::open_in(&dir, key).unwrap();
        assert!(c.get((10, 1, 2), 0).unwrap().is_ok());
        assert!(c.get((10, 1, 2), 1).unwrap().is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}

