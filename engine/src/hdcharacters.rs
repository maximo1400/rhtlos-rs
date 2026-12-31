//! Local 2× and 4× character art. Group consecutive bank IDs into small files, but compress
//! each frame independently so drawing one pose never decodes a whole animation.
//! A fixed index allows sparse, overlapping selections and constant-time lookups.

use crate::formats::bank::SpriteBank;
use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const GROUP: u32 = 128;
const MAGIC: &[u8; 8] = b"RHCHAR01";
const ENTRY: usize = 16;
const HEADER: usize = MAGIC.len() + GROUP as usize * ENTRY;
// The model field belongs to each frame. A pack may mix resolutions.
/// RH4P keeps the bank anchor with an eight-world-pixel margin on each side.
pub(crate) const MARGIN: u32 = 8;
fn frame_dimensions(tag: u32, w: u32, h: u32) -> (u32, u32) {
    match &tag.to_le_bytes() {
        b"RH4P" => (4 * (w + 2 * MARGIN), 4 * (h + 2 * MARGIN)),
        b"RH4X" => (4 * w, 4 * h),
        _ => (2 * w, 2 * h),
    }
}

/// Open `.rhc` files kept per reader (32 KiB of cached index headers).
const READER_CACHE_FILES: usize = 16;

pub fn path(root: &Path, id: u32) -> PathBuf {
    root.join("Characters").join(format!("{:05}.rhc", id / GROUP))
}

/// Check the actual decoded colours, including palette changes, without hashing
/// the entire bank on scene load. The dimensions are part of the identity.
pub fn source_crc(w: u32, h: u32, px: &[u16]) -> u32 {
    let mut crc = crc32fast::Hasher::new();
    crc.update(&w.to_le_bytes());
    crc.update(&h.to_le_bytes());
    crc.update(bytemuck::cast_slice(px));
    crc.finalize()
}

/// Compact bitset of frame IDs present in a character pack (~50 KiB for the full bank).
#[derive(Default, Clone)]
pub struct FrameSet {
    words: Vec<u64>,
    len: usize,
}

impl FrameSet {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn contains(&self, id: u32) -> bool {
        let idx = id as usize;
        self.words.get(idx >> 6).is_some_and(|&w| (w >> (idx & 63)) & 1 != 0)
    }

    pub fn insert(&mut self, id: u32) -> bool {
        let idx = id as usize;
        let word = idx >> 6;
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let bit = 1u64 << (idx & 63);
        let was = self.words[word] & bit != 0;
        if !was {
            self.words[word] |= bit;
            self.len += 1;
        }
        !was
    }

    pub fn remove(&mut self, id: u32) -> bool {
        let idx = id as usize;
        let Some(w) = self.words.get_mut(idx >> 6) else { return false };
        let bit = 1u64 << (idx & 63);
        let was = *w & bit != 0;
        if was {
            *w &= !bit;
            self.len -= 1;
        }
        was
    }

    pub fn from_dir(root: &Path) -> Self {
        let mut out = Self::default();
        scan_present(root, |id| {
            out.insert(id);
        });
        out
    }
}

fn scan_present(root: &Path, mut visit: impl FnMut(u32)) {
    let files = std::fs::read_dir(root.join("Characters")).into_iter().flatten().flatten().map(|f| f.path());
    let mut head = [0u8; HEADER];
    for file in files.filter(|f| f.extension().is_some_and(|e| e == "rhc")) {
        let Some(group) = file.file_stem().and_then(|s| s.to_str()?.parse::<u32>().ok()) else { continue };
        if File::open(&file).and_then(|mut f| f.read_exact(&mut head)).is_err() || &head[..MAGIC.len()] != MAGIC {
            continue;
        }
        let Some(first) = group.checked_mul(GROUP) else { continue };
        for slot in 0..GROUP {
            let off = MAGIC.len() + slot as usize * ENTRY + 12;
            let len = u32::from_le_bytes(head[off..off + 4].try_into().unwrap());
            if len > 0 {
                if let Some(id) = first.checked_add(slot) {
                    visit(id);
                }
            }
        }
    }
}

/// The frames held by all the files under `root`.
pub fn list(root: &Path) -> std::collections::HashSet<u32> {
    let mut out = std::collections::HashSet::new();
    scan_present(root, |id| {
        out.insert(id);
    });
    out
}

fn entry(id: u32) -> usize {
    MAGIC.len() + (id % GROUP) as usize * ENTRY
}

fn entry_from_header(head: &[u8; HEADER], id: u32) -> [u32; 4] {
    let slice = &head[entry(id)..][..ENTRY];
    [
        u32::from_le_bytes(slice[0..4].try_into().unwrap()),
        u32::from_le_bytes(slice[4..8].try_into().unwrap()),
        u32::from_le_bytes(slice[8..12].try_into().unwrap()),
        u32::from_le_bytes(slice[12..16].try_into().unwrap()),
    ]
}

fn read_entry(mut file: impl Read + Seek, id: u32) -> Result<[u32; 4]> {
    let mut magic = [0; 8];
    file.read_exact(&mut magic)?;
    ensure!(&magic == MAGIC, "unsupported character pack");
    file.seek(SeekFrom::Start(entry(id) as u64))?;
    let mut fields = [0u32; 4];
    file.read_exact(bytemuck::cast_slice_mut(&mut fields))?;
    Ok(fields.map(u32::from_le))
}

fn inflate_frame(compressed: &[u8], expected_u16s: usize) -> Result<Vec<u16>> {
    let mut dec = ZlibDecoder::new(compressed);
    let mut pixels = vec![0u16; expected_u16s];
    dec.read_exact(bytemuck::cast_slice_mut(&mut pixels))?;
    ensure!(
        dec.read(&mut [0])? == 0 && dec.total_in() == compressed.len() as u64,
        "bad frame length"
    );
    Ok(pixels)
}

/// Read exactly one frame. Never trust sizes in a player-supplied pack.
pub fn load(root: &Path, bank: &SpriteBank, id: u32) -> Result<(u32, u32, Vec<u16>)> {
    let mut f = File::open(path(root, id))?;
    let file_len = f.metadata()?.len();
    let [crc, tag, offset, len] = read_entry(&mut f, id)?;
    ensure!(
        offset as usize >= HEADER
            && len > 0
            && u64::from(offset).checked_add(u64::from(len)).is_some_and(|end| end <= file_len),
        "missing frame"
    );
    let (w, h, src) = bank.decode_565(id)?;
    ensure!(source_crc(w, h, &src) == crc, "stale frame");
    f.seek(SeekFrom::Start(offset.into()))?;
    let mut compressed = vec![0u8; len as usize];
    f.read_exact(&mut compressed)?;
    let (w, h) = frame_dimensions(tag, w, h);
    let pixels = inflate_frame(&compressed, w as usize * h as usize)?;
    Ok((w, h, pixels))
}

struct OpenGroup {
    path: PathBuf,
    file: Option<(File, u64, Box<[u8; HEADER]>)>,
}

/// Reusable reader that keeps a small LRU of open `.rhc` files and their 2 KiB headers so
/// consecutive frames of an animation do not reopen files or re-read headers.
#[derive(Default)]
pub struct PackReader {
    open: VecDeque<OpenGroup>,
    buf: Vec<u8>,
}

impl PackReader {
    pub fn clear(&mut self) {
        self.open.clear();
        self.buf.clear();
    }

    pub fn load(&mut self, root: &Path, bank: &SpriteBank, id: u32) -> Result<(u32, u32, Vec<u16>)> {
        let p = path(root, id);
        let pos = if let Some(i) = self.open.iter().position(|e| e.path == p) {
            if i != 0 {
                let entry = self.open.remove(i).unwrap();
                self.open.push_front(entry);
            }
            0
        } else {
            let file = File::open(&p).ok().and_then(|mut f| {
                let file_len = f.metadata().ok()?.len();
                let mut head = Box::new([0u8; HEADER]);
                f.read_exact(&mut *head).ok()?;
                (&head[..MAGIC.len()] == MAGIC).then_some((f, file_len, head))
            });
            if self.open.len() >= READER_CACHE_FILES {
                self.open.pop_back();
            }
            self.open.push_front(OpenGroup { path: p, file });
            0
        };
        let Some((f, file_len, head)) = self.open[pos].file.as_mut() else {
            bail!("missing or invalid character pack");
        };
        let [crc, tag, offset, len] = entry_from_header(head, id);
        ensure!(
            offset as usize >= HEADER
                && len > 0
                && u64::from(offset).checked_add(u64::from(len)).is_some_and(|end| end <= *file_len),
            "missing frame"
        );
        let (w, h, src) = bank.decode_565(id)?;
        ensure!(source_crc(w, h, &src) == crc, "stale frame");
        let len_usize = len as usize;
        if self.buf.len() < len_usize {
            self.buf.resize(len_usize, 0);
        }
        f.seek(SeekFrom::Start(offset.into()))?;
        f.read_exact(&mut self.buf[..len_usize])?;
        let (w, h) = frame_dimensions(tag, w, h);
        let pixels = inflate_frame(&self.buf[..len_usize], w as usize * h as usize)?;
        Ok((w, h, pixels))
    }
}

/// A builder rewrites one group atomically, copying untouched entries verbatim.
pub struct Group {
    bytes: Vec<u8>,
}

impl Group {
    pub fn open(path: &Path) -> Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) if bytes.starts_with(MAGIC) && bytes.len() >= HEADER => bytes,
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => vec![],
        };
        Ok(Self { bytes })
    }

    fn get(&self, id: u32) -> Option<(u32, u32, &[u8])> {
        let [src, model, off, len] = read_entry(Cursor::new(&self.bytes), id).ok()?;
        if (off as usize) < HEADER || len == 0 {
            return None;
        }
        Some((
            src,
            model,
            self.bytes.get(off as usize..off.checked_add(len)? as usize)?,
        ))
    }

    pub fn matches(&self, id: u32, src: u32, model: Option<u32>) -> bool {
        self.get(id)
            .is_some_and(|(s, m, _)| s == src && model.is_none_or(|v| v == m))
    }

    pub fn update(
        &self,
        path: &Path,
        first: u32,
        model: u32,
        frames: &std::collections::BTreeMap<u32, (u32, Vec<u16>)>,
    ) -> Result<()> {
        let mut bytes = vec![0; HEADER];
        bytes[..MAGIC.len()].copy_from_slice(MAGIC);
        for id in first..first + GROUP {
            let start = bytes.len();
            let (src, tag) = if let Some((crc, px)) = frames.get(&id) {
                let mut enc = ZlibEncoder::new(&mut bytes, Compression::fast());
                enc.write_all(bytemuck::cast_slice(px))?;
                enc.finish()?;
                (*crc, model)
            } else if let Some((src, tag, data)) = self.get(id) {
                bytes.extend_from_slice(data);
                (src, tag)
            } else {
                continue;
            };
            let fields = [src, tag, u32::try_from(start)?, u32::try_from(bytes.len() - start)?];
            for (dst, field) in bytes[entry(id)..][..ENTRY].chunks_exact_mut(4).zip(fields) {
                dst.copy_from_slice(&field.to_le_bytes());
            }
        }
        crate::save::paths::write_atomic(path, &bytes).with_context(|| format!("writing {}", path.display()))
    }
}
