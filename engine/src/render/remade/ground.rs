//! A whole new ground picture for a map **[eng]**, twice the original's size, instead of the backdrop. The
//! crossroads' trees are part of it: their `Treecr0N` sprites only repeat the backdrop's own leaves at half
//! opacity over whoever walks under them [data]. So the leaves are cut from the new picture along the sprites'
//! outlines and bent by the wind twice, in the ground and half clear at the sprite's depth: both are always the
//! same picture, and a tree never shows double. Sprites that are a still piece of the backdrop are cut anew too.

use super::super::motion::Way;
use super::super::{Camera, SceneRenderer};
use super::ahead::{for_all, lock, threads, wide};
use super::cache::{CacheKey, GroundCache, ground_key};
use super::facing::Facings;
use super::relight::{BAND as RELIGHT_BAND, SpanScratch, relight_all, relight_span, span_count};
use super::water::{Water, is_water};
use super::{Remade, Wind, is_checkered, pickups, swing_on};
use crate::formats::backdrop::{Image565, load_images};
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT, rgb565_to_rgb888};
use crate::scene::{Placement, Scene, SpriteKind};
use crate::text::lettering::blurred;
use anyhow::{Context, Result, ensure};
use sdl3::pixels::PixelFormat;
use sdl3::render::{BlendMode, Canvas, FRect, RenderTarget, Texture};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

/// By the name of the backdrop, `-night` for the night's; its size. The forest's pictures serve the one light they were
/// painted in.
const GROUNDS: [(&str, (u32, u32), &[u8]); 5] = [
    ("Croisement01", (1408, 960), include_bytes!("../../../art/remade/ground/Croisement01.jpg")),
    ("Croisement02", (1792, 1152), include_bytes!("../../../art/remade/ground/Croisement02.jpg")),
    ("Croisement03", (1408, 960), include_bytes!("../../../art/remade/ground/Croisement03.jpg")),
    ("Sherwood", (1920, 1088), include_bytes!("../../../art/remade/ground/Sherwood.jpg")),
    // The epilogue. Its crowns are painted in, and the engine cuts them out again.
    ("Sherwood-night", (1920, 1088), include_bytes!("../../../art/remade/ground/Sherwood-night.jpg")),
];

/// The towns, painted by day for every light (`relight.rs`), with sprites that lie on them (`facing.rs`). To add one:
/// its picture, a line here, and a mission for each of its lights in the tests.
const TOWNS: [(&str, (u32, u32), &[u8]); 5] = [
    ("Derby", (1920, 2752), include_bytes!("../../../art/remade/ground/Derby.jpg")),
    ("York", (3136, 2318), include_bytes!("../../../art/remade/ground/York.jpg")),
    ("Lincoln", (2944, 2176), include_bytes!("../../../art/remade/ground/Lincoln.jpg")),
    ("Leicester", (3136, 1984), include_bytes!("../../../art/remade/ground/Leicester.jpg")),
    ("Nottingham", (2304, 3520), include_bytes!("../../../art/remade/ground/Nottingham.jpg")),
];

/// What another map of a town has besides, in the light of day, and where it lies on the painting: the banners, stall and
/// targets of the contest in Nottingham's castle [data]. By town, map and thing.
const THINGS: [(&str, (usize, usize), &[u8]); 2] = [
    ("Nottingham-custom1-stall", (1784, 1704), include_bytes!("../../../art/remade/ground/Nottingham-custom1-stall.jpg")),
    ("Nottingham-custom1-targets", (624, 2320), include_bytes!("../../../art/remade/ground/Nottingham-custom1-targets.jpg")),
];

/// Tile size in original pixels for 2× remade grounds at zoom > 1: 1026×1026 texels (4.2 MB).
const REMADE_TILE_2X: u32 = 512;
/// Tile size in original pixels at zoom <= 1: 1026×1026 texels (4.2 MB), matching the original grid.
const REMADE_TILE_1X: u32 = 1024;

/// A picture without holes, RGBA.
pub(super) struct Rgb {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) px: Vec<[u8; 4]>,
}

/// Halve `full` rows (`full_w` wide, even height) into `out` (`full_w / 2` wide): `(a0 + a1 + b0 + b1 + 3) >> 2`.
#[inline(always)]
pub(super) fn halve_rows_wide(full: &[[u8; 4]], full_w: usize, out: &mut [[u8; 4]]) {
    let w = full_w / 2;
    for (dst, rows) in out.chunks_exact_mut(w).zip(full.chunks_exact(2 * full_w)) {
        let (a, b) = rows.split_at(full_w);
        let a2 = a.as_chunks::<2>().0;
        let b2 = b.as_chunks::<2>().0;
        for ((o, a), b) in dst.iter_mut().zip(a2).zip(b2) {
            *o = [
                ((u16::from(a[0][0]) + u16::from(a[1][0]) + u16::from(b[0][0]) + u16::from(b[1][0]) + 3) >> 2) as u8,
                ((u16::from(a[0][1]) + u16::from(a[1][1]) + u16::from(b[0][1]) + u16::from(b[1][1]) + 3) >> 2) as u8,
                ((u16::from(a[0][2]) + u16::from(a[1][2]) + u16::from(b[0][2]) + u16::from(b[1][2]) + 3) >> 2) as u8,
                ((u16::from(a[0][3]) + u16::from(a[1][3]) + u16::from(b[0][3]) + u16::from(b[1][3]) + 3) >> 2) as u8,
            ];
        }
    }
}

impl Rgb {
    pub(super) fn decode(jpeg: &[u8]) -> Result<Self> {
        let mut d = decoder(jpeg);
        d.decode_headers()?;
        let (w, h) = d.dimensions().context("no size")?;
        let mut px = vec![[0; 4]; w * h];
        let bands = bands(jpeg).filter(|b| b.rows * b.starts.len() >= h && b.rows * (b.starts.len() - 1) < h);
        if let Some(bands) = bands {
            let broken = AtomicBool::new(false);
            for_all(px.chunks_mut(bands.rows * w).enumerate().collect(), |(i, px)| {
                let rows = px.len() / w;
                if decoder(&bands.alone(i, rows)).decode_into(px.as_flattened_mut()).is_err() {
                    broken.store(true, Ordering::Relaxed);
                }
            });
            ensure!(!broken.into_inner(), "broken picture");
        } else {
            d.decode_into(px.as_flattened_mut())?;
        }
        Ok(Self { w, h, px })
    }

    /// Decode a JPEG and halve each band while it is still hot in cache.
    fn decode_and_halve(jpeg: &[u8]) -> Result<(Self, Self)> {
        let mut d = decoder(jpeg);
        d.decode_headers()?;
        let (w, h) = d.dimensions().context("no size")?;
        let bands = bands(jpeg).filter(|b| b.rows % 2 == 0 && b.rows * b.starts.len() >= h && b.rows * (b.starts.len() - 1) < h);
        let Some(bands) = bands else {
            let full = Self::decode(jpeg)?;
            let half = full.half();
            return Ok((full, half));
        };
        let (hw, hh) = (w / 2, h / 2);
        let mut full = vec![[0; 4]; w * h];
        let mut half = vec![[0; 4]; hw * hh];
        let broken = AtomicBool::new(false);
        for_all(
            full.chunks_mut(bands.rows * w).zip(half.chunks_mut((bands.rows / 2) * hw)).enumerate().collect(),
            |(i, (fpx, hpx))| {
                let rows = fpx.len() / w;
                if decoder(&bands.alone(i, rows)).decode_into(fpx.as_flattened_mut()).is_err() {
                    broken.store(true, Ordering::Relaxed);
                    return;
                }
                wide(|| halve_rows_wide(fpx, w, hpx));
            },
        );
        ensure!(!broken.into_inner(), "broken picture");
        Ok((Self { w, h, px: full }, Self { w: hw, h: hh, px: half }))
    }

    /// Overlap JPEG band decoding with relighting and halving so relight starts as soon as the first
    /// bands decode and never holds a whole-map intermediate `Relight` table in RAM.
    fn decode_relight_and_halve(jpeg: &[u8], day_path: &Path, other: &Image565) -> Result<(Self, Self)> {
        let mut d = decoder(jpeg);
        d.decode_headers()?;
        let (fw, fh) = d.dimensions().context("no size")?;
        let (ow, oh) = (other.width as usize, other.height as usize);
        let band_rows = 2 * RELIGHT_BAND;
        let parsed = bands(jpeg).filter(|b| {
            (fw, fh) == (2 * ow, 2 * oh)
                && ow % 2 == 0
                && oh % 2 == 0
                && b.rows == band_rows
                && b.rows * b.starts.len() >= fh
                && b.rows * (b.starts.len() - 1) < fh
        });
        let Some(bands) = parsed else {
            let (painted, day) = std::thread::scope(|s| {
                let day = s.spawn(|| load_images(day_path)?.into_iter().next().context("empty image file"));
                (Self::decode(jpeg), day.join().expect("day"))
            });
            let full = relight_all(&day?, other, painted?)?;
            let half = full.half();
            return Ok((full, half));
        };

        let num_bands = bands.starts.len();
        let spans = span_count(ow);
        let mut full = vec![[0u8; 4]; fw * fh];
        let mut half = vec![[0u8; 4]; ow * oh];
        let full_bands: Vec<Mutex<&mut [[u8; 4]]>> = full.chunks_mut(band_rows * fw).map(Mutex::new).collect();
        let half_bands: Vec<Mutex<&mut [[u8; 4]]>> = half.chunks_mut(RELIGHT_BAND * ow).map(Mutex::new).collect();
        let spans_left: Vec<AtomicUsize> = (0..num_bands).map(|_| AtomicUsize::new(spans)).collect();
        let broken = AtomicBool::new(false);
        let queue = (Mutex::new((VecDeque::<(usize, usize)>::with_capacity(num_bands), false)), Condvar::new());
        let next_band = AtomicUsize::new(0);
        let dec_workers = (threads() / 2).clamp(2, 3).min(num_bands);
        let dec_left = AtomicUsize::new(dec_workers);

        let load_res: Result<()> = std::thread::scope(|scope| {
            let full_ref = &full_bands;
            let half_ref = &half_bands;
            let spans_ref = &spans_left;
            let queue_ref = &queue;
            let bands_ref = &bands;
            let broken_ref = &broken;
            let next_ref = &next_band;
            let dec_left_ref = &dec_left;

            // Start decoding JPEG bands immediately while the main thread loads the day `.map`.
            let dec_handles: Vec<_> = (0..dec_workers)
                .map(|_| {
                    scope.spawn(move || {
                        loop {
                            let b = next_ref.fetch_add(1, Ordering::Relaxed);
                            if b >= num_bands || broken_ref.load(Ordering::Relaxed) {
                                break;
                            }
                            let ok = {
                                let mut px = lock(&full_ref[b]);
                                let rows = px.len() / fw;
                                decoder(&bands_ref.alone(b, rows)).decode_into(px.as_flattened_mut()).is_ok()
                            };
                            if !ok {
                                broken_ref.store(true, Ordering::Relaxed);
                                break;
                            }
                            lock(&queue_ref.0).0.push_back((b, 0));
                            queue_ref.1.notify_all();
                        }
                        if dec_left_ref.fetch_sub(1, Ordering::AcqRel) == 1 {
                            lock(&queue_ref.0).1 = true;
                            queue_ref.1.notify_all();
                        }
                    })
                })
                .collect();

            let day_res = load_images(day_path).and_then(|v| v.into_iter().next().context("empty image file"));
            let day = match day_res {
                Ok(d) => d,
                Err(e) => {
                    broken_ref.store(true, Ordering::Relaxed);
                    for h in dec_handles {
                        let _ = h.join();
                    }
                    return Err(e);
                }
            };
            if (day.width, day.height) != (other.width, other.height) {
                broken_ref.store(true, Ordering::Relaxed);
                for h in dec_handles {
                    let _ = h.join();
                }
                anyhow::bail!("two sizes of one map");
            }

            let relight_worker = || {
                let mut scratch = SpanScratch::default();
                loop {
                    let task = {
                        let mut q = lock(&queue_ref.0);
                        loop {
                            if broken_ref.load(Ordering::Relaxed) {
                                return;
                            }
                            if let Some((b, s)) = q.0.pop_front() {
                                if s + 1 < spans {
                                    q.0.push_back((b, s + 1));
                                }
                                break Some((b, s));
                            }
                            if q.1 {
                                break None;
                            }
                            q = queue_ref.1.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let Some((band, span)) = task else { break };
                    relight_span(&day, other, band, span, &full_ref[band], &mut scratch);
                    if spans_ref[band].fetch_sub(1, Ordering::AcqRel) == 1 {
                        let full_px = lock(&full_ref[band]);
                        let mut half_px = lock(&half_ref[band]);
                        wide(|| halve_rows_wide(&full_px, fw, &mut half_px));
                    }
                }
            };

            let relight_workers = threads().min(num_bands * spans);
            std::thread::scope(|rscope| {
                let relight_handles: Vec<_> = (1..relight_workers).map(|_| rscope.spawn(relight_worker)).collect();
                relight_worker();
                for h in relight_handles {
                    h.join().expect("relight");
                }
            });
            for h in dec_handles {
                h.join().expect("decode");
            }
            Ok(())
        });
        drop(full_bands);
        drop(half_bands);
        load_res?;
        ensure!(!broken.into_inner(), "broken picture");
        Ok((Self { w: fw, h: fh, px: full }, Self { w: ow, h: oh, px: half }))
    }

    pub(super) fn half(&self) -> Self {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = vec![[0; 4]; w * h];
        const ROWS: usize = 64;
        for_all(px.chunks_mut(ROWS * w).zip(self.px.chunks(2 * ROWS * self.w)).collect(), |(px, from)| {
            wide(|| halve_rows_wide(from, self.w, px));
        });
        Self { w, h, px }
    }

    /// Lay a smaller picture over it.
    fn lay(&mut self, (x, y): (usize, usize), over: &Self) -> Result<()> {
        ensure!(x + over.w <= self.w && y + over.h <= self.h, "{}x{} at {x},{y}", over.w, over.h);
        for (row, from) in self.px.chunks_exact_mut(self.w).skip(y).zip(over.px.chunks_exact(over.w)) {
            row[x..][..over.w].copy_from_slice(from);
        }
        Ok(())
    }

    /// The rectangle at `x`, `y`; the nearest pixel stands for those outside.
    pub(super) fn cut(&self, x: i32, y: i32, w: usize, h: usize) -> Vec<[u8; 4]> {
        let at = |v: i32, n: usize| v.clamp(0, n as i32 - 1) as usize;
        let mut out = Vec::with_capacity(w * h);
        for j in 0..h as i32 {
            let row = &self.px[at(y + j, self.h) * self.w..][..self.w];
            out.extend((0..w as i32).map(|i| row[at(x + i, self.w)]));
        }
        out
    }
}

fn decoder(jpeg: &[u8]) -> JpegDecoder<ZCursor<&[u8]>> {
    JpegDecoder::new_with_options(ZCursor::new(jpeg), DecoderOptions::new_fast().jpeg_set_out_colorspace(ColorSpace::RGBA))
}

/// Fast scan for JPEG restart markers (`0xff 0xd0..0xd7`), skipping 8-byte words without `0xff`.
fn restart_starts(data: &[u8]) -> Vec<usize> {
    let mut starts = vec![0usize];
    let mut i = 0;
    let n = data.len();
    while i + 8 <= n {
        let w = u64::from_ne_bytes(data[i..i + 8].try_into().unwrap());
        let has_ff = (!w).wrapping_sub(0x0101_0101_0101_0101) & w & 0x8080_8080_8080_8080;
        if has_ff != 0 {
            for j in i..i + 8 {
                if data[j] == 0xff && j + 1 < n && (0xd0..0xd8).contains(&data[j + 1]) {
                    starts.push(j + 2);
                }
            }
        }
        i += 8;
    }
    while i + 1 < n {
        if data[i] == 0xff && (0xd0..0xd8).contains(&data[i + 1]) {
            starts.push(i + 2);
        }
        i += 1;
    }
    starts
}

/// A picture that begins anew at some rows, by its restart markers: each band of rows is a picture for itself.
struct Bands<'a> {
    /// What comes before the pixels, and where in it the height and the distance of the markers are.
    head: &'a [u8],
    height: usize,
    distance: usize,
    /// Rows in a band, and where in `data` each begins.
    rows: usize,
    starts: Vec<usize>,
    data: &'a [u8],
}

/// `None`: there are no such markers, or the picture is not one of ours, with three colours of the same size.
fn bands(jpeg: &[u8]) -> Option<Bands<'_>> {
    let (mut at, mut height, mut distance, mut columns) = (2, None, None, 0);
    let two = |i: usize| Some(usize::from(u16::from_be_bytes([*jpeg.get(i)?, *jpeg.get(i + 1)?])));
    loop {
        let (kind, length) = (*jpeg.get(at + 1)?, two(at + 2)?);
        match kind {
            0xc0 => {
                let sizes = [11, 14, 17].map(|i| jpeg.get(at + i));
                (jpeg.get(at + 9) == Some(&3) && sizes == [Some(&0x11); 3]).then_some(())?;
                height = Some(at + 5);
                columns = two(at + 7)?.div_ceil(8);
            }
            0xdd => distance = Some(at + 4),
            0xda => {
                let (height, distance) = (height?, distance?);
                let blocks = two(distance)?;
                (blocks > 0 && blocks % columns == 0).then_some(())?;
                let (head, data) = jpeg.split_at_checked(at + 2 + length)?;
                let starts = restart_starts(data);
                return Some(Bands { head, height, distance, rows: 8 * blocks / columns, starts, data });
            }
            _ => {}
        }
        at += 2 + length;
    }
}

impl Bands<'_> {
    /// Band `i` as a picture of `rows` rows.
    fn alone(&self, i: usize, rows: usize) -> Vec<u8> {
        let end = self.starts.get(i + 1).map_or(self.data.len(), |e| e - 2);
        let mut out = Vec::with_capacity(self.head.len() + end - self.starts[i] + 2);
        out.extend_from_slice(self.head);
        out[self.height..][..2].copy_from_slice(&(rows as u16).to_be_bytes());
        out[self.distance..][..2].fill(0);
        out.extend_from_slice(&self.data[self.starts[i]..end]);
        out.extend([0xff, 0xd9]);
        out
    }
}

/// Shared full-resolution ground picture for [`Facings`], owning any background `.rhg` cache writer.
pub(super) struct GroundSource {
    full: Arc<Rgb>,
    cache_key: Option<CacheKey>,
    writer: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl GroundSource {
    fn new(full: Arc<Rgb>, cache_key: Option<CacheKey>, writer: Option<std::thread::JoinHandle<()>>) -> Self {
        Self { full, cache_key, writer: Mutex::new(writer) }
    }

    pub(super) fn cache_key(&self) -> Option<CacheKey> {
        self.cache_key
    }

    /// Cut `(x, y, w, h)` from the full 2× picture, clamping outside pixels.
    pub(super) fn cut_full(&self, x: i32, y: i32, w: usize, h: usize) -> Result<Vec<[u8; 4]>> {
        let mut out = Vec::new();
        cut_rgb_into(&self.full, x, y, w, h, &mut out);
        Ok(out)
    }
}

impl Drop for GroundSource {
    fn drop(&mut self) {
        if let Some(h) = lock(&self.writer).take() {
            let _ = h.join();
        }
    }
}

fn cut_rgb_into(rgb: &Rgb, x: i32, y: i32, w: usize, h: usize, out: &mut Vec<[u8; 4]>) {
    let (lw, lh) = (rgb.w, rgb.h);
    out.clear();
    out.reserve(w * h);
    let left_pad = (-x).max(0).min(w as i32) as usize;
    let x_start = x.max(0).min(lw as i32 - 1) as usize;
    let x_end = (x + w as i32).clamp(0, lw as i32) as usize;
    let mid_len = x_end.saturating_sub(x_start);
    let right_pad = w.saturating_sub(left_pad + mid_len);
    for j in 0..h as i32 {
        let sy = (y + j).clamp(0, lh as i32 - 1) as usize;
        let row = &rgb.px[sy * lw..][..lw];
        if left_pad > 0 {
            out.resize(out.len() + left_pad, row[0]);
        }
        if mid_len > 0 {
            out.extend_from_slice(&row[x_start..x_start + mid_len]);
        }
        if right_pad > 0 {
            out.resize(out.len() + right_pad, row[lw - 1]);
        }
    }
}

/// Part of the ground that is drawn again at a sprite's depth.
struct Piece<'tc> {
    sprite: usize,
    /// Its bank frames: they are the phases of the sway.
    frames: std::ops::RangeInclusive<u32>,
    world: FRect,
    tex: [Texture<'tc>; 2],
    /// Leaves; otherwise a still piece in front of the characters.
    wind: Option<Wind>,
}

/// The ground in tiles, its textures made on demand and pre-uploaded one 4 MB tile per idle frame ([`Tiles::prepare`]).
pub(in crate::render) struct Tiles<'tc> {
    /// Pixel pictures per zoom level; each level is dropped once all its tiles are uploaded.
    levels: Vec<Option<Arc<Rgb>>>,
    /// World rectangle of each tile, per zoom level (512×512 at 2×, 1024×1024 at 1×).
    world: Vec<Vec<FRect>>,
    /// For each zoom level (0 = 2×, 1 = 1×; or 0 = 1× alone).
    made: Vec<Vec<Option<Texture<'tc>>>>,
    staging: Vec<[u8; 4]>,
}

fn tile_grid(w: u32, h: u32, step: u32) -> Vec<FRect> {
    let mut out = Vec::new();
    for ty in (0..h).step_by(step as usize) {
        for tx in (0..w).step_by(step as usize) {
            out.push(FRect::new(tx as f32, ty as f32, step.min(w - tx) as f32, step.min(h - ty) as f32));
        }
    }
    out
}

impl<'tc> Tiles<'tc> {
    pub(super) fn from_levels(levels: Vec<Arc<Rgb>>, map_size: (u32, u32)) -> Self {
        let world: Vec<Vec<FRect>> = if levels.len() > 1 {
            vec![
                tile_grid(map_size.0, map_size.1, REMADE_TILE_2X),
                tile_grid(map_size.0, map_size.1, REMADE_TILE_1X),
            ]
        } else {
            vec![tile_grid(map_size.0, map_size.1, REMADE_TILE_1X)]
        };
        let made = world.iter().map(|g| (0..g.len()).map(|_| None).collect()).collect();
        let levels = levels.into_iter().map(Some).collect();
        Self { levels, world, made, staging: Vec::new() }
    }

    pub(super) fn new_calm(picture: Rgb) -> Self {
        let map_size = (picture.w as u32, picture.h as u32);
        Self::from_levels(vec![Arc::new(picture)], map_size)
    }

    /// The picture for a zoom.
    fn level(&self, zoom: f32) -> usize {
        usize::from(self.made.len() > 1 && zoom <= 1.)
    }

    pub(in crate::render) fn world(&self, zoom: f32) -> &[FRect] {
        &self.world[self.level(zoom)]
    }

    /// Tile `i` and the part of its texture that is no border.
    pub(in crate::render) fn get(&self, i: usize, zoom: f32) -> Option<(&Texture<'tc>, FRect)> {
        let tex = self.made[self.level(zoom)].get(i)?.as_ref()?;
        Some((tex, FRect::new(1., 1., tex.width() as f32 - 2., tex.height() as f32 - 2.)))
    }

    fn upload_tile<C>(&mut self, r: &SceneRenderer<'tc, C>, level: usize, index: usize) -> Result<Texture<'tc>> {
        let rgb = Arc::clone(self.levels[level].as_ref().context("tile source dropped")?);
        let k = (self.made.len() - level) as i32;
        let w_r = self.world[level][index];
        let (x, y, w, h) = (w_r.x as i32 * k - 1, w_r.y as i32 * k - 1, w_r.w as i32 * k + 2, w_r.h as i32 * k + 2);
        cut_rgb_into(&rgb, x, y, w as usize, h as usize, &mut self.staging);
        let bytes = self.staging.as_flattened();
        let mut tex = r.creator.create_texture_static(PixelFormat::RGBA32, w as u32, h as u32)?;
        tex.update(None, bytes, w as usize * 4)?;
        super::super::profile::texture(bytes.len());
        tex.set_blend_mode(BlendMode::None);
        tex.set_scale_mode(r.filter);
        Ok(tex)
    }

    /// Make every tile in view at this zoom, or pre-upload one off-screen tile (<= 4.2 MB).
    /// Returns `true` if any tile was uploaded on this frame.
    pub(in crate::render) fn prepare<C>(
        &mut self,
        r: &SceneRenderer<'tc, C>,
        cam: &Camera,
        view: (u32, u32),
        wanted: impl Fn(&FRect) -> bool,
    ) -> Result<bool> {
        if self.levels.iter().all(Option::is_none) {
            return Ok(false);
        }
        let now = self.level(cam.zoom);
        let visible_missing: Vec<usize> = (0..self.world[now].len())
            .filter(|&i| self.made[now][i].is_none() && wanted(&self.world[now][i]))
            .collect();
        if !visible_missing.is_empty() {
            for i in visible_missing {
                let tex = self.upload_tile(r, now, i)?;
                self.made[now][i] = Some(tex);
            }
            self.release_done();
            return Ok(true);
        }

        // No visible tiles needed: pre-upload one tile (<= 4.2 MB), preferring tiles visible at the
        // other zoom level first so crossing zoom = 1.0 never bursts multiple tiles in one frame.
        let center = cam.center(view);
        let dist2 = |lvl: usize, i: usize| {
            let r = self.world[lvl][i];
            let (dx, dy) = (r.x + r.w * 0.5 - center.0, r.y + r.h * 0.5 - center.1);
            dx * dx + dy * dy
        };
        let other_visible = (self.made.len() > 1).then(|| {
            let other = 1 - now;
            (0..self.world[other].len())
                .filter(|&i| self.made[other][i].is_none() && wanted(&self.world[other][i]))
                .min_by(|&a, &b| dist2(other, a).total_cmp(&dist2(other, b)))
                .map(|i| (other, i))
        }).flatten();
        let next = other_visible.or_else(|| {
            (0..self.made.len()).find_map(|off| {
                let lvl = (now + off) % self.made.len();
                (0..self.world[lvl].len())
                    .filter(|&i| self.made[lvl][i].is_none())
                    .min_by(|&a, &b| dist2(lvl, a).total_cmp(&dist2(lvl, b)))
                    .map(|i| (lvl, i))
            })
        });
        if let Some((lvl, i)) = next {
            let tex = self.upload_tile(r, lvl, i)?;
            self.made[lvl][i] = Some(tex);
            self.release_done();
            return Ok(true);
        }
        self.release_done();
        Ok(false)
    }

    fn release_done(&mut self) {
        for (lvl, made) in self.made.iter().enumerate() {
            if made.iter().all(Option::is_some) {
                self.levels[lvl] = None;
            }
        }
        if self.levels.iter().all(Option::is_none) {
            self.staging = Vec::new();
        }
    }

    /// The whole picture at twice the size (for Sherwood-night crowns).
    pub(super) fn full(&self) -> Option<&Rgb> {
        self.levels.first()?.as_deref()
    }
}

pub(super) struct Ground<'tc> {
    pieces: Vec<Piece<'tc>>,
    /// Bank frames of moving water: it lies on the ground, and over its leaves.
    water: Vec<u32>,
    /// The new water, if this map has a river.
    pub(super) stream: Option<Water<'tc>>,
    /// Was it made for the night? Then the crowns are cut from it.
    pub(super) night: bool,
    /// What lies on a town.
    pub(super) facings: Option<Facings<'tc>>,
}

impl Ground<'_> {
    pub(super) fn has(&self, frame: u32) -> bool {
        self.water.contains(&frame) || self.facings.as_ref().is_some_and(|f| f.has(frame)) || self.pieces.iter().any(|p| p.frames.contains(&frame))
    }

    pub(super) fn draw_piece<T: RenderTarget>(&self, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera, tick: f64, way: Option<Way>) -> Result<bool> {
        if self.stream.as_ref().map_or(Ok(false), |s| s.draw(canvas, p, cam, tick))? {
            return Ok(true);
        }
        let Some(piece) = self.pieces.iter().find(|piece| piece.frames.contains(&p.bank_frame)) else { return Ok(false) };
        piece.draw(canvas, p.bank_frame, way, cam, if piece.wind.is_some() { 0.5 } else { 1. })?;
        Ok(true)
    }
}

impl Piece<'_> {
    fn draw<T: RenderTarget>(&self, canvas: &mut Canvas<T>, frame: u32, way: Option<Way>, cam: &Camera, opacity: f32) -> Result<()> {
        let dst = cam.rect(self.world.x, self.world.y, self.world.w, self.world.h);
        let (vw, vh) = canvas.output_size()?;
        if dst.x >= vw as f32 || dst.y >= vh as f32 || dst.x + dst.w <= 0. || dst.y + dst.h <= 0. {
            return Ok(());
        }
        let tex = &self.tex[usize::from(cam.zoom <= 1.)];
        if let Some(wind) = &self.wind {
            let (first, last) = (*self.frames.start(), *self.frames.end());
            let next = way.map(|w| w.next).filter(|n| self.frames.contains(n)).map(|n| (n - first) as usize);
            let swung = swing_on((frame - first) as usize, next, (last - first + 1) as usize, way);
            let (vertices, indices) = wind.mesh(swung, dst, opacity);
            canvas.render_geometry(&vertices, Some(tex), &indices[..])?;
        } else {
            canvas.copy(tex, None, dst)?;
        }
        super::super::profile::copies(1);
        Ok(())
    }
}

impl Remade<'_> {
    /// The original's water, smoothed.
    pub(in crate::render) fn calm_water(&self, frame: u32) -> Option<&[u8]> {
        self.water.get(&frame).map(Vec::as_slice)
    }
}

impl<'tc, C> SceneRenderer<'tc, C> {
    pub(in crate::render) fn has_new_ground(&self) -> bool {
        self.remade.as_ref().is_some_and(|r| r.ground.is_some())
    }

    /// Bend the leaves of the ground picture, before anyone is drawn on it.
    pub(in crate::render) fn draw_swaying_ground<T: RenderTarget<Context = C>>(
        &self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
    ) -> Result<()> {
        self.draw_leaves(canvas, scene, cam, tick, None)
    }

    /// Water has just been drawn at `p`: put the leaves that hang over it back.
    pub(in crate::render) fn draw_leaves_over_water<T: RenderTarget<Context = C>>(
        &self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        p: &Placement,
        cam: &Camera,
        tick: u64,
    ) -> Result<()> {
        let water = self.remade.as_ref().and_then(|r| r.ground.as_ref()).is_some_and(|g| g.water.contains(&p.bank_frame));
        match self.bank.frame(p.bank_frame).filter(|_| water) {
            Some(f) => self.draw_leaves(canvas, scene, cam, tick, Some(FRect::new(p.x as f32, p.y as f32, f32::from(f.width), f32::from(f.height)))),
            None => Ok(()),
        }
    }

    /// Those of the trees that reach into `area`.
    fn draw_leaves<T: RenderTarget<Context = C>>(
        &self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
        area: Option<FRect>,
    ) -> Result<()> {
        let touches = |a: &FRect, b: &FRect| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
        for piece in self.remade.iter().filter_map(|r| r.ground.as_ref()).flat_map(|g| &g.pieces).filter(|p| p.wind.is_some()) {
            if area.is_some_and(|a| !touches(&a, &piece.world)) {
                continue;
            }
            if let Some(p) = scene.sprite_placement_at(piece.sprite, tick).filter(|p| piece.frames.contains(&p.bank_frame)) {
                let way = Way::of(&scene.sprites[piece.sprite], tick, self.scenery_fraction);
                piece.draw(canvas, p.bank_frame, way, cam, 1.)?;
            }
        }
        Ok(())
    }

    /// The new ground of this map, if there is one.
    pub(super) fn load_ground(&self, scene: &Scene, dir: Option<&Path>) -> Result<Option<(Ground<'tc>, Tiles<'tc>)>> {
        let name = scene.backdrop_path.file_stem().unwrap_or_default().to_string_lossy();
        let size = (scene.backdrop.width, scene.backdrop.height);
        // The epilogue's camp at night is another picture of the same name.
        let time = scene.backdrop_path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().to_lowercase();
        let own = if time == "day" { name.to_string() } else { format!("{name}-{time}") };
        let town = TOWNS.iter().find(|g| g.0.eq_ignore_ascii_case(&name) && g.1 == size);
        let Some((name, _, jpeg)) = town.or_else(|| GROUNDS.iter().find(|g| g.0.eq_ignore_ascii_case(&own) && g.1 == size)) else { return Ok(None) };
        let things: Vec<_> = THINGS.iter().filter(|t| t.0.starts_with(&format!("{name}-{time}-"))).copied().collect();
        let (fw, fh) = (2 * size.0 as usize, 2 * size.1 as usize);

        let read_bytes = |name: &str, jpeg: &'static [u8]| -> Result<std::borrow::Cow<'static, [u8]>> {
            match dir {
                Some(dir) => Ok(std::borrow::Cow::Owned(std::fs::read(dir.join(format!("{name}.jpg")))?)),
                None => Ok(std::borrow::Cow::Borrowed(jpeg)),
            }
        };
        let needs_relight = town.is_some() && things.is_empty() && time != "day";
        let day_path = needs_relight.then(|| day_map_path(&scene.backdrop_path)).transpose()?;
        let cache_key = if town.is_some() && dir.is_none() {
            ground_key(name, size, jpeg, &things, &scene.backdrop, day_path.as_deref())
        } else {
            None
        };
        // Only relit towns (night and fog) cache the ground picture; day towns unpack straight from JPEG.
        let cached = needs_relight
            .then_some(cache_key)
            .flatten()
            .and_then(|k| GroundCache::load_all(k, fw, fh, 2 * RELIGHT_BAND));
        let (full, half, writer) = if let Some((full, half)) = cached {
            (Arc::new(full), half, None)
        } else {
            let (full, half) = if !things.is_empty() {
                let mut full = Rgb::decode(&read_bytes(name, jpeg)?)?;
                for (name, at, jpeg) in things {
                    full.lay(at, &Rgb::decode(&read_bytes(name, jpeg)?)?)?;
                }
                ensure!((full.w, full.h) == (fw, fh), "{name}: {}x{}", full.w, full.h);
                let half = full.half();
                (full, half)
            } else if let Some(day_path) = day_path.as_deref() {
                Rgb::decode_relight_and_halve(&read_bytes(name, jpeg)?, day_path, &scene.backdrop)?
            } else {
                Rgb::decode_and_halve(&read_bytes(name, jpeg)?)?
            };
            ensure!((full.w, full.h) == (fw, fh), "{name}: {}x{}", full.w, full.h);
            let full = Arc::new(full);
            let writer = if needs_relight && let Some(key) = cache_key {
                let full_bg = Arc::clone(&full);
                Some(std::thread::spawn(move || {
                    let _ = GroundCache::write(key, &full_bg, 2 * RELIGHT_BAND);
                }))
            } else {
                None
            };
            (full, half, writer)
        };
        let levels = [&*full, &half];
        let pieces = (0..scene.sprites.len()).filter_map(|i| self.cut_piece(scene, i, levels).transpose()).collect::<Result<Vec<Piece<'tc>>>>()?;
        let water = (0..scene.sprites.len()).filter(|&i| is_water(scene, i));
        let water = water.flat_map(|i| scene.sprites[i].group().frames.iter().map(|f| f.bank_frame)).collect();
        // Without it, the original's.
        let stream = self.load_water(scene, name, levels, dir).map_err(|e| eprintln!("warning: remade water: {e:#}")).ok().flatten();
        let source = Arc::new(GroundSource::new(Arc::clone(&full), cache_key, writer));
        let facings = town.map(|t| self.find_facings(scene, t.0, Arc::clone(&source), |f| pickups::has(f) || pieces.iter().any(|p| p.frames.contains(&f)))).transpose()?;
        let night = time == "night" && town.is_none();
        let ground = Ground { pieces, water, stream, night, facings };
        Ok(Some((ground, Tiles::from_levels(vec![full, Arc::new(half)], size))))
    }

    /// What the sprite shows of the ground, from the new picture. `None`: it is something else.
    fn cut_piece(&self, scene: &Scene, i: usize, levels: [&Rgb; 2]) -> Result<Option<Piece<'tc>>> {
        let sprite = &scene.sprites[i];
        // A door that stands open now may differ little from the wall, but it is no part of it.
        if sprite.kind != SpriteKind::Element {
            return Ok(None);
        }
        let frames = sprite.group().frames.iter().map(|f| f.bank_frame);
        let (Some(first), Some(last)) = (frames.clone().min(), frames.max()) else { return Ok(None) };
        let Some(p) = scene.sprite_placement_at(i, 0).filter(|p| p.bank_frame == first) else { return Ok(None) };
        let (w, h, px) = self.bank.decode_565(first)?;
        let clear = |c: u16| matches!(c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT);
        let leaves = is_checkered(&px, w as usize, 1);
        if !leaves && (first != last || scene.actor_of_sprite(i).is_some() || !same_as_ground(scene, p, w, &px, clear)) {
            return Ok(None);
        }
        let cuts = [
            levels[0].cut(p.x * 2, p.y * 2, w as usize * 2, h as usize * 2),
            levels[1].cut(p.x, p.y, w as usize, h as usize),
        ];
        self.build_piece(i, first..=last, p, w, h, &px, leaves, cuts)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_piece(
        &self,
        i: usize,
        frames: std::ops::RangeInclusive<u32>,
        p: Placement,
        w: u32,
        h: u32,
        px: &[u16],
        leaves: bool,
        mut cuts: [Vec<[u8; 4]>; 2],
    ) -> Result<Option<Piece<'tc>>> {
        let clear = |c: u16| matches!(c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT);
        // Its outline at twice the size, without the holes between single leaves and pixels.
        let (w2, h2) = (2 * w as usize, 2 * h as usize);
        let solid: Vec<f32> = (0..w2 * h2).map(|i| f32::from(u8::from(!clear(px[i / w2 / 2 * w as usize + i % w2 / 2])))).collect();
        let (sigma, full) = if leaves { (2., 0.5) } else { (0.8, 1.) };
        let near = blurred(&solid, w2, sigma);
        let room = blurred(&vec![1.; w2 * h2], w2, sigma);
        let cover: Vec<f32> = near.iter().zip(&room).map(|(n, r)| ((n / r / full - 0.25) * 2.).clamp(0., 1.)).collect();
        let mut texture = |level: usize| {
            let k = 2 >> level;
            let (tw, th) = (w as usize * k, h as usize * k);
            let cut = &mut cuts[level];
            for (j, c) in cut.iter_mut().enumerate() {
                let (x, y) = (j % tw * (2 / k), j / tw * (2 / k));
                let a = if k == 2 { cover[j] } else { [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(u, v)| cover[(y + v) * w2 + x + u]).sum::<f32>() / 4. };
                c[3] = (a * 255.).round() as u8;
            }
            self.upload_ground(cut, tw as u32, th as u32, BlendMode::Blend)
        };
        Ok(Some(Piece {
            sprite: i,
            frames,
            world: FRect::new(p.x as f32, p.y as f32, w as f32, h as f32),
            tex: [texture(0)?, texture(1)?],
            // From the foot of the tree.
            wind: leaves.then(|| Wind { size: (w, h), root: (w as f32 / 2., h as f32) }),
        }))
    }

    pub(super) fn upload_ground(&self, px: &[[u8; 4]], w: u32, h: u32, blend: BlendMode) -> Result<Texture<'tc>> {
        let mut t = self.creator.create_texture_static(PixelFormat::RGBA32, w, h)?;
        t.update(None, px.as_flattened(), w as usize * 4)?;
        super::super::profile::texture(px.len() * 4);
        t.set_blend_mode(blend);
        t.set_scale_mode(self.filter);
        Ok(t)
    }
}

/// Path to the original's day `.map` for the fog or night backdrop at `path`.
fn day_map_path(path: &Path) -> Result<PathBuf> {
    let (time, file) = (path.parent().context("no folder")?, path.file_name().context("no name")?.to_string_lossy());
    let find = |dir: &Path, name: &str| {
        let mut all = std::fs::read_dir(dir).into_iter().flatten().flatten();
        all.find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
    };
    time.parent().and_then(|p| find(p, "Day")).and_then(|d| find(&d, &file)).with_context(|| format!("no {file} by day"))
}

/// The original's day picture of the map whose fog or night is at `path`.
#[cfg(test)]
fn by_day(path: &Path) -> Result<Image565> {
    load_images(&day_map_path(path)?)?.into_iter().next().context("empty image file")
}

/// Is a sprite just a piece of the backdrop it lies on?
fn same_as_ground(scene: &Scene, p: Placement, w: u32, px: &[u16], clear: impl Fn(u16) -> bool) -> bool {
    let ground = &scene.backdrop;
    let (mut n, mut off, mut lean) = (0i32, 0i32, 0i32);
    for (i, &c) in px.iter().enumerate().filter(|(_, c)| !clear(**c)) {
        let (x, y) = (p.x + (i as u32 % w) as i32, p.y + (i as u32 / w) as i32);
        if (0..ground.width as i32).contains(&x) && (0..ground.height as i32).contains(&y) {
            let q = rgb565_to_rgb888(ground.pixels[(y as u32 * ground.width + x as u32) as usize]);
            let diff = rgb565_to_rgb888(c).iter().zip(q).map(|(&a, b)| i32::from(a) - i32::from(b)).collect::<Vec<_>>();
            n += 1;
            off += diff.iter().map(|d| d.abs()).sum::<i32>() / 3;
            lean += diff.iter().sum::<i32>() / 3;
        }
    }
    // A shadow on dark ground differs little too, but all to one side.
    n >= 200 && off < 14 * n && 2 * lean.abs() < off
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::bank::SpriteBank;
    use crate::gamedata::test_game_data;
    use crate::render::DrawOptions;
    use sdl3::surface::Surface;

    /// Every ground has the restart markers that let threads share it; without them, it is the same picture, only later.
    #[test]
    fn grounds_unpack_in_bands() {
        for (name, (w, h), jpeg) in GROUNDS.iter().chain(&TOWNS) {
            let bands = bands(jpeg).unwrap_or_else(|| panic!("{name} has no restart markers"));
            assert!(bands.starts.len() > 4 && (2 * *h as usize).div_ceil(bands.rows) == bands.starts.len(), "{name}");
            assert!(bands.rows * 2 * (*w as usize) < 3_000_000, "{name}");
        }
        let jpeg = GROUNDS[0].2;
        let all = Rgb::decode(jpeg).unwrap();
        let whole = decoder(jpeg).decode().unwrap();
        assert!(all.px.as_flattened() == whole);
    }

    #[test]
    fn towns_are_painted_for_all_their_lights() {
        let Some(gd) = test_game_data() else { return };
        for (name, size, _) in &TOWNS {
            for time in ["Day", "Fog", "Night", "Custom1"] {
                let there = gd.find(&["DATA", "Levels", time, &format!("{name}.map")]).is_some();
                assert_eq!(there, IN_TOWN.iter().any(|m| (m.1, m.2) == (*name, time)), "{name} {time}");
            }
            assert!(size.0 % 2 == 0 && size.1 % 2 == 0);
        }
        for (mission, name, time) in IN_TOWN {
            let scene = Scene::load(&gd, mission).unwrap();
            assert!(scene.backdrop_path.parent().unwrap().ends_with(time), "{mission}");
            assert!(scene.backdrop_path.file_stem().unwrap().eq_ignore_ascii_case(name));
            let day = by_day(&scene.backdrop_path).unwrap();
            assert_eq!(day.pixels == scene.backdrop.pixels, time == "Day");
        }
    }

    /// A mission on each map, and the pieces of its ground that stand still.
    const MISSIONS: [(&str, usize); GROUNDS.len()] = [("Tac01_FoA_MP", 1), ("Tac02_FoB_EC", 0), ("Tac03_FoC_MP", 1), ("Sherwood", 0), ("SherwoodOutro", 0)];

    /// A mission for every light of every town, and the time it plays.
    const IN_TOWN: [(&str, &str, &str); 15] = [
        ("Str02_Der_MP", "Derby", "Day"),
        ("H03_Der_MK", "Derby", "Fog"),
        ("S04_Der_EC", "Derby", "Night"),
        ("S05_Yrk_EC", "York", "Day"),
        ("Str03_Yor_MK", "York", "Fog"),
        ("H10_Yor_VL", "York", "Night"),
        ("H01_Lin_VL", "Lincoln", "Day"),
        ("Str01_Lin_EC", "Lincoln", "Fog"),
        ("H05_Lin_EC", "Lincoln", "Night"),
        ("H04_Lei_VL", "Leicester", "Day"),
        ("S02_Lei_MP", "Leicester", "Night"),
        ("S01_Not_VL", "Nottingham", "Day"),
        ("H09_Not_VL", "Nottingham", "Fog"),
        ("H02_Not_EC", "Nottingham", "Night"),
        ("H07_Not_MK", "Nottingham", "Custom1"),
    ];

    /// York's door on the castle wall looks much like the closed one that is painted, and must be drawn all the same.
    #[test]
    fn an_open_door_is_no_part_of_the_ground() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let mut scene = Scene::load(&gd, "S05_Yrk_EC").unwrap();
        scene.activate_patch(3, 0).unwrap();
        let canvas = Canvas::from_surface(Surface::new(64, 64, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        r.set_remade_art(true, &scene);
        let door = scene.sprites.iter().find(|s| s.object().name.contains("Patch05")).unwrap().group().frames[0].bank_frame;
        assert!(bank.frame(door).unwrap().width > 1);
        let ground = r.remade.as_ref().unwrap().ground.as_ref().unwrap();
        assert!(ground.pieces.iter().all(|p| !p.frames.contains(&door)));
        assert!(ground.facings.as_ref().unwrap().has(door));
    }

    #[test]
    fn new_grounds_lie_where_the_old_ones_did() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let forest = MISSIONS.iter().zip(&GROUNDS).map(|(&(mission, still), g)| (mission, still, g));
        let town = |name: &str| TOWNS.iter().find(|t| t.0 == name).unwrap();
        for (mission, still, (name, size, _)) in forest.chain(IN_TOWN.iter().map(|m| (m.0, 0, town(m.1)))) {
            let scene = Scene::load(&gd, mission).unwrap();
            assert_eq!(size, &(scene.backdrop.width, scene.backdrop.height), "{name}");
            let mut canvas = Canvas::from_surface(Surface::new(size.0, size.1, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
            let cam = Camera::centered_on((size.0 as f32 / 2., size.1 as f32 / 2.), *size, 1.);
            let mut shot = |on| {
                r.set_remade_art(on, &scene);
                assert_eq!(r.has_new_ground(), on, "{name}");
                r.draw(&mut canvas, &scene, &cam, 20, DrawOptions::default()).unwrap();
                canvas.read_pixels(None).unwrap().with_lock(|px| px.to_vec())
            };
            let (mut old, new) = (shot(false), shot(true));
            assert!(old != new);
            if name.ends_with("-night") {
                // Over it, the original draws the crowns and the water of the day.
                old = scene.backdrop.pixels.iter().map(|&c| rgb565_to_rgb888(c)).flat_map(|[r, g, b]| [r, g, b, 255]).collect();
            }
            // The same light on every part of the map.
            const CELL: usize = 64;
            let w = size.0 as usize;
            let mean = |px: &[u8], cx: usize, cy: usize| {
                let sum: u32 = (0..CELL * CELL).map(|i| px[4 * ((cy * CELL + i / CELL) * w + cx * CELL + i % CELL)..][..3].iter().map(|&c| u32::from(c)).sum::<u32>()).sum();
                sum as f32 / (3 * CELL * CELL) as f32
            };
            // The original's pigs, cows and the banners of Nottingham's gate by night have the light of day; the new ones do not.
            let beast = |cx: usize, cy: usize| scene.sprites.iter().filter(|s| ["cochon", "vache", "drapeau06"].iter().any(|n| s.object().name.contains(n))).any(|s| {
                let f = &s.group().frames[0];
                let b = bank.frame(f.bank_frame).unwrap();
                let hit = |at: i32, long: u16, c: usize| at < ((c + 1) * CELL) as i32 && at + i32::from(long) > (c * CELL) as i32;
                hit(s.origin.0 + i32::from(f.x), b.width, cx) && hit(s.origin.1 + i32::from(f.y), b.height, cy)
            });
            for (cx, cy) in (0..size.1 as usize / CELL).flat_map(|y| (0..w / CELL).map(move |x| (x, y))) {
                if scene.backdrop_path.parent().unwrap().ends_with("Night") && beast(cx, cy) {
                    continue;
                }
                let (a, b) = (mean(&old, cx, cy), mean(&new, cx, cy));
                assert!((a - b).abs() < 14., "{name} at {cx},{cy}: {a} became {b}");
            }
            let pieces = &r.remade.as_ref().unwrap().ground.as_ref().unwrap().pieces;
            // Every see-through tree is cut anew.
            let see_through = |s: &&crate::scene::Sprite| {
                let (w, _, px) = bank.decode_565(s.group().frames[0].bank_frame).unwrap();
                s.object().name.contains("Arbre") && is_checkered(&px, w as usize, 1)
            };
            let trees = scene.sprites.iter().filter(see_through).count();
            assert_eq!(trees, if name.starts_with("Sherwood") || TOWNS.iter().any(|t| t.0 == *name) { 0 } else { 8 });
            assert_eq!(pieces.iter().filter(|p| p.wind.is_some()).count(), trees, "{name}");
            let others: Vec<_> = pieces.iter().filter(|p| p.wind.is_none()).map(|p| (&scene.sprites[p.sprite].object().name, p.world)).collect();
            assert_eq!(others.len(), still, "{name}: {others:?}");
        }
    }
}
