//! Disposable disk cache for relit town grounds (`.rhg`) and town facings (`.rhf`) **[eng]**.
//! Pixels are stored losslessly with per-band / per-frame QOI compression (only full 2× RGB for grounds;
//! 1× is halved on load). Every entry is keyed by art CRCs and format/code version, validated by CRC32 on
//! read, published atomically, and pruned oldest-first to stay within [`CACHE_MAX_BYTES`].

use super::Image;
use super::ahead::{spread_out, threads, wide};
use super::ground::{Rgb, halve_rows_wide};
use crate::formats::backdrop::Image565;
use anyhow::{Context, Result, ensure};
use memmap2::Mmap;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

const GROUND_MAGIC: &[u8; 8] = b"RHGRND04";
const FACING_MAGIC: &[u8; 8] = b"RHFAC002";
/// Bump whenever `relight.rs` or `ground.rs` changes pixel output.
const GROUND_VERSION: u32 = 4;
/// Bump whenever `facing.rs` or `closed.rs` changes pixel output.
const FACING_VERSION: u32 = 3;
/// Total disk budget for cached grounds and facings (512 MiB).
const CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;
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

/// Platform cache folder (`$XDG_CACHE_HOME/robinhood/remade-v2`). Disabled in unit tests unless given explicitly.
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
    Some(base.join("robinhood").join("remade-v2"))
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
    root()?;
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
    entries: &[(u32, i32, i32, u16, u16, u32, u32, u16, u8, u32)],
) -> Option<CacheKey> {
    if crate::hdpack::default_root().is_some_and(|r| r.join("Characters").is_dir()) {
        return None;
    }
    let mut k = KeyBuilder::new(FACING_VERSION);
    k.bytes(&ground_key);
    k.u32(entries.len() as u32);
    for &(frame, x, y, w, h, off, sz, pal, flags, art) in entries {
        k.u32(frame);
        k.i32(x);
        k.i32(y);
        k.u32((u32::from(w) << 16) | u32::from(h));
        k.u32(off);
        k.u32(sz);
        k.u32((u32::from(pal) << 8) | u32::from(flags));
        k.u32(art);
    }
    Some(k.finish())
}

// --- Lossless delta-RGB (grounds, no hash table for maximum speed) and QOI-RGBA (facings) ---

#[inline(always)]
fn hash_rgba([r, g, b, a]: [u8; 4]) -> usize {
    (usize::from(r).wrapping_mul(3)
        .wrapping_add(usize::from(g).wrapping_mul(5))
        .wrapping_add(usize::from(b).wrapping_mul(7))
        .wrapping_add(usize::from(a).wrapping_mul(11)))
        & 63
}

/// Fast lossless 8-pixel block delta codec for opaque town grounds:
/// tag 0 = constant (0 B), tag 1 = 2-bit delta (-2..=1, 6 B), tag 2 = 4-bit delta (-8..=7, 12 B),
/// tag 3 = 5-bit delta (-16..=15, 16 B), tag 4 = raw RGB24 (3 * count B).
fn qoi_encode_rgb(px: &[[u8; 4]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(px.len() * 2 + 64);
    let mut prev = [0u8; 3];
    for chunk in px.chunks(8) {
        if chunk.len() < 8 {
            out.push(4);
            for &[r, g, b, _] in chunk {
                out.extend_from_slice(&[r, g, b]);
                prev = [r, g, b];
            }
            continue;
        }
        let (mut dr, mut dg, mut db) = ([0i8; 8], [0i8; 8], [0i8; 8]);
        let mut p = prev;
        let (mut lo, mut hi) = (0i8, 0i8);
        for i in 0..8 {
            let [r, g, b, _] = chunk[i];
            let a = r.wrapping_sub(p[0]) as i8;
            let c = g.wrapping_sub(p[1]) as i8;
            let d = b.wrapping_sub(p[2]) as i8;
            dr[i] = a;
            dg[i] = c;
            db[i] = d;
            lo = lo.min(a).min(c).min(d);
            hi = hi.max(a).max(c).max(d);
            p = [r, g, b];
        }
        prev = p;
        if lo == 0 && hi == 0 {
            out.push(0);
        } else if (-2..=1).contains(&lo) && (-2..=1).contains(&hi) {
            out.push(1);
            let mut buf = [0u8; 6];
            for k in 0..2 {
                let i = 4 * k;
                let pack = |idx: usize| {
                    (((dr[idx] + 2) as u32) << 4) | (((dg[idx] + 2) as u32) << 2) | ((db[idx] + 2) as u32)
                };
                let w = pack(i) | (pack(i + 1) << 6) | (pack(i + 2) << 12) | (pack(i + 3) << 18);
                buf[3 * k] = w as u8;
                buf[3 * k + 1] = (w >> 8) as u8;
                buf[3 * k + 2] = (w >> 16) as u8;
            }
            out.extend_from_slice(&buf);
        } else if (-8..=7).contains(&lo) && (-8..=7).contains(&hi) {
            out.push(2);
            let mut buf = [0u8; 12];
            for k in 0..4 {
                let i = 2 * k;
                let (r0, g0, b0) = ((dr[i] + 8) as u8, (dg[i] + 8) as u8, (db[i] + 8) as u8);
                let (r1, g1, b1) = ((dr[i + 1] + 8) as u8, (dg[i + 1] + 8) as u8, (db[i + 1] + 8) as u8);
                buf[3 * k] = (r0 << 4) | g0;
                buf[3 * k + 1] = (b0 << 4) | r1;
                buf[3 * k + 2] = (g1 << 4) | b1;
            }
            out.extend_from_slice(&buf);
        } else if (-16..=15).contains(&lo) && (-16..=15).contains(&hi) {
            out.push(3);
            let mut buf = [0u8; 16];
            for i in 0..8 {
                let v = (((dr[i] + 16) as u16) << 10) | (((dg[i] + 16) as u16) << 5) | ((db[i] + 16) as u16);
                buf[2 * i..2 * i + 2].copy_from_slice(&v.to_le_bytes());
            }
            out.extend_from_slice(&buf);
        } else {
            out.push(4);
            let mut buf = [0u8; 24];
            for i in 0..8 {
                buf[3 * i] = chunk[i][0];
                buf[3 * i + 1] = chunk[i][1];
                buf[3 * i + 2] = chunk[i][2];
            }
            out.extend_from_slice(&buf);
        }
    }
    out
}

fn qoi_decode_rgb(data: &[u8], out: &mut [[u8; 4]]) -> Result<()> {
    let mut pos = 0usize;
    let dlen = data.len();
    let (mut pr, mut pg, mut pb) = (0u8, 0u8, 0u8);
    for chunk in out.chunks_mut(8) {
        ensure!(pos < dlen, "truncated ground block");
        let tag = data[pos];
        pos += 1;
        match tag {
            0 => chunk.fill([pr, pg, pb, 255]),
            1 => {
                ensure!(chunk.len() == 8 && pos + 6 <= dlen, "truncated 2-bit block");
                let s = &data[pos..pos + 6];
                pos += 6;
                for k in 0..2 {
                    let mut w = u32::from(s[3 * k]) | (u32::from(s[3 * k + 1]) << 8) | (u32::from(s[3 * k + 2]) << 16);
                    for j in 0..4 {
                        pr = pr.wrapping_add(((w >> 4) & 3) as u8).wrapping_sub(2);
                        pg = pg.wrapping_add(((w >> 2) & 3) as u8).wrapping_sub(2);
                        pb = pb.wrapping_add((w & 3) as u8).wrapping_sub(2);
                        chunk[4 * k + j] = [pr, pg, pb, 255];
                        w >>= 6;
                    }
                }
            }
            2 => {
                ensure!(chunk.len() == 8 && pos + 12 <= dlen, "truncated 4-bit block");
                let s = &data[pos..pos + 12];
                pos += 12;
                for k in 0..4 {
                    let (b0, b1, b2) = (s[3 * k], s[3 * k + 1], s[3 * k + 2]);
                    pr = pr.wrapping_add((b0 >> 4).wrapping_sub(8));
                    pg = pg.wrapping_add((b0 & 15).wrapping_sub(8));
                    pb = pb.wrapping_add((b1 >> 4).wrapping_sub(8));
                    chunk[2 * k] = [pr, pg, pb, 255];
                    pr = pr.wrapping_add((b1 & 15).wrapping_sub(8));
                    pg = pg.wrapping_add((b2 >> 4).wrapping_sub(8));
                    pb = pb.wrapping_add((b2 & 15).wrapping_sub(8));
                    chunk[2 * k + 1] = [pr, pg, pb, 255];
                }
            }
            3 => {
                ensure!(chunk.len() == 8 && pos + 16 <= dlen, "truncated 5-bit block");
                let s = &data[pos..pos + 16];
                pos += 16;
                for i in 0..8 {
                    let v = u16::from_le_bytes([s[2 * i], s[2 * i + 1]]);
                    pr = pr.wrapping_add(((v >> 10) & 31) as u8).wrapping_sub(16);
                    pg = pg.wrapping_add(((v >> 5) & 31) as u8).wrapping_sub(16);
                    pb = pb.wrapping_add((v & 31) as u8).wrapping_sub(16);
                    chunk[i] = [pr, pg, pb, 255];
                }
            }
            4 => {
                let len = chunk.len();
                ensure!(pos + 3 * len <= dlen, "truncated raw block");
                let s = &data[pos..pos + 3 * len];
                pos += 3 * len;
                for i in 0..len {
                    pr = s[3 * i];
                    pg = s[3 * i + 1];
                    pb = s[3 * i + 2];
                    chunk[i] = [pr, pg, pb, 255];
                }
            }
            _ => anyhow::bail!("bad ground block tag {tag}"),
        }
    }
    ensure!(pos == dlen, "ground block trailing bytes ({pos}/{dlen})");
    Ok(())
}

fn qoi_encode_rgba(rgba: &[u8]) -> Vec<u8> {
    let px = rgba.as_chunks::<4>().0;
    let mut out = Vec::with_capacity(px.len() + 64);
    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut run = 0u8;
    let last = px.len().saturating_sub(1);
    for (i, &cur) in px.iter().enumerate() {
        if cur == prev {
            run += 1;
            if run == 62 || i == last {
                out.push(0xc0 | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(0xc0 | (run - 1));
            run = 0;
        }
        let h = hash_rgba(cur);
        if index[h] == cur {
            out.push(h as u8);
        } else {
            index[h] = cur;
            if cur[3] == prev[3] {
                let dr = cur[0].wrapping_sub(prev[0]) as i8;
                let dg = cur[1].wrapping_sub(prev[1]) as i8;
                let db = cur[2].wrapping_sub(prev[2]) as i8;
                let dgr = dr.wrapping_sub(dg);
                let dgb = db.wrapping_sub(dg);
                if (-2..=1).contains(&dr) && (-2..=1).contains(&dg) && (-2..=1).contains(&db) {
                    out.push(0x40 | (((dr + 2) as u8) << 4) | (((dg + 2) as u8) << 2) | ((db + 2) as u8));
                } else if (-32..=31).contains(&dg) && (-8..=7).contains(&dgr) && (-8..=7).contains(&dgb) {
                    out.push(0x80 | ((dg + 32) as u8));
                    out.push((((dgr + 8) as u8) << 4) | ((dgb + 8) as u8));
                } else {
                    out.push(0xfe);
                    out.extend_from_slice(&cur[..3]);
                }
            } else {
                out.push(0xff);
                out.extend_from_slice(&cur);
            }
        }
        prev = cur;
    }
    out
}

fn qoi_decode_rgba(data: &[u8], expected_px: usize) -> Result<Vec<u8>> {
    let mut out = vec![0u8; expected_px * 4];
    let dst = out.as_chunks_mut::<4>().0;
    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut pos = 0usize;
    let mut i = 0usize;
    let dlen = data.len();
    while i < expected_px && pos < dlen {
        let b1 = data[pos];
        pos += 1;
        if b1 == 0xfe {
            ensure!(pos + 3 <= dlen, "truncated QOI RGB");
            prev[0] = data[pos];
            prev[1] = data[pos + 1];
            prev[2] = data[pos + 2];
            pos += 3;
            index[hash_rgba(prev)] = prev;
            dst[i] = prev;
            i += 1;
        } else if b1 == 0xff {
            ensure!(pos + 4 <= dlen, "truncated QOI RGBA");
            prev = [data[pos], data[pos + 1], data[pos + 2], data[pos + 3]];
            pos += 4;
            index[hash_rgba(prev)] = prev;
            dst[i] = prev;
            i += 1;
        } else {
            match b1 >> 6 {
                0 => {
                    prev = index[b1 as usize];
                    dst[i] = prev;
                    i += 1;
                }
                1 => {
                    prev[0] = prev[0].wrapping_add(((b1 >> 4) & 3).wrapping_sub(2));
                    prev[1] = prev[1].wrapping_add(((b1 >> 2) & 3).wrapping_sub(2));
                    prev[2] = prev[2].wrapping_add((b1 & 3).wrapping_sub(2));
                    index[hash_rgba(prev)] = prev;
                    dst[i] = prev;
                    i += 1;
                }
                2 => {
                    ensure!(pos < dlen, "truncated QOI luma");
                    let b2 = data[pos];
                    pos += 1;
                    let dg = (b1 & 0x3f).wrapping_sub(32);
                    prev[0] = prev[0].wrapping_add(dg.wrapping_add(((b2 >> 4) & 0x0f).wrapping_sub(8)));
                    prev[1] = prev[1].wrapping_add(dg);
                    prev[2] = prev[2].wrapping_add(dg.wrapping_add((b2 & 0x0f).wrapping_sub(8)));
                    index[hash_rgba(prev)] = prev;
                    dst[i] = prev;
                    i += 1;
                }
                _ => {
                    let run = usize::from(b1 & 0x3f) + 1;
                    let end = (i + run).min(expected_px);
                    dst[i..end].fill(prev);
                    i = end;
                }
            }
        }
    }
    ensure!(i == expected_px && pos == dlen, "QOI RGBA length mismatch ({i}/{expected_px}, {pos}/{dlen})");
    Ok(out)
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

/// Cached relit town ground: 2× RGB bands stored as QOI; 1× is halved on load while each band is in cache.
pub(super) struct GroundCache;

const BAND_RECORD: usize = 16;

impl GroundCache {
    pub(super) fn load_all(key: CacheKey, w: usize, h: usize, band_rows: usize) -> Option<(Rgb, Rgb)> {
        let dir = root()?;
        Self::load_all_in(&dir, key, w, h, band_rows).ok()
    }

    pub(super) fn load_all_in(dir: &Path, key: CacheKey, w: usize, h: usize, band_rows: usize) -> Result<(Rgb, Rgb)> {
        let path = dir.join(format!("{}.rhg", hex_key(&key)));
        let file = File::open(&path)?;
        // SAFETY: cache files are published atomically via rename and never modified in place.
        let mmap = unsafe { Mmap::map(&file) }?;
        let num_bands = h.div_ceil(band_rows);
        let table_end = 40 + num_bands * BAND_RECORD;
        ensure!(mmap.len() >= table_end, "truncated ground cache");
        ensure!(&mmap[0..8] == GROUND_MAGIC, "bad ground cache magic");
        ensure!(&mmap[8..24] == &key, "stale ground cache key");
        let r32 = |off: usize| u32::from_le_bytes(mmap[off..off + 4].try_into().unwrap());
        let r64 = |off: usize| u64::from_le_bytes(mmap[off..off + 8].try_into().unwrap());
        ensure!(
            r32(24) as usize == w && r32(28) as usize == h && r32(32) as usize == band_rows && r32(36) as usize == num_bands,
            "ground cache geometry mismatch"
        );
        let mut bands = Vec::with_capacity(num_bands);
        for i in 0..num_bands {
            let o = 40 + i * BAND_RECORD;
            let off = r64(o) as usize;
            let len = r32(o + 8) as usize;
            let crc = r32(o + 12);
            ensure!(off >= table_end && off.checked_add(len).is_some_and(|e| e <= mmap.len()), "bad ground band slice");
            bands.push((off, len, crc));
        }
        let mut full = vec![[0u8; 4]; w * h];
        let mut half = vec![[0u8; 4]; (w / 2) * (h / 2)];
        let hw = w / 2;
        let half_band_rows = band_rows / 2;
        let failed = AtomicBool::new(false);
        let mut work: Vec<_> = full
            .chunks_mut(band_rows * w)
            .zip(half.chunks_mut(half_band_rows * hw))
            .enumerate()
            .map(std::sync::Mutex::new)
            .collect();
        let mmap_ref: &[u8] = &mmap;
        let bands_ref = &bands;
        spread_out(work.len(), |i| {
            let mut guard = super::ahead::lock(&work[i]);
            let (b, (full_band, half_band)) = &mut *guard;
            let (off, len, crc) = bands_ref[*b];
            let slice = &mmap_ref[off..off + len];
            if crc32fast::hash(slice) != crc || qoi_decode_rgb(slice, full_band).is_err() {
                failed.store(true, Ordering::Relaxed);
                return None::<()>;
            }
            wide(|| halve_rows_wide(full_band, w, half_band));
            None
        });
        let _ = &mut work;
        ensure!(!failed.into_inner(), "corrupt ground cache band");
        touch(&path);
        Ok((Rgb { w, h, px: full }, Rgb { w: hw, h: h / 2, px: half }))
    }

    pub(super) fn write(key: CacheKey, full: &Rgb, band_rows: usize) -> Result<()> {
        let Some(dir) = root() else { return Ok(()) };
        Self::write_in(&dir, key, full, band_rows, CACHE_MAX_BYTES)
    }

    pub(super) fn write_in(dir: &Path, key: CacheKey, full: &Rgb, band_rows: usize, limit: u64) -> Result<()> {
        let (w, h) = (full.w, full.h);
        let num_bands = h.div_ceil(band_rows);
        fs::create_dir_all(dir)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = dir.join(format!("{}.rhg", hex_key(&key)));
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("{}-{id}.tmp", std::process::id()));
        let res = (|| -> Result<()> {
            let file = File::create_new(&temp)?;
            let mut out = BufWriter::with_capacity(1 << 20, file);
            let mut header = vec![0u8; 40 + num_bands * BAND_RECORD];
            header[0..8].copy_from_slice(GROUND_MAGIC);
            header[8..24].copy_from_slice(&key);
            header[24..28].copy_from_slice(&(w as u32).to_le_bytes());
            header[28..32].copy_from_slice(&(h as u32).to_le_bytes());
            header[32..36].copy_from_slice(&(band_rows as u32).to_le_bytes());
            header[36..40].copy_from_slice(&(num_bands as u32).to_le_bytes());
            out.write_all(&header)?;

            // Stream bands in small batches across up to 3 threads so extra RAM stays under ~12 MB
            // while finishing quickly enough to overlap with the rest of mission startup.
            let mut data_off = header.len() as u64;
            let bands: Vec<&[[u8; 4]]> = full.px.chunks(band_rows * w).collect();
            let workers = (threads() * 2 / 3).clamp(2, 4);
            let mut table = Vec::with_capacity(num_bands * BAND_RECORD);
            for batch in bands.chunks(workers * 2) {
                let encoded: Vec<(Vec<u8>, u32)> = if batch.len() == 1 {
                    let q = qoi_encode_rgb(batch[0]);
                    let c = crc32fast::hash(&q);
                    vec![(q, c)]
                } else {
                    let next = std::sync::atomic::AtomicUsize::new(0);
                    let slots: Vec<std::sync::Mutex<Option<(Vec<u8>, u32)>>> =
                        (0..batch.len()).map(|_| std::sync::Mutex::new(None)).collect();
                    let n_workers = workers.min(batch.len());
                    std::thread::scope(|s| {
                        let work = || loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            if i >= batch.len() {
                                break;
                            }
                            let q = qoi_encode_rgb(batch[i]);
                            let c = crc32fast::hash(&q);
                            *super::ahead::lock(&slots[i]) = Some((q, c));
                        };
                        let handles: Vec<_> = (1..n_workers).map(|_| s.spawn(work)).collect();
                        work();
                        for h in handles {
                            let _ = h.join();
                        }
                    });
                    slots.into_iter().map(|m| m.into_inner().unwrap().unwrap()).collect()
                };
                for (q, crc) in encoded {
                    let len = q.len() as u32;
                    table.extend_from_slice(&data_off.to_le_bytes());
                    table.extend_from_slice(&len.to_le_bytes());
                    table.extend_from_slice(&crc.to_le_bytes());
                    out.write_all(&q)?;
                    data_off += u64::from(len);
                }
            }
            out.flush()?;
            let mut file = out.into_inner().map_err(|e| e.into_error())?;
            file.seek(SeekFrom::Start(40))?;
            file.write_all(&table)?;
            file.flush()?;
            drop(file);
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

/// One facing level pre-encoded as lossless QOI RGBA for compact RAM storage and fast cache flush.
pub(super) struct EncodedLevel {
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) qoi: Vec<u8>,
    pub(super) crc: u32,
}

impl EncodedLevel {
    pub(super) fn encode(img: &Image) -> Self {
        let qoi = qoi_encode_rgba(&img.rgba);
        let crc = crc32fast::hash(&qoi);
        Self { w: img.w, h: img.h, qoi, crc }
    }
}

#[derive(Clone, Copy)]
struct FacingMeta {
    present: bool,
    levels: [(u32, u32, usize, usize, u32); 2],
}

/// Memory-mapped cache of a town's pre-computed facing images (2× and 1× QOI RGBA).
pub(super) struct FacingCache {
    mmap: Mmap,
    entries: HashMap<(u32, i32, i32), FacingMeta>,
}

const FACING_RECORD: usize = 64;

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
            let l0 = (r32(o + 16), r32(o + 20), r64(o + 24) as usize, r32(o + 32) as usize, r32(o + 36));
            let l1 = (r32(o + 40), r32(o + 44), r64(o + 48) as usize, r32(o + 56) as usize, r32(o + 60));
            if present {
                for &(w, h, off, len, _) in &[l0, l1] {
                    let _ = (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)).context("overflow")?;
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
        let (w, h, off, len, crc) = meta.levels[level];
        let bytes = &self.mmap[off..off + len];
        if crc32fast::hash(bytes) != crc {
            return Some(Err(anyhow::anyhow!("corrupt cached facing {key:?} level {level}")));
        }
        Some(qoi_decode_rgba(bytes, (w as usize) * (h as usize)).map(|rgba| Some(Image { w, h, rgba })))
    }

    /// Copy the already-encoded QOI levels of a cached entry (for merging a partial cache without re-encoding).
    pub(super) fn get_encoded(&self, key: (u32, i32, i32)) -> Option<Result<Option<[EncodedLevel; 2]>>> {
        let meta = self.entries.get(&key)?;
        if !meta.present {
            return Some(Ok(None));
        }
        let mut out = Vec::with_capacity(2);
        for &(w, h, off, len, crc) in &meta.levels {
            let bytes = &self.mmap[off..off + len];
            if crc32fast::hash(bytes) != crc {
                return Some(Err(anyhow::anyhow!("corrupt cached facing {key:?}")));
            }
            out.push(EncodedLevel { w, h, qoi: bytes.to_vec(), crc });
        }
        let [a, b]: [EncodedLevel; 2] = out.try_into().ok()?;
        Some(Ok(Some([a, b])))
    }

    pub(super) fn write(key: CacheKey, items: &[((u32, i32, i32), Option<&[EncodedLevel; 2]>)]) -> Result<()> {
        let Some(dir) = root() else { return Ok(()) };
        Self::write_in(&dir, key, items, CACHE_MAX_BYTES)
    }

    pub(super) fn write_in(
        dir: &Path,
        key: CacheKey,
        items: &[((u32, i32, i32), Option<&[EncodedLevel; 2]>)],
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
                    for lvl in [a, b] {
                        out.write_all(&lvl.w.to_le_bytes())?;
                        out.write_all(&lvl.h.to_le_bytes())?;
                        out.write_all(&data_off.to_le_bytes())?;
                        out.write_all(&(lvl.qoi.len() as u32).to_le_bytes())?;
                        out.write_all(&lvl.crc.to_le_bytes())?;
                        data_off += lvl.qoi.len() as u64;
                    }
                } else {
                    out.write_all(&[0u8; 52])?;
                }
            }
            for &(_, imgs) in items {
                if let Some([a, b]) = imgs {
                    out.write_all(&a.qoi)?;
                    out.write_all(&b.qoi)?;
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
    fn qoi_round_trips_rgb_and_rgba() {
        let mut rgb = Vec::new();
        rgb.extend(std::iter::repeat_n([12, 34, 56, 255], 130));
        for i in 0..256u16 {
            rgb.push([(i * 3) as u8, (i * 5) as u8, (i * 7) as u8, 255]);
        }
        rgb.push([255, 0, 128, 255]);
        let enc = qoi_encode_rgb(&rgb);
        let mut dec = vec![[0u8; 4]; rgb.len()];
        qoi_decode_rgb(&enc, &mut dec).unwrap();
        assert_eq!(dec, rgb);

        let mut rgba = Vec::new();
        for _ in 0..100 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        }
        for i in 0..256u16 {
            rgba.extend_from_slice(&[(i * 7) as u8, (i * 11) as u8, (i * 13) as u8, (i % 5 * 60) as u8]);
        }
        let enc_a = qoi_encode_rgba(&rgba);
        let dec_a = qoi_decode_rgba(&enc_a, rgba.len() / 4).unwrap();
        assert_eq!(dec_a, rgba);
    }

    #[test]
    fn ground_cache_validates_key_crc_and_evicts_oldest() {
        let dir = temp_dir("ground");
        let k1 = KeyBuilder::new(1).finish();
        let mut kb2 = KeyBuilder::new(1);
        kb2.u32(42);
        let k2 = kb2.finish();
        let px: Vec<[u8; 4]> = (0..64).map(|i| [(i * 4) as u8, (i * 3) as u8, (i * 2) as u8, 255]).collect();
        let full = Rgb { w: 8, h: 8, px };
        let expected_half = full.half();
        GroundCache::write_in(&dir, k1, &full, 4, 1024 * 1024).unwrap();
        let (got_full, got_half) = GroundCache::load_all_in(&dir, k1, 8, 8, 4).unwrap();
        assert_eq!(got_full.px, full.px);
        assert_eq!(got_half.px, expected_half.px);

        // Wrong key misses.
        assert!(GroundCache::load_all_in(&dir, k2, 8, 8, 4).is_err());

        // Corrupting a byte fails band CRC.
        let p1 = dir.join(format!("{}.rhg", hex_key(&k1)));
        let mut bytes = fs::read(&p1).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(&p1, &bytes).unwrap();
        assert!(GroundCache::load_all_in(&dir, k1, 8, 8, 4).is_err());

        // Writing k2 with a tight size limit evicts older k1.
        File::options().write(true).open(&p1).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
        GroundCache::write_in(&dir, k2, &full, 4, 250).unwrap();
        assert!(!p1.exists());
        assert!(dir.join(format!("{}.rhg", hex_key(&k2))).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn facing_cache_round_trips_and_detects_corruption() {
        let dir = temp_dir("facing");
        let key = KeyBuilder::new(2).finish();
        let pair = [
            EncodedLevel::encode(&Image { w: 4, h: 2, rgba: vec![7; 32] }),
            EncodedLevel::encode(&Image { w: 2, h: 1, rgba: vec![9; 8] }),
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
