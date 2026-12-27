//! A town is painted once, by day **[eng]**. Its fog and night come from the original, which has the same picture in
//! every light: around each spot the brightness and contrast of one picture follow from those of the other, and the
//! painting gets the same change. Haze so takes contrast away and does not merely brighten. Where the original shows
//! something else in this light, a lamp lit or a door open, the difference that is left is laid over the painting.

use super::ahead::{in_worker, lock, threads, wide};
use super::ground::Rgb;
use crate::formats::backdrop::Image565;
use crate::formats::rgb565_to_rgb888;
use anyhow::{Result, ensure};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Rows of the original done at once, and how many more on either side they depend on. Even.
pub(super) const BAND: usize = 128;
const ROOM: usize = 24;
/// Columns done at once, so that the work stays in the processor's cache, and how many on either side: enough for the same
/// result as in one go. Even.
const SPAN: usize = 384;
const SIDE: usize = 40;
/// How far a spot reaches, in pixels of half the original's size.
const REACH: f32 = 1.5;
/// Contrast, squared, below which the original tells little: marks then get no stronger, and weaker if it is darker.
const FLAT: f32 = 20.;
/// A difference that is left counts from here: below is the grain of the original.
const GRAIN: f32 = 8.;
/// Share of the original's marks that the day does not explain: from here on it shows something else, and wholly.
const STRANGE: (f32, f32) = (0.4, 0.7);

#[derive(Default)]
struct BlurScratch {
    across: Vec<f32>,
    line: Vec<f32>,
}

/// Gaussian blur of a picture `w` wide; what is at its border goes on beyond.
pub(super) fn blur(src: &[f32], w: usize, sigma: f32) -> Vec<f32> {
    let mut scratch = BlurScratch::default();
    let mut out = Vec::new();
    wide(|| blur_wide(src, w, sigma, &mut scratch, &mut out));
    out
}

#[inline(always)]
fn convolve_row<const M: usize>(out: &mut [f32], kernel: &[f32; M], rows: [(&[f32], &[f32]); M]) {
    let w = out.len();
    for i in 0..w {
        let mut sum = 0.0f32;
        for d in 0..M {
            sum += kernel[d] * (rows[d].0[i] + rows[d].1[i]);
        }
        out[i] = sum;
    }
}

#[inline(always)]
fn add_pairs_fallback<'a>(out: &mut [f32], kernel: &[f32], pair: impl Fn(usize) -> (&'a [f32], &'a [f32])) {
    #[inline(always)]
    fn some<'a, const N: usize>(out: &mut [f32], kernel: &[f32; N], pair: impl Fn(usize) -> (&'a [f32], &'a [f32])) {
        let w = out.len();
        let rows: [_; N] = std::array::from_fn(|d| { let (a, b) = pair(d); (&a[..w], &b[..w]) });
        for (i, o) in out.iter_mut().enumerate() {
            let mut sum = *o;
            for ((a, b), k) in rows.iter().zip(kernel) {
                sum += k * (a[i] + b[i]);
            }
            *o = sum;
        }
    }
    out.fill(0.0);
    let (twos, last) = kernel.as_chunks::<2>();
    let (fours, two) = twos.as_chunks::<2>();
    for (i, k) in fours.iter().enumerate() {
        some(out, &[k[0][0], k[0][1], k[1][0], k[1][1]], |d| pair(4 * i + d));
    }
    for k in two {
        some(out, k, |d| pair(4 * fours.len() + d));
    }
    for k in last {
        some(out, &[*k], |_| pair(kernel.len() - 1));
    }
}

/// Convolve one row in a single pass for kernels up to 8 pairs (all sigmas up to 2.5), keeping exact left-to-right sum order.
#[inline(always)]
fn convolve_pairs<'a>(out: &mut [f32], kernel: &[f32], pair: impl Fn(usize) -> (&'a [f32], &'a [f32])) {
    macro_rules! dispatch {
        ($m:literal) => {{
            let k: &[f32; $m] = kernel.try_into().unwrap();
            let w = out.len();
            let rows: [(&[f32], &[f32]); $m] = std::array::from_fn(|d| { let (a, b) = pair(d); (&a[..w], &b[..w]) });
            convolve_row(out, k, rows);
        }};
    }
    match kernel.len() {
        1 => dispatch!(1),
        2 => dispatch!(2),
        3 => dispatch!(3),
        4 => dispatch!(4),
        5 => dispatch!(5),
        6 => dispatch!(6),
        7 => dispatch!(7),
        8 => dispatch!(8),
        _ => add_pairs_fallback(out, kernel, pair),
    }
}

#[inline(always)]
fn blur_wide(src: &[f32], w: usize, sigma: f32, scratch: &mut BlurScratch, out: &mut Vec<f32>) {
    let n = (2.8 * sigma).ceil() as usize;
    let two_s2 = 2. * sigma * sigma;
    let mut kbuf = [0.0f32; 8];
    let mut kvec: Vec<f32>;
    let kernel: &mut [f32] = if n < 8 {
        for (i, slot) in kbuf[..=n].iter_mut().enumerate() {
            *slot = (-((i * i) as f32) / two_s2).exp();
        }
        &mut kbuf[..=n]
    } else {
        kvec = (0..=n).map(|i| (-((i * i) as f32) / two_s2).exp()).collect();
        &mut kvec
    };
    let total = 2. * kernel.iter().sum::<f32>() - 1.;
    kernel.iter_mut().for_each(|k| *k /= total);
    kernel[0] /= 2.;
    let h = src.len() / w;
    scratch.across.resize(src.len(), 0.);
    scratch.line.resize(w + 2 * n, 0.);
    let line = &mut scratch.line[..w + 2 * n];
    for (row, across_row) in src.chunks_exact(w).zip(scratch.across.chunks_exact_mut(w)) {
        line[..n].fill(row[0]);
        line[n..n + w].copy_from_slice(row);
        line[n + w..].fill(row[w - 1]);
        convolve_pairs(across_row, kernel, |d| (&line[n - d..], &line[n + d..]));
    }
    out.resize(src.len(), 0.);
    let across = &scratch.across[..src.len()];
    for (y, out_row) in out.chunks_exact_mut(w).enumerate() {
        convolve_pairs(out_row, kernel, |d| (&across[y.saturating_sub(d) * w..], &across[(y + d).min(h - 1) * w..]));
    }
}

/// Row `y` of a picture `w` wide enlarged `K` times, an even number.
pub(super) fn stretched<const K: usize>(src: &[f32], w: usize, y: usize, out: &mut Vec<f32>) {
    wide(|| stretch::<K>(src, w, y, out));
}

#[inline(always)]
fn stretch<const K: usize>(src: &[f32], w: usize, y: usize, out: &mut Vec<f32>) {
    let last = src.len() / w - 1;
    let at = ((y as f32 + 0.5) / K as f32 - 0.5).clamp(0., last as f32);
    let (up, t) = (at as usize, at.fract());
    let (a, b) = (&src[up * w..][..w], &src[(up + 1).min(last) * w..][..w]);
    out.resize(K * w, 0.);
    let first = a[0] + t * (b[0] - a[0]);
    out[..K / 2].fill(first);
    let share: [f32; K] = std::array::from_fn(|i| (i as f32 + 0.5) / K as f32);
    let mut left = first;
    for ((cell, a), b) in out[K / 2..].as_chunks_mut::<K>().0.iter_mut().zip(&a[1..]).zip(&b[1..]) {
        let right = a + t * (b - a);
        *cell = share.map(|k| left + k * (right - left));
        left = right;
    }
    out[K * w - K / 2..].fill(left);
}

/// `each!(a in x, b in y => a + b)`: that for every place in rows of the same length.
macro_rules! each {
    ($first:ident in $from:expr $(, $v:ident in $of:expr)* => $made:expr) => {{
        let $first: &[f32] = &$from;
        let n = $first.len();
        $(let $v: &[f32] = &$of[..n];)*
        (0..n).map(|i| {
            let $first = $first[i];
            $(let $v = $v[i];)*
            $made
        }).collect::<Vec<f32>>()
    }};
}

/// Four pixels to one, computed from `f(i)` without materializing the full-size plane.
#[inline(always)]
fn halved_by(w: usize, h: usize, out: &mut Vec<f32>, mut f: impl FnMut(usize) -> f32) {
    let hw = w / 2;
    let hh = h / 2;
    out.resize(hw * hh, 0.);
    for (y, row) in out.chunks_exact_mut(hw).enumerate() {
        let r0 = 2 * y * w;
        let r1 = r0 + w;
        for (x, slot) in row.iter_mut().enumerate() {
            let i0 = r0 + 2 * x;
            let i1 = r1 + 2 * x;
            *slot = (f(i0) + f(i0 + 1) + f(i1) + f(i1 + 1)) / 4.;
        }
    }
}

#[inline(always)]
fn mean_by(w: usize, h: usize, blur_scratch: &mut BlurScratch, half_tmp: &mut Vec<f32>, f: impl FnMut(usize) -> f32) -> Vec<f32> {
    halved_by(w, h, half_tmp, f);
    let mut out = Vec::new();
    blur_wide(half_tmp, w / 2, REACH, blur_scratch, &mut out);
    out
}

#[inline(always)]
fn light([r, g, b]: [f32; 3]) -> f32 {
    (r + g + b) / 3.
}

#[inline(always)]
fn grey(p: [f32; 3]) -> [f32; 3] {
    p.map(|v| v - light(p))
}

#[inline(always)]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How some rows change. A colour becomes `gain` of the light, `tint` of what sets it apart from grey, and `lift`:
/// all at half the original's size. `rest` is what is left, at its own.
struct Change {
    gain: [Vec<f32>; 3],
    tint: Vec<f32>,
    lift: [Vec<f32>; 3],
    rest: [Vec<f32>; 3],
}

/// Red, green and blue apart.
type Planes = [Vec<f32>; 3];

/// Scratch buffers reused across spans of a band to avoid repeated heap allocations.
#[derive(Default)]
struct ApplyScratch {
    col: [Vec<f32>; 3],
    bright: Vec<f32>,
    tint: Vec<f32>,
    gain: Vec<f32>,
    lift: Vec<f32>,
    rest: Vec<f32>,
}

impl Change {
    #[inline(always)]
    fn find(day: &Planes, other: &Planes, w: usize, blur_scratch: &mut BlurScratch, half_tmp: &mut Vec<f32>) -> Self {
        let h = day[0].len() / w;
        let hw = w / 2;
        let old: Planes = std::array::from_fn(|c| {
            let src = &day[c];
            mean_by(w, h, blur_scratch, half_tmp, |i| src[i])
        });
        let new: Planes = std::array::from_fn(|c| {
            let src = &other[c];
            mean_by(w, h, blur_scratch, half_tmp, |i| src[i])
        });
        let bright = each!(r in day[0], g in day[1], b in day[2] => light([r, g, b]));
        let squares = mean_by(w, h, blur_scratch, half_tmp, |i| bright[i] * bright[i]);
        let (was, is) = (each!(r in old[0], g in old[1], b in old[2] => light([r, g, b])), each!(r in new[0], g in new[1], b in new[2] => light([r, g, b])));
        let gain: Planes = std::array::from_fn(|c| {
            let oc = &other[c];
            let both = mean_by(w, h, blur_scratch, half_tmp, |i| bright[i] * oc[i]);
            each!(both in both, was in was, new in new[c], squares in squares => {
                ((both - was * new + FLAT * ((new + 6.) / (was + 6.)).min(1.)) / (squares - was * was + FLAT)).clamp(0., 3.)
            })
        });
        // Of all three colours together.
        let own = mean_by(w, h, blur_scratch, half_tmp, |i| {
            let g = grey([day[0][i], day[1][i], day[2][i]]);
            dot(g, g)
        });
        let both = mean_by(w, h, blur_scratch, half_tmp, |i| {
            dot(grey([day[0][i], day[1][i], day[2][i]]), grey([other[0][i], other[1][i], other[2][i]]))
        });
        let apart = each!(r in old[0], g in old[1], b in old[2], s in new[0], h in new[1], c in new[2] => dot(grey([r, g, b]), grey([s, h, c])));
        let alone = each!(r in old[0], g in old[1], b in old[2] => dot(grey([r, g, b]), grey([r, g, b])));
        let tint = each!(both in both, apart in apart, is in is, was in was, own in own, alone in alone => {
            ((both - apart + FLAT * ((is + 6.) / (was + 6.)).min(1.)) / (own - alone + FLAT)).clamp(0., 1.2)
        });
        let lift: Planes = std::array::from_fn(|c| {
            each!(new in new[c], gain in gain[c], was in was, tint in tint, old in old[c] => new - gain * was - tint * (old - was))
        });
        let mut soft_half = |v: Vec<f32>| {
            let mut out = Vec::new();
            blur_wide(&v, hw, REACH, blur_scratch, &mut out);
            out
        };
        let gain = gain.map(&mut soft_half);
        let tint = soft_half(tint);
        let lift = lift.map(&mut soft_half);

        let mut left: Planes = std::array::from_fn(|_| vec![0.; bright.len()]);
        let mut tint_row = Vec::new();
        let mut gain_row = Vec::new();
        let mut lift_row = Vec::new();
        for (y, bright_row) in bright.chunks_exact(w).enumerate() {
            stretch::<2>(&tint, hw, y, &mut tint_row);
            let tint_s = &tint_row[..w];
            for c in 0..3 {
                stretch::<2>(&gain[c], hw, y, &mut gain_row);
                stretch::<2>(&lift[c], hw, y, &mut lift_row);
                let (day_s, other_s) = (&day[c][y * w..][..w], &other[c][y * w..][..w]);
                let (gain_s, lift_s) = (&gain_row[..w], &lift_row[..w]);
                let dst = &mut left[c][y * w..][..w];
                for x in 0..w {
                    let made = gain_s[x] * bright_row[x] + tint_s[x] * (day_s[x] - bright_row[x]) + lift_s[x];
                    dst[x] = other_s[x] - made.clamp(0., 255.);
                }
            }
        }
        // Where most of the marks are others than by day (the gate that is broken in one light alone), all of them
        // are the original's.
        let marks = mean_by(w, h, blur_scratch, half_tmp, |i| dot([other[0][i], other[1][i], other[2][i]], [other[0][i], other[1][i], other[2][i]]));
        let missed = mean_by(w, h, blur_scratch, half_tmp, |i| dot([left[0][i], left[1][i], left[2][i]], [left[0][i], left[1][i], left[2][i]]));
        let strange = each!(missed in missed, marks in marks, r in new[0], g in new[1], b in new[2] => {
            let all = marks - (r * r + g * g + b * b);
            ((missed / (all + FLAT) - STRANGE.0) / (STRANGE.1 - STRANGE.0)).clamp(0., 1.)
        });
        let soft: Planes = std::array::from_fn(|c| {
            let mut out = Vec::new();
            blur_wide(&left[c], w, 0.8, blur_scratch, &mut out);
            out
        });
        let mut rest: Planes = std::array::from_fn(|_| vec![0.; bright.len()]);
        let mut str_row = Vec::new();
        for y in 0..h {
            stretch::<2>(&strange, hw, y, &mut str_row);
            let off = y * w;
            let (s0, s1, s2) = (&soft[0][off..off + w], &soft[1][off..off + w], &soft[2][off..off + w]);
            let (l0, l1, l2) = (&left[0][off..off + w], &left[1][off..off + w], &left[2][off..off + w]);
            let [r0, r1, r2] = &mut rest;
            let (r0, r1, r2) = (&mut r0[off..off + w], &mut r1[off..off + w], &mut r2[off..off + w]);
            let k_s = &str_row[..w];
            for x in 0..w {
                let most = s0[x].abs().max(s1[x].abs()).max(s2[x].abs());
                let share = ((most - GRAIN) / most.max(0.001) * 1.5).clamp(0., 1.);
                let k = k_s[x];
                let one_minus_k = 1. - k;
                r0[x] = share * s0[x] * one_minus_k + l0[x] * k;
                r1[x] = share * s1[x] * one_minus_k + l1[x] * k;
                r2[x] = share * s2[x] * one_minus_k + l2[x] * k;
            }
        }
        Self { gain, tint, lift, rest }
    }

    /// Apply this span to `band_px` (`full_w` wide) for rows `first..` in the column slice `dst_x0..dst_x1`.
    #[inline(always)]
    fn apply_span(&self, band_px: &mut [[u8; 4]], full_w: usize, dst_x0: usize, dst_x1: usize, (x, first): (usize, usize), span_w2: usize, s: &mut ApplyScratch) {
        let len = dst_x1 - dst_x0;
        s.col.iter_mut().for_each(|v| v.resize(len, 0.));
        s.bright.resize(len, 0.);
        let [col0, col1, col2] = &mut s.col;
        let bright = &mut s.bright[..len];
        for (y, full_row) in (first..).zip(band_px.chunks_exact_mut(full_w)) {
            let row = &mut full_row[dst_x0..dst_x1];
            for (i, p) in row.iter().enumerate() {
                let (r, g, b) = (f32::from(p[0]), f32::from(p[1]), f32::from(p[2]));
                col0[i] = r;
                col1[i] = g;
                col2[i] = b;
                bright[i] = (r + g + b) / 3.;
            }
            stretch::<4>(&self.tint, span_w2 / 4, y, &mut s.tint);
            let tint = &s.tint[x..x + len];
            for c in 0..3 {
                stretch::<4>(&self.gain[c], span_w2 / 4, y, &mut s.gain);
                stretch::<4>(&self.lift[c], span_w2 / 4, y, &mut s.lift);
                stretch::<2>(&self.rest[c], span_w2 / 2, y, &mut s.rest);
                let col: &[f32] = match c {
                    0 => &col0[..len],
                    1 => &col1[..len],
                    _ => &col2[..len],
                };
                let (gain, lift, rest) = (&s.gain[x..x + len], &s.lift[x..x + len], &s.rest[x..x + len]);
                for i in 0..len {
                    let b = bright[i];
                    row[i][c] = (gain[i] * b + tint[i] * (col[i] - b) + lift[i] + rest[i] + 0.5) as u8;
                }
            }
        }
    }
}

/// Unpack a rectangular slice of an RGB565 image into three float planes in one pass.
#[inline(always)]
fn unpack_planes(im: &Image565, rows: std::ops::Range<usize>, left: usize, right: usize, out: &mut Planes) {
    let w = im.width as usize;
    let sw = right - left;
    let n = rows.len() * sw;
    out.iter_mut().for_each(|v| v.resize(n, 0.));
    let [r_out, g_out, b_out] = out;
    for (row_i, y) in rows.enumerate() {
        let src = &im.pixels[y * w + left..y * w + right];
        let off = row_i * sw;
        let (rr, gg, bb) = (&mut r_out[off..off + sw], &mut g_out[off..off + sw], &mut b_out[off..off + sw]);
        for i in 0..sw {
            let [r, g, b] = rgb565_to_rgb888(src[i]);
            rr[i] = f32::from(r);
            gg[i] = f32::from(g);
            bb[i] = f32::from(b);
        }
    }
}

/// The first row that is looked at for a band.
fn top(band: usize) -> usize {
    (band * BAND).saturating_sub(ROOM)
}

/// Per-thread scratch buffers reused across all `(span, band)` tasks in [`relight_all`].
#[derive(Default)]
pub(super) struct SpanScratch {
    day: Planes,
    other: Planes,
    blur: BlurScratch,
    half_tmp: Vec<f32>,
    apply: ApplyScratch,
}

/// Number of horizontal spans in an original-resolution width `orig_w`.
pub(super) fn span_count(orig_w: usize) -> usize {
    orig_w.div_ceil(SPAN)
}

/// Relight one `(band, span)` slice of `painted_band` in place. Runs `Change::find` lock-free and
/// holds `painted_band`'s mutex only while writing the finished span.
pub(super) fn relight_span(
    day: &Image565,
    other: &Image565,
    band: usize,
    span: usize,
    painted_band: &Mutex<&mut [[u8; 4]]>,
    s: &mut SpanScratch,
) {
    let (w, h) = (day.width as usize, day.height as usize);
    let full_w = 2 * w;
    let rows = top(band)..((band + 1) * BAND + ROOM).min(h);
    let first = 2 * (band * BAND - top(band));
    let from = span * SPAN;
    let (left, right) = (from.saturating_sub(SIDE), (from + SPAN + SIDE).min(w));
    let sw = right - left;
    let dst_x0 = 2 * from;
    let dst_x1 = (2 * (from + SPAN)).min(full_w);
    let x_off = 2 * (from - left);
    let change = wide(|| {
        unpack_planes(day, rows.clone(), left, right, &mut s.day);
        unpack_planes(other, rows, left, right, &mut s.other);
        Change::find(&s.day, &s.other, sw, &mut s.blur, &mut s.half_tmp)
    });
    let mut band_px = lock(painted_band);
    wide(|| change.apply_span(&mut band_px, full_w, dst_x0, dst_x1, (x_off, first), 2 * sw, &mut s.apply));
}

/// Relight a whole `painted` picture across `(span, band)` tasks in parallel. Ordering tasks by
/// `(span, band)` keeps worker threads on distinct bands so applying a span never contends on a lock.
pub(super) fn relight_all(day: &Image565, other: &Image565, mut painted: Rgb) -> Result<Rgb> {
    let (w, h) = (day.width as usize, day.height as usize);
    ensure!((day.width, day.height) == (other.width, other.height), "two sizes of one map");
    ensure!(w % 2 == 0 && h % 2 == 0, "{w}x{h}");
    let full_w = 2 * w;
    ensure!((painted.w, painted.h) == (full_w, 2 * h), "painted at {}x{}", painted.w, painted.h);

    let bands: Vec<Mutex<&mut [[u8; 4]]>> = painted.px.chunks_mut(2 * BAND * full_w).map(Mutex::new).collect();
    let num_bands = bands.len();
    let spans = span_count(w);
    let total = spans * num_bands;
    let next = AtomicUsize::new(0);
    let workers = if in_worker() { 1 } else { threads().min(total.max(1)) };

    let run = || {
        let mut s = SpanScratch::default();
        loop {
            let task = next.fetch_add(1, Ordering::Relaxed);
            if task >= total {
                break;
            }
            relight_span(day, other, task % num_bands, task / num_bands, &bands[task % num_bands], &mut s);
        }
    };

    if workers <= 1 {
        run();
    } else {
        std::thread::scope(|scope| {
            let handles: Vec<_> = (1..workers).map(|_| scope.spawn(run)).collect();
            run();
            for handle in handles {
                handle.join().expect("relight");
            }
        });
    }
    drop(bands);
    Ok(painted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::occlusion::rgb565;

    /// Haze takes contrast from the painting as it does from the original, and a lamp of the night is lit in it.
    #[test]
    fn the_painting_changes_as_the_original_does() {
        let (w, h) = (96usize, 160usize);
        let wall = |i: usize| if (i % w / 4 + i / w / 4) % 2 == 0 { 40u8 } else { 120 };
        let lamp = |i: usize| (40..48).contains(&(i % w)) && (60..68).contains(&(i / w));
        let image = |f: &dyn Fn(usize) -> u8| Image565 {
            width: w as u32,
            height: h as u32,
            kind: 0,
            pixels: (0..w * h).map(|i| rgb565(f(i), f(i), f(i))).collect(),
        };
        let day = image(&wall);
        let painted = || Rgb { w: 2 * w, h: 2 * h, px: (0..4 * w * h).map(|i| { let v = wall(i / (2 * w) / 2 * w + i % (2 * w) / 2); [v, v, v, 255] }).collect() };
        let relit = |light: &Image565| relight_all(&day, light, painted()).unwrap();
        let fog = relit(&image(&|i| 100 + wall(i) / 4));
        let night = relit(&image(&|i| if lamp(i) { 250 } else { wall(i) / 4 }));
        for (i, p) in fog.px.iter().enumerate() {
            let v = wall(i / (2 * w) / 2 * w + i % (2 * w) / 2);
            assert!(p[0].abs_diff(100 + v / 4) < 9 && p[3] == 255, "{i}: {v} became {p:?}");
        }
        assert!(night.px[128 * 2 * w + 88][0] > 200);
        assert!(night.px[20 * 2 * w + 20][0] < 40);
    }

    /// Single-pass `blur` matches a plain reference convolution to the last bit.
    #[test]
    fn blur_is_bit_exact() {
        let (w, h) = (37, 29);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 73 + 19) % 256) as f32 * 0.75).collect();
        for sigma in [0.5, 0.7, 0.8, 1.2, 1.25, 1.5, 2.5, 3.5] {
            let got = blur(&src, w, sigma);
            let n = (2.8 * sigma).ceil() as usize;
            let mut k: Vec<f32> = (0..=n).map(|i| (-((i * i) as f32) / (2. * sigma * sigma)).exp()).collect();
            let total = 2. * k.iter().sum::<f32>() - 1.;
            k.iter_mut().for_each(|v| *v /= total);
            k[0] /= 2.;
            let mut across = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0f32;
                    for d in 0..=n {
                        let a = src[y * w + x.saturating_sub(d)];
                        let b = src[y * w + (x + d).min(w - 1)];
                        s += k[d] * (a + b);
                    }
                    across[y * w + x] = s;
                }
            }
            let mut want = vec![0.0f32; w * h];
            for y in 0..h {
                for x in 0..w {
                    let mut s = 0.0f32;
                    for d in 0..=n {
                        let a = across[y.saturating_sub(d) * w + x];
                        let b = across[(y + d).min(h - 1) * w + x];
                        s += k[d] * (a + b);
                    }
                    want[y * w + x] = s;
                }
            }
            for i in 0..w * h {
                assert_eq!(got[i].to_bits(), want[i].to_bits(), "sigma={sigma} i={i}: {} vs {}", got[i], want[i]);
            }
        }
    }
}
