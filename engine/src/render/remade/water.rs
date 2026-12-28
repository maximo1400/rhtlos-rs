//! The stream on a new ground picture **[eng]**. The ground has it painted, still; here that painting drifts
//! along the stream, in place of the original's few soft frames, and what stands in the water is laid back over it.
//! Every spot of the painting is carried a little way, fades out and starts anew: three copies, each a third of the
//! way behind the last, always add up to one picture of the same strength. Rapids have copies of their own, which go
//! faster and start anew more often. `tools/art/make_water.py` made the pictures and the map of the stream.

use super::super::{Camera, SceneRenderer};
use super::ground::Rgb;
use crate::scene::{Placement, Scene, TICK_SECONDS};
use anyhow::{Context, Result, ensure};
use sdl3::pixels::FColor;
use sdl3::render::{BlendMode, Canvas, FPoint, FRect, RenderTarget, Texture, Vertex};
use std::path::Path;

/// Size of the cells of the stream's map, in original pixels.
const CELL: i32 = 16;
/// Copies of the painting that take turns.
const COPIES: usize = 3;
/// How long a copy lives, in seconds, on calm water and on rapids: neither is carried further than about 35 pixels.
const LIFE: [f32; 2] = [2.4, 0.6];
/// Calm water is no faster than this, in original pixels per second; what is faster fades over to rapids.
const CALM: f32 = 14.;
const RAPID: f32 = 28.;
/// Room for the drift around a part's picture, in original pixels.
const MARGIN: i32 = 20;

struct River {
    /// Of the map.
    name: &'static str,
    /// Where its pictures lie, in original pixels.
    at: (i32, i32),
    /// The painted water alone; where it shows; the stream at every corner of the cells.
    jpeg: &'static [u8],
    mask: &'static [u8],
    flow: &'static [u8],
}

const RIVERS: [River; 3] = [
    River {
        name: "Croisement03",
        at: (594, 494),
        jpeg: include_bytes!("../../../art/remade/water/Croisement03.jpg"),
        mask: include_bytes!("../../../art/remade/water/Croisement03.png"),
        flow: include_bytes!("../../../art/remade/water/Croisement03-flow.png"),
    },
    River {
        name: "Sherwood",
        at: (1160, 84),
        jpeg: include_bytes!("../../../art/remade/water/Sherwood.jpg"),
        mask: include_bytes!("../../../art/remade/water/Sherwood.png"),
        flow: include_bytes!("../../../art/remade/water/Sherwood-flow.png"),
    },
    // The same river by night.
    River {
        name: "Sherwood-night",
        at: (1160, 84),
        jpeg: include_bytes!("../../../art/remade/water/Sherwood-night.jpg"),
        mask: include_bytes!("../../../art/remade/water/Sherwood.png"),
        flow: include_bytes!("../../../art/remade/water/Sherwood-flow.png"),
    },
];

/// A corner of the cells.
#[derive(Clone, Copy)]
struct Corner {
    /// In original pixels.
    at: (f32, f32),
    /// Pixels per second.
    speed: (f32, f32),
    /// How far its copies are ahead, in lives.
    ahead: f32,
}

impl Corner {
    /// How much of what is seen here is rapids.
    fn rapid(&self) -> f32 {
        let t = ((self.speed.0.hypot(self.speed.1) - CALM) / (RAPID - CALM)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }

    /// How far a copy has carried the water, and how much of it is seen, at `time` seconds.
    fn copy(&self, rapid: bool, copy: usize, time: f64) -> ((f32, f32), f32) {
        let life = LIFE[usize::from(rapid)];
        let age = (time / f64::from(life) + copy as f64 / COPIES as f64 + f64::from(self.ahead)).rem_euclid(1.) as f32;
        let calm = if rapid { 1. } else { (CALM / self.speed.0.hypot(self.speed.1).max(CALM)).min(1.) };
        // Out and home evenly, so that foam stays about where it is painted.
        let way = (age - 0.5) * life * calm;
        // These add up to 1, and so do their squares to one half: no pulse in strength either.
        let seen = (1. - (std::f32::consts::TAU * age).cos()) / COPIES as f32;
        ((self.speed.0 * way, self.speed.1 * way), seen * if rapid { self.rapid() } else { 1. - self.rapid() })
    }
}

/// What one of the original's sprites covers.
struct Part<'tc> {
    frames: std::ops::RangeInclusive<u32>,
    /// Its picture, in original pixels, with [`MARGIN`] around it.
    world: FRect,
    corners: Vec<Corner>,
    /// Two triangles for each cell; those with rapids.
    cells: Vec<u32>,
    rapids: Vec<u32>,
    water: [Texture<'tc>; 2],
    /// The ground, clear where water shows.
    still: [Texture<'tc>; 2],
}

pub(super) struct Water<'tc> {
    parts: Vec<Part<'tc>>,
}

impl Water<'_> {
    /// `false`: not water.
    pub(super) fn draw<T: RenderTarget>(&self, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera, tick: f64) -> Result<bool> {
        let Some(part) = self.parts.iter().find(|part| part.frames.contains(&p.bank_frame)) else { return Ok(false) };
        let level = usize::from(cam.zoom <= 1.);
        let (vertices, indices) = part.mesh(cam, tick * TICK_SECONDS);
        canvas.render_geometry(&vertices, Some(&part.water[level]), &indices[..])?;
        let vertices: Vec<_> = part.corners.iter().map(|c| part.vertex(c, (0., 0.), 1., cam)).collect();
        canvas.render_geometry(&vertices, Some(&part.still[level]), &part.cells[..])?;
        super::super::profile::copies(2);
        Ok(true)
    }
}

impl Part<'_> {
    fn vertex(&self, c: &Corner, way: (f32, f32), alpha: f32, cam: &Camera) -> Vertex {
        let r = &self.world;
        Vertex {
            position: cam.to_screen(c.at.0, c.at.1),
            color: FColor::RGBA(1., 1., 1., alpha),
            tex_coord: FPoint::new((c.at.0 - way.0 - r.x) / r.w, (c.at.1 - way.1 - r.y) / r.h),
        }
    }

    /// All copies, one over the other. Each is as opaque as its share of what has been drawn up to it, so that in
    /// the end all have the shares they should.
    fn mesh(&self, cam: &Camera, time: f64) -> (Vec<Vertex>, Vec<u32>) {
        let copies = if self.rapids.is_empty() { COPIES } else { 2 * COPIES };
        let mut vertices = Vec::with_capacity(copies * self.corners.len());
        let mut indices = Vec::with_capacity(COPIES * (self.cells.len() + self.rapids.len()));
        let mut drawn = vec![0.; self.corners.len()];
        for i in 0..copies {
            let (rapid, first) = (i >= COPIES, vertices.len() as u32);
            for (c, drawn) in self.corners.iter().zip(&mut drawn) {
                let (way, seen) = c.copy(rapid, i % COPIES, time);
                *drawn += seen;
                let alpha = if i == 0 { 1. } else { seen / drawn.max(1e-6) };
                vertices.push(self.vertex(c, way, alpha, cam));
            }
            indices.extend((if rapid { &self.rapids } else { &self.cells }).iter().map(|v| first + v));
        }
        (vertices, indices)
    }
}

/// An 8-bit PNG: width, height, samples.
fn png(bytes: &[u8], channels: usize) -> Result<(usize, usize, Vec<u8>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
    let mut buf = vec![0; reader.output_buffer_size().context("png too large")?];
    let info = reader.next_frame(&mut buf)?;
    let (w, h) = (info.width as usize, info.height as usize);
    ensure!(info.bit_depth == png::BitDepth::Eight && info.buffer_size() == w * h * channels, "{w}x{h} {:?}", info.color_type);
    Ok((w, h, buf))
}

impl<'tc, C> SceneRenderer<'tc, C> {
    /// The river of the map `name`; `ground`: its new picture, and half of that.
    pub(super) fn load_water(&self, scene: &Scene, name: &str, ground: [&Rgb; 2], dir: Option<&Path>) -> Result<Option<Water<'tc>>> {
        let Some(river) = RIVERS.iter().find(|r| r.name == name) else { return Ok(None) };
        let read = |file: &str, own: &'static [u8]| -> Result<std::borrow::Cow<'static, [u8]>> {
            // Those trying another ground may leave the water as it is.
            let path = dir.map(|d| d.join("water").join(file)).filter(|p| p.exists());
            Ok(path.map(std::fs::read).transpose()?.map_or(own.into(), Into::into))
        };
        let water = Rgb::decode(&read(&format!("{name}.jpg"), river.jpeg)?)?;
        let bed = name.trim_end_matches("-night");
        let (mw, mh, mask) = png(&read(&format!("{bed}.png"), river.mask)?, 1)?;
        let (fw, fh, flow) = png(&read(&format!("{bed}-flow.png"), river.flow)?, 3)?;
        ensure!((mw, mh) == (water.w, water.h), "{name}: water {}x{}, mask {mw}x{mh}", water.w, water.h);
        ensure!((fw, fh) == (ground[1].w / CELL as usize + 1, ground[1].h / CELL as usize + 1), "{name}: stream {fw}x{fh}");
        let (ox, oy) = river.at;
        let waters = [&water, &water.half()];
        // How much water shows at a pixel of twice the original's size.
        let shows = |x: i32, y: i32| {
            let (u, v) = (x - 2 * ox, y - 2 * oy);
            if (0..mw as i32).contains(&u) && (0..mh as i32).contains(&v) { mask[v as usize * mw + u as usize] } else { 0 }
        };

        let sprites: Vec<_> = (0..scene.sprites.len()).filter(|&i| is_water(scene, i)).collect();
        // Each cell once, with the first sprite that reaches it.
        let mut cells = vec![Vec::new(); sprites.len()];
        let placed = sprites.iter().map(|&i| scene.sprite_placement_at(i, 0).and_then(|p| Some((p, self.bank.frame(p.bank_frame)?))));
        let rects: Vec<_> = placed.map(|p| p.map_or((0, 0, 0, 0), |(p, f)| (p.x, p.y, p.x + i32::from(f.width), p.y + i32::from(f.height)))).collect();
        for (cx, cy) in (0..fh as i32 - 1).flat_map(|y| (0..fw as i32 - 1).map(move |x| (x, y))) {
            let (x, y) = (cx * CELL, cy * CELL);
            let wet = |i: i32| shows(2 * x + i % (2 * CELL), 2 * y + i / (2 * CELL)) > 0;
            let owner = rects.iter().position(|r| x + CELL > r.0 && x < r.2 && y + CELL > r.1 && y < r.3);
            if let Some(owner) = owner.filter(|_| (0..4 * CELL * CELL).any(wet)) {
                cells[owner].push((cx, cy));
            }
        }
        let corner = |x: i32, y: i32| {
            let f = &flow[3 * (y as usize * fw + x as usize)..][..3];
            let v = |c: usize| (f32::from(f[c]) - 128.) / 2.;
            Corner { at: ((x * CELL) as f32, (y * CELL) as f32), speed: (v(0), v(1)), ahead: f32::from(f[2]) / 256. }
        };
        let mut parts = Vec::new();
        for (&i, cells) in sprites.iter().zip(&cells).filter(|(_, c)| !c.is_empty()) {
            let frames = scene.sprites[i].group().frames.iter().map(|f| f.bank_frame);
            let (first, last) = (frames.clone().min().unwrap_or_default(), frames.max().unwrap_or_default());
            let (mut corners, mut index) = (Vec::new(), std::collections::HashMap::new());
            let (mut all, mut rapids) = (Vec::new(), Vec::new());
            for &(x, y) in cells {
                let [a, b, c, d] = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|at| {
                    *index.entry(at).or_insert_with(|| {
                        corners.push(corner(at.0, at.1));
                        corners.len() as u32 - 1
                    })
                });
                all.extend([a, b, c, b, d, c]);
                if [a, b, c, d].iter().any(|&v| corners[v as usize].rapid() > 0.) {
                    rapids.extend([a, b, c, b, d, c]);
                }
            }
            let x0 = cells.iter().map(|c| c.0).min().unwrap_or_default() * CELL - MARGIN;
            let y0 = cells.iter().map(|c| c.1).min().unwrap_or_default() * CELL - MARGIN;
            let w = cells.iter().map(|c| c.0 + 1).max().unwrap_or_default() * CELL + MARGIN - x0;
            let h = cells.iter().map(|c| c.1 + 1).max().unwrap_or_default() * CELL + MARGIN - y0;
            let moving = |level: usize| {
                let k = 2 >> level;
                let px = waters[level].cut((x0 - ox) * k, (y0 - oy) * k, (w * k) as usize, (h * k) as usize);
                self.upload_ground(&px, (w * k) as u32, (h * k) as u32, BlendMode::Blend)
            };
            let still = |level: usize| {
                let k = 2 >> level;
                let mut px = ground[level].cut(x0 * k, y0 * k, (w * k) as usize, (h * k) as usize);
                for (i, p) in (0..).zip(&mut px) {
                    let (x, y, n) = (2 * x0 + i % (w * k) * (2 / k), 2 * y0 + i / (w * k) * (2 / k), 2 / k);
                    let water: i32 = (0..n * n).map(|j| i32::from(shows(x + j % n, y + j / n))).sum();
                    p[3] = 255 - (water / (n * n)) as u8;
                }
                self.upload_ground(&px, (w * k) as u32, (h * k) as u32, BlendMode::Blend)
            };
            parts.push(Part {
                frames: first..=last,
                world: FRect::new(x0 as f32, y0 as f32, w as f32, h as f32),
                corners,
                cells: all,
                rapids,
                water: [moving(0)?, moving(1)?],
                still: [still(0)?, still(1)?],
            });
        }
        Ok(Some(Water { parts }))
    }
}

/// The rivers of the maps with a new ground [data].
pub(super) fn is_water(scene: &Scene, sprite: usize) -> bool {
    scene.sprites[sprite].object().name.contains("Riviere")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::bank::SpriteBank;
    use crate::gamedata::test_game_data;
    use sdl3::pixels::{Color, PixelFormat};
    use sdl3::surface::Surface;

    /// The copies always make one whole picture, just as strong, and none jumps while it is seen.
    #[test]
    fn copies_add_up() {
        for speed in [(0., 0.), (-9., 4.), (12., 16.), (20., -48.)] {
            let c = Corner { at: (0., 0.), speed, ahead: 0.3 };
            let at = |time: f64| [false, true].map(|rapid| std::array::from_fn::<_, COPIES, _>(|i| c.copy(rapid, i, time)));
            for t in 0..200 {
                let (now, next) = (at(f64::from(t) * 0.04), at(f64::from(t) * 0.04 + 0.001));
                let seen = now.iter().flatten().map(|c| c.1);
                assert!((seen.sum::<f32>() - 1.).abs() < 1e-4);
                for (copies, share) in now.iter().zip([1. - c.rapid(), c.rapid()]) {
                    let strength: f32 = copies.iter().map(|c| c.1 * c.1).sum();
                    assert!((strength - share * share / 2.).abs() < 1e-4);
                }
                for (a, b) in now.iter().flatten().zip(next.iter().flatten()) {
                    let jump = (a.0.0 - b.0.0).hypot(a.0.1 - b.0.1);
                    assert!(jump < 0.1 || a.1.max(b.1) < 0.001, "{speed:?} at {t}: {jump} seen {}", a.1);
                    assert!(a.0.0.abs().max(a.0.1.abs()) < MARGIN as f32);
                }
            }
        }
    }

    #[test]
    fn water_runs_and_stones_stand() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        for (river, mission) in RIVERS.iter().zip(["Tac03_FoC_MP", "Sherwood", "SherwoodOutro"]) {
            let scene = Scene::load(&gd, mission).unwrap();
            let (w, h, mask) = png(river.mask, 1).unwrap();
            let mut canvas = Canvas::from_surface(Surface::new(w as u32, h as u32, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
            let middle = (river.at.0 as f32 + w as f32 / 4., river.at.1 as f32 + h as f32 / 4.);
            let cam = Camera::centered_on(middle, (w as u32, h as u32), 2.);
            r.set_remade_art(true, &scene);
            let sprites: Vec<_> = (0..scene.sprites.len()).filter(|&i| is_water(&scene, i)).collect();
            assert_eq!(r.remade.as_ref().unwrap().ground.as_ref().unwrap().stream.as_ref().unwrap().parts.len(), sprites.len());
            // Only the water's own sprites, on black.
            let mut shot = |tick| {
                canvas.set_draw_color(Color::BLACK);
                canvas.clear();
                for &i in &sprites {
                    let p = scene.sprite_placement_at(i, tick).unwrap();
                    assert!(r.draw_remade(&mut canvas, &p, &cam, tick, None).unwrap());
                }
                canvas.read_pixels(None).unwrap().with_lock(|px| px.as_chunks::<4>().0.to_vec())
            };
            let (a, b, later) = (shot(20), shot(20), shot(33));
            assert!(a == b, "{}: not repeatable", river.name);
            let change = |i: usize| (0..3).map(|c| a[i][c].abs_diff(later[i][c])).max().unwrap();
            let (mut wet, mut moved, mut light) = (0, 0, [0u64; 2]);
            for (i, &m) in mask.iter().enumerate() {
                match m {
                    // Right beside the water, some of it shines through.
                    0 if [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w].iter().all(|&n| mask.get(n).is_none_or(|&m| m == 0)) => {
                        assert!(change(i) <= 1, "{}: {},{} moves", river.name, i % w, i / w);
                    }
                    255 => {
                        wet += 1;
                        moved += usize::from(change(i) > 2);
                        light[0] += u64::from(a[i][1]);
                        light[1] += u64::from(later[i][1]);
                    }
                    _ => {}
                }
            }
            assert!(wet > 100_000 && moved * 2 > wet, "{}: {moved} of {wet} move", river.name);
            assert!(light[0].abs_diff(light[1]) * 100 < light[0], "{}: {light:?} pulses", river.name);
        }
    }
}
