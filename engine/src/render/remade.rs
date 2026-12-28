//! Repainted sprites **[eng]**: newly painted art drawn instead of an original sprite. One still
//! picture per object, twice the original's size with real opacity; the original's sway is made from it.
//! The crossroads have a whole new ground picture (`ground.rs`), on which the water runs (`water.rs`).
//! What lies on them, bushes, pits and logs, is in `props.rs`, what can be taken or shot at in `pickups.rs`,
//! animals, flags, carts and signs in `moving.rs`; a painted town gets its other lights in `relight.rs` and
//! its walls in front of rooms in `facing.rs`; `calm.rs` smooths the water and backdrops of the towns.
//! `art/remade/README.md` tells how the pictures were made. `$RH_REMADE_DIR` reads them from a folder instead.

mod ahead;
mod cache;
mod calm;
mod closed;
mod facing;
mod ground;
pub(super) mod moving;
mod pickups;
mod props;
mod relight;
mod water;

use super::motion::Way;
use super::{Camera, SceneRenderer};
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
use crate::scene::{Placement, Scene};
use anyhow::{Context, Result, ensure};
use sdl3::pixels::{FColor, PixelFormat};
use sdl3::render::{BlendMode, Canvas, FPoint, FRect, RenderTarget, Texture, Vertex};
use std::collections::HashMap;
use std::path::PathBuf;

/// Sway frames of a tree: played 0 to 8 and back [data].
const PHASES: usize = 9;
/// How far the leaves swing between the first and the last frame, in original pixels.
const SWAY: f32 = 1.6;
/// Size of the cells the wind bends, in original pixels: small against its waves.
const CELL: u32 = 12;

struct Object {
    name: &'static str,
    png: &'static [u8],
    /// Its first bank frame, and that frame's size [data].
    frame: u32,
    size: (u32, u32),
    /// How far each frame's corner lies from the first one's [data]: the new picture stands still.
    shift: [(i32, i32); PHASES],
    /// Where it grows from the painted trunk, in original pixels: nothing moves there.
    root: (f32, f32),
}

const OBJECTS: [Object; 6] = [
    Object {
        name: "Arbre01",
        png: include_bytes!("../../art/remade/quilted/Arbre01.png"),
        frame: 5554,
        size: (672, 341),
        shift: [(0, 0), (0, 0), (0, 0), (3, 0), (-1, 0), (-2, 0), (-2, 0), (-2, 0), (-2, 0)],
        root: (400., 120.),
    },
    Object {
        name: "Arbre02",
        png: include_bytes!("../../art/remade/quilted/Arbre02.png"),
        frame: 5563,
        size: (728, 274),
        shift: [(0, 0); PHASES],
        root: (205., 60.),
    },
    Object {
        name: "Arbre03",
        png: include_bytes!("../../art/remade/quilted/Arbre03.png"),
        frame: 5572,
        size: (464, 490),
        shift: [(0, 0); PHASES],
        root: (320., 230.),
    },
    Object {
        name: "Arbre04",
        png: include_bytes!("../../art/remade/quilted/Arbre04.png"),
        frame: 5581,
        size: (300, 237),
        shift: [(0, 0); PHASES],
        root: (175., 200.),
    },
    Object {
        name: "Arbre05",
        png: include_bytes!("../../art/remade/quilted/Arbre05.png"),
        frame: 5590,
        size: (368, 231),
        shift: [(0, 0), (0, -1), (0, -1), (0, 0), (1, -1), (1, -1), (1, -1), (1, -1), (1, -1)],
        root: (200., 260.),
    },
    Object {
        name: "Arbre06",
        png: include_bytes!("../../art/remade/quilted/Arbre06.png"),
        frame: 5599,
        size: (280, 200),
        shift: [(0, 0), (0, 0), (0, 0), (1, 0), (1, 1), (1, 1), (2, 1), (2, 1), (2, 1)],
        root: (145., 131.),
    },
];

/// How the wind bends a picture.
struct Wind {
    size: (u32, u32),
    root: (f32, f32),
}

impl Wind {
    /// How far the wind has moved the leaves at a point of the picture, in original pixels. Neighbours lean
    /// together, those further out swing more. `swing` goes from 0 to 1.
    fn lean(&self, swing: f32, (u, v): (f32, f32)) -> (f32, f32) {
        let lean = 0.5 - 0.5 * (std::f32::consts::PI * swing).cos();
        let far = ((u - self.root.0).hypot(v - self.root.1) / 60.).min(1.);
        let k = SWAY * lean * far;
        (k * (0.45 + 0.55 * (u / 23. + (v / 31.).sin()).sin()), k * 0.5 * (v / 27. + 1.3 * (u / 37.).cos()).sin())
    }

    /// The picture on `dst`, bent. The mesh stays put and its texture moves, held at the border: a crown cut by the
    /// map's edge stays on it, the others are clear there.
    fn mesh(&self, swing: f32, dst: FRect, opacity: f32) -> (Vec<Vertex>, Vec<u32>) {
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let (nx, ny) = (self.size.0.div_ceil(CELL), self.size.1.div_ceil(CELL));
        let mut vertices = Vec::with_capacity(((nx + 1) * (ny + 1)) as usize);
        let mut indices = Vec::with_capacity((nx * ny * 6) as usize);
        for j in 0..=ny {
            for i in 0..=nx {
                let (fx, fy) = (i as f32 / nx as f32, j as f32 / ny as f32);
                let (dx, dy) = self.lean(swing, (fx * w, fy * h));
                vertices.push(Vertex {
                    position: FPoint::new(dst.x + fx * dst.w, dst.y + fy * dst.h),
                    color: FColor::RGBA(1., 1., 1., opacity),
                    tex_coord: FPoint::new((fx - dx / w).clamp(0., 1.), (fy - dy / h).clamp(0., 1.)),
                });
                if i < nx && j < ny {
                    let a = j * (nx + 1) + i;
                    indices.extend([a, a + 1, a + nx + 1, a + 1, a + nx + 2, a + nx + 1]);
                }
            }
        }
        (vertices, indices)
    }
}

impl Object {
    fn wind(&self) -> Wind {
        Wind { size: self.size, root: self.root }
    }
}

/// How far a tree has swung in one of its frames.
fn swing(phase: usize, phases: usize) -> f32 {
    phase as f32 / (phases - 1).max(1) as f32
}

/// The same between two of its frames.
fn swing_on(phase: usize, next: Option<usize>, phases: usize, way: Option<Way>) -> f32 {
    let now = swing(phase, phases);
    way.zip(next).map_or(now, |(w, n)| w.lerp(now, swing(n, phases)))
}

/// The object and sway phase a bank frame belongs to.
fn find(frame: u32) -> Option<(usize, usize)> {
    OBJECTS.iter().enumerate().find_map(|(i, o)| {
        let phase = frame.checked_sub(o.frame)? as usize;
        (phase < PHASES).then_some((i, phase))
    })
}

struct Picture {
    w: usize,
    h: usize,
    /// Premultiplied, so that resampling keeps clean edges.
    px: Vec<[f32; 4]>,
}

impl Picture {
    /// `png`, or the file of this name in `dir`, for a sprite of `size`.
    fn load(name: &str, size: (u32, u32), png: &[u8], dir: Option<&PathBuf>) -> Result<Self> {
        let file = dir.map(|d| d.join(format!("{name}.png"))).filter(|f| f.exists()).map(std::fs::read).transpose()?;
        let bytes = file.as_deref().unwrap_or(png);
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes)).read_info()?;
        let info = reader.info();
        ensure!(
            info.size() == (2 * size.0, 2 * size.1)
                && (info.color_type, info.bit_depth) == (png::ColorType::Rgba, png::BitDepth::Eight),
            "expected {}x{} 8-bit RGBA",
            2 * size.0,
            2 * size.1
        );
        let mut buf = vec![0; reader.output_buffer_size().context("png too large")?];
        reader.next_frame(&mut buf)?;
        let px = buf.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| {
            let k = f32::from(a) / 255.;
            [f32::from(r) * k, f32::from(g) * k, f32::from(b) * k, f32::from(a)]
        });
        Ok(Self { w: 2 * size.0 as usize, h: 2 * size.1 as usize, px: px.collect() })
    }

    fn half(&self) -> Self {
        let (w, h) = (self.w.div_ceil(2), self.h.div_ceil(2));
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            let r0 = (2 * y).min(self.h - 1) * self.w;
            let r1 = (2 * y + 1).min(self.h - 1) * self.w;
            let (row0, row1) = (&self.px[r0..r0 + self.w], &self.px[r1..r1 + self.w]);
            let pairs = self.w / 2;
            for x in 0..pairs {
                let (a, b, c, d) = (row0[2 * x], row0[2 * x + 1], row1[2 * x], row1[2 * x + 1]);
                px.push([
                    (a[0] + b[0] + c[0] + d[0]) / 4.,
                    (a[1] + b[1] + c[1] + d[1]) / 4.,
                    (a[2] + b[2] + c[2] + d[2]) / 4.,
                    (a[3] + b[3] + c[3] + d[3]) / 4.,
                ]);
            }
            if pairs < w {
                let (a, c) = (row0[self.w - 1], row1[self.w - 1]);
                px.push([
                    (a[0] + a[0] + c[0] + c[0]) / 4.,
                    (a[1] + a[1] + c[1] + c[1]) / 4.,
                    (a[2] + a[2] + c[2] + c[2]) / 4.,
                    (a[3] + a[3] + c[3] + c[3]) / 4.,
                ]);
            }
        }
        Self { w, h, px }
    }

    fn image(&self) -> Image {
        let mut out = vec![0u8; self.px.len() * 4];
        for (dst, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(&self.px) {
            let k = 255. / p[3].max(1.);
            *dst = [(p[0] * k).round() as u8, (p[1] * k).round() as u8, (p[2] * k).round() as u8, p[3].round() as u8];
        }
        super::bleed_transparent_rgb(&mut out, self.w as u32, self.h as u32);
        Image { w: self.w as u32, h: self.h as u32, rgba: out }
    }

    /// At its size and at half of it.
    fn images(&self) -> [Image; 2] {
        [self.image(), self.half().image()]
    }
}

/// A picture ready to become a texture.
struct Image {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

/// Is every other pixel clear, the original's way to draw half-transparent leaves [data]? `scale` is the size of
/// an original pixel in this frame.
pub(super) fn is_checkered(px: &[u16], w: usize, scale: usize) -> bool {
    let mut solid = [0usize; 2];
    for (i, c) in px.iter().enumerate() {
        if !matches!(*c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT) {
            solid[(i % w / scale + i / w / scale) % 2] += 1;
        }
    }
    let (few, many) = (solid[0].min(solid[1]), solid[0].max(solid[1]));
    many >= 256 * scale * scale && few * 50 < many
}

/// Turn the checkerboard into real half opacity: half of a pixel, half of its four neighbours. That is the same
/// everywhere inside a leaf, so cover and colour stay those of the original.
pub(super) fn smooth_checker(rgba: &mut [u8], w: usize, scale: usize) {
    let src = rgba.to_vec();
    let src = src.as_chunks::<4>().0;
    let h = src.len() / w;
    for (i, out) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i % w, i / w);
        let mut sum = [0u32; 4];
        let mut add = |p: [u8; 4], weight: u32| {
            let a = u32::from(p[3]) * weight;
            (0..3).for_each(|c| sum[c] += u32::from(p[c]) * a);
            sum[3] += a;
        };
        add(src[i], 4);
        // Outside the frame, the opposite neighbour stands in: no pale rim along a tree cut by the map's edge.
        for (back, fwd) in [
            ((x >= scale).then(|| i - scale), (x + scale < w).then(|| i + scale)),
            ((y >= scale).then(|| i - scale * w), (y + scale < h).then(|| i + scale * w)),
        ] {
            for n in [back.or(fwd), fwd.or(back)].into_iter().flatten() {
                add(src[n], 1);
            }
        }
        if sum[3] > 0 {
            *out = [0, 1, 2, 3].map(|c| (if c < 3 { (sum[c] + sum[3] / 2) / sum[3] } else { (sum[3] + 4) / 8 }) as u8);
        }
    }
}

/// The new art of a scene, each picture at twice the original's size and at that size.
pub(super) struct Remade<'tc> {
    objects: HashMap<usize, [Texture<'tc>; 2]>,
    ground: Option<ground::Ground<'tc>>,
    props: props::Props<'tc>,
    pickups: pickups::Pickups<'tc>,
    /// The original's water where there is no new one, smoothed: RGBA by bank frame.
    water: HashMap<u32, Vec<u8>>,
    /// The new ground, or the original's smoothed.
    pub(super) tiles: Option<ground::Tiles<'tc>>,
}

/// A hero under a leaf pile?
pub(super) fn is_pile(frame: u32) -> bool {
    props::PILES.contains(&frame)
}

/// Where the people made from scratch lie (`Characters/*.rhc`; too large for the program): `$RH_PEOPLE_DIR`, else
/// `<data_dir>/remade`. Tests see only the former, never the player's.
fn people_root() -> Option<PathBuf> {
    std::env::var_os("RH_PEOPLE_DIR").map(PathBuf::from).or_else(|| (!cfg!(test)).then(crate::save::paths::data_dir).flatten().map(|d| d.join("remade")))
}

impl<'tc, C> SceneRenderer<'tc, C> {
    /// Draw the new art instead of the original, and smooth checkered leaves. Off frees it.
    pub fn set_remade_art(&mut self, on: bool, scene: &Scene) {
        if on == self.remade.is_some() {
            return;
        }
        self.frames.clear();
        self.set_remade_people(on.then(people_root).flatten());
        self.remade = on.then(|| {
            let dir = std::env::var_os("RH_REMADE_DIR").map(PathBuf::from);
            let used = |o: &Object| scene.sprites.iter().any(|s| s.group().frames.first().is_some_and(|f| f.bank_frame == o.frame));
            // Another edition of the game may number its frames differently.
            let same = |o: &Object| self.bank.frame(o.frame).is_some_and(|f| (u32::from(f.width), u32::from(f.height)) == o.size);
            let ground = self.load_ground(scene, dir.as_deref()).map_err(|e| eprintln!("warning: repainted ground: {e:#}")).ok().flatten();
            // At night the crowns have the colours of the ground picture, which holds them too.
            let (ground, mut tiles) = ground.unzip();
            let night = tiles.as_ref().filter(|_| ground.as_ref().is_some_and(|g| g.night)).and_then(|t| t.full());
            let at = |o: &Object| {
                let i = scene.sprites.iter().position(|s| s.group().frames.first().is_some_and(|f| f.bank_frame == o.frame));
                i.and_then(|i| scene.sprite_placement_at(i, 0)).map_or((0, 0), |p| (p.x, p.y))
            };
            let objects: Vec<_> = OBJECTS.iter().enumerate().filter(|(_, o)| used(o) && same(o)).map(|(i, o)| (i, o, at(o))).collect();
            let objects = ahead::spread_out(objects.len(), |n| {
                let (i, o, (x, y)) = objects[n];
                let load = || {
                    let mut full = Picture::load(o.name, o.size, o.png, dir.as_ref())?;
                    if let Some(night) = &night {
                        for (p, new) in full.px.iter_mut().zip(night.cut(2 * x, 2 * y, full.w, full.h)) {
                            (0..3).for_each(|c| p[c] = f32::from(new[c]) * p[3] / 255.);
                        }
                    }
                    Ok::<_, anyhow::Error>(full.images())
                };
                Some((i, load()))
            });
            let objects = objects.into_iter().filter_map(|(i, images)| {
                let textures = images.and_then(|images| self.textures(&images));
                Some((i, textures.map_err(|e| eprintln!("warning: repainted {}: {e:#}", OBJECTS[i].name)).ok()?))
            });
            let objects = objects.collect();
            let old = ground.is_none();
            tiles.get_or_insert_with(|| ground::Tiles::new_calm(calm::backdrop(&scene.backdrop)));
            Remade {
                objects,
                props: self.load_props(scene, ground.is_some(), dir.as_ref()),
                pickups: pickups::Pickups::new(dir),
                ground,
                water: if old { calm::water(self.bank, scene) } else { HashMap::new() },
                tiles,
            }
        });
    }

    /// Is something else than the original drawn for this bank frame? For listings.
    pub fn is_remade(&self, frame: u32) -> bool {
        self.remade.as_ref().is_some_and(|r| {
            r.ground.as_ref().is_some_and(|g| g.has(frame)) || r.props.has(frame) || pickups::has(frame) || moving::has(frame) || r.water.contains_key(&frame) || find(frame).is_some()
        })
    }

    fn textures(&self, [full, half]: &[Image; 2]) -> Result<[Texture<'tc>; 2]> {
        Ok([self.texture(full)?, self.texture(half)?])
    }

    fn texture(&self, p: &Image) -> Result<Texture<'tc>> {
        let mut t = self.creator.create_texture_static(PixelFormat::RGBA32, p.w, p.h)?;
        t.update(None, &p.rgba, p.w as usize * 4)?;
        super::profile::texture(p.rgba.len());
        t.set_blend_mode(BlendMode::Blend);
        t.set_scale_mode(self.filter);
        Ok(t)
    }

    /// Draw a placed frame's new picture. `false`: it has none.
    pub(super) fn draw_remade<T: RenderTarget<Context = C>>(&self, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera, tick: u64, way: Option<Way>) -> Result<bool> {
        let Some(remade) = &self.remade else { return Ok(false) };
        if remade.ground.as_ref().map_or(Ok(false), |g| g.draw_piece(canvas, p, cam, tick as f64 + f64::from(self.scenery_fraction), way))? {
            return Ok(true);
        }
        if self.draw_prop(&remade.props, canvas, p, cam)? {
            return Ok(true);
        }
        if self.draw_pickup(&remade.pickups, canvas, p, cam)? {
            return Ok(true);
        }
        if let Some(facings) = remade.ground.as_ref().and_then(|g| g.facings.as_ref())
            && self.draw_facing(facings, canvas, p, cam)?
        {
            return Ok(true);
        }
        let Some((i, phase)) = find(p.bank_frame) else { return Ok(false) };
        // At the original's size when not enlarged, so that it is as sharp as what is around it.
        let Some(tex) = remade.objects.get(&i).map(|t| &t[usize::from(cam.zoom <= 1.)]) else { return Ok(false) };
        let o = &OBJECTS[i];
        let (dx, dy) = o.shift[phase];
        let dst = cam.rect((p.x - dx) as f32, (p.y - dy) as f32, o.size.0 as f32, o.size.1 as f32);
        let next = way.map(|w| w.next).and_then(find).filter(|n| n.0 == i);
        let swung = swing_on(phase, next.map(|n| n.1), PHASES, way);
        if swung == 0. {
            canvas.copy(tex, None, dst)?;
        } else {
            let (vertices, indices) = o.wind().mesh(swung, dst, 1.);
            canvas.render_geometry(&vertices, Some(tex), &indices[..])?;
        }
        super::profile::copies(1);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::bank::SpriteBank;
    use crate::gamedata::test_game_data;
    use crate::render::DrawOptions;
    use sdl3::surface::Surface;

    #[test]
    fn pictures_load_and_sway_around_the_trunk() {
        for o in &OBJECTS {
            let p = Picture::load(o.name, o.size, o.png, None).unwrap();
            let cover = p.px.iter().map(|p| p[3]).sum::<f32>() / p.px.len() as f32 / 255.;
            assert!((0.25..0.6).contains(&cover), "{}: {cover}", o.name);
            let half = p.half();
            assert_eq!((half.w as u32, half.h as u32), o.size);

            assert_eq!(o.wind().lean(1., o.root), (0., 0.));
            let dst = FRect::new(10., 20., o.size.0 as f32, o.size.1 as f32);
            let (still, _) = o.wind().mesh(0., dst, 1.);
            let (bent, indices) = o.wind().mesh(1., dst, 1.);
            assert!(indices.iter().all(|&i| (i as usize) < bent.len()));
            let mut most = 0f32;
            for (a, b) in still.iter().zip(&bent) {
                assert_eq!((a.position.x, a.position.y), (b.position.x, b.position.y));
                most = most.max((a.tex_coord.x - b.tex_coord.x).abs() * dst.w);
            }
            assert!((1. ..SWAY + 0.01).contains(&most), "{}: {most}", o.name);
            let last = still.last().unwrap();
            assert_eq!((last.position.x, last.position.y, last.tex_coord.x), (dst.x + dst.w, dst.y + dst.h, 1.));
        }
    }

    #[test]
    fn checkers_become_even_half_opacity() {
        for scale in [1, 2] {
            let (w, h) = (40 * scale, 30 * scale);
            let cell = |i: usize| (i % w / scale + i / w / scale) % 2 == 0;
            let px: Vec<u16> = (0..w * h).map(|i| if cell(i) { 0x8400 } else { KEY_TRANSPARENT }).collect();
            assert!(is_checkered(&px, w, scale));
            assert!(!is_checkered(&vec![0x8400; w * h], w, scale));
            let mut rgba: Vec<u8> = px.iter().flat_map(|&c| crate::formats::sprite_pixel_rgba(c)).collect();
            smooth_checker(&mut rgba, w, scale);
            let [r, g, b] = crate::formats::rgb565_to_rgb888(0x8400);
            assert!(rgba.as_chunks::<4>().0.iter().all(|p| *p == [r, g, b, 128]));
        }
    }

    /// The frames, sizes and shifts above are those of the game's own trees.
    #[test]
    fn replaces_sherwoods_trees_in_place() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "Sherwood").unwrap();
        let mut canvas = Canvas::from_surface(Surface::new(320, 240, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        for o in &OBJECTS {
            let i = scene.sprites.iter().position(|s| s.label.ends_with(o.name)).unwrap();
            let frames = &scene.sprites[i].group().frames;
            let first = &frames[0];
            assert_eq!(first.bank_frame, o.frame);
            for f in frames {
                let (_, phase) = find(f.bank_frame).unwrap();
                let shift = (f.x as i32 - first.x as i32, f.y as i32 - first.y as i32);
                assert_eq!(shift, o.shift[phase], "{} {phase}", o.name);
            }
            let p = scene.sprite_placement_at(i, 0).unwrap();
            let at = (p.x as f32 + o.size.0 as f32 / 2., p.y as f32 + o.size.1 as f32 / 2.);
            for (zoom, tick) in [(2., 0), (1., 0), (2., 20), (0.5, 20)] {
                let cam = Camera::centered_on(at, (320, 240), zoom);
                let mut shot = |on| {
                    r.set_remade_art(on, &scene);
                    let p = scene.sprite_placement_at(i, tick).unwrap();
                    assert_eq!(r.draw_remade(&mut canvas, &p, &cam, tick, None).unwrap(), on);
                    r.draw(&mut canvas, &scene, &cam, tick, DrawOptions::default()).unwrap();
                    canvas.read_pixels(None).unwrap().with_lock(|px| px.to_vec())
                };
                assert!(shot(false) != shot(true), "{} at {zoom}", o.name);
            }
        }
    }
}
