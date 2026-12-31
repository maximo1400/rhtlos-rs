//! HD sprites: characters, and map elements, building patches and carts ("scenery"), from the same packs.
//! Characters follow the "HD characters" option, scenery the "HD backgrounds" one it has to blend into.
//! The HD texture cache is separate so switching zoom never poisons the original
//! caches. A cold miss reads only the displayed pose (typically a few KiB).
//! People made from scratch lie in a folder of the same form and belong to "Remade textures": they come before the
//! upscaled ones and are drawn at every zoom, so that nobody changes his looks at zoom 1.

use super::{FastMap, FrameKey, FrameTex, PrepEnv, PreparedFrame, SceneRenderer, Style, prepare_frame_pixels};
use crate::formats::bank::SpriteBank;
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
use crate::hdcharacters::{FrameSet, PackReader};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// One opened-up building is up to 10 MB, so leave room for several and their animations.
const BUDGET: usize = 192 * 1024 * 1024;

/// Antialias only the binary silhouette of a 4× bake. Preserve the original
/// colour inside the sprite, including small features like eyes and stitching.
pub(super) fn filter_four_x(rgba: &mut [u8], w: usize) {
    let pixels = rgba.as_chunks_mut::<4>().0;
    let h = pixels.len() / w;
    let mut rows = vec![[0u16; 4]; 3 * w];
    for y in 0..h {
        // Read the next row before replacing the current one.
        for sy in (if y == 0 { 0 } else { y + 1 })..=(y + 1).min(h - 1) {
            let src = &pixels[sy * w..(sy + 1) * w];
            for x in 0..w {
                let mut sum = [0; 4];
                for (i, weight) in [(x.saturating_sub(1), 1), (x, 2), ((x + 1).min(w - 1), 1)] {
                    if src[i][3] != 0 {
                        for c in 0..3 {
                            sum[c] += weight * u16::from(src[i][c]);
                        }
                        sum[3] += weight;
                    }
                }
                rows[sy % 3 * w + x] = sum;
            }
        }
        for x in 0..w {
            let a = rows[y.saturating_sub(1) % 3 * w + x];
            let b = rows[y % 3 * w + x];
            let c = rows[(y + 1).min(h - 1) % 3 * w + x];
            let sum = |k: usize| a[k] + 2 * b[k] + c[k];
            let weight = sum(3);
            if weight > 0 && weight < 16 {
                let p = &mut pixels[y * w + x];
                for k in 0..3 {
                    p[k] = ((sum(k) + weight / 2) / weight) as u8;
                }
                p[3] = ((255 * weight + 8) / 16) as u8;
            }
        }
    }
}
/// Also bound fully occluded placements, which have no textures.
const FRAME_LIMIT: usize = 4096;
/// Memory cap for decoded frames waiting to be uploaded on the render thread.
const READY_BYTE_LIMIT: usize = 24 * 1024 * 1024;
const READY_COUNT_LIMIT: usize = 512;
const QUEUE_LIMIT: usize = 256;
/// How many coming frames of a visible sprite's current movement to prefetch ahead.
const LOOKAHEAD: usize = 4;
/// Per-frame budget for speculative pre-uploads on truly idle frames.
const PREUPLOAD_MAX_COUNT: usize = 1;
const PREUPLOAD_MAX_BYTES: usize = 192 * 1024;
const PREUPLOAD_START_MAX: Duration = Duration::from_micros(600);

#[derive(Default)]
pub(super) struct Cache<'tc> {
    pub(super) root: PathBuf,
    pub(super) characters: bool,
    pub(super) scenery: bool,
    pub(super) missing: HashSet<u32>,
    /// The people made from scratch: their folder and frames.
    pub(super) people: (PathBuf, FrameSet),
    pub(super) frames: FastMap<FrameKey, (FrameTex<'tc>, u64, Vec<usize>)>,
    pub(super) bytes: usize,
}

fn size(tex: &FrameTex<'_>) -> usize {
    tex.src.w as usize * tex.src.h as usize * 4 * (tex.color.is_some() as usize + tex.shadow.is_some() as usize)
}

impl<'tc> Cache<'tc> {
    pub(super) fn complete_group(&self, group: &crate::formats::rhs::RhsGroup) -> bool {
        group.frames.iter().all(|f| self.people.1.contains(f.bank_frame))
    }

    pub(super) fn clear(&mut self) {
        self.frames.clear();
        self.bytes = 0;
    }

    pub(super) fn insert(&mut self, key: FrameKey, tex: FrameTex<'tc>, draws: u64, masks: Vec<usize>) {
        if let Some((old, ..)) = self.frames.remove(&key) {
            self.bytes -= size(&old);
        }
        self.bytes += size(&tex);
        if self.bytes > BUDGET || self.frames.len() >= FRAME_LIMIT {
            // Evict in batches so we only sort when the budget fills.
            let mut ages: Vec<_> = self.frames.iter().map(|(&k, (_, age, _))| (*age, k)).collect();
            ages.sort_unstable_by_key(|&(age, _)| age);
            for (_, k) in ages {
                let (old, ..) = self.frames.remove(&k).unwrap();
                self.bytes -= size(&old);
                if self.bytes <= BUDGET * 3 / 4 && self.frames.len() <= FRAME_LIMIT * 3 / 4 {
                    break;
                }
            }
        }
        self.frames.insert(key, (tex, draws, masks));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PackSource {
    RemadePeople,
    HdPack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PrepJob {
    HdPrepared(PackSource, FrameKey),
    HdRaw(PackSource, u32),
    BasePrepared(FrameKey),
}

pub(super) enum PrepOut {
    HdPrepared(Result<Option<PreparedFrame>, ()>),
    HdRaw(Option<(u32, u32, Vec<u16>)>),
    BasePrepared(Option<PreparedFrame>),
}

impl PrepOut {
    fn bytes(&self) -> usize {
        match self {
            Self::HdPrepared(Ok(Some(p))) | Self::BasePrepared(Some(p)) => p.bytes(),
            Self::HdRaw(Some((_, _, px))) => px.len() * 2,
            _ => 0,
        }
    }
}

pub(super) struct PrepConfig {
    pub(super) bank: SpriteBank,
    pub(super) env: PrepEnv,
    pub(super) people_root: Option<PathBuf>,
    pub(super) hd_root: Option<PathBuf>,
    pub(super) mended_root: Option<PathBuf>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum JobState {
    Queued,
    InFlight,
    Ready,
}

#[derive(Default)]
struct PrepState {
    stop: bool,
    high: VecDeque<PrepJob>,
    low: VecDeque<PrepJob>,
    status: FastMap<PrepJob, JobState>,
    ready: FastMap<PrepJob, (PrepOut, usize)>,
    ready_high: VecDeque<PrepJob>,
    ready_low: VecDeque<PrepJob>,
    ready_raw: VecDeque<PrepJob>,
    ready_bytes: usize,
}

impl PrepState {
    fn evict_one(&mut self) -> bool {
        for q in [&mut self.ready_low, &mut self.ready_raw, &mut self.ready_high] {
            while let Some(job) = q.pop_front() {
                if let Some((_, bytes)) = self.ready.remove(&job) {
                    self.status.remove(&job);
                    self.ready_bytes = self.ready_bytes.saturating_sub(bytes);
                    return true;
                }
            }
        }
        false
    }
}

struct PrepShared {
    state: Mutex<PrepState>,
    work_cv: Condvar,
    done_cv: Condvar,
}

/// Background decoder and CPU pixel preparer for upcoming character and moving-sprite frames.
pub(super) struct FramePrep {
    shared: Arc<PrepShared>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

struct InFlightGuard<'a> {
    shared: &'a PrepShared,
    job: PrepJob,
    armed: bool,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if self.armed {
            let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            if st.status.get(&self.job) == Some(&JobState::InFlight) {
                st.status.remove(&self.job);
            }
            self.shared.done_cv.notify_all();
        }
    }
}

// PackReader has already validated both dimensions against the original bank.
fn quadrupled(bank: &SpriteBank, id: u32, width: u32) -> bool {
    bank.frame(id).is_some_and(|f| width >= 4 * u32::from(f.width))
}

fn execute_job(cfg: &PrepConfig, reader: &mut PackReader, job: PrepJob) -> PrepOut {
    match job {
        PrepJob::HdPrepared(src, key) => {
            let root = match src {
                PackSource::RemadePeople => cfg.people_root.as_deref(),
                PackSource::HdPack => cfg.hd_root.as_deref(),
            };
            let Some(root) = root else {
                return PrepOut::HdPrepared(Err(()));
            };
            match reader.load(root, &cfg.bank, key.frame) {
                Ok(frame) if quadrupled(&cfg.bank, key.frame, frame.0) => {
                    PrepOut::HdPrepared(Ok(prepare_frame_pixels::<4>(cfg.env, key, &[], None, frame)))
                }
                Ok(frame) => PrepOut::HdPrepared(Ok(prepare_frame_pixels::<2>(cfg.env, key, &[], None, frame))),
                Err(_) => PrepOut::HdPrepared(Err(())),
            }
        }
        PrepJob::HdRaw(src, id) => {
            let root = match src {
                PackSource::RemadePeople => cfg.people_root.as_deref(),
                PackSource::HdPack => cfg.hd_root.as_deref(),
            };
            let out = root.and_then(|r| reader.load(r, &cfg.bank, id).ok());
            PrepOut::HdRaw(out)
        }
        PrepJob::BasePrepared(key) => {
            let mended = cfg.env.remade_on && key.style != Style::Character && super::remade::moving::has(key.frame);
            if mended
                && let Some(root) = cfg.mended_root.as_deref()
                && let Some(mut frame) = super::remade::moving::doubled_with(reader, root, &cfg.bank, key.frame)
            {
                super::remade::moving::free_shadow(key.frame, frame.0 as usize, &mut frame.2);
                return PrepOut::BasePrepared(prepare_frame_pixels::<2>(cfg.env, key, &[], None, frame));
            }
            let Ok(mut frame) = cfg.bank.decode_565(key.frame) else {
                return PrepOut::BasePrepared(None);
            };
            if mended {
                super::remade::moving::free_shadow(key.frame, frame.0 as usize, &mut frame.2);
            }
            PrepOut::BasePrepared(prepare_frame_pixels::<1>(cfg.env, key, &[], None, frame))
        }
    }
}

impl FramePrep {
    pub(super) fn new(cfg: PrepConfig) -> Self {
        let threads = (std::thread::available_parallelism().map_or(2, usize::from) / 4).clamp(1, 2);
        Self::with_threads(cfg, threads)
    }

    pub(super) fn with_threads(cfg: PrepConfig, threads: usize) -> Self {
        let cfg = Arc::new(cfg);
        let shared = Arc::new(PrepShared {
            state: Mutex::new(PrepState::default()),
            work_cv: Condvar::new(),
            done_cv: Condvar::new(),
        });
        let mut workers = Vec::with_capacity(threads);
        for _ in 0..threads.max(1) {
            let cfg = Arc::clone(&cfg);
            let shared = Arc::clone(&shared);
            workers.push(std::thread::spawn(move || {
                let mut reader = PackReader::default();
                loop {
                    let (job, is_high) = {
                        let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if st.stop {
                                return;
                            }
                            if let Some(j) = st.high.pop_front() {
                                if st.status.get(&j) == Some(&JobState::Queued) {
                                    st.status.insert(j, JobState::InFlight);
                                    break (j, true);
                                }
                                continue;
                            }
                            if st.ready_bytes < READY_BYTE_LIMIT
                                && st.ready.len() < READY_COUNT_LIMIT
                                && let Some(j) = st.low.pop_front()
                            {
                                if st.status.get(&j) == Some(&JobState::Queued) {
                                    st.status.insert(j, JobState::InFlight);
                                    break (j, false);
                                }
                                continue;
                            }
                            st = shared.work_cv.wait(st).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let mut guard = InFlightGuard { shared: &shared, job, armed: true };
                    let out = execute_job(&cfg, &mut reader, job);
                    let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.armed = false;
                    if st.stop {
                        st.status.remove(&job);
                        shared.done_cv.notify_all();
                        return;
                    }
                    let bytes = out.bytes();
                    while (st.ready_bytes + bytes > READY_BYTE_LIMIT || st.ready.len() >= READY_COUNT_LIMIT)
                        && st.evict_one()
                    {}
                    st.ready.insert(job, (out, bytes));
                    st.ready_bytes += bytes;
                    st.status.insert(job, JobState::Ready);
                    match job {
                        PrepJob::HdRaw(..) => st.ready_raw.push_back(job),
                        _ if is_high => st.ready_high.push_back(job),
                        _ => st.ready_low.push_back(job),
                    }
                    shared.done_cv.notify_all();
                }
            }));
        }
        Self { shared, workers }
    }

    pub(super) fn enqueue(&self, job: PrepJob, high: bool) {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        if st.stop || st.status.contains_key(&job) {
            return;
        }
        if !high && (st.ready_bytes >= READY_BYTE_LIMIT || st.ready.len() >= READY_COUNT_LIMIT) {
            return;
        }
        if st.high.len() + st.low.len() >= QUEUE_LIMIT {
            if !high {
                return;
            }
            while let Some(old) = st.low.pop_front() {
                if st.status.get(&old) == Some(&JobState::Queued) {
                    st.status.remove(&old);
                    break;
                }
            }
            if st.high.len() + st.low.len() >= QUEUE_LIMIT {
                return;
            }
        }
        st.status.insert(job, JobState::Queued);
        if high {
            st.high.push_back(job);
        } else {
            st.low.push_back(job);
        }
        self.shared.work_cv.notify_one();
    }

    /// Take a completed result, wait if a worker is already computing it, or steal it from the queue
    /// (returning `None` so the draw thread computes it immediately without waiting on backlog).
    pub(super) fn take_or_wait(&self, job: PrepJob) -> Option<PrepOut> {
        let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            match st.status.get(&job).copied() {
                Some(JobState::Ready) => {
                    st.status.remove(&job);
                    if let Some((out, bytes)) = st.ready.remove(&job) {
                        let was_full = st.ready_bytes >= READY_BYTE_LIMIT || st.ready.len() + 1 >= READY_COUNT_LIMIT;
                        st.ready_bytes = st.ready_bytes.saturating_sub(bytes);
                        if was_full && !st.low.is_empty() {
                            self.shared.work_cv.notify_all();
                        }
                        return Some(out);
                    }
                    return None;
                }
                Some(JobState::InFlight) => {
                    if st.stop {
                        return None;
                    }
                    st = self.shared.done_cv.wait(st).unwrap_or_else(|e| e.into_inner());
                }
                Some(JobState::Queued) => {
                    st.status.remove(&job);
                    return None;
                }
                None => return None,
            }
        }
    }

    /// Pop the next ready high-priority uploadable frame.
    pub(super) fn pop_ready(&self) -> Option<(PrepJob, PrepOut)> {
        let mut guard = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
        let st = &mut *guard;
        while let Some(job) = st.ready_high.pop_front() {
            if let Some((out, bytes)) = st.ready.remove(&job) {
                st.status.remove(&job);
                let was_full = st.ready_bytes >= READY_BYTE_LIMIT || st.ready.len() + 1 >= READY_COUNT_LIMIT;
                st.ready_bytes = st.ready_bytes.saturating_sub(bytes);
                if was_full && !st.low.is_empty() {
                    self.shared.work_cv.notify_all();
                }
                return Some((job, out));
            }
        }
        None
    }

    #[cfg(test)]
    fn ready_bytes(&self) -> usize {
        self.shared.state.lock().unwrap_or_else(|e| e.into_inner()).ready_bytes
    }
}

impl Drop for FramePrep {
    fn drop(&mut self) {
        {
            let mut st = self.shared.state.lock().unwrap_or_else(|e| e.into_inner());
            st.stop = true;
            st.high.clear();
            st.low.clear();
            st.ready.clear();
            st.status.clear();
            st.ready_bytes = 0;
        }
        self.shared.work_cv.notify_all();
        self.shared.done_cv.notify_all();
        for h in self.workers.drain(..) {
            let _ = h.join();
        }
    }
}

/// A pack knows only solid and empty texels, which shows as steps on the finer ground. Let the outline fade over two
/// texels instead, and the shadow (if any) reach under it. The empty texels must have their neighbours' colours.
pub(super) fn soften_edges(rgba: &mut [u8], shadow: &mut [u8], w: usize) {
    if w == 0 {
        return;
    }
    let (px, shadow) = (rgba.as_chunks_mut::<4>().0, shadow.as_chunks_mut::<4>().0);
    let h = px.len() / w;
    if h == 0 {
        return;
    }
    let solid: Vec<u8> = px.iter().map(|p| u8::from(p[3] != 0)).collect();
    let fill_hsum = |y: usize, out: &mut [u8]| {
        let row = &solid[y * w..(y + 1) * w];
        if w == 1 {
            out[0] = row[0] * 4;
            return;
        }
        out[0] = row[0] * 3 + row[1];
        for x in 1..w - 1 {
            out[x] = row[x - 1] + row[x] * 2 + row[x + 1];
        }
        out[w - 1] = row[w - 2] + row[w - 1] * 3;
    };
    let mut r_up = vec![0u8; w];
    let mut r_cur = vec![0u8; w];
    let mut r_dn = vec![0u8; w];
    fill_hsum(0, &mut r_cur);
    r_up.copy_from_slice(&r_cur);
    if h > 1 {
        fill_hsum(1, &mut r_dn);
    } else {
        r_dn.copy_from_slice(&r_cur);
    }
    let has_shadow = !shadow.is_empty();
    let mut shadow_updates: Vec<(usize, u8)> = Vec::new();
    for y in 0..h {
        let row_off = y * w;
        let px_row = &mut px[row_off..row_off + w];
        for x in 0..w {
            let sum = r_up[x] + r_cur[x] * 2 + r_dn[x];
            if sum > 0 && sum < 16 {
                px_row[x][3] = ((i32::from(sum) - 8) * 26 + 128).clamp(0, 255) as u8;
                if has_shadow && solid[row_off + x] != 0 {
                    let mut near = None;
                    'find: for dy in 0..3 {
                        let ny = (y + dy).clamp(1, h) - 1;
                        let srow = &shadow[ny * w..(ny + 1) * w];
                        for dx in 0..3 {
                            let nx = (x + dx).clamp(1, w) - 1;
                            let s = srow[nx][0];
                            if s != 255 {
                                near = Some(s);
                                break 'find;
                            }
                        }
                    }
                    if let Some(s) = near {
                        shadow_updates.push((row_off + x, s));
                    }
                }
            }
        }
        std::mem::swap(&mut r_up, &mut r_cur);
        std::mem::swap(&mut r_cur, &mut r_dn);
        if y + 2 < h {
            fill_hsum(y + 2, &mut r_dn);
        } else {
            r_dn.copy_from_slice(&r_cur);
        }
    }
    for (i, s) in shadow_updates {
        shadow[i] = [s, s, s, 255];
    }
}

fn shadow_kernel() -> &'static ([f32; 9], f32) {
    static K: std::sync::OnceLock<([f32; 9], f32)> = std::sync::OnceLock::new();
    K.get_or_init(|| {
        let sigma = 1.3f32;
        let k = std::array::from_fn(|i| {
            let d = i as isize - 4;
            (-(d * d) as f32 / (2. * sigma * sigma)).exp()
        });
        let total = k.iter().sum();
        (k, total)
    })
}

/// The shadow of a frame at `k` times its size, without steps: silhouettes of people not seen yet are nothing else.
/// It goes on a little under the body, which is drawn over it, so that no light shows between them.
pub(super) fn smooth_shadow(px: &[u16], w: usize, k: usize, shade: u8) -> Vec<u8> {
    if w == 0 || px.is_empty() {
        return Vec::new();
    }
    let h = px.len() / w;
    let (out_w, out_h) = (w * k, h * k);
    let mut out = vec![255u8; out_w * out_h * 4];
    let mut row_has_dark = vec![false; h];
    let (mut dark_y0, mut dark_y1) = (h, 0usize);
    for (y, row) in px.chunks_exact(w).enumerate() {
        if row.contains(&KEY_SHADOW) {
            row_has_dark[y] = true;
            dark_y0 = dark_y0.min(y);
            dark_y1 = y;
        }
    }
    if dark_y0 == h {
        return out;
    }
    let reach = 4 / k;
    let dark_rows = dark_y1 - dark_y0 + 1;
    let mut hd = vec![0u8; dark_rows * w];
    for y in dark_y0..=dark_y1 {
        if !row_has_dark[y] {
            continue;
        }
        let src = &px[y * w..(y + 1) * w];
        let dst = &mut hd[(y - dark_y0) * w..(y - dark_y0 + 1) * w];
        let mut rem = 0usize;
        for x in 0..w {
            if src[x] == KEY_SHADOW {
                rem = reach + 1;
            }
            if rem > 0 {
                dst[x] = 1;
                rem -= 1;
            }
        }
        rem = 0;
        for x in (0..w).rev() {
            if src[x] == KEY_SHADOW {
                rem = reach + 1;
            }
            if rem > 0 {
                dst[x] = 1;
                rem -= 1;
            }
        }
    }
    let my0 = dark_y0.saturating_sub(reach);
    let my1 = (dark_y1 + reach).min(h - 1);
    let active_rows = my1 - my0 + 1;
    let mut mask = vec![0u8; active_rows * w];
    let mut near_row = vec![0u8; w];
    let (mut mask_x0, mut mask_x1) = (w, 0usize);
    let (mut mask_y0, mut mask_y1) = (h, 0usize);
    for y in my0..=my1 {
        near_row.fill(0);
        for vy in y.saturating_sub(reach).max(dark_y0)..=(y + reach).min(dark_y1) {
            if row_has_dark[vy] {
                let drow = &hd[(vy - dark_y0) * w..(vy - dark_y0 + 1) * w];
                for (n, &d) in near_row.iter_mut().zip(drow) {
                    *n |= d;
                }
            }
        }
        let src = &px[y * w..(y + 1) * w];
        let mrow = &mut mask[(y - my0) * w..(y - my0 + 1) * w];
        let mut row_any = false;
        for x in 0..w {
            let c = src[x];
            let m = c == KEY_SHADOW
                || (!matches!(c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT) && near_row[x] != 0);
            if m {
                mrow[x] = 1;
                mask_x0 = mask_x0.min(x);
                mask_x1 = mask_x1.max(x);
                row_any = true;
            }
        }
        if row_any {
            mask_y0 = mask_y0.min(y);
            mask_y1 = y;
        }
    }
    if mask_y0 == h {
        return out;
    }
    let (kernel, total) = shadow_kernel();
    const R: isize = 4;
    let bx0 = (mask_x0 * k).saturating_sub(R as usize);
    let bx1 = ((mask_x1 + 1) * k + R as usize).min(out_w);
    let bw = bx1 - bx0;
    let h_band_rows = mask_y1 - mask_y0 + 1;
    let mut h_blur = vec![0.0f32; h_band_rows * bw];
    let mut scaled_row = vec![0.0f32; out_w];
    for y in mask_y0..=mask_y1 {
        let mrow = &mask[(y - my0) * w..(y - my0 + 1) * w];
        let sx0 = mask_x0 * k;
        let sx1 = (mask_x1 + 1) * k;
        if k == 1 {
            for x in mask_x0..=mask_x1 {
                scaled_row[x] = f32::from(mrow[x]);
            }
        } else {
            for x in mask_x0..=mask_x1 {
                let v = f32::from(mrow[x]);
                scaled_row[x * k..(x + 1) * k].fill(v);
            }
        }
        let dst = &mut h_blur[(y - mask_y0) * bw..(y - mask_y0 + 1) * bw];
        for (kv, d) in kernel.iter().zip(-R..=R) {
            let off = d.unsigned_abs();
            // Match `blurred`: `out[ox] += kv * row[ox + d]` for `0 <= ox + d < out_w`.
            let (ox_start, ox_end) = if d < 0 { (bx0.max(off), bx1) } else { (bx0, bx1.min(out_w.saturating_sub(off))) };
            if ox_start >= ox_end {
                continue;
            }
            let src_start = ox_start.wrapping_add_signed(d);
            let src_end = ox_end.wrapping_add_signed(d);
            // Skip if outside the non-zero source range [sx0, sx1).
            if src_end <= sx0 || src_start >= sx1 {
                continue;
            }
            let c_src0 = src_start.max(sx0);
            let c_src1 = src_end.min(sx1);
            let c_ox0 = c_src0.wrapping_add_signed(-d);
            let len = c_src1 - c_src0;
            let to = &mut dst[c_ox0 - bx0..c_ox0 - bx0 + len];
            let from = &scaled_row[c_src0..c_src1];
            for (o, &s) in to.iter_mut().zip(from) {
                *o += kv * s;
            }
        }
        for o in dst.iter_mut() {
            *o /= *total;
        }
    }
    let vy0 = (mask_y0 * k).saturating_sub(R as usize);
    let vy1 = ((mask_y1 + 1) * k + R as usize).min(out_h);
    let mut v_row = vec![0.0f32; bw];
    let shade_span = 255.0 - f32::from(shade);
    let out_px = out.as_chunks_mut::<4>().0;
    for oy in vy0..vy1 {
        v_row.fill(0.0);
        for (kv, d) in kernel.iter().zip(-R..=R) {
            let Some(sy) = oy.checked_add_signed(d).filter(|&sy| sy < out_h) else { continue };
            let orig_y = sy / k;
            if orig_y < mask_y0 || orig_y > mask_y1 {
                continue;
            }
            let hrow = &h_blur[(orig_y - mask_y0) * bw..(orig_y - mask_y0 + 1) * bw];
            for (o, &s) in v_row.iter_mut().zip(hrow) {
                *o += kv * s;
            }
        }
        let dst_row = &mut out_px[oy * out_w + bx0..oy * out_w + bx1];
        for (dst, &sum) in dst_row.iter_mut().zip(&v_row) {
            let v = sum / *total;
            let l = (255.0 - shade_span * ((v - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0)) as u8;
            *dst = [l, l, l, 255];
        }
    }
    out
}

impl<'tc, C> SceneRenderer<'tc, C> {
    pub(super) fn reset_frame_prep(&mut self) {
        self.frame_prep = None;
        self.pack_reader.clear();
        self.mended_root = None;
    }

    pub(super) fn ensure_frame_prep(&mut self) {
        if self.frame_prep.is_some() {
            return;
        }
        let people_root = self.hd_characters.as_ref().and_then(|c| (!c.people.1.is_empty()).then(|| c.people.0.clone()));
        let hd_root = self.hd_characters.as_ref().and_then(|c| {
            ((c.characters || c.scenery) && c.root.join("Characters").is_dir()).then(|| c.root.clone())
        });
        let mended_root = if self.remade.is_some() {
            self.mended_root.get_or_insert_with(crate::hdpack::default_root).clone()
        } else {
            None
        };
        let cfg = PrepConfig {
            bank: self.bank.clone(),
            env: self.prep_env(),
            people_root,
            hd_root,
            mended_root,
        };
        self.frame_prep = Some(FramePrep::new(cfg));
    }

    /// Enable character packs independently of the backdrop. Turning both off releases all HD poses.
    pub fn set_hd_characters(&mut self, on: bool, root: Option<&Path>) {
        let scenery = self.hd_characters.as_ref().is_some_and(|c| c.scenery);
        self.set_hd_sprites(on, scenery, root);
    }

    /// The same for map elements, building patches and carts, switched with the backdrop.
    pub(super) fn set_hd_scenery(&mut self, on: bool, root: Option<&Path>) {
        let characters = self.hd_characters.as_ref().is_some_and(|c| c.characters);
        self.set_hd_sprites(characters, on, root);
    }

    fn set_hd_sprites(&mut self, characters: bool, scenery: bool, root: Option<&Path>) {
        let cache = self.hd_characters.get_or_insert_default();
        (cache.characters, cache.scenery) = (characters, scenery);
        if !characters && !scenery {
            cache.clear();
        } else if let Some(root) = root.map(Path::to_path_buf).or_else(crate::hdpack::default_root)
            && cache.root != root
        {
            cache.clear();
            cache.missing.clear();
            cache.root = root;
        }
        self.drop_idle_sprites();
        self.reset_frame_prep();
    }

    /// The people made from scratch, of `root`.
    pub(super) fn set_remade_people(&mut self, root: Option<PathBuf>) {
        let cache = self.hd_characters.get_or_insert_default();
        cache.clear();
        cache.people = root.map(|r| (r.clone(), FrameSet::from_dir(&r))).unwrap_or_default();
        self.drop_idle_sprites();
        self.reset_frame_prep();
    }

    fn drop_idle_sprites(&mut self) {
        self.hd_characters.take_if(|c| {
            let packed = (c.characters || c.scenery) && c.root.join("Characters").is_dir();
            !packed && c.people.1.is_empty()
        });
    }

    fn hd_source(&self, key: FrameKey, zoom: f32) -> Option<PackSource> {
        let cache = self.hd_characters.as_ref()?;
        let remade = !key.original_group && key.style == Style::Character && cache.people.1.contains(key.frame);
        if remade {
            return Some(PackSource::RemadePeople);
        }
        let on = match key.style {
            Style::Character | Style::Target => cache.characters,
            Style::ElementSoft | Style::ElementHard => cache.scenery,
        };
        if on && zoom > 1.0 && !cache.missing.contains(&key.frame) {
            Some(PackSource::HdPack)
        } else {
            None
        }
    }

    /// Get a doubled frame ready to be drawn at `zoom`. `false`: there is none, or it is not wanted.
    pub(super) fn prepare_hd_character(&mut self, key: FrameKey, masks: &[usize], zoom: f32) -> bool {
        let Some(src) = self.hd_source(key, zoom) else {
            return false;
        };
        let cache = self.hd_characters.as_mut().unwrap();
        if let Some((_, last, cut)) = cache.frames.get_mut(&key)
            && cut == masks
        {
            *last = self.draws;
            return true;
        }
        let remade = src == PackSource::RemadePeople;
        let root = if remade { cache.people.0.clone() } else { cache.root.clone() };
        if key.masked.is_none() && masks.is_empty() {
            if let Some(PrepOut::HdPrepared(res)) = self.frame_prep.as_ref().and_then(|p| p.take_or_wait(PrepJob::HdPrepared(src, key))) {
                match res {
                    Ok(Some(prepared)) => {
                        let Some(tex) = self.upload_prepared(prepared) else { return false };
                        self.hd_characters.as_mut().unwrap().insert(key, tex, self.draws, Vec::new());
                        return true;
                    }
                    Ok(None) => return false,
                    Err(()) => {
                        let cache = self.hd_characters.as_mut().unwrap();
                        if remade {
                            cache.people.1.remove(key.frame);
                            return self.prepare_hd_character(key, masks, zoom);
                        }
                        cache.missing.insert(key.frame);
                        return false;
                    }
                }
            }
        }
        let frame = if let Some(PrepOut::HdRaw(raw)) = (!masks.is_empty())
            .then(|| self.frame_prep.as_ref()?.take_or_wait(PrepJob::HdRaw(src, key.frame)))
            .flatten()
        {
            raw
        } else {
            self.pack_reader.load(&root, self.bank, key.frame).ok()
        };
        let Some(frame) = frame else {
            let cache = self.hd_characters.as_mut().unwrap();
            if remade {
                cache.people.1.remove(key.frame);
                return self.prepare_hd_character(key, masks, zoom);
            }
            cache.missing.insert(key.frame);
            return false;
        };
        let uploaded = if quadrupled(self.bank, key.frame, frame.0) {
            let mut draw_key = key;
            if self.bank.frame(key.frame).is_some_and(|f| frame.0 > 4 * u32::from(f.width))
                && let Some((x, y, ..)) = &mut draw_key.masked
            {
                *x -= crate::hdcharacters::MARGIN as i32;
                *y -= crate::hdcharacters::MARGIN as i32;
            }
            self.upload_frame::<4>(draw_key, masks, frame)
        } else {
            self.upload_frame::<2>(key, masks, frame)
        };
        let Some(tex) = uploaded else {
            return false;
        };
        self.hd_characters.as_mut().unwrap().insert(key, tex, self.draws, masks.to_vec());
        true
    }

    fn enqueue_frame(&self, key: FrameKey, masked: bool, zoom: f32, high: bool) {
        let Some(prep) = &self.frame_prep else { return };
        if let Some(src) = self.hd_source(key, zoom) {
            if masked {
                prep.enqueue(PrepJob::HdRaw(src, key.frame), high);
            } else if !self.hd_characters.as_ref().is_some_and(|c| c.frames.contains_key(&key)) {
                prep.enqueue(PrepJob::HdPrepared(src, key.frame_unmasked()), high);
            }
            return;
        }
        if !masked
            && !self.frames.contains_key(&key)
            && self.remade.as_ref().is_none_or(|r| r.calm_water(key.frame).is_none())
        {
            prep.enqueue(PrepJob::BasePrepared(key), high);
        }
    }

    /// Enqueue upcoming frames of `sprite`'s current movement group for background preparation.
    pub(super) fn prefetch_movement(
        &self,
        s: &crate::scene::Sprite,
        group: usize,
        cur_frame: u32,
        key: FrameKey,
        zoom: f32,
    ) {
        let Some(g) = s.object().groups.get(group) else { return };
        let len = g.frames.len();
        if len <= 1 {
            return;
        }
        let fi = g.frames.iter().position(|f| f.bank_frame == cur_frame).unwrap_or(0);
        let masked = key.masked.is_some();
        let steps = (len - 1).min(LOOKAHEAD);
        for step in 1..=steps {
            let next_frame = g.frames[(fi + step) % len].bank_frame;
            if next_frame == cur_frame {
                continue;
            }
            let next_key = FrameKey { frame: next_frame, masked: None, ..key };
            self.enqueue_frame(next_key, masked, zoom, step <= 2);
        }
    }

    /// Enqueue current frame of nearby off-screen characters and moving sprites at low priority,
    /// prioritizing 2× remade/mended sprites so approaching crowds never stall on entry.
    pub(super) fn prefetch_near(
        &self,
        scene: &crate::scene::Scene,
        near: &[(usize, crate::scene::Placement)],
        tick: u64,
        transparent_shadows: bool,
        zoom: f32,
    ) {
        if self.frame_prep.is_none() || near.is_empty() {
            return;
        }
        let tints = crate::occlusion::tint_for_mode(self.mode).is_some();
        for pass in 0..2 {
            for &(idx, p) in near.iter().take(64) {
                let Some(mut si) = self.info.get(idx).copied() else { continue };
                let s = &scene.sprites[idx];
                if let Some(m) = s.motion.as_deref() {
                    si.layer = m.layer;
                }
                let character = si.style == Style::Character;
                if character && super::remade::is_pile(p.bank_frame) {
                    continue;
                }
                let walk = character.then(|| s.walk_state(tick)).flatten();
                let group = walk.map_or(s.group, |w| w.group);
                let original_group = character
                    && self.hd_characters.as_ref().is_some_and(|cache| {
                        s.object().groups.get(group).is_some_and(|g| !cache.complete_group(g))
                    });
                let tinted = if character {
                    let feet = walk.map_or(s.pos, |w| w.pos);
                    tints
                        && self.lighting
                        && !crate::occlusion::in_lit_zone(&scene.level, self.mode, si.layer, (feet.0 as f32, feet.1 as f32))
                } else {
                    false
                };
                let key = FrameKey {
                    original_group,
                    frame: p.bank_frame,
                    style: si.style,
                    tinted,
                    transparent_shadows,
                    stronger_shadows: self.stronger_shadows,
                    blipped: character && scene.is_blipped(idx),
                    lighting: self.lighting,
                    masked: None,
                };
                let heavy = self.hd_source(key, zoom).is_some() || self.is_mended(key);
                if (pass == 0) != heavy {
                    continue;
                }
                self.enqueue_frame(key, false, zoom, false);
            }
        }
    }

    /// On idle frames, pre-upload at most one background-prepared upcoming frame of a visible
    /// sprite so its next pose is already on the GPU without adding latency to typical frames.
    pub(super) fn preupload_ready(&mut self, frame_start: Instant, tiles_uploaded: bool) {
        if tiles_uploaded || self.frame_prep.is_none() || frame_start.elapsed() >= PREUPLOAD_START_MAX {
            return;
        }
        let mut count = 0usize;
        let mut bytes = 0usize;
        while count < PREUPLOAD_MAX_COUNT && bytes < PREUPLOAD_MAX_BYTES && frame_start.elapsed() < PREUPLOAD_START_MAX {
            let Some((job, out)) = self.frame_prep.as_ref().and_then(FramePrep::pop_ready) else {
                break;
            };
            match (job, out) {
                (PrepJob::HdPrepared(src, key), PrepOut::HdPrepared(res)) => {
                    let Some(cache) = self.hd_characters.as_mut() else { continue };
                    match res {
                        Ok(Some(prepared)) => {
                            if cache.frames.contains_key(&key) {
                                continue;
                            }
                            let b = prepared.bytes();
                            if let Some(tex) = self.upload_prepared(prepared) {
                                self.hd_characters.as_mut().unwrap().insert(key, tex, self.draws, Vec::new());
                                count += 1;
                                bytes += b;
                            }
                        }
                        Ok(None) => {}
                        Err(()) => {
                            if src == PackSource::RemadePeople {
                                cache.people.1.remove(key.frame);
                            } else {
                                cache.missing.insert(key.frame);
                            }
                        }
                    }
                }
                (PrepJob::BasePrepared(key), PrepOut::BasePrepared(Some(prepared))) => {
                    if self.frames.contains_key(&key) {
                        continue;
                    }
                    let b = prepared.bytes();
                    if let Some(tex) = self.upload_prepared(prepared) {
                        self.frames.insert(key, tex);
                        count += 1;
                        bytes += b;
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hdcharacters;

    fn soften_edges_ref(rgba: &mut [u8], shadow: &mut [u8], w: usize) {
        let (px, shadow) = (rgba.as_chunks_mut::<4>().0, shadow.as_chunks_mut::<4>().0);
        let solid: Vec<bool> = px.iter().map(|p| p[3] != 0).collect();
        let dark: Vec<Option<u8>> = shadow.iter().map(|s| (s[0] != 255).then_some(s[0])).collect();
        let h = px.len() / w;
        for (i, p) in px.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let (mut sum, mut near) = (0, None);
            for (dy, ky) in [(0, 1), (1, 2), (2, 1)] {
                for (dx, kx) in [(0, 1), (1, 2), (2, 1)] {
                    let j = (y + dy).clamp(1, h) - 1;
                    let j = j * w + (x + dx).clamp(1, w) - 1;
                    sum += ky * kx * i32::from(solid[j]);
                    near = near.or(dark.get(j).copied().flatten());
                }
            }
            if (1..16).contains(&sum) {
                p[3] = ((sum - 8) * 26 + 128).clamp(0, 255) as u8;
                if let (true, Some(s)) = (solid[i], near) {
                    shadow[i] = [s, s, s, 255];
                }
            }
        }
    }

    fn smooth_shadow_ref(px: &[u16], w: usize, k: usize, shade: u8) -> Vec<u8> {
        let (h, dark) = (px.len() / w, |c: u16| c == KEY_SHADOW);
        let body = |c: u16| !matches!(c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT);
        let reach = 4 / k;
        let near = |i: usize| {
            let (x, y) = (i % w, i / w);
            (y.saturating_sub(reach)..(y + reach + 1).min(h))
                .any(|y| px[y * w..][x.saturating_sub(reach)..(x + reach + 1).min(w)].iter().any(|&c| dark(c)))
        };
        let mask: Vec<bool> = px.iter().enumerate().map(|(i, &c)| dark(c) || body(c) && near(i)).collect();
        let big: Vec<f32> = (0..h * k * w * k)
            .map(|i| f32::from(u8::from(mask[i / (w * k) / k * w + i % (w * k) / k])))
            .collect();
        let soft = crate::text::lettering::blurred(&big, w * k, 1.3);
        let light = |v: f32| 255. - (255. - f32::from(shade)) * ((v - 0.5) * 1.8 + 0.5).clamp(0., 1.);
        soft.iter().flat_map(|&v| [light(v) as u8, light(v) as u8, light(v) as u8, 255]).collect()
    }

    #[test]
    fn optimized_soften_and_smooth_shadow_match_reference() {
        for (w, h) in [(1, 1), (1, 5), (5, 1), (12, 12), (37, 43)] {
            let mut px = vec![KEY_TRANSPARENT; w * h];
            for y in 0..h {
                for x in 0..w {
                    let hash = (x * 31 + y * 17 + x * y * 7) % 19;
                    px[y * w + x] = if y >= h * 2 / 3 && hash < 3 {
                        KEY_SHADOW
                    } else if hash < 9 {
                        0x1234
                    } else {
                        KEY_TRANSPARENT
                    };
                }
            }
            for k in [1, 2] {
                assert_eq!(smooth_shadow(&px, w, k, 130), smooth_shadow_ref(&px, w, k, 130), "{w}x{h} k={k}");
            }
            let mut rgba_a: Vec<u8> = px
                .iter()
                .flat_map(|&c| if c == 0x1234 { [40, 80, 120, 255] } else { [0, 0, 0, 0] })
                .collect();
            let mut shad_a: Vec<u8> = px
                .iter()
                .flat_map(|&c| if c == KEY_SHADOW { [140, 140, 140, 255] } else { [255, 255, 255, 255] })
                .collect();
            let mut rgba_b = rgba_a.clone();
            let mut shad_b = shad_a.clone();
            soften_edges(&mut rgba_a, &mut shad_a, w);
            soften_edges_ref(&mut rgba_b, &mut shad_b, w);
            assert_eq!(rgba_a, rgba_b, "rgba {w}x{h}");
            assert_eq!(shad_a, shad_b, "shadow {w}x{h}");
            let mut empty_a = Vec::new();
            let mut empty_b = Vec::new();
            soften_edges(&mut rgba_a, &mut empty_a, w);
            soften_edges_ref(&mut rgba_b, &mut empty_b, w);
            assert_eq!(rgba_a, rgba_b, "no-shadow {w}x{h}");
        }
    }

    #[test]
    fn smooth_shadows_keep_the_shape() {
        // Shadow on the left, body in the middle, nothing on the right.
        let px: Vec<u16> = (0..12 * 12).map(|i| if i % 12 < 4 { KEY_SHADOW } else if i % 12 < 8 { 9 } else { KEY_TRANSPARENT }).collect();
        for k in [1, 2] {
            let out = smooth_shadow(&px, 12, k, 100);
            assert_eq!(out.len(), 4 * 144 * k * k);
            let at = |x: usize| out[(6 * k * 12 * k + x * k) * 4];
            assert_eq!((at(1), at(4), at(10)), (100, 100, 255));
        }
    }

    #[test]
    fn soft_edges_keep_the_shape() {
        // A square of 4 in a frame of 8, with shadow on its right.
        let inside = |i: usize| (2..6).contains(&(i % 8)) && (2..6).contains(&(i / 8));
        let mut rgba: Vec<u8> = (0..64).flat_map(|i| [9, 9, 9, if inside(i) { 255 } else { 0 }]).collect();
        let mut shadow: Vec<u8> = (0..64).flat_map(|i| [if i % 8 >= 6 { 150 } else { 255 }; 3].into_iter().chain([255])).collect();
        soften_edges(&mut rgba, &mut shadow, 8);
        let alpha = |x: usize, y: usize| rgba[(y * 8 + x) * 4 + 3];
        assert_eq!((alpha(3, 3), alpha(0, 0), alpha(0, 4)), (255, 0, 0));
        assert!(alpha(2, 4) > 200 && (1..60).contains(&alpha(1, 4)), "{} {}", alpha(2, 4), alpha(1, 4));
        assert!(alpha(2, 2) < alpha(2, 4), "corners are rounded");
        let s = |x: usize| shadow[(4 * 8 + x) * 4];
        assert_eq!((s(4), s(5), s(6)), (255, 150, 150), "no light gap between body and shadow");
    }

    use crate::formats::bank::SpriteBank;
    use crate::gamedata::test_game_data;
    use crate::hdcharacters::{GROUP, Group, source_crc};
    use crate::render::{Camera, DrawOptions};
    use crate::scene::Scene;
    use sdl3::pixels::PixelFormat;
    use sdl3::render::{Canvas, ScaleMode};
    use sdl3::surface::Surface;

    #[test]
    fn only_magnified_valid_frames_replace_original_colours() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let p = scene.sprite_placement_at(scene.start_hero().unwrap(), 0).unwrap();
        let id = p.bank_frame;
        let (w, h, src) = bank.decode_565(id).unwrap();
        let crc = source_crc(w, h, &src);
        let root = std::env::temp_dir().join(format!("rh-hd-poses-{}", std::process::id()));
        let path = hdcharacters::path(&root, id);
        let first = id / GROUP * GROUP;
        let replace = |tag| {
            let mut hd = Vec::new();
            for row in src.chunks_exact(w as usize) {
                for _ in 0..2 {
                    for &c in row {
                        hd.extend(
                            [if matches!(c, KEY_TRANSPARENT | KEY_SHADOW) {
                                c
                            } else {
                                0xf81f
                            }; 2],
                        );
                    }
                }
            }
            Group::open(&path)
                .unwrap()
                .update(&path, first, 7, &[(id, (tag, hd))].into())
                .unwrap();
        };
        let mut canvas = Canvas::from_surface(Surface::new(320, 240, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut renderer = SceneRenderer::with_filter(&creator, &bank, &scene, ScaleMode::Nearest).unwrap();
        let mut draw = |hd, zoom| {
            renderer.set_hd_characters(hd, Some(&root));
            let cam = Camera::centered_on((p.x as f32 + 20., p.y as f32 + 30.), (320, 240), zoom);
            renderer
                .draw(&mut canvas, &scene, &cam, 0, DrawOptions::default())
                .unwrap();
            canvas
                .read_pixels(None)
                .unwrap()
                .convert_format(PixelFormat::RGBA32)
                .unwrap()
                .with_lock(|b| b.to_vec())
        };
        let original = draw(false, 2.);
        replace(crc ^ 1);
        assert!(original == draw(true, 2.), "stale frame");
        replace(crc);
        let old = Group::open(&path).unwrap();
        assert!(old.matches(id, crc, Some(7)));
        assert!(!old.matches(id, crc, Some(8)));
        // A different selection in the same group must preserve this frame.
        old.update(&path, first, 8, &[(id ^ 1, (0, vec![0; 4]))].into())
            .unwrap();
        assert!(draw(false, 1.) == draw(true, 1.));
        let hd = draw(true, 2.);
        let mut changed = 0;
        for (a, b) in original.chunks_exact(4).zip(hd.chunks_exact(4)) {
            if a != b {
                assert_eq!(b, [255, 0, 255, 255], "only body colour should change");
                changed += 1;
            }
        }
        assert!(changed > 100);
        assert!(original == draw(false, 2.));
        std::fs::write(&path, b"RHCHAR01").unwrap();
        assert!(original == draw(true, 2.), "truncated pack");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn four_x_filter_preserves_colour_at_transparent_edges() {
        let mut detail = [24, 50, 30, 255].repeat(9);
        detail[16..20].copy_from_slice(&[251, 193, 60, 255]);
        let original = detail.clone();
        filter_four_x(&mut detail, 3);
        assert_eq!(detail, original);
        let mut px = [0u8; 36];
        px[16..20].copy_from_slice(&[240, 80, 20, 255]);
        filter_four_x(&mut px, 3);
        for (p, alpha) in px.chunks_exact(4).zip([16, 32, 16, 32, 64, 32, 16, 32, 16]) {
            assert_eq!(p, [240, 80, 20, alpha]);
        }
        for w in [1, 2, 7] {
            for h in [1, 2, 9] {
                let mut flat = [32, 80, 60, 255].repeat(w * h);
                let original = flat.clone();
                filter_four_x(&mut flat, w);
                assert_eq!(flat, original);
            }
        }
    }

    #[test]
    fn four_x_people_keep_their_bank_size_and_shadow() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let p = scene.sprite_placement_at(scene.start_hero().unwrap(), 0).unwrap();
        let id = p.bank_frame;
        let (w, h, src) = bank.decode_565(id).unwrap();
        let root = std::env::temp_dir().join(format!("rh-4x-{}", std::process::id()));
        let path = hdcharacters::path(&root, id);
        let crc = source_crc(w, h, &src);
        let tag = u32::from_le_bytes(*b"RH4X");
        let write = |px| {
            Group::open(&path).unwrap().update(&path, id / GROUP * GROUP, tag, &[(id, (crc, px))].into()).unwrap();
        };
        write(vec![0xf81f; src.len() * 4]);
        assert!(hdcharacters::load(&root, &bank, id).is_err());
        let mut pixels = vec![0xf81f; src.len() * 16];
        pixels[0] = KEY_SHADOW;
        write(pixels);
        let raw = hdcharacters::load(&root, &bank, id).unwrap();
        assert_eq!((raw.0, raw.1), (4 * w, 4 * h));
        assert_eq!(PackReader::default().load(&root, &bank, id).unwrap(), raw);
        let mut canvas = Canvas::from_surface(Surface::new(480, 400, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        r.set_remade_people(Some(root.clone()));
        let cam = Camera::centered_on((p.x as f32 + 20., p.y as f32 + 30.), (480, 400), 4.);
        r.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
        let cache = r.hd_characters.as_ref().unwrap();
        let tex = &cache.frames.iter().find(|(k, _)| k.frame == id).unwrap().1.0;
        assert_eq!((tex.src.w as u32, tex.src.h as u32), (4 * w, 4 * h));
        assert!(r.hd_frame_usage().1 >= src.len() * 16 * 4);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn padded_four_x_keeps_the_bank_anchor() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let id = scene.sprite_placement_at(scene.start_hero().unwrap(), 0).unwrap().bank_frame;
        let (w, h, src) = bank.decode_565(id).unwrap();
        let root = std::env::temp_dir().join(format!("rh-4p-{}", std::process::id()));
        let path = hdcharacters::path(&root, id);
        let tag = u32::from_le_bytes(*b"RH4P");
        let crc = source_crc(w, h, &src);
        let size = (4 * (w + 16), 4 * (h + 16));
        let mut pixels = vec![0x7c0; (size.0 * size.1) as usize];
        pixels[0] = 0xf81f;
        Group::open(&path).unwrap().update(&path, id / GROUP * GROUP, tag, &[(id, (crc, pixels))].into()).unwrap();
        let raw = hdcharacters::load(&root, &bank, id).unwrap();
        assert_eq!((raw.0, raw.1), size);
        assert_eq!(raw.2[0], 0xf81f);
        assert_eq!(PackReader::default().load(&root, &bank, id).unwrap(), raw);
        assert!(quadrupled(&bank, id, raw.0));
        let rect = sdl3::render::FRect::new(0., 0., raw.0 as f32, raw.1 as f32);
        assert_eq!(crate::render::character_margin(rect, w as i32), 8);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn remade_people_come_first_at_every_zoom() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let p = scene.sprite_placement_at(scene.start_hero().unwrap(), 0).unwrap();
        let (w, h, src) = bank.decode_565(p.bank_frame).unwrap();
        let root = std::env::temp_dir().join(format!("rh-remade-people-{}", std::process::id()));
        let path = hdcharacters::path(&root, p.bank_frame);
        let pack = |crc| {
            let frames = [(p.bank_frame, (crc, vec![0xf81f; src.len() * 4]))].into();
            Group::open(&path).unwrap().update(&path, p.bank_frame / GROUP * GROUP, 1, &frames).unwrap();
        };
        pack(source_crc(w, h, &src));
        assert_eq!(hdcharacters::list(&root), [p.bank_frame].into());
        let mut canvas = Canvas::from_surface(Surface::new(320, 240, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        let mut drawn = |r: &mut SceneRenderer<_>, zoom| {
            let cam = Camera::centered_on((p.x as f32 + 20., p.y as f32 + 30.), (320, 240), zoom);
            r.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
            r.hd_characters.as_ref().is_some_and(|c| c.frames.keys().any(|k| k.frame == p.bank_frame))
        };
        assert!(!drawn(&mut r, 1.));
        r.set_remade_people(Some(root.clone()));
        assert!(drawn(&mut r, 0.6) && drawn(&mut r, 2.));
        r.set_hd_characters(false, None);
        assert!(drawn(&mut r, 1.), "they do not follow the HD option");
        r.set_remade_people(None);
        assert!(!drawn(&mut r, 1.));
        pack(1);
        r.set_remade_people(Some(root.clone()));
        assert!(!drawn(&mut r, 1.), "of another edition of the game");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scenery_follows_the_backdrop_option() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let root = std::env::temp_dir().join(format!("rh-hd-scenery-{}", std::process::id()));
        let mut canvas = Canvas::from_surface(Surface::new(320, 240, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        let i = r.info.iter().position(|s| s.style == Style::ElementSoft).unwrap();
        let p = scene.sprite_placement_at(i, 0).unwrap();
        let (w, h, src) = bank.decode_565(p.bank_frame).unwrap();
        let path = hdcharacters::path(&root, p.bank_frame);
        let frames = [(p.bank_frame, (source_crc(w, h, &src), vec![0xf81f; src.len() * 4]))].into();
        Group::open(&path).unwrap().update(&path, p.bank_frame / GROUP * GROUP, 1, &frames).unwrap();
        let cam = Camera::centered_on((p.x as f32 + w as f32 / 2., p.y as f32 + h as f32 / 2.), (320, 240), 2.);
        let mut draws_hd = |characters, backgrounds| {
            r.set_hd_characters(characters, Some(&root));
            r.set_hd_backgrounds(backgrounds, Some(&root));
            r.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
            r.hd_characters.as_ref().is_some_and(|c| c.frames.keys().any(|k| k.frame == p.bank_frame))
        };
        assert!(!draws_hd(false, false));
        assert!(!draws_hd(true, false), "a map element is not a character");
        assert!(draws_hd(true, true));
        assert!(!draws_hd(false, false), "off frees the textures");
        assert!(draws_hd(false, true));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn background_frame_prep_matches_synchronous_output() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let hero = scene.start_hero().unwrap();
        let group = &scene.sprites[hero].object().groups[scene.sprites[hero].group];
        let ids: Vec<u32> = group.frames.iter().map(|f| f.bank_frame).take(4).collect();
        let root = std::env::temp_dir().join(format!("rh-frame-prep-{}", std::process::id()));
        let mut by_group: std::collections::BTreeMap<u32, std::collections::BTreeMap<u32, (u32, Vec<u16>)>> =
            Default::default();
        for &id in &ids {
            let (w, h, src) = bank.decode_565(id).unwrap();
            let crc = source_crc(w, h, &src);
            let mut hd = Vec::with_capacity(src.len() * 4);
            for row in src.chunks_exact(w as usize) {
                for _ in 0..2 {
                    for &c in row {
                        hd.extend([c, c]);
                    }
                }
            }
            by_group.entry(id / GROUP * GROUP).or_default().insert(id, (crc, hd));
        }
        for (first, frames) in by_group {
            let p = hdcharacters::path(&root, first);
            Group::open(&p).unwrap().update(&p, first, 1, &frames).unwrap();
        }
        let env = PrepEnv { mode: scene.mission.mode, remade_on: true, linear: true };
        let prep = FramePrep::with_threads(
            PrepConfig {
                bank: (*bank).clone(),
                env,
                people_root: Some(root.clone()),
                hd_root: None,
                mended_root: None,
            },
            2,
        );
        let key_for = |frame| FrameKey {
            original_group: false,
            frame,
            style: Style::Character,
            tinted: false,
            transparent_shadows: true,
            stronger_shadows: false,
            blipped: false,
            lighting: true,
            masked: None,
        };
        for (i, &id) in ids.iter().enumerate() {
            prep.enqueue(PrepJob::HdPrepared(PackSource::RemadePeople, key_for(id)), i < 2);
            // Duplicate enqueue is ignored cleanly.
            prep.enqueue(PrepJob::HdPrepared(PackSource::RemadePeople, key_for(id)), true);
        }
        // Wait for background workers to finish at least one frame and verify byte-exact equality.
        for &id in &ids {
            let key = key_for(id);
            let job = PrepJob::HdPrepared(PackSource::RemadePeople, key);
            // Poll briefly so workers run off-thread before take_or_wait.
            let deadline = Instant::now() + Duration::from_secs(2);
            let out = loop {
                if let Some(o) = prep.take_or_wait(job) {
                    break o;
                }
                if Instant::now() >= deadline {
                    panic!("worker did not produce frame {id}");
                }
                prep.enqueue(job, true);
                std::thread::sleep(Duration::from_millis(2));
            };
            let PrepOut::HdPrepared(Ok(Some(bg))) = out else { panic!("expected prepared frame") };
            let raw = hdcharacters::load(&root, &bank, id).unwrap();
            let sync = prepare_frame_pixels::<2>(env, key, &[], None, raw).unwrap();
            assert_eq!((bg.w, bg.h), (sync.w, sync.h));
            assert_eq!(bg.color, sync.color);
            assert_eq!(bg.shadow, sync.shadow);
        }
        assert!(prep.ready_bytes() <= READY_BYTE_LIMIT);
        // Verify PackReader handles valid + invalid frames.
        let mut reader = PackReader::default();
        assert!(reader.load(&root, &bank, ids[0]).is_ok());
        assert!(reader.load(&root, &bank, 404_000).is_err());
        let set = FrameSet::from_dir(&root);
        for &id in &ids {
            assert!(set.contains(id));
        }
        assert!(!set.contains(404_000));
        std::fs::remove_dir_all(root).unwrap();
    }
}
