//! A whole new ground picture for a map **[eng]**, twice the original's size, instead of the backdrop. The
//! crossroads' trees are part of it: their `Treecr0N` sprites only repeat the backdrop's own leaves at half
//! opacity over whoever walks under them [data]. So the leaves are cut from the new picture along the sprites'
//! outlines and bent by the wind twice, in the ground and half clear at the sprite's depth: both are always the
//! same picture, and a tree never shows double. Sprites that are a still piece of the backdrop are cut anew too.

use super::super::{Camera, SceneRenderer};
use super::ahead::for_all;
use super::water::{Water, is_water};
use super::facing::Facings;
use super::relight::Relight;
use super::{Remade, Wind, is_checkered, pickups, swing};
use crate::formats::backdrop::{Image565, load_images};
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT, rgb565_to_rgb888};
use crate::scene::{Placement, Scene, SpriteKind};
use crate::text::lettering::blurred;
use anyhow::{Context, Result, ensure};
use sdl3::pixels::PixelFormat;
use sdl3::rect::Rect;
use sdl3::render::{BlendMode, Canvas, FRect, RenderTarget, Texture};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// A picture without holes, RGBA.
pub(super) struct Rgb {
    pub(super) w: usize,
    pub(super) h: usize,
    pub(super) px: Vec<[u8; 4]>,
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

    pub(super) fn half(&self) -> Self {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = vec![[0; 4]; w * h];
        const ROWS: usize = 64;
        for_all(px.chunks_mut(ROWS * w).zip(self.px.chunks(2 * ROWS * self.w)).collect(), |(px, from)| {
            for (px, rows) in px.chunks_exact_mut(w).zip(from.chunks_exact(2 * self.w)) {
                let (a, b) = rows.split_at(self.w);
                for ((out, a), b) in px.iter_mut().zip(a.as_chunks::<2>().0).zip(b.as_chunks::<2>().0) {
                    *out = std::array::from_fn(|c| [a[0][c], a[1][c], b[0][c], b[1][c]].map(u16::from).iter().sum::<u16>().div_ceil(4) as u8);
                }
            }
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
                let marks = data.windows(2).enumerate().filter(|(_, m)| m[0] == 0xff && (0xd0..0xd8).contains(&m[1]));
                let starts = std::iter::once(0).chain(marks.map(|(i, _)| i + 2)).collect();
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
        let mut out = self.head.to_vec();
        out[self.height..][..2].copy_from_slice(&(rows as u16).to_be_bytes());
        out[self.distance..][..2].fill(0);
        out.extend_from_slice(&self.data[self.starts[i]..end]);
        out.extend([0xff, 0xd9]);
        out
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

/// The ground in the tiles of the backdrop, its textures made one by one ([`SceneRenderer::prepare_tiles`]).
pub(in crate::render) struct Tiles<'tc> {
    /// At twice the original's size and at that size, or at that size alone. None are left when all is made.
    pictures: Vec<Rgb>,
    /// For each of them, in the order of the backdrop's own tiles.
    made: Vec<Vec<Option<Texture<'tc>>>>,
}

impl<'tc> Tiles<'tc> {
    pub(super) fn new(pictures: Vec<Rgb>, count: usize) -> Self {
        let made = pictures.iter().map(|_| (0..count).map(|_| None).collect()).collect();
        Self { pictures, made }
    }

    /// The picture for a zoom, and how much larger than the original it is.
    fn level(&self, zoom: f32) -> usize {
        usize::from(self.made.len() > 1 && zoom <= 1.)
    }

    /// Tile `i` and the part of its texture that is no border.
    pub(in crate::render) fn get(&self, i: usize, zoom: f32) -> Option<(&Texture<'tc>, FRect)> {
        let tex = self.made[self.level(zoom)].get(i)?.as_ref()?;
        Some((tex, FRect::new(1., 1., tex.width() as f32 - 2., tex.height() as f32 - 2.)))
    }

    /// Make those `wanted` at this zoom, or else one more. `world`: where the tiles lie.
    pub(in crate::render) fn prepare<C>(&mut self, r: &SceneRenderer<'tc, C>, zoom: f32, world: &[FRect], wanted: impl Fn(&FRect) -> bool) -> Result<()> {
        if self.pictures.is_empty() {
            return Ok(());
        }
        let now = self.level(zoom);
        let missing = |made: &[Vec<Option<Texture>>], level: usize| (0..world.len()).filter(|&i| made[level][i].is_none()).map(|i| (level, i)).collect::<Vec<_>>();
        let mut next: Vec<_> = missing(&self.made, now).into_iter().filter(|t| wanted(&world[t.1])).collect();
        if next.is_empty() {
            next.extend((0..self.made.len()).map(|l| (now + l) % self.made.len()).find_map(|l| missing(&self.made, l).first().copied()));
        }
        if next.is_empty() {
            self.pictures = Vec::new();
        }
        for (level, i) in next {
            let k = (self.made.len() - level) as i32;
            let (x, y, w, h) = (world[i].x as i32 * k, world[i].y as i32 * k, world[i].w as i32 * k, world[i].h as i32 * k);
            // With a border of a pixel, so that filtering shows no seams.
            self.made[level][i] = Some(r.ground_texture(&self.pictures[level], (x - 1, y - 1), (w + 2, h + 2))?);
        }
        Ok(())
    }

    /// The whole picture at twice the size.
    pub(super) fn full(&self) -> &Rgb {
        &self.pictures[0]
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

    pub(super) fn draw_piece<T: RenderTarget>(&self, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera, tick: u64) -> Result<bool> {
        if self.stream.as_ref().map_or(Ok(false), |s| s.draw(canvas, p, cam, tick))? {
            return Ok(true);
        }
        let Some(piece) = self.pieces.iter().find(|piece| piece.frames.contains(&p.bank_frame)) else { return Ok(false) };
        piece.draw(canvas, p.bank_frame, cam, if piece.wind.is_some() { 0.5 } else { 1. })?;
        Ok(true)
    }
}

impl Piece<'_> {
    fn draw<T: RenderTarget>(&self, canvas: &mut Canvas<T>, frame: u32, cam: &Camera, opacity: f32) -> Result<()> {
        let dst = cam.rect(self.world.x, self.world.y, self.world.w, self.world.h);
        let (vw, vh) = canvas.output_size()?;
        if dst.x >= vw as f32 || dst.y >= vh as f32 || dst.x + dst.w <= 0. || dst.y + dst.h <= 0. {
            return Ok(());
        }
        let tex = &self.tex[usize::from(cam.zoom <= 1.)];
        if let Some(wind) = &self.wind {
            let (first, last) = (*self.frames.start(), *self.frames.end());
            let (vertices, indices) = wind.mesh(swing((frame - first) as usize, (last - first + 1) as usize), dst, opacity);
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
                piece.draw(canvas, p.bank_frame, cam, 1.)?;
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
        let read = |name: &str, jpeg: &[u8]| match dir {
            Some(dir) => Rgb::decode(&std::fs::read(dir.join(format!("{name}.jpg")))?),
            None => Rgb::decode(jpeg),
        };
        let paint = || read(name, jpeg);
        let things: Vec<_> = THINGS.iter().filter(|t| t.0.starts_with(&format!("{name}-{time}-"))).collect();
        let full = if !things.is_empty() {
            let mut full = paint()?;
            for (name, at, jpeg) in things {
                full.lay(*at, &read(name, jpeg)?)?;
            }
            full
        } else if town.is_some() && time != "day" {
            let (path, backdrop) = (&scene.backdrop_path, &scene.backdrop);
            let (painted, light) = std::thread::scope(|s| {
                let light = s.spawn(|| Relight::new(&by_day(path)?, backdrop));
                (paint(), light.join().expect("light"))
            });
            light?.apply(painted?)?
        } else {
            paint()?
        };
        ensure!((full.w, full.h) == (2 * size.0 as usize, 2 * size.1 as usize), "{name}: {}x{}", full.w, full.h);
        let half = full.half();
        let levels = [&full, &half];
        let pieces = (0..scene.sprites.len()).filter_map(|i| self.cut_piece(scene, i, levels).transpose()).collect::<Result<Vec<Piece<'tc>>>>()?;
        let water = (0..scene.sprites.len()).filter(|&i| is_water(scene, i));
        let water = water.flat_map(|i| scene.sprites[i].group().frames.iter().map(|f| f.bank_frame)).collect();
        // Without it, the original's.
        let stream = self.load_water(scene, name, levels, dir).map_err(|e| eprintln!("warning: remade water: {e:#}")).ok().flatten();
        let facings = town.map(|_| self.find_facings(scene, &full, |f| pickups::has(f) || pieces.iter().any(|p| p.frames.contains(&f)))).transpose()?;
        let night = time == "night" && town.is_none();
        let ground = Ground { pieces, water, stream, night, facings };
        Ok(Some((ground, Tiles::new(vec![full, half], self.tiles.len()))))
    }

    /// What the sprite shows of the ground, from the new picture. `None`: it is something else.
    fn cut_piece(&self, scene: &Scene, i: usize, levels: [&Rgb; 2]) -> Result<Option<Piece<'tc>>> {
        let sprite = &scene.sprites[i];
        // A door that stands open now may differ little from the wall, but it is no part of it.
        if sprite.kind == SpriteKind::Patch {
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
        // Its outline at twice the size, without the holes between single leaves and pixels.
        let (w2, h2) = (2 * w as usize, 2 * h as usize);
        let solid: Vec<f32> = (0..w2 * h2).map(|i| f32::from(u8::from(!clear(px[i / w2 / 2 * w as usize + i % w2 / 2])))).collect();
        let (sigma, full) = if leaves { (2., 0.5) } else { (0.8, 1.) };
        let near = blurred(&solid, w2, sigma);
        let room = blurred(&vec![1.; w2 * h2], w2, sigma);
        let cover: Vec<f32> = near.iter().zip(&room).map(|(n, r)| ((n / r / full - 0.25) * 2.).clamp(0., 1.)).collect();
        let texture = |level: usize| {
            let k = 2 >> level;
            let (tw, th) = (w as usize * k, h as usize * k);
            let mut cut = levels[level].cut(p.x * k as i32, p.y * k as i32, tw, th);
            for (j, c) in cut.iter_mut().enumerate() {
                let (x, y) = (j % tw * (2 / k), j / tw * (2 / k));
                let a = if k == 2 { cover[j] } else { [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(u, v)| cover[(y + v) * w2 + x + u]).sum::<f32>() / 4. };
                c[3] = (a * 255.).round() as u8;
            }
            self.upload_ground(&cut, tw as u32, th as u32, BlendMode::Blend)
        };
        Ok(Some(Piece {
            sprite: i,
            frames: first..=last,
            world: FRect::new(p.x as f32, p.y as f32, w as f32, h as f32),
            tex: [texture(0)?, texture(1)?],
            // From the foot of the tree.
            wind: leaves.then(|| Wind { size: (w, h), root: (w as f32 / 2., h as f32) }),
        }))
    }

    /// The rectangle of a big picture; the nearest pixel stands for those outside, as in [`Rgb::cut`].
    fn ground_texture(&self, from: &Rgb, (x, y): (i32, i32), (w, h): (i32, i32)) -> Result<Texture<'tc>> {
        let mut t = self.creator.create_texture_static(PixelFormat::RGBA32, w as u32, h as u32)?;
        let (l, u) = (x.max(0), y.max(0));
        let (r, d) = ((x + w).min(from.w as i32), (y + h).min(from.h as i32));
        t.update(Rect::new(l - x, u - y, (r - l) as u32, (d - u) as u32), from.px[u as usize * from.w + l as usize..].as_flattened(), from.w * 4)?;
        let strips = [(x, y, w, u - y), (x, d, w, y + h - d), (x, y, l - x, h), (r, y, x + w - r, h)];
        for (sx, sy, sw, sh) in strips.into_iter().filter(|s| s.2 > 0 && s.3 > 0) {
            t.update(Rect::new(sx - x, sy - y, sw as u32, sh as u32), from.cut(sx, sy, sw as usize, sh as usize).as_flattened(), sw as usize * 4)?;
        }
        super::super::profile::texture((w * h * 4) as usize);
        t.set_blend_mode(BlendMode::None);
        t.set_scale_mode(self.filter);
        Ok(t)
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

/// The original's day picture of the map whose fog or night is at `path`.
fn by_day(path: &Path) -> Result<Image565> {
    let (time, file) = (path.parent().context("no folder")?, path.file_name().context("no name")?.to_string_lossy());
    let find = |dir: &Path, name: &str| {
        let mut all = std::fs::read_dir(dir).into_iter().flatten().flatten();
        all.find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name)).map(|e| e.path())
    };
    let day = time.parent().and_then(|p| find(p, "Day")).and_then(|d| find(&d, &file)).with_context(|| format!("no {file} by day"))?;
    load_images(&day)?.into_iter().next().context("empty image file")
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
