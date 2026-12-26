//! A town is painted once, by day **[eng]**. Its fog and night come from the original, which has the same picture in
//! every light: around each spot the brightness and contrast of one picture follow from those of the other, and the
//! painting gets the same change. Haze so takes contrast away and does not merely brighten. Where the original shows
//! something else in this light, a lamp lit or a door open, the difference that is left is laid over the painting.

use super::ahead::{for_all, spread_out, wide};
use super::ground::Rgb;
use crate::formats::backdrop::Image565;
use crate::formats::rgb565_to_rgb888;
use anyhow::{Result, ensure};

/// Rows of the original done at once, and how many more on either side they depend on. Even.
const BAND: usize = 128;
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

/// Gaussian blur of a picture `w` wide; what is at its border goes on beyond.
pub(super) fn blur(src: &[f32], w: usize, sigma: f32) -> Vec<f32> {
    let n = (2.8 * sigma).ceil() as usize;
    let mut kernel: Vec<f32> = (0..=n).map(|i| (-((i * i) as f32) / (2. * sigma * sigma)).exp()).collect();
    let total = 2. * kernel.iter().sum::<f32>() - 1.;
    kernel.iter_mut().for_each(|k| *k /= total);
    kernel[0] /= 2.;
    let h = src.len() / w;
    let mut across = vec![0.; src.len()];
    let mut line = vec![0.; w + 2 * n];
    for (row, out) in src.chunks_exact(w).zip(across.chunks_exact_mut(w)) {
        line[..n].fill(row[0]);
        line[n..n + w].copy_from_slice(row);
        line[n + w..].fill(row[w - 1]);
        add_pairs(out, &kernel, |d| (&line[n - d..], &line[n + d..]));
    }
    let mut out = vec![0.; src.len()];
    for (y, out) in out.chunks_exact_mut(w).enumerate() {
        add_pairs(out, &kernel, |d| (&across[y.saturating_sub(d) * w..], &across[(y + d).min(h - 1) * w..]));
    }
    out
}

/// Add to `out` the two rows of `pair(d)` for each distance `d`, weighed by `kernel`: a few distances at once, one
/// after the other.
fn add_pairs<'a>(out: &mut [f32], kernel: &[f32], pair: impl Fn(usize) -> (&'a [f32], &'a [f32])) {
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
    wide(|| {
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
    });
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

/// Four pixels to one.
#[inline(always)]
fn halved(all: &[f32], w: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(all.len() / 4);
    for rows in all.chunks_exact(2 * w) {
        let (up, down) = rows.split_at(w);
        out.extend(up.as_chunks::<2>().0.iter().zip(down.as_chunks::<2>().0).map(|(a, b)| (a[0] + a[1] + b[0] + b[1]) / 4.));
    }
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

impl Change {
    fn new(day: &Planes, other: &Planes, w: usize) -> Self {
        wide(|| Self::find(day, other, w))
    }

    #[inline(always)]
    fn find(day: &Planes, other: &Planes, w: usize) -> Self {
        let mean = |all: &[f32]| blur(&halved(all, w), w / 2, REACH);
        let old: Planes = std::array::from_fn(|c| mean(&day[c]));
        let new: Planes = std::array::from_fn(|c| mean(&other[c]));
        let bright = each!(r in day[0], g in day[1], b in day[2] => light([r, g, b]));
        let squares = mean(&each!(b in bright => b * b));
        let (was, is) = (each!(r in old[0], g in old[1], b in old[2] => light([r, g, b])), each!(r in new[0], g in new[1], b in new[2] => light([r, g, b])));
        let gain: Planes = std::array::from_fn(|c| {
            let both = mean(&each!(b in bright, o in other[c] => b * o));
            each!(both in both, was in was, new in new[c], squares in squares => {
                ((both - was * new + FLAT * ((new + 6.) / (was + 6.)).min(1.)) / (squares - was * was + FLAT)).clamp(0., 3.)
            })
        });
        // Of all three colours together.
        let own = mean(&each!(r in day[0], g in day[1], b in day[2] => dot(grey([r, g, b]), grey([r, g, b]))));
        let both = mean(&each!(r in day[0], g in day[1], b in day[2], s in other[0], h in other[1], c in other[2] => dot(grey([r, g, b]), grey([s, h, c]))));
        let apart = each!(r in old[0], g in old[1], b in old[2], s in new[0], h in new[1], c in new[2] => dot(grey([r, g, b]), grey([s, h, c])));
        let alone = each!(r in old[0], g in old[1], b in old[2] => dot(grey([r, g, b]), grey([r, g, b])));
        let tint = each!(both in both, apart in apart, is in is, was in was, own in own, alone in alone => {
            ((both - apart + FLAT * ((is + 6.) / (was + 6.)).min(1.)) / (own - alone + FLAT)).clamp(0., 1.2)
        });
        let lift: Planes = std::array::from_fn(|c| {
            each!(new in new[c], gain in gain[c], was in was, tint in tint, old in old[c] => new - gain * was - tint * (old - was))
        });
        let soft = |v: Vec<f32>| blur(&v, w / 2, REACH);
        let (gain, tint, lift) = (gain.map(soft), soft(tint), lift.map(soft));
        let mut rows: Planes = Default::default();
        let left: Planes = std::array::from_fn(|c| {
            let mut rest = Vec::with_capacity(bright.len());
            for (y, bright) in bright.chunks_exact(w).enumerate() {
                rows.iter_mut().zip([&gain[c], &tint, &lift[c]]).for_each(|(row, from)| stretch::<2>(from, w / 2, y, row));
                let (day, other) = (&day[c][y * w..][..w], &other[c][y * w..][..w]);
                let (gain, tint, lift) = (&rows[0][..w], &rows[1][..w], &rows[2][..w]);
                rest.extend((0..w).map(|x| {
                    let made = gain[x] * bright[x] + tint[x] * (day[x] - bright[x]) + lift[x];
                    other[x] - made.clamp(0., 255.)
                }));
            }
            rest
        });
        // Where most of the marks are others than by day (the gate that is broken in one light alone), all of them
        // are the original's.
        let marks = mean(&each!(r in other[0], g in other[1], b in other[2] => dot([r, g, b], [r, g, b])));
        let missed = mean(&each!(r in left[0], g in left[1], b in left[2] => dot([r, g, b], [r, g, b])));
        let strange = each!(missed in missed, marks in marks, r in new[0], g in new[1], b in new[2] => {
            let all = marks - (r * r + g * g + b * b);
            ((missed / (all + FLAT) - STRANGE.0) / (STRANGE.1 - STRANGE.0)).clamp(0., 1.)
        });
        let soft: Planes = std::array::from_fn(|c| blur(&left[c], w, 0.8));
        let most = each!(r in soft[0], g in soft[1], b in soft[2] => r.abs().max(g.abs()).max(b.abs()));
        let share = each!(most in most => ((most - GRAIN) / most.max(0.001) * 1.5).clamp(0., 1.));
        let mut strangeness = Vec::with_capacity(share.len());
        let mut row = Vec::new();
        for y in 0..share.len() / w {
            stretch::<2>(&strange, w / 2, y, &mut row);
            strangeness.extend_from_slice(&row);
        }
        let rest = std::array::from_fn(|c| each!(share in share, soft in soft[c], k in strangeness, left in left[c] => share * soft * (1. - k) + left * k));
        Self { gain, tint, lift, rest }
    }

    /// Change part of row `y`, at four times the size of these, which are `w` wide there, from `x`.
    #[inline(always)]
    fn apply(&self, row: &mut [[u8; 4]], (x, y): (usize, usize), w: usize, room: &mut [Vec<f32>; 4]) {
        let colours: Planes = std::array::from_fn(|c| row.iter().map(|p| p[c].into()).collect());
        let bright = each!(r in colours[0], g in colours[1], b in colours[2] => light([r, g, b]));
        let [tint, gain, lift, rest] = room;
        stretch::<4>(&self.tint, w / 4, y, tint);
        for c in 0..3 {
            stretch::<4>(&self.gain[c], w / 4, y, gain);
            stretch::<4>(&self.lift[c], w / 4, y, lift);
            stretch::<2>(&self.rest[c], w / 2, y, rest);
            let new = each!(p in colours[c], bright in bright, gain in gain[x..], tint in tint[x..], lift in lift[x..], rest in rest[x..] => {
                gain * bright + tint * (p - bright) + lift + rest + 0.5
            });
            row.iter_mut().zip(new).for_each(|(p, v)| p[c] = v as u8);
        }
    }
}

/// What a piece of the map becomes in another light.
struct Part {
    change: Change,
    /// How far into it the piece begins, and how wide it is with what is around, at twice the original's size.
    from: usize,
    width: usize,
}

/// How a whole map changes: by bands, and pieces of these.
pub(super) struct Relight {
    size: (usize, usize),
    parts: Vec<Part>,
}

/// The first row that is looked at for a band.
fn top(band: usize) -> usize {
    (band * BAND).saturating_sub(ROOM)
}

impl Relight {
    /// From `day` to `other`.
    pub(super) fn new(day: &Image565, other: &Image565) -> Result<Self> {
        let (w, h) = (day.width as usize, day.height as usize);
        ensure!((day.width, day.height) == (other.width, other.height), "two sizes of one map");
        ensure!(w % 2 == 0 && h % 2 == 0, "{w}x{h}");
        let spans = w.div_ceil(SPAN);
        let mut parts = spread_out(h.div_ceil(BAND) * spans, |i| {
            let (n, from) = (i / spans, i % spans * SPAN);
            let (left, right) = (from.saturating_sub(SIDE), (from + SPAN + SIDE).min(w));
            let rows = top(n)..((n + 1) * BAND + ROOM).min(h);
            let part = |im: &Image565| -> Planes {
                std::array::from_fn(|c| rows.clone().flat_map(|y| &im.pixels[y * w + left..y * w + right]).map(|&p| rgb565_to_rgb888(p)[c].into()).collect())
            };
            let change = Change::new(&part(day), &part(other), right - left);
            Some((i, Part { change, from: 2 * (from - left), width: 2 * (right - left) }))
        });
        parts.sort_unstable_by_key(|p| p.0);
        Ok(Self { size: (w, h), parts: parts.into_iter().map(|p| p.1).collect() })
    }

    /// `painted`, the day at twice its size, in the other light.
    pub(super) fn apply(&self, mut painted: Rgb) -> Result<Rgb> {
        let (w, h) = (2 * self.size.0, 2 * self.size.1);
        ensure!((painted.w, painted.h) == (w, h), "painted at {}x{}", painted.w, painted.h);
        // Small enough that no thread is left with a long one at the end.
        const ROWS: usize = 32;
        let bands = painted.px.chunks_mut(2 * BAND * w).zip(self.parts.chunks(self.size.0.div_ceil(SPAN))).enumerate();
        let bits = bands.flat_map(|(n, (out, parts))| {
            let first = 2 * (n * BAND - top(n));
            out.chunks_mut(ROWS * w).enumerate().map(move |(i, out)| (out, parts, first + i * ROWS))
        });
        for_all(bits.collect(), |(out, parts, first)| {
            let mut room = Default::default();
            for (i, part) in parts.iter().enumerate() {
                for (y, row) in (first..).zip(out.chunks_exact_mut(w)) {
                    let row = &mut row[2 * i * SPAN..(2 * (i + 1) * SPAN).min(w)];
                    wide(|| part.change.apply(row, (part.from, y), part.width, &mut room));
                }
            }
        });
        Ok(painted)
    }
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
        let relit = |light: &Image565| Relight::new(&day, light).unwrap().apply(painted()).unwrap();
        let fog = relit(&image(&|i| 100 + wall(i) / 4));
        let night = relit(&image(&|i| if lamp(i) { 250 } else { wall(i) / 4 }));
        for (i, p) in fog.px.iter().enumerate() {
            let v = wall(i / (2 * w) / 2 * w + i % (2 * w) / 2);
            assert!(p[0].abs_diff(100 + v / 4) < 9 && p[3] == 255, "{i}: {v} became {p:?}");
        }
        assert!(night.px[128 * 2 * w + 88][0] > 200);
        assert!(night.px[20 * 2 * w + 20][0] < 40);
    }
}
