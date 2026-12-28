//! New pictures of what lies about to be taken, and of the targets for the bow **[eng]**: all frames of a thing in one
//! sheet, by bank frame, so every way it is drawn (dropped, thrown, on any map) gets them. Made by `tools/art/pickups.py`.

use super::super::{Camera, SceneRenderer, occlusion, profile, STRONGER_SHADOW_MOD};
use super::Picture;
use crate::formats::rgb565_to_rgb888;
use crate::scene::Placement;
use anyhow::{Result, ensure};
use sdl3::render::{Canvas, FRect, RenderTarget, Texture};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

/// Its name, first bank frame, number of frames, sheet.
struct Thing(&'static str, u32, u32, &'static [u8]);

macro_rules! things {
    ($(($name:literal, $first:literal, $count:literal),)*) => {
        [$(Thing($name, $first, $count, include_bytes!(concat!("../../../art/remade/pickups/", $name, ".png")))),*]
    };
}

#[rustfmt::skip]
const THINGS: [Thing; 33] = things![
    ("target", 6041, 20), ("ale", 58644, 16), ("apples", 58660, 16), ("arrows", 58676, 16), ("clover", 58692, 16),
    ("ransom2", 58708, 17), ("ransom1", 58725, 17), ("ransom3", 58742, 17), ("ransom4", 58759, 17), ("ransom5", 58776, 17),
    ("meat", 58793, 16), ("purse", 58809, 16), ("net", 58825, 16),
    ("scroll1", 58841, 16), ("scroll2", 58857, 16), ("scroll3", 58873, 16), ("scroll4", 58889, 16), ("plants", 58905, 16),
    ("shield1", 58921, 32), ("shield2", 58953, 15), ("shield3", 58968, 15), ("shield4", 58983, 15), ("shield5", 58998, 15),
    ("stones", 59013, 16), ("wasps", 59029, 16),
    ("ampulla", 286_263, 16), ("arrow", 286_279, 16), ("book", 286_295, 16), ("crown", 286_311, 16), ("sceptre", 286_327, 16),
    ("spoon", 286_343, 16), ("stamp", 286_359, 16), ("sword", 286_375, 16),
];
/// Cells of a sheet beside each other.
const ROW: u32 = 8;
/// Clear pixels between them, in original pixels.
const GAP: u32 = 2;

/// Where a frame stands: its thing, and its number in it.
fn find(frame: u32) -> Option<(usize, u32)> {
    THINGS.iter().enumerate().find_map(|(i, t)| Some((i, frame.checked_sub(t.1).filter(|n| *n < t.2)?)))
}

pub(super) fn has(frame: u32) -> bool {
    find(frame).is_some()
}

struct Sheet<'tc> {
    /// At twice the original's size and at that size.
    tex: [Texture<'tc>; 2],
    /// Size of a cell, in original pixels, and rows of pictures. As many rows of shadows follow.
    cell: (u32, u32),
    rows: u32,
}

/// Each sheet is read when it is first drawn; none if it cannot be.
#[derive(Default)]
pub(super) struct Pickups<'tc> {
    sheets: RefCell<HashMap<usize, Option<Sheet<'tc>>>>,
    dir: Option<PathBuf>,
}

impl Pickups<'_> {
    pub(super) fn new(dir: Option<PathBuf>) -> Self {
        Self { sheets: RefCell::default(), dir }
    }
}

impl Thing {
    /// The cell its largest frame needs, and the rows of pictures.
    fn layout(&self, size: impl Fn(u32) -> Option<(u32, u32)>) -> Option<((u32, u32), u32)> {
        let sizes: Option<Vec<_>> = (self.1..self.1 + self.2).map(size).collect();
        let (w, h) = sizes?.iter().fold((0, 0), |a, s| (a.0.max(s.0), a.1.max(s.1)));
        Some(((w + GAP, h + GAP), self.2.div_ceil(ROW)))
    }

    /// The sheet, its shadows white, to be coloured as they are drawn.
    fn load(&self, cell: (u32, u32), rows: u32, dir: Option<&PathBuf>) -> Result<Picture> {
        let mut all = Picture::load(self.0, (ROW * cell.0, 2 * rows * cell.1), self.3, dir)?;
        let shadows = all.px.len() / 2;
        all.px[shadows..].iter_mut().for_each(|p| *p = [p[3]; 4]);
        Ok(all)
    }
}

impl<'tc, C> SceneRenderer<'tc, C> {
    fn load_pickup(&self, t: &Thing, dir: Option<&PathBuf>) -> Result<Sheet<'tc>> {
        let layout = t.layout(|f| self.bank.frame(f).map(|f| (u32::from(f.width), u32::from(f.height))));
        // Another edition of the game may number its frames differently: then the sheet has another size.
        ensure!(layout.is_some(), "no such frames");
        let (cell, rows) = layout.expect("just checked");
        let full = t.load(cell, rows, dir)?;
        Ok(Sheet { tex: self.textures(&full.images())?, cell, rows })
    }

    pub(super) fn draw_pickup<T: RenderTarget<Context = C>>(&self, pickups: &Pickups<'tc>, canvas: &mut Canvas<T>, p: &Placement, cam: &Camera) -> Result<bool> {
        let Some((i, n)) = find(p.bank_frame) else { return Ok(false) };
        let mut sheets = pickups.sheets.borrow_mut();
        let sheet = sheets.entry(i).or_insert_with(|| {
            let t = &THINGS[i];
            self.load_pickup(t, pickups.dir.as_ref()).map_err(|e| eprintln!("warning: new picture of {}: {e:#}", t.0)).ok()
        });
        let (Some(Sheet { tex, cell, rows }), Some(size)) = (sheet, self.bank.frame(p.bank_frame)) else { return Ok(false) };
        let (tex, k) = if cam.zoom <= 1. { (&mut tex[1], 1.) } else { (&mut tex[0], 2.) };
        let (w, h) = (f32::from(size.width), f32::from(size.height));
        let from = |row: u32| FRect::new(k * (n % ROW * cell.0) as f32, k * ((n / ROW + row) * cell.1) as f32, k * w, k * h);
        let dst = cam.rect(p.x as f32, p.y as f32, w, h);
        // As the original's shadow would be drawn, see `upload_frame`.
        let ([r, g, b], opacity) = if !self.lighting {
            ([0; 3], 110)
        } else if self.transparent_shadows {
            let light = occlusion::shadow_factor(self.mode, false) * if self.stronger_shadows { u32::from(STRONGER_SHADOW_MOD) } else { 152 } / 152;
            ([0; 3], 255 - light.min(255) as u8)
        } else {
            (rgb565_to_rgb888(occlusion::shadow_color(self.mode)), 255)
        };
        tex.set_color_mod(r, g, b);
        tex.set_alpha_mod(opacity);
        let shadow = canvas.copy(tex, Some(from(*rows)), dst);
        tex.set_color_mod(255, 255, 255);
        tex.set_alpha_mod(255);
        shadow?;
        canvas.copy(tex, Some(from(0)), dst)?;
        profile::copies(2);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::bank::SpriteBank;
    use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
    use crate::gamedata::test_game_data;
    use crate::render::DrawOptions;
    use crate::scene::{Scene, SpriteKind};
    use sdl3::pixels::PixelFormat;
    use sdl3::surface::Surface;

    /// Each frame of each thing is as large, as light and as coloured as the original's, and lies where it lay.
    #[test]
    fn pickups_look_like_the_originals_from_afar() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        for t in &THINGS {
            let size = |f| bank.frame(f).map(|f| (u32::from(f.width), u32::from(f.height)));
            let (cell, rows) = t.layout(size).unwrap();
            let all = t.load(cell, rows, None).unwrap().half();
            let (mut old, mut new) = ([0.; 4], [0.; 4]);
            let mut shares = 0.;
            for n in 0..t.2 {
                let (w, _, px) = bank.decode_565(t.1 + n).unwrap();
                let (mut before, mut after, mut both) = (0., 0., 0.);
                for (i, &c) in px.iter().enumerate() {
                    let (x, y) = (i as u32 % w + n % ROW * cell.0, i as u32 / w + n / ROW * cell.1);
                    let p = all.px[y as usize * all.w + x as usize];
                    (0..4).for_each(|c| new[c] += p[c]);
                    after += p[3] / 255.;
                    if !matches!(c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT) {
                        let rgb = rgb565_to_rgb888(c);
                        (0..3).for_each(|c| old[c] += f32::from(rgb[c]));
                        old[3] += 1.;
                        before += 1.;
                        both += p[3] / 255.;
                    }
                }
                let share = both / (before + after - both);
                assert!((0.6..1.25).contains(&(after / before)), "{} {n} covers {} of the original", t.0, after / before);
                // Thin things seen from their edge share least.
                assert!(share > 0.25, "{} {n} shares {share} with the original", t.0);
                shares += share / t.2 as f32;
            }
            assert!(shares > 0.5, "{} shares {shares} with the original", t.0);
            for c in 0..3 {
                let (a, b) = (old[c] / old[3], new[c] * 255. / new[3]);
                assert!((a - b).abs() < 40., "{} colour {c}: {a} became {b}", t.0);
            }
        }
    }

    #[test]
    fn pickups_and_targets_are_drawn_with_the_setting_on() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "Tac03_FoC_MP").unwrap();
        let mut canvas = Canvas::from_surface(Surface::new(200, 200, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut r = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        let things: Vec<usize> = (0..scene.sprites.len()).filter(|&i| matches!(scene.sprites[i].kind, SpriteKind::Bonus | SpriteKind::Scroll) && !scene.sprites[i].hidden).collect();
        assert!(!things.is_empty());
        for i in things {
            let p = scene.sprite_placement_at(i, 0).unwrap();
            let cam = Camera::centered_on((p.x as f32 + 8., p.y as f32 + 10.), (200, 200), 2.);
            let mut shot = |on| {
                r.set_remade_art(on, &scene);
                r.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
                r.draw_remade(&mut canvas, &p, &cam, 0, None).unwrap()
            };
            assert!(!shot(false) && shot(true), "{}", scene.sprites[i].label);
        }
        // Not only what the map has: a thing may be dropped, or thrown.
        r.set_remade_art(true, &scene);
        for t in &THINGS {
            for f in [t.1, t.1 + t.2 - 1] {
                let p = Placement { bank_frame: f, x: 40, y: 40, ..scene.sprite_placement_at(0, 0).unwrap() };
                for zoom in [1., 2.] {
                    assert!(r.draw_remade(&mut canvas, &p, &Camera::centered_on((60., 60.), (200, 200), zoom), 0, None).unwrap(), "{} {f}", t.0);
                }
            }
        }
        assert!(find(6061).is_none() && find(59045).is_none() && find(58643).is_none());
    }
}
