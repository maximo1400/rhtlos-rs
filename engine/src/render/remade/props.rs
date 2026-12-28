//! New pictures of the still things on the crossroads **[eng]**: bushes that hide archers, pits, leaf piles, nets, logs
//! and rocks, each at rest and after it has been set off. While they move the original's frames are drawn.
//! Their painted shadows are pieces of the old ground, only darker [data]: here the new ground is darkened as much.

use super::super::{Camera, SceneRenderer, profile};
use super::ahead::Ahead;
use super::{Image, Picture};
use crate::formats::backdrop::Image565;
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT, rgb565_to_rgb888};
use crate::scene::{Placement, Scene};
use crate::text::lettering::blurred;
use anyhow::Result;
use sdl3::render::{Canvas, RenderTarget, Texture};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Bank frame, its size, its picture.
struct Prop(u32, (u32, u32), &'static [u8]);

macro_rules! props {
    ($(($frame:literal, $w:literal, $h:literal),)*) => {
        [$(Prop($frame, ($w, $h), include_bytes!(concat!("../../../art/remade/props/", stringify!($frame), ".png")))),*]
    };
}

#[rustfmt::skip]
const PROPS: [Prop; 93] = props![
    (7251, 132, 148), (7252, 136, 143), (7253, 140, 138), (7254, 144, 142), (7255, 172, 164), (7256, 176, 160),
    (7257, 176, 156), (7258, 176, 152), (7259, 52, 33), (7274, 92, 51), (7275, 68, 42), (7305, 76, 58),
    (7383, 172, 105), (7384, 124, 325), (7506, 140, 128), (7507, 112, 250), (7552, 100, 148), (7553, 104, 143),
    (7554, 112, 143), (7555, 112, 147), (7601, 124, 110), (7647, 256, 166), (7648, 80, 63), (7700, 128, 68),
    (7825, 104, 69), (7826, 92, 192), (7994, 88, 54), (7995, 92, 51), (7996, 96, 50), (7997, 96, 50),
    (7998, 148, 96), (7999, 152, 96), (8000, 156, 97), (8001, 160, 101), (8002, 108, 74), (8003, 112, 71),
    (8004, 116, 69), (8005, 120, 68), (8006, 124, 80), (8007, 128, 77), (8008, 132, 72), (8009, 136, 69),
    (8010, 84, 86), (8011, 88, 87), (8012, 92, 89), (8013, 96, 91), (8091, 152, 92), (8092, 136, 244),
    (8137, 68, 42), (8167, 76, 58), (8168, 48, 35), (8203, 80, 60), (8240, 128, 110), (8276, 220, 172),
    (8308, 52, 33), (8323, 92, 51), (8401, 192, 101), (8402, 100, 239), (8524, 148, 88), (8525, 112, 208),
    (8570, 68, 42), (8600, 76, 58), (8601, 72, 47), (8646, 104, 101), (8693, 124, 90), (8729, 188, 115),
    (8761, 52, 33), (8776, 92, 51), (8777, 120, 110), (8778, 124, 110), (8779, 128, 109), (8780, 132, 109),
    (8781, 148, 66), (8782, 152, 63), (8783, 160, 60), (8784, 164, 58), (8785, 148, 79), (8786, 152, 75),
    (8787, 156, 73), (8788, 164, 71), (8789, 128, 96), (8790, 132, 94), (8791, 136, 91), (8792, 140, 91),
    // [`PILES`].
    (98725, 52, 33), (185398, 52, 33), (191111, 52, 33), (213992, 52, 33), (219689, 52, 33),
    (228570, 52, 33), (293527, 52, 33), (384712, 52, 33), (398710, 52, 33),
];

/// Heroes under a leaf pile.
pub(super) const PILES: [u32; 9] = [98725, 185398, 191111, 213992, 219689, 228570, 293527, 384712, 398710];

/// The camp fire of Sherwood. The originals hold a square of the old ground, these are flames alone.
#[rustfmt::skip]
const FIRE: [Prop; 20] = props![
    (5708, 36, 27), (5709, 36, 27), (5710, 36, 27), (5711, 36, 27), (5712, 36, 27),
    (5713, 36, 27), (5714, 36, 27), (5715, 36, 27), (5716, 36, 27), (5717, 36, 27),
    (5718, 36, 27), (5719, 36, 27), (5720, 36, 27), (5721, 36, 27), (5722, 36, 27),
    (5723, 36, 27), (5724, 36, 27), (5725, 36, 27), (5726, 36, 27), (5727, 36, 27),
];

/// Sprites that only darken the ground: those of logs and rocks, and the bank behind a bush of the first map.
fn is_shade(name: &str) -> bool {
    name.ends_with("ombre") || name.ends_with("hidden archer03o")
}

pub(super) struct Props<'tc> {
    /// By bank frame, its place in `ahead`, and once it was drawn, at twice the original's size and at that size; `None`
    /// if it cannot be read.
    pictures: RefCell<HashMap<u32, (usize, Option<Option<[Texture<'tc>; 2]>>)>>,
    /// Read by other threads.
    ahead: Ahead<Result<[Image; 2]>>,
    /// By bank frame, at the original's size: shadows are soft. Made when first drawn, as most are of things that roll.
    shades: RefCell<HashMap<u32, Option<Texture<'tc>>>>,
    /// The old ground they are measured against; none if it is still drawn.
    ground: Option<Arc<Image565>>,
}

impl Props<'_> {
    pub(super) fn has(&self, frame: u32) -> bool {
        self.pictures.borrow().contains_key(&frame) || self.ground.is_some() && self.shades.borrow().contains_key(&frame)
    }
}

impl<'tc, C> SceneRenderer<'tc, C> {
    pub(super) fn draw_prop<T: RenderTarget<Context = C>>(&self, props: &Props<'tc>, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera) -> Result<bool> {
        let (mut shades, mut pictures) = (props.shades.borrow_mut(), props.pictures.borrow_mut());
        let picture = pictures.get_mut(&p.bank_frame).and_then(|(i, made)| {
            let make = || {
                let textures = props.ahead.take(*i)?.and_then(|images| self.textures(&images));
                textures.map_err(|e| eprintln!("warning: repainted prop {}: {e:#}", p.bank_frame)).ok()
            };
            made.get_or_insert_with(make).as_ref()
        });
        let (tex, k) = if let Some(t) = picture {
            if cam.zoom <= 1. { (&t[1], 1.) } else { (&t[0], 0.5) }
        } else if let (Some(shade), Some(ground)) = (shades.get_mut(&p.bank_frame), &props.ground) {
            if shade.is_none() {
                *shade = Some(self.shade(ground, p)?);
            }
            (shade.as_ref().expect("just made"), 1.)
        } else {
            return Ok(false);
        };
        canvas.copy(tex, None, cam.rect(p.x as f32, p.y as f32, tex.width() as f32 * k, tex.height() as f32 * k))?;
        profile::copies(1);
        Ok(true)
    }

    /// `ground`: the map has a new one.
    pub(super) fn load_props(&self, scene: &Scene, ground: bool, dir: Option<&PathBuf>) -> Props<'tc> {
        // People have thousands of frames.
        let mut used = vec![false; self.bank.frames.len()];
        for f in scene.sprites.iter().flat_map(|s| &s.object().groups).flat_map(|g| &g.frames) {
            used.get_mut(f.bank_frame as usize).into_iter().for_each(|u| *u = true);
        }
        // Another edition of the game may number its frames differently.
        let same = |p: &Prop| self.bank.frame(p.0).is_some_and(|f| (u32::from(f.width), u32::from(f.height)) == p.1);
        let wanted: Vec<_> = PROPS.iter().chain(&FIRE).filter(|p| used.get(p.0 as usize) == Some(&true) && same(p)).collect();
        let pictures = RefCell::new(wanted.iter().enumerate().map(|(i, p)| (p.0, (i, None))).collect());
        let dir = dir.cloned();
        let ahead = Ahead::new(wanted.len(), move |i| {
            let Prop(frame, size, png) = wanted[i];
            Ok(Picture::load(&frame.to_string(), *size, png, dir.as_ref())?.images())
        });
        let shades = scene.sprites.iter().filter(|s| is_shade(&s.object().name)).flat_map(|s| &s.object().groups).flat_map(|g| &g.frames);
        let shades = RefCell::new(shades.map(|f| (f.bank_frame, None)).collect());
        Props { pictures, ahead, shades, ground: ground.then(|| Arc::clone(&scene.backdrop)) }
    }

    /// Black, as opaque as this frame is darker than the ground it lies on.
    fn shade(&self, ground: &Image565, p: &Placement) -> Result<Texture<'tc>> {
        let (w, h, px) = self.bank.decode_565(p.bank_frame)?;
        let light = |c: u16| rgb565_to_rgb888(c).iter().map(|&v| f32::from(v)).sum::<f32>();
        let (mut cover, mut here, mut below) = (vec![0.; px.len()], vec![0.; px.len()], vec![0.; px.len()]);
        for (i, &c) in px.iter().enumerate().filter(|(_, c)| !matches!(**c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT)) {
            let (x, y) = (p.x + (i as u32 % w) as i32, p.y + (i as u32 / w) as i32);
            if (0..ground.width as i32).contains(&x) && (0..ground.height as i32).contains(&y) {
                cover[i] = 1.;
                here[i] = light(c);
                below[i] = light(ground.pixels[(y as u32 * ground.width + x as u32) as usize]);
            }
        }
        // Over a few pixels: the two never have the very same grain.
        let [here, below] = [here, below].map(|v| blurred(&v, w as usize, 1.5));
        let edge = blurred(&cover, w as usize, 0.7);
        let px = (0..px.len()).map(|i| {
            let dark = 1. - (here[i] / below[i].max(1.)).min(1.);
            [0., 0., 0., 255. * dark * (edge[i] * 1.5).min(1.)]
        });
        self.texture(&Picture { w: w as usize, h: h as usize, px: px.collect() }.image())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::bank::SpriteBank;
    use crate::gamedata::test_game_data;
    use crate::render::DrawOptions;
    use sdl3::pixels::PixelFormat;
    use sdl3::surface::Surface;

    /// Every prop of the crossroads has a picture for its two still states, of the original's size, light and extent.
    #[test]
    fn props_look_like_the_originals_from_afar() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        for Prop(frame, size, png) in &PROPS {
            let (w, h, px) = bank.decode_565(*frame).unwrap();
            assert_eq!((w, h), *size, "{frame}");
            let new = Picture::load("", *size, png, None).unwrap().half();
            let clear = |c: u16| matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT);
            let old: Vec<_> = px.iter().filter(|c| !clear(**c)).map(|&c| rgb565_to_rgb888(c)).collect();
            let covered = new.px.iter().map(|p| p[3]).sum::<f32>() / 255.;
            let share = covered / old.len() as f32;
            assert!((0.75..1.7).contains(&share), "{frame} covers {share} of the original");
            for c in 0..3 {
                let a = old.iter().map(|p| f32::from(p[c])).sum::<f32>() / old.len() as f32;
                let b = new.px.iter().map(|p| p[c]).sum::<f32>() / covered;
                assert!((a - b).abs() < 26., "{frame} colour {c}: {a} became {b}");
            }
        }
    }

    /// The fire burns on the new ground: no frame has a square around it, and each differs a little from the one before.
    #[test]
    fn the_camp_fire_is_flames_alone() {
        let light = |p: &Picture| p.px.iter().map(|p| p[0] * p[3] / 255.).sum::<f32>();
        let frames: Vec<_> = FIRE.iter().map(|Prop(f, size, png)| Picture::load(&f.to_string(), *size, png, None).unwrap()).collect();
        for (a, b) in frames.iter().zip(frames.iter().cycle().skip(1)) {
            let rim = (0..a.px.len()).filter(|i| i / a.w == 0 || i % a.w == 0 || i % a.w == a.w - 1);
            assert!(rim.into_iter().all(|i| a.px[i][3] < 60.));
            assert!(a.px != b.px && (light(a) / light(b) - 1.).abs() < 0.25, "{} {}", light(a), light(b));
        }
    }

    #[test]
    fn a_hero_under_leaves_has_the_new_pile() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "Tac03_FoC_MP").unwrap();
        let canvas = Canvas::from_surface(Surface::new(40, 40, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        r.set_remade_art(true, &scene);
        let props = r.remade.as_ref().unwrap().props.pictures.borrow();
        let piles: Vec<_> = PROPS.iter().map(|p| p.0).filter(|f| *f > 90_000).collect();
        assert_eq!(piles, PILES);
        for h in scene.heroes() {
            let s = &scene.sprites[h];
            let mut frames = s.object().groups.iter().flat_map(|g| &g.frames);
            assert!(frames.any(|f| piles.contains(&f.bank_frame) && props.contains_key(&f.bank_frame)), "{}", s.label);
        }
    }

    #[test]
    fn props_are_drawn_at_rest_and_not_while_they_move() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        for mission in ["Tac01_FoA_MP", "Tac02_FoB_EC", "Tac03_FoC_MP"] {
            let scene = Scene::load(&gd, mission).unwrap();
            let mut canvas = Canvas::from_surface(Surface::new(400, 400, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
            let named = |i: &usize| {
                let name = &scene.sprites[*i].object().name;
                ["hidden archer", "hole", "hiding Pc", "buche", "rocher"].iter().any(|k| name.contains(k)) || name.contains("piege") && name.ends_with('h')
            };
            let mut seen = 0;
            for i in (0..scene.sprites.len()).filter(named) {
                let s = &scene.sprites[i];
                let p = scene.sprite_placement_at(i, 0).unwrap();
                let (w, h) = bank.frame(p.bank_frame).map(|f| (f.width, f.height)).unwrap();
                // Logs and rocks that have not rolled yet are 4x1 stand-ins.
                if h <= 1 {
                    continue;
                }
                seen += 1;
                let at = (f32::from(w) / 2. + p.x as f32, f32::from(h) / 2. + p.y as f32);
                for zoom in [1., 2.] {
                    let cam = Camera::centered_on(at, (400, 400), zoom);
                    r.set_remade_art(true, &scene);
                    let new = r.draw_remade(&mut canvas, &p, &cam, 0, None).unwrap();
                    assert!(new, "{mission}: {}", s.object().name);
                    r.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
                }
                // A bush opens in three pictures, all new; shadows are made for every frame.
                let name = &s.object().name;
                let whole = is_shade(name) || name.contains("hidden archer");
                let moving = Placement { bank_frame: s.object().groups[1].frames[0].bank_frame, ..p };
                assert_eq!(r.draw_remade(&mut canvas, &moving, &Camera::centered_on(at, (400, 400), 2.), 0, None).unwrap(), whole, "{name}");
            }
            assert!(seen >= 12, "{mission}: {seen}");
        }
    }
}
