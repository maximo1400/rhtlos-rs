//! Sprites that lie on a painted town **[eng]**: walls and roofs in front of rooms, doors, drawbridges, candles, fires
//! and moving water. The original cut them from its own picture of the town, often with a rim or a whole square of it [data]. Where they
//! still show just that, the painting is drawn; what is theirs comes from the HD pack if there is one, whatever its
//! options say, and fades into the painting.

use super::ahead::{Ahead, for_all, lock};
use super::cache::{CacheKey, FacingCache, facing_key};
use super::ground::GroundSource;
use super::relight::{blur, stretched};
use super::{Image, Picture, calm, is_checkered, moving};
use crate::formats::backdrop::Image565;
use crate::formats::bank::SpriteBank;
use crate::formats::rhs::{RhsFrame, RhsObject};
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT, rgb565_to_rgb888, sprite_pixel_rgba};
use crate::render::{Camera, SceneRenderer, profile};
use crate::scene::{Placement, Scene, SpriteKind};
use anyhow::Result;
use sdl3::render::{Canvas, RenderTarget, Texture};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// By how much a sprite must differ from the old ground to count as something else, and to count wholly: one step of
/// 16-bit colour is 8.
const SAME: f32 = 9.;
const OTHER: f32 = 21.;
/// The pack's masonry has harder edges than the painting's: no finer mark stands out by more than this.
const EDGE: f32 = 45.;
/// Frames with more pixels than this are made ahead of time.
const BIG: u32 = 2000;
/// By its name a river, it is the turning wheel of Leicester's mill, with some water at its foot [data].
const WHEEL: &str = "Leicester - riviere_b3";

/// The ground around one sprite, old and new.
struct Site {
    #[allow(dead_code)]
    at: (i32, i32),
    size: (usize, usize),
    old: Vec<[u8; 3]>,
    /// At twice the size.
    new: Vec<[u8; 4]>,
    /// The mean of its frames, if it is water.
    water: Option<Vec<[u8; 3]>>,
    smoke: bool,
    /// Where a frame shows the old ground only if it is exactly that, by pixel; empty: nowhere. By night a dark wall is
    /// much like the dark room behind it, and a drawbridge like the moat.
    exact: Vec<bool>,
}

/// Lightweight site descriptor; the full [`Site`] (ground cuts, water mean, exact masks) is built on first use.
struct LazySite {
    at: (i32, i32),
    size: (usize, usize),
    name: String,
    kind: SpriteKind,
    frames: Vec<(u32, i32, i32)>,
    built: OnceLock<Site>,
}

impl LazySite {
    fn place(&self, p: &Placement, (w, h): (usize, usize)) -> Option<(usize, usize)> {
        let (x, y) = (usize::try_from(p.x - self.at.0).ok()?, usize::try_from(p.y - self.at.1).ok()?);
        (x + w <= self.size.0 && y + h <= self.size.1).then_some((x, y))
    }

    fn get(&self, old: &Image565, bank: &SpriteBank, ground: &GroundSource) -> Result<&Site> {
        if let Some(s) = self.built.get() {
            return Ok(s);
        }
        let ((l, t), size) = (self.at, self.size);
        let (r, b) = (l + size.0 as i32, t + size.1 as i32);
        let at = |v: i32, n: u32| v.clamp(0, n as i32 - 1) as usize;
        let under = (t..b).flat_map(|y| (l..r).map(move |x| (x, y)));
        let old_px: Vec<_> = under.map(|(x, y)| rgb565_to_rgb888(old.pixels[at(y, old.height) * old.width as usize + at(x, old.width)])).collect();
        let wheel = self.name == WHEEL;
        let water = if !wheel && (calm::is_water(&self.name) || self.name.contains("bulles")) {
            let mut sums = vec![[0u32; 4]; old_px.len()];
            for &(frame, fx, fy) in &self.frames {
                let (w, _, px) = bank.decode_565(frame)?;
                let (x, y) = ((fx - l) as usize, (fy - t) as usize);
                for (i, &c) in px.iter().enumerate().filter(|(_, c)| !clear(**c)) {
                    let sum = &mut sums[(y + i / w as usize) * size.0 + x + i % w as usize];
                    sum.iter_mut().zip(rgb565_to_rgb888(c).into_iter().chain([1])).for_each(|(s, v)| *s += u32::from(v));
                }
            }
            Some(sums.iter().map(|s| std::array::from_fn(|c| ((s[c] + s[3] / 2) / s[3].max(1)) as u8)).collect())
        } else {
            None
        };
        // Walls and roofs repeat the old ground exactly or not at all [data]. What moves, a drawbridge or its winch,
        // may have a piece of ground with it, in every frame. With a single frame it is a wall too, whatever its name.
        let exact = if wheel || self.name.to_lowercase().contains("patch") {
            vec![true; old_px.len()]
        } else if self.kind == SpriteKind::Element {
            Vec::new()
        } else {
            let (mut covered, mut all) = (vec![0; old_px.len()], 0);
            for &(frame, fx, fy) in &self.frames {
                let (w, _, px) = bank.decode_565(frame)?;
                if px.len() < 2 {
                    continue;
                }
                all += 1;
                let (x, y) = ((fx - l) as usize, (fy - t) as usize);
                for i in (0..px.len()).filter(|&i| !clear(px[i])) {
                    covered[(y + i / w as usize) * size.0 + x + i % w as usize] += 1;
                }
            }
            covered.into_iter().map(|n| all == 1 || n < all).collect()
        };
        let built = Site {
            at: (l, t),
            size,
            old: old_px,
            new: ground.cut_full(2 * l, 2 * t, 2 * size.0, 2 * size.1)?,
            water,
            smoke: self.name.contains("fumee"),
            exact,
        };
        let _ = self.built.set(built);
        Ok(self.built.get().expect("just set"))
    }
}

/// Lazily uploaded textures for one facing frame: each zoom level is uploaded only when needed.
struct Made<'tc> {
    tex: [Option<Texture<'tc>>; 2],
    img: [Option<Image>; 2],
}

/// Collects computed facings and writes the `.rhf` disk cache once all `big` frames are ready,
/// or writes the already-computed subset on drop so even short runs populate the cache.
struct FacingRecorder {
    key: CacheKey,
    keys: Vec<Key>,
    slots: Vec<Mutex<Option<Arc<Option<[Image; 2]>>>>>,
    done: AtomicUsize,
    started: AtomicBool,
    had_partial: bool,
    writer: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl FacingRecorder {
    fn record(&self, n: usize, value: Arc<Option<[Image; 2]>>) {
        let mut slot = lock(&self.slots[n]);
        if slot.is_some() {
            return;
        }
        *slot = Some(value);
        drop(slot);
        if self.done.fetch_add(1, Ordering::AcqRel) + 1 == self.keys.len() && !self.started.swap(true, Ordering::AcqRel) {
            let kept: Vec<Arc<Option<[Image; 2]>>> = self.slots.iter().filter_map(|s| lock(s).take()).collect();
            if kept.len() != self.keys.len() {
                return;
            }
            let (key, keys) = (self.key, self.keys.clone());
            let handle = std::thread::spawn(move || {
                let items: Vec<(Key, Option<&[Image; 2]>)> = keys.iter().copied().zip(kept.iter().map(|v| v.as_ref().as_ref())).collect();
                let _ = FacingCache::write(key, &items);
            });
            *lock(&self.writer) = Some(handle);
        }
    }
    fn flush(&self) {
        if let Some(h) = lock(&self.writer).take() {
            let _ = h.join();
            return;
        }
        // If no cache file existed yet and some frames finished, save those so the next run hits them.
        if !self.had_partial && self.done.load(Ordering::Acquire) > 0 && !self.started.swap(true, Ordering::AcqRel) {
            let mut pairs: Vec<(Key, Arc<Option<[Image; 2]>>)> = Vec::new();
            for (i, slot) in self.slots.iter().enumerate() {
                if let Some(val) = lock(slot).take() {
                    pairs.push((self.keys[i], val));
                }
            }
            if !pairs.is_empty() {
                let items: Vec<(Key, Option<&[Image; 2]>)> = pairs.iter().map(|(k, v)| (*k, v.as_ref().as_ref())).collect();
                let _ = FacingCache::write(self.key, &items);
            }
        }
    }
}

impl Drop for FacingRecorder {
    fn drop(&mut self) {
        self.flush();
    }
}

pub(super) struct Facings<'tc> {
    sites: Arc<Vec<LazySite>>,
    old: Arc<Image565>,
    ground: Arc<GroundSource>,
    /// By bank frame: an object may stand in several places.
    sites_of: HashMap<u32, Vec<usize>>,
    /// Each frame where it is drawn, uploaded per zoom level on demand; `None` if the original's own is drawn.
    made: RefCell<HashMap<Key, Option<Made<'tc>>>>,
    /// Warm disk cache of pre-computed facings, if present.
    cache: Option<Arc<FacingCache>>,
    /// The precomputed frames in order, and their index by key.
    big_keys: Vec<Key>,
    big: HashMap<Key, usize>,
    ahead: Option<Ahead<Result<Arc<Option<[Image; 2]>>>>>,
    recorder: Option<Arc<FacingRecorder>>,
    preupload_next: Cell<usize>,
}

impl Drop for Facings<'_> {
    fn drop(&mut self) {
        self.ahead = None;
        if let Some(rec) = &self.recorder {
            rec.flush();
        }
    }
}

/// Bank frame and where it lies.
type Key = (u32, i32, i32);

fn clear(c: u16) -> bool {
    matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT)
}

/// The frame `px` at twice its size, from the pack if it is there.
fn doubled(bank: &SpriteBank, frame: u32, w: usize, px: &[u16]) -> Vec<[u8; 4]> {
    if let Some((_, _, px)) = moving::doubled(bank, frame) {
        return px.into_iter().map(sprite_pixel_rgba).collect();
    }
    let h = px.len() / w;
    let mut rgba: Vec<u8> = px.iter().flat_map(|&c| sprite_pixel_rgba(c)).collect();
    crate::render::bleed_transparent_rgb(&mut rgba, w as u32, h as u32);
    let planes: [Vec<f32>; 3] = std::array::from_fn(|c| rgba.iter().skip(c).step_by(4).map(|&v| f32::from(v)).collect());
    let mut rows = [Vec::new(), Vec::new(), Vec::new()];
    let mut art = Vec::with_capacity(4 * w * h);
    for v in 0..2 * h {
        planes.iter().zip(&mut rows).for_each(|(p, row)| stretched::<2>(p, w, v, row));
        art.extend((0..2 * w).map(|u| {
            let a = rgba[4 * (v / 2 * w + u / 2) + 3];
            [rows[0][u] as u8, rows[1][u] as u8, rows[2][u] as u8, a]
        }));
    }
    art
}

impl Facings<'_> {
    pub(super) fn has(&self, frame: u32) -> bool {
        self.sites_of.contains_key(&frame)
    }

}

/// The site of a placed frame, and where in it.
fn site(sites: &[LazySite], sites_of: &HashMap<u32, Vec<usize>>, bank: &SpriteBank, p: &Placement) -> Option<(usize, (usize, usize))> {
    let size = bank.frame(p.bank_frame).map(|f| (f.width.into(), f.height.into()))?;
    sites_of.get(&p.bank_frame)?.iter().find_map(|&i| Some((i, sites[i].place(p, size)?)))
}

/// How opaque a sprite is, by its blurred outline.
fn opacity(edge: f32) -> f32 {
    (edge * 1.6 - 0.3).clamp(0., 1.)
}

/// A pixel of the painting, seen as much as the sprite is opaque.
fn uncovered(ground: [u8; 4], a: f32) -> [f32; 4] {
    [a * f32::from(ground[0]), a * f32::from(ground[1]), a * f32::from(ground[2]), a * 255.]
}

impl Site {
    /// Where in the site a frame of this size lies, if it does.
    #[allow(dead_code)]
    fn place(&self, p: &Placement, (w, h): (usize, usize)) -> Option<(usize, usize)> {
        let (x, y) = (usize::try_from(p.x - self.at.0).ok()?, usize::try_from(p.y - self.at.1).ok()?);
        (x + w <= self.size.0 && y + h <= self.size.1).then_some((x, y))
    }

    /// A frame at twice the original's size and at that size. `None`: it stays the original's.
    fn make(&self, bank: &SpriteBank, at: (usize, usize), frame: u32) -> Result<Option<[Image; 2]>> {
        let (w, h, px) = bank.decode_565(frame)?;
        let (w, h) = (w as usize, h as usize);
        if w * h <= 1 || px.contains(&KEY_SHADOW) || is_checkered(&px, w, 1) {
            return Ok(None);
        }
        let full = match &self.water {
            Some(mean) => self.ripples(at, w, &px, mean),
            None if self.smoke => self.veil(at, w, &px),
            None => self.picture(at, w, &px, &doubled(bank, frame, w, &px)),
        };
        Ok(Some(full.images()))
    }

    /// Water `px`: the painting's own, on it the rings and ripples that move in the frame, and what lies in all of them
    /// but not on the old ground: York's floes. The frames' own grain and seams are neither.
    fn ripples(&self, (x, y): (usize, usize), w: usize, px: &[u16], mean: &[[u8; 3]]) -> Picture {
        let (w2, h2) = (2 * w, px.len() / w * 2);
        let at = |i: usize| (y + i / w) * self.size.0 + x + i % w;
        let less = |a: [u8; 3], b: [u8; 3]| [0, 1, 2].map(|c| f32::from(a[c]) - f32::from(b[c]));
        let still: Vec<[f32; 3]> = (0..px.len()).map(|i| if clear(px[i]) { [0.; 3] } else { less(mean[at(i)], self.old[at(i)]) }).collect();
        let off: Vec<f32> = still.iter().map(|d| d.iter().fold(0f32, |m, v| m.max(v.abs())).min(40.)).collect();
        let own: Vec<f32> = blur(&off, w, 0.8).iter().map(|o| ((o - SAME) / (OTHER - SAME)).clamp(0., 1.)).collect();
        let change: Vec<[f32; 3]> = (0..px.len()).map(|i| {
            let moved = if clear(px[i]) { [0.; 3] } else { less(rgb565_to_rgb888(px[i]), mean[at(i)]) };
            [0, 1, 2].map(|c| moved[c] + own[i] * still[i][c])
        }).collect();
        let planes: [Vec<f32>; 3] = std::array::from_fn(|c| blur(&change.iter().map(|d| d[c]).collect::<Vec<_>>(), w, 0.5));
        let mut rows: [Vec<f32>; 3] = Default::default();
        let mut out = Vec::with_capacity(w2 * h2);
        for v in 0..h2 {
            rows.iter_mut().zip(&planes).for_each(|(row, p)| stretched::<2>(p, w, v, row));
            let ground = &self.new[(2 * y + v) * 2 * self.size.0 + 2 * x..][..w2];
            out.extend((0..w2).map(|u| {
                if clear(px[v / 2 * w + u / 2]) {
                    return [0.; 4];
                }
                let at = |c: usize| (f32::from(ground[u][c]) + rows[c][u]).clamp(0., 255.);
                [at(0), at(1), at(2), 255.]
            }));
        }
        Picture { w: w2, h: h2, px: out }
    }

    /// Smoke `px`, a square of the old ground seen through it: the painting, as much of its contrast as the smoke lets
    /// through, and the smoke's own light, both worked out over a few pixels.
    fn veil(&self, (x, y): (usize, usize), w: usize, px: &[u16]) -> Picture {
        const NEAR: f32 = 1.5;
        /// Less contrast than this is grain and tells nothing.
        const GRAIN: f32 = 30.;
        let (w2, h2) = (2 * w, px.len() / w * 2);
        let old: Vec<[u8; 3]> = (0..px.len()).map(|i| self.old[(y + i / w) * self.size.0 + x + i % w]).collect();
        // Where the frame is clear, there is no smoke.
        let seen: Vec<[u8; 3]> = px.iter().zip(&old).map(|(&c, o)| if clear(c) { *o } else { rgb565_to_rgb888(c) }).collect();
        let plane = |of: &[[u8; 3]], c: usize| of.iter().map(|p| f32::from(p[c])).collect::<Vec<f32>>();
        let near = |a: &[f32], b: &[f32]| blur(&a.iter().zip(b).map(|(a, b)| a * b).collect::<Vec<_>>(), w, NEAR);
        let mut through = vec![(GRAIN, GRAIN); px.len()];
        let means: [_; 3] = std::array::from_fn(|c| {
            let (o, s) = (plane(&old, c), plane(&seen, c));
            let (mean_o, mean_s) = (blur(&o, w, NEAR), blur(&s, w, NEAR));
            for (i, (both, own)) in near(&o, &s).into_iter().zip(near(&o, &o)).enumerate() {
                through[i].0 += both - mean_o[i] * mean_s[i];
                through[i].1 += own - mean_o[i] * mean_o[i];
            }
            (mean_o, mean_s)
        });
        let through: Vec<f32> = through.iter().map(|(both, own)| (both / own).clamp(0., 1.)).collect();
        let light = means.map(|(o, s)| s.iter().zip(&o).zip(&through).map(|((s, o), k)| s - k * o).collect::<Vec<f32>>());
        let (mut share, mut rows) = (Vec::new(), <[Vec<f32>; 3]>::default());
        let mut out = Vec::with_capacity(w2 * h2);
        for v in 0..h2 {
            stretched::<2>(&through, w, v, &mut share);
            rows.iter_mut().zip(&light).for_each(|(row, p)| stretched::<2>(p, w, v, row));
            let ground = &self.new[(2 * y + v) * 2 * self.size.0 + 2 * x..][..w2];
            out.extend((0..w2).map(|u| {
                if clear(px[v / 2 * w + u / 2]) {
                    return [0.; 4];
                }
                let at = |c: usize| (share[u] * f32::from(ground[u][c]) + rows[c][u]).clamp(0., 255.);
                [at(0), at(1), at(2), 255.]
            }));
        }
        Picture { w: w2, h: h2, px: out }
    }

    /// The painting alone, where `art` is.
    fn painting(&self, (x, y): (usize, usize), w: usize, art: &[[u8; 4]]) -> Picture {
        let (w2, h2) = (2 * w, art.len() / (2 * w));
        let solid: Vec<f32> = art.iter().map(|p| f32::from(u8::from(p[3] > 0))).collect();
        let edge = blur(&solid, w2, 0.7);
        let ground = |v: usize| &self.new[(2 * y + v) * 2 * self.size.0 + 2 * x..][..w2];
        let px = edge.chunks_exact(w2).enumerate().flat_map(|(v, edge)| edge.iter().zip(ground(v)).map(|(e, g)| uncovered(*g, opacity(*e))));
        Picture { w: w2, h: h2, px: px.collect() }
    }

    /// `art` at twice the size of the sprite `px`, on the painting. `x`, `y`: where in the site it is.
    fn picture(&self, (x, y): (usize, usize), w: usize, px: &[u16], art: &[[u8; 4]]) -> Picture {
        let h = px.len() / w;
        let (w2, h2) = (2 * w, 2 * h);
        let here: Vec<f32> = px.iter().map(|&c| f32::from(u8::from(!clear(c)))).collect();
        let off = |i: usize| {
            let at = (y + i / w) * self.size.0 + x + i % w;
            let old = self.old[at];
            match rgb565_to_rgb888(px[i]).iter().zip(old).map(|(a, b)| a.abs_diff(b)).max() {
                Some(1..) if self.exact.get(at) == Some(&true) => u8::MAX,
                off => off.unwrap_or(0),
            }
        };
        let off: Vec<f32> = (0..px.len()).map(|i| if here[i] > 0. { f32::from(off(i)).min(40.) } else { 0. }).collect();
        let (off, near) = (blur(&off, w, 1.2), blur(&here, w, 1.2));
        let own: Vec<f32> = off.iter().zip(&near).map(|(o, n)| ((o / n.max(0.001) - SAME) / (OTHER - SAME)).clamp(0., 1.)).collect();

        if own.iter().all(|k| *k == 0.) {
            return self.painting((x, y), w, art);
        }
        let solid: Vec<f32> = art.iter().map(|p| f32::from(u8::from(p[3] > 0))).collect();
        let edge = blur(&solid, w2, 0.7);
        let room = blur(&solid, w2, 2.5);
        let mut wide: [Vec<f32>; 3] = Default::default();
        for_all(wide.iter_mut().enumerate().collect(), |(c, wide)| {
            let light: Vec<f32> = art.iter().zip(&solid).map(|(p, s)| s * f32::from(p[c])).collect();
            *wide = blur(&light, w2, 2.5);
        });
        // The pack's nights lean to green and rust: the light over a few pixels is the original's.
        let around = blur(&here, w, 1.25);
        let true_light: [Vec<f32>; 3] = std::array::from_fn(|c| {
            let light: Vec<f32> = px.iter().zip(&here).map(|(&p, h)| h * f32::from(rgb565_to_rgb888(p)[c])).collect();
            blur(&light, w, 1.25).iter().zip(&around).map(|(l, n)| l / n.max(0.001)).collect()
        });
        let mut out = vec![[0.; 4]; w2 * h2];
        const ROWS: usize = 64;
        for_all(out.chunks_mut(ROWS * w2).enumerate().collect(), |(part, out)| {
            let mut share = Vec::new();
            let mut lights: [Vec<f32>; 3] = Default::default();
            for (v, out) in (part * ROWS..).zip(out.chunks_exact_mut(w2)) {
                stretched::<2>(&own, w, v, &mut share);
                lights.iter_mut().zip(&true_light).for_each(|(row, light)| stretched::<2>(light, w, v, row));
                let ground = &self.new[(2 * y + v) * 2 * self.size.0 + 2 * x..][..w2];
                for u in 0..w2 {
                    let i = v * w2 + u;
                    // Far from any pixel of its own `true_light` knows nothing, but there it is clear.
                    let a = opacity(edge[i]);
                    let k = if a > 0. { share[u] } else { 0. };
                    if k == 0. {
                        out[u] = uncovered(ground[u], a);
                        continue;
                    }
                    let colour = |c: usize| {
                        let wide = wide[c][i] / room[i].max(0.001);
                        // Under the soft edge its own clear pixels have no colour.
                        let fine = if solid[i] > 0. { f32::from(art[i][c]) - wide } else { 0. };
                        let own = (lights[c][u] + EDGE * (fine / EDGE).tanh()).clamp(0., 255.);
                        a * (f32::from(ground[u][c]) * (1. - k) + own * k)
                    };
                    out[u] = [colour(0), colour(1), colour(2), a * 255.];
                }
            }
        });
        Picture { w: w2, h: h2, px: out }
    }
}

impl<'tc, C> SceneRenderer<'tc, C> {
    /// Remember the ground under everything in this town that `skip` does not name. `ground` is twice the size of the old.
    pub(super) fn find_facings(&self, scene: &Scene, ground: Arc<GroundSource>, skip: impl Fn(u32) -> bool) -> Result<Facings<'tc>> {
        let old = Arc::clone(&scene.backdrop);
        let bank = self.bank;
        fn frames(object: &RhsObject) -> Vec<&RhsFrame> {
            object.groups.iter().flat_map(|g| &g.frames).collect()
        }
        let things = scene.sprites.iter().filter(|s| matches!(s.kind, SpriteKind::Element | SpriteKind::Patch | SpriteKind::Target));
        let things: Vec<_> = things.map(|s| (s.object(), s.origin, s.kind)).filter(|(object, ..)| {
            let frames = frames(object);
            // Others are stand-ins of a pixel.
            let big = frames.iter().any(|f| bank.frame(f.bank_frame).is_some_and(|b| b.width > 1 && b.height > 1));
            big && !frames.iter().any(|f| skip(f.bank_frame) || moving::has(f.bank_frame))
        }).collect();
        let (mut sites, mut sites_of) = (Vec::new(), HashMap::<u32, Vec<usize>>::new());
        for (object, origin, kind) in things {
            let f_list = frames(object);
            let rects = f_list.iter().filter_map(|f| {
                let b = bank.frame(f.bank_frame)?;
                let (x, y) = (origin.0 + i32::from(f.x), origin.1 + i32::from(f.y));
                Some((x, y, x + i32::from(b.width), y + i32::from(b.height)))
            });
            let Some((l, t, r, b)) = rects.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))) else { continue };
            let idx = sites.len();
            let mut placed = Vec::with_capacity(f_list.len());
            for f in &f_list {
                sites_of.entry(f.bank_frame).or_default().push(idx);
                placed.push((f.bank_frame, origin.0 + i32::from(f.x), origin.1 + i32::from(f.y)));
            }
            sites.push(LazySite {
                at: (l, t),
                size: ((r - l) as usize, (b - t) as usize),
                name: object.name.clone(),
                kind,
                frames: placed,
                built: OnceLock::new(),
            });
        }
        let mut big = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let patches = scene.sprites.iter().filter(|s| s.kind == SpriteKind::Patch).flat_map(|s| s.object().groups.iter().filter_map(|g| g.frames.first()).map(move |f| (s, f)));
        let others = scene.sprites.iter().filter(|s| s.kind != SpriteKind::Patch).flat_map(|s| s.group().frames.iter().map(move |f| (s, f)));
        for (s, f) in patches.chain(others) {
            let p = Placement { bank_frame: f.bank_frame, x: s.origin.0 + i32::from(f.x), y: s.origin.1 + i32::from(f.y) };
            let key = (p.bank_frame, p.x, p.y);
            if seen.insert(key) && bank.frame(p.bank_frame).is_some_and(|b| u32::from(b.width) * u32::from(b.height) > BIG / 2) {
                big.extend(site(&sites, &sites_of, bank, &p).map(|(i, at)| (key, i, at)));
            }
        }
        big.sort_by_key(|&((frame, ..), ..)| bank.frame(frame).map(|b| std::cmp::Reverse(u32::from(b.width) * u32::from(b.height))));
        let big_keys: Vec<Key> = big.iter().map(|b| b.0).collect();
        let places: HashMap<Key, usize> = big_keys.iter().enumerate().map(|(n, &k)| (k, n)).collect();

        let key_entries: Vec<_> = big
            .iter()
            .filter_map(|&((frame, x, y), si, _)| {
                let info = bank.frame(frame)?;
                let ls = &sites[si];
                let flags = u8::from(ls.kind == SpriteKind::Element)
                    | (u8::from(ls.name == WHEEL) << 1)
                    | (u8::from(ls.name.contains("fumee")) << 2)
                    | (u8::from(ls.name.to_lowercase().contains("patch")) << 3);
                Some((frame, x, y, info.width, info.height, info.offset, info.size, info.palette, flags))
            })
            .collect();
        let cache_key = ground.cache_key().and_then(|gk| facing_key(gk, &key_entries));
        let cache = cache_key.and_then(FacingCache::open).map(Arc::new);
        let all_cached = cache.as_ref().is_some_and(|c| big_keys.iter().all(|&k| c.has(k)));
        let sites = Arc::new(sites);
        let (ahead, recorder) = if all_cached {
            (None, None)
        } else {
            let had_partial = cache.is_some();
            let recorder = cache_key.filter(|_| !big_keys.is_empty()).map(|key| {
                Arc::new(FacingRecorder {
                    key,
                    keys: big_keys.clone(),
                    slots: (0..big_keys.len()).map(|_| Mutex::new(None)).collect(),
                    done: AtomicUsize::new(0),
                    started: AtomicBool::new(false),
                    had_partial,
                    writer: Mutex::new(None),
                })
            });
            let (sites_bg, old_bg, ground_bg, bank_bg, rec_bg, cache_bg) = (
                Arc::clone(&sites),
                Arc::clone(&old),
                Arc::clone(&ground),
                bank.clone(),
                recorder.clone(),
                cache.clone(),
            );
            let ahead = Ahead::new(big.len(), move |n| {
                let (key, si, at) = big[n];
                if let Some(c) = &cache_bg
                    && let (Some(Ok(a)), Some(Ok(b))) = (c.get(key, 0), c.get(key, 1))
                {
                    let imgs = Arc::new(a.zip(b).map(|(a, b)| [a, b]));
                    if let Some(rec) = &rec_bg {
                        rec.record(n, Arc::clone(&imgs));
                    }
                    return Ok(imgs);
                }
                let s = sites_bg[si].get(&old_bg, &bank_bg, &ground_bg)?;
                let imgs = Arc::new(s.make(&bank_bg, at, key.0)?);
                if let Some(rec) = &rec_bg {
                    rec.record(n, Arc::clone(&imgs));
                }
                Ok(imgs)
            });
            (Some(ahead), recorder)
        };
        Ok(Facings {
            sites,
            old,
            ground,
            sites_of,
            made: RefCell::default(),
            cache,
            big_keys,
            big: places,
            ahead,
            recorder,
            preupload_next: Cell::new(0),
        })
    }

    pub(super) fn draw_facing<T: RenderTarget<Context = C>>(
        &self, facings: &Facings<'tc>, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera,
    ) -> Result<bool> {
        if !facings.has(p.bank_frame) {
            return Ok(false);
        }
        let level = usize::from(cam.zoom <= 1.);
        self.prepare_facing(facings, p, level)?;
        let made = facings.made.borrow();
        let Some(Some(entry)) = made.get(&(p.bank_frame, p.x, p.y)) else { return Ok(false) };
        let Some(tex) = entry.tex[level].as_ref() else { return Ok(false) };
        let k = if level == 1 { 1. } else { 0.5 };
        canvas.copy(tex, None, cam.rect(p.x as f32, p.y as f32, tex.width() as f32 * k, tex.height() as f32 * k))?;
        profile::copies(1);
        Ok(true)
    }

    /// Pre-upload one large ready facing texture (>= 16k original px, e.g. building walls) on an idle frame.
    pub(super) fn preupload_facing(&self, facings: &Facings<'tc>, zoom: f32) -> Result<()> {
        const HUGE: u32 = 16_000;
        let level = usize::from(zoom <= 1.);
        let total = facings.big_keys.len();
        if total == 0 {
            return Ok(());
        }
        let start = facings.preupload_next.get() % total;
        for step in 0..total {
            let n = (start + step) % total;
            let key = facings.big_keys[n];
            if self.bank.frame(key.0).is_none_or(|b| u32::from(b.width) * u32::from(b.height) < HUGE) {
                continue;
            }
            let needs = {
                let made = facings.made.borrow();
                match made.get(&key) {
                    Some(None) => false,
                    Some(Some(m)) => m.tex[level].is_none(),
                    None => true,
                }
            };
            if !needs {
                continue;
            }
            if let Some(cache) = &facings.cache
                && let Some(Ok(opt)) = cache.get(key, level)
            {
                let mut made = facings.made.borrow_mut();
                match opt {
                    None => { made.insert(key, None); }
                    Some(img) => {
                        let tex = self.texture(&img)?;
                        let entry = made.entry(key).or_insert_with(|| Some(Made { tex: [None, None], img: [None, None] })).as_mut().unwrap();
                        entry.tex[level] = Some(tex);
                    }
                }
                facings.preupload_next.set((n + 1) % total);
                return Ok(());
            }
            let pending_img = facings.made.borrow_mut().get_mut(&key).and_then(|o| o.as_mut()).and_then(|m| m.img[level].take());
            if let Some(img) = pending_img {
                let tex = self.texture(&img)?;
                if let Some(Some(m)) = facings.made.borrow_mut().get_mut(&key) {
                    m.tex[level] = Some(tex);
                }
                facings.preupload_next.set((n + 1) % total);
                return Ok(());
            }
            if let Some(ahead) = &facings.ahead
                && let Some(res) = ahead.try_take_ready(n)
            {
                let pair = res?;
                let mut entry = pair.as_ref().as_ref().map(|[a, b]| Made {
                    tex: [None, None],
                    img: [
                        Some(Image { w: a.w, h: a.h, rgba: a.rgba.clone() }),
                        Some(Image { w: b.w, h: b.h, rgba: b.rgba.clone() }),
                    ],
                });
                if let Some(m) = entry.as_mut()
                    && let Some(img) = m.img[level].take()
                {
                    m.tex[level] = Some(self.texture(&img)?);
                }
                facings.made.borrow_mut().insert(key, entry);
                facings.preupload_next.set((n + 1) % total);
                return Ok(());
            }
        }
        Ok(())
    }

    fn prepare_facing(&self, facings: &Facings<'tc>, p: &Placement, level: usize) -> Result<()> {
        let key = (p.bank_frame, p.x, p.y);
        {
            let mut made = facings.made.borrow_mut();
            if let Some(slot) = made.get_mut(&key) {
                let Some(entry) = slot.as_mut() else { return Ok(()) };
                if entry.tex[level].is_some() {
                    return Ok(());
                }
                if let Some(img) = entry.img[level].take() {
                    entry.tex[level] = Some(self.texture(&img)?);
                    return Ok(());
                }
                if let Some(cache) = &facings.cache
                    && let Some(Ok(Some(img))) = cache.get(key, level)
                {
                    entry.tex[level] = Some(self.texture(&img)?);
                    return Ok(());
                }
                // Cache read failed or missing: drop and fall through to recompute.
                made.remove(&key);
            }
        }
        // Try warm disk cache first (reads only the needed zoom level).
        if let Some(cache) = &facings.cache
            && let Some(Ok(opt)) = cache.get(key, level)
        {
            let entry = match opt {
                None => None,
                Some(img) => {
                    let mut tex = [None, None];
                    tex[level] = Some(self.texture(&img)?);
                    Some(Made { tex, img: [None, None] })
                }
            };
            facings.made.borrow_mut().insert(key, entry);
            return Ok(());
        }
        // Otherwise take from Ahead or compute lazily.
        let make = || {
            site(&facings.sites, &facings.sites_of, self.bank, p).map(|(i, at)| {
                let s = facings.sites[i].get(&facings.old, self.bank, &facings.ground)?;
                Ok::<_, anyhow::Error>(Arc::new(s.make(self.bank, at, p.bank_frame)?))
            })
        };
        let made = facings
            .big
            .get(&key)
            .and_then(|&n| facings.ahead.as_ref()?.take(n))
            .or_else(make)
            .transpose()?;
        let entry = match made.and_then(|arc| match Arc::try_unwrap(arc) {
            Ok(opt) => opt,
            Err(arc) => arc.as_ref().as_ref().map(|[a, b]| [
                Image { w: a.w, h: a.h, rgba: a.rgba.clone() },
                Image { w: b.w, h: b.h, rgba: b.rgba.clone() },
            ]),
        }) {
            None => None,
            Some([full, half]) => {
                let mut imgs = [Some(full), Some(half)];
                let mut tex = [None, None];
                if let Some(img) = imgs[level].take() {
                    tex[level] = Some(self.texture(&img)?);
                }
                Some(Made { tex, img: imgs })
            }
        };
        facings.made.borrow_mut().insert(key, entry);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_game_data;
    use crate::occlusion::rgb565;
    use sdl3::pixels::PixelFormat;
    use sdl3::surface::Surface;

    /// A rim of the old ground becomes the painting, what is new in it stays, and what is clear stays clear.
    #[test]
    fn only_what_is_not_ground_covers_the_painting() {
        let n = 40;
        let site = Site { at: (0, 0), size: (n, n), old: vec![[80; 3]; n * n], new: vec![[90, 90, 90, 255]; 4 * n * n], water: None, smoke: false, exact: Vec::new() };
        let px: Vec<u16> = (0..n * n).map(|i| match (i % n, i / n) {
            (10..30, 10..30) => rgb565(200, 40, 40),
            (0..5, _) => KEY_TRANSPARENT,
            _ => rgb565(80, 80, 80),
        }).collect();
        let art: Vec<_> = (0..4 * n * n).map(|i| sprite_pixel_rgba(px[i / (2 * n) / 2 * n + i % (2 * n) / 2])).collect();
        let made = site.picture((0, 0), n, &px, &art);
        let at = |x: usize, y: usize| made.px[2 * y * made.w + 2 * x].map(f32::round);
        assert_eq!(at(35, 20), [90., 90., 90., 255.]);
        assert_eq!(at(1, 20)[3], 0.);
        let own = at(20, 20);
        assert!((own[0] - 200.).abs() < 9. && (own[1] - 40.).abs() < 9., "{own:?}");
    }

    /// A dark wall over a dark room, two steps of 16-bit colour apart: nothing of the room shows through.
    #[test]
    fn a_wall_hides_the_room_by_night() {
        let n = 40;
        let px: Vec<u16> = (0..n * n).map(|i| if i % n < 20 { rgb565(16, 16, 16) } else { rgb565(24, 24, 24) }).collect();
        let art: Vec<_> = (0..4 * n * n).map(|i| sprite_pixel_rgba(px[i / (2 * n) / 2 * n + i % (2 * n) / 2])).collect();
        let old = vec![rgb565_to_rgb888(rgb565(16, 16, 16)); n * n];
        let site = Site { at: (0, 0), size: (n, n), old, new: vec![[90, 40, 0, 255]; 4 * n * n], water: None, smoke: false, exact: vec![true; n * n] };
        let made = site.picture((0, 0), n, &px, &art);
        let at = |x: usize| made.px[2 * 20 * made.w + 2 * x][0];
        assert!((at(5) - 90.).abs() < 1. && (at(32) - 24.).abs() < 3., "{} {}", at(5), at(32));
    }

    /// Still water is the painting alone; a ring on it and a floe that only the frames have are as strong as in the original.
    #[test]
    fn water_ripples_on_the_painting() {
        let n = 20;
        let [low, mid, high] = [80, 100, 120].map(|v| rgb565_to_rgb888(rgb565(v, v, v)));
        let row = |i: usize| i / n;
        let mean: Vec<_> = (0..n * n).map(|i| match row(i) { 8..12 => mid, 14..18 => high, _ => low }).collect();
        let site = Site { at: (0, 0), size: (n, n), old: vec![low; n * n], new: vec![[60, 90, 100, 255]; 4 * n * n], water: None, smoke: false, exact: Vec::new() };
        let px: Vec<u16> = (0..n * n).map(|i| match (i % n, row(i)) {
            (0, _) => KEY_TRANSPARENT,
            (_, 8..12 | 14..18) => rgb565(120, 120, 120),
            _ => rgb565(80, 80, 80),
        }).collect();
        let made = site.ripples((0, 0), n, &px, &mean);
        let at = |x: usize, y: usize| made.px[2 * y * made.w + 2 * x];
        assert_eq!(at(10, 3), [60., 90., 100., 255.]);
        assert_eq!(at(0, 3)[3], 0.);
        for y in [10, 16] {
            assert!((at(10, y)[0] - 100.).abs() < 6., "{y}: {:?}", at(10, y));
        }
    }

    /// Without smoke the painting shows as it is, even with 16-bit grain; under half thick smoke half its contrast is left.
    #[test]
    fn smoke_veils_the_painting() {
        let n = 40;
        let marks = |i: usize, low: u8, high: u8| if (i / n + i % n) % 4 < 2 { low } else { high };
        let old: Vec<_> = (0..n * n).map(|i| [marks(i, 41, 121); 3]).collect();
        let new = (0..4 * n * n).map(|i| { let v = marks(i / (2 * n) / 2 * n + i % (2 * n) / 2, 60, 100); [v, v, v, 255] }).collect();
        let site = Site { at: (0, 0), size: (n, n), old: old.clone(), new, water: None, smoke: true, exact: Vec::new() };
        let px: Vec<u16> = (0..n * n).map(|i| {
            let v = if i % n < 20 { old[i][0] } else { old[i][0] / 2 + 80 };
            rgb565(v, v, v)
        }).collect();
        let made = site.veil((0, 0), n, &px);
        let at = |x: usize, y: usize| made.px[2 * y * made.w + 2 * x][0];
        let (low, high) = (at(8, 20), at(10, 20));
        assert!((low - 60.).abs() < 6. && (high - 100.).abs() < 6., "{low} {high}");
        let (low, high) = (at(32, 20), at(34, 20));
        assert!((high - low - 20.).abs() < 5. && ((high + low) / 2. - 120.).abs() < 6., "{low} {high}");
    }

    /// Every wall, door, drawbridge, candle, fire and water of the towns lies on the painting, in each state.
    #[test]
    fn facings_are_drawn_in_every_light() {
        const NAMES: [&str; 20] = ["Patch0", "Pont_levis", "bougie", "feu", "torche", "herse", "mecanisme", "porte0", "flotte", "Riviere", "fumee", "patch08", "riviere", "bulles", "Pontlevis", "chateau", "prison", "eglise", "- eau", "cheminee"];
        const SEEN: [(&str, usize); 15] = [("Str02_Der_MP", 20), ("H03_Der_MK", 20), ("S04_Der_EC", 20), ("Str03_Yor_MK", 62), ("H10_Yor_VL", 60), ("S05_Yrk_EC", 60), ("H01_Lin_VL", 41), ("Str01_Lin_EC", 41), ("H05_Lin_EC", 41), ("H04_Lei_VL", 49), ("S02_Lei_MP", 49), ("S01_Not_VL", 47), ("H09_Not_VL", 47), ("H02_Not_EC", 47), ("H07_Not_MK", 47)];
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let mut all = Vec::new();
        for (mission, _) in SEEN {
            let scene = Scene::load(&gd, mission).unwrap();
            let mut canvas = Canvas::from_surface(Surface::new(64, 64, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
            r.set_remade_art(true, &scene);
            let mut seen = 0;
            for s in scene.sprites.iter().filter(|s| NAMES.iter().any(|k| s.object().name.contains(k))) {
                for g in &s.object().groups {
                    let f = &g.frames[g.frames.len() - 1];
                    if bank.frame(f.bank_frame).unwrap().width < 2 {
                        continue;
                    }
                    let p = Placement { bank_frame: f.bank_frame, x: s.origin.0 + i32::from(f.x), y: s.origin.1 + i32::from(f.y) };
                    let cam = Camera { x: p.x as f32, y: p.y as f32, zoom: 1. };
                    let new = r.draw_remade(&mut canvas, &p, &cam, 0).unwrap();
                    // Some torches are half clear, and stay.
                    assert!(new || s.object().name.contains("torche"), "{mission} {}", s.object().name);
                    seen += usize::from(new);
                }
            }
            all.push((mission, seen));
        }
        assert_eq!(all, SEEN);
    }
}
