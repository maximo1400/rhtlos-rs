//! HD sprites: characters, and map elements, building patches and carts ("scenery"), from the same packs.
//! Characters follow the "HD characters" option, scenery the "HD backgrounds" one it has to blend into.
//! The HD texture cache is separate so switching zoom never poisons the original
//! caches. A cold miss reads only the displayed pose (typically a few KiB).
//! People made from scratch lie in a folder of the same form and belong to "Remade textures": they come before the
//! upscaled ones and are drawn at every zoom, so that nobody changes his looks at zoom 1.

use super::{FastMap, FrameKey, FrameTex, SceneRenderer, Style};
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
use crate::hdcharacters;
use crate::text::lettering::blurred;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One opened-up building is up to 10 MB, so leave room for several and their animations.
const BUDGET: usize = 192 * 1024 * 1024;
/// Also bound fully occluded placements, which have no textures.
const FRAME_LIMIT: usize = 4096;

#[derive(Default)]
pub(super) struct Cache<'tc> {
    root: PathBuf,
    characters: bool,
    scenery: bool,
    missing: HashSet<u32>,
    /// The people made from scratch: their folder and frames.
    people: (PathBuf, HashSet<u32>),
    pub(super) frames: FastMap<FrameKey, (FrameTex<'tc>, u64, Vec<usize>)>,
    pub(super) bytes: usize,
}

fn size(tex: &FrameTex<'_>) -> usize {
    tex.src.w as usize * tex.src.h as usize * 4 * (tex.color.is_some() as usize + tex.shadow.is_some() as usize)
}

impl Cache<'_> {
    pub(super) fn complete_group(&self, group: &crate::formats::rhs::RhsGroup) -> bool {
        group.frames.iter().all(|f| self.people.1.contains(&f.bank_frame))
    }

    pub(super) fn clear(&mut self) {
        self.frames.clear();
        self.bytes = 0;
    }
}

/// A pack knows only solid and empty texels, which shows as steps on the finer ground. Let the outline fade over two
/// texels instead, and the shadow (if any) reach under it. The empty texels must have their neighbours' colours.
pub(super) fn soften_edges(rgba: &mut [u8], shadow: &mut [u8], w: usize) {
    let (px, shadow) = (rgba.as_chunks_mut::<4>().0, shadow.as_chunks_mut::<4>().0);
    let solid: Vec<bool> = px.iter().map(|p| p[3] != 0).collect();
    let dark: Vec<Option<u8>> = shadow.iter().map(|s| (s[0] != 255).then_some(s[0])).collect();
    let h = px.len() / w;
    for (i, p) in px.iter_mut().enumerate() {
        let (x, y) = (i % w, i / w);
        let (mut sum, mut near) = (0, None);
        for (dy, ky) in [(0, 1), (1, 2), (2, 1)] {
            for (dx, kx) in [(0, 1), (1, 2), (2, 1)] {
                // Beyond the frame lies what is at its border.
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

/// The shadow of a frame at `k` times its size, without steps: silhouettes of people not seen yet are nothing else.
/// It goes on a little under the body, which is drawn over it, so that no light shows between them.
pub(super) fn smooth_shadow(px: &[u16], w: usize, k: usize, shade: u8) -> Vec<u8> {
    let (h, dark) = (px.len() / w, |c: u16| c == KEY_SHADOW);
    let body = |c: u16| !matches!(c, KEY_SHADOW | KEY_TRANSPARENT | KEY_TRANSPARENT_ALT);
    let reach = 4 / k;
    let near = |i: usize| {
        let (x, y) = (i % w, i / w);
        (y.saturating_sub(reach)..(y + reach + 1).min(h)).any(|y| px[y * w..][x.saturating_sub(reach)..(x + reach + 1).min(w)].iter().any(|&c| dark(c)))
    };
    let mask: Vec<bool> = px.iter().enumerate().map(|(i, &c)| dark(c) || body(c) && near(i)).collect();
    let big: Vec<f32> = (0..h * k * w * k).map(|i| f32::from(u8::from(mask[i / (w * k) / k * w + i % (w * k) / k]))).collect();
    let soft = blurred(&big, w * k, 1.3);
    let light = |v: f32| 255. - (255. - f32::from(shade)) * ((v - 0.5) * 1.8 + 0.5).clamp(0., 1.);
    soft.iter().flat_map(|&v| [light(v) as u8, light(v) as u8, light(v) as u8, 255]).collect()
}

impl<'tc, C> SceneRenderer<'tc, C> {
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
    }

    /// The people made from scratch, of `root`.
    pub(super) fn set_remade_people(&mut self, root: Option<PathBuf>) {
        let cache = self.hd_characters.get_or_insert_default();
        cache.clear();
        cache.people = root.map(|r| (r.clone(), hdcharacters::list(&r))).unwrap_or_default();
        self.drop_idle_sprites();
    }

    fn drop_idle_sprites(&mut self) {
        self.hd_characters.take_if(|c| {
            let packed = (c.characters || c.scenery) && c.root.join("Characters").is_dir();
            !packed && c.people.1.is_empty()
        });
    }

    /// Get a doubled frame ready to be drawn at `zoom`. `false`: there is none, or it is not wanted.
    pub(super) fn prepare_hd_character(&mut self, key: FrameKey, masks: &[usize], zoom: f32) -> bool {
        let Some(cache) = &mut self.hd_characters else {
            return false;
        };
        let remade = !key.original_group && key.style == Style::Character && cache.people.1.contains(&key.frame);
        let on = match key.style {
            Style::Character | Style::Target => cache.characters,
            Style::ElementSoft | Style::ElementHard => cache.scenery,
        };
        if !remade && (!on || zoom <= 1.0) {
            return false;
        }
        if !remade && cache.missing.contains(&key.frame) {
            return false;
        }
        if let Some((_, last, cut)) = cache.frames.get_mut(&key)
            && cut == masks
        {
            *last = self.draws;
            return true;
        }
        let root = if remade { &cache.people.0 } else { &cache.root };
        let Ok(frame) = hdcharacters::load(root, self.bank, key.frame) else {
            if remade {
                cache.people.1.remove(&key.frame);
                return self.prepare_hd_character(key, masks, zoom);
            }
            cache.missing.insert(key.frame);
            return false;
        };
        let Some(tex) = self.upload_frame::<2>(key, masks, frame) else {
            return false;
        };
        let cache = self.hd_characters.as_mut().unwrap();
        if let Some((old, ..)) = cache.frames.remove(&key) {
            cache.bytes -= size(&old);
        }
        cache.bytes += size(&tex);
        if cache.bytes > BUDGET || cache.frames.len() >= FRAME_LIMIT {
            // Evict in batches so we only sort when the budget fills.
            let mut ages: Vec<_> = cache.frames.iter().map(|(&k, (_, age, _))| (*age, k)).collect();
            ages.sort_unstable_by_key(|&(age, _)| age);
            for (_, k) in ages {
                let (old, ..) = cache.frames.remove(&k).unwrap();
                cache.bytes -= size(&old);
                if cache.bytes <= BUDGET * 3 / 4 && cache.frames.len() <= FRAME_LIMIT * 3 / 4 {
                    break;
                }
            }
        }
        cache.frames.insert(key, (tex, self.draws, masks.to_vec()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
