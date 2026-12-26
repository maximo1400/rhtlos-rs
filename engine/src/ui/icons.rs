//! The interface's small pictures at twice the size **[eng]** (Options → *Remade textures*, `tools/art/make_ui.py`):
//! and those of the message scrolls, from `Level.res`:
//! sheets of colours (JPEG) and opacity (PNG), with a list of what lies where.

use anyhow::{Result, ensure};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, OnceLock};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

struct Sheet {
    list: &'static str,
    colours: &'static [u8],
    opacity: &'static [u8],
    /// Width and RGBA, once one of its pictures was drawn.
    pixels: OnceLock<Option<(usize, Vec<u8>)>>,
}

macro_rules! sheets {
    ($($name:literal)*) => {
        [$(Sheet {
            list: include_str!(concat!("../../art/remade/ui/", $name, ".txt")),
            colours: include_bytes!(concat!("../../art/remade/ui/", $name, ".jpg")),
            opacity: include_bytes!(concat!("../../art/remade/ui/", $name, ".png")),
            pixels: OnceLock::new(),
        }),*]
    };
}

// In-mission HUD and scroll sheets first (largest early so it finishes before mission start); menu/map follow.
static SHEETS: [Sheet; 14] = sheets!["hud" "actions" "scenes" "heads" "cursors" "marks" "signs" "figures" "cards" "leaves" "seals" "map" "films" "menu"];

/// A picture's sheet, its place there and the size of the original.
#[derive(Clone, Copy)]
struct Place {
    sheet: usize,
    at: (usize, usize),
    size: (u32, u32),
}

static PLACES: LazyLock<HashMap<(u32, u8), Place>> = LazyLock::new(|| {
    let line = |sheet, line: &str| {
        let (id, rest) = line.split_once(' ')?;
        let n: Vec<u32> = rest.split(' ').map_while(|v| v.parse().ok()).collect();
        let &[slot, x, y, w, h] = n.as_slice() else { return None };
        Some(((u32::from_str_radix(id, 16).ok()?, slot as u8), Place { sheet, at: (x as usize, y as usize), size: (w, h) }))
    };
    SHEETS.iter().enumerate().flat_map(|(i, s)| s.list.lines().filter_map(move |l| line(i, l))).collect()
});

/// Is there a new picture for `slot` of `id`, whose original is `w` x `h`?
pub fn has(id: u32, slot: u8, w: u32, h: u32) -> bool {
    PLACES.get(&(id, slot)).is_some_and(|p| p.size == (w, h))
}

/// RGBA of `slot` of `id`, twice the original's size.
pub fn pixels(id: u32, slot: u8) -> Option<Vec<u8>> {
    let &Place { sheet, at: (x, y), size } = PLACES.get(&(id, slot))?;
    let sheet = &SHEETS[sheet];
    let (width, px) = sheet.pixels.get_or_init(|| decode(sheet).ok()).as_ref()?;
    let (w, h) = (2 * size.0 as usize, 2 * size.1 as usize);
    Some((y..y + h).flat_map(|y| &px[4 * (y * width + x)..][..4 * w]).copied().collect())
}

/// Unpack all sheets, and the large scrolls, on other threads: in the middle of the game one would hold up a frame for up to a fifth of a second.
pub fn load_ahead() {
    static BEGUN: AtomicUsize = AtomicUsize::new(0);
    const THREADS: usize = 1;
    if BEGUN.load(Ordering::Relaxed) == 0 {
        super::paint::load_remade_ahead();
        for _ in 0..THREADS {
            std::thread::spawn(|| {
                while let Some(sheet) = SHEETS.get(BEGUN.fetch_add(1, Ordering::Relaxed)) {
                    sheet.pixels.get_or_init(|| decode(sheet).ok());
                }
            });
        }
    }
}

fn decode(sheet: &Sheet) -> Result<(usize, Vec<u8>)> {
    let options = DecoderOptions::new_fast().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut px = JpegDecoder::new_with_options(ZCursor::new(sheet.colours), options).decode()?;
    let mut mask = png::Decoder::new(std::io::Cursor::new(sheet.opacity)).read_info()?;
    let mut cover = vec![0; px.len() / 4];
    ensure!(mask.output_buffer_size() == Some(cover.len()), "colours and opacity differ in size");
    let width = mask.info().width as usize;
    mask.next_frame(&mut cover)?;
    for (p, a) in px.as_chunks_mut::<4>().0.iter_mut().zip(cover) {
        p[3] = a;
    }
    Ok((width, px))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::sres::ResArchive;

    fn originals() -> Option<ResArchive> {
        let gd = crate::gamedata::test_game_data()?;
        Some(ResArchive::parse(&gd.read(&["DATA", "Interface", "DEFAULT.RES"]).unwrap()).unwrap())
    }

    /// Ids of `Level.res` begin here.
    const LEVEL: u32 = 0xf4240;

    /// Mean colour of what is opaque, and the mean opacity in percent.
    fn mean(px: &[u8]) -> [f32; 4] {
        let mut sum = [0.; 4];
        for p in px.as_chunks::<4>().0 {
            let a = f32::from(p[3]) / 255.;
            for (s, c) in sum.iter_mut().zip([p[0], p[1], p[2], 255]) {
                *s += f32::from(c) * a;
            }
        }
        let n = px.len() as f32 / 4.;
        [0, 1, 2, 3].map(|c| if c < 3 { sum[c] / (sum[3] / 255.).max(1.) } else { sum[3] / 2.55 / n })
    }

    #[test]
    fn every_line_is_a_picture_in_its_sheet() {
        assert_eq!(PLACES.len(), SHEETS.iter().map(|s| s.list.lines().count()).sum::<usize>());
        for (&(id, slot), p) in PLACES.iter() {
            let px = pixels(id, slot).unwrap_or_else(|| panic!("{id:#x} {slot}"));
            assert_eq!(px.len() as u32, 16 * p.size.0 * p.size.1, "{id:#x} {slot}");
        }
    }

    #[test]
    fn every_state_has_the_size_and_colours_of_the_original() {
        let Some(res) = originals() else { return };
        let ids: std::collections::BTreeSet<u32> = PLACES.keys().map(|k| k.0).filter(|id| *id < LEVEL).collect();
        // The splashes' opacity lies in their blue; the crossroads' arrows and the armies lost the old map round them.
        let free = |id: u32| matches!(id, 0x21 | 0x82..=0x84 | 0xe3..=0xea);
        for id in ids {
            let mut old_light = Vec::new();
            for (slot, img) in res.get(id).unwrap_or_else(|| panic!("no {id:#x}")).body.images() {
                // Lines, and the minimap's dots, have no new picture.
                if img.width == 1 || img.height == 1 || (id == 0x1e && slot != 0x12) {
                    continue;
                }
                assert!(has(id, slot, img.width.into(), img.height.into()), "{id:#x} {slot}");
                let (old, new) = (mean(&img.decode_rgba().unwrap()), mean(&pixels(id, slot).unwrap()));
                // Soft edges weigh more in a sign of a few pixels; the seals lost the opaque rim of paper round them.
                let limit = if img.width.max(img.height) <= 24 { 28. } else { 20. };
                for (a, b) in old.iter().zip(new).filter(|_| !free(id)) {
                    assert!((a - b).abs() < limit, "{id:#x} {slot}: {old:?} became {new:?}");
                }
                old_light.push((old[..3].iter().sum::<f32>(), new[..3].iter().sum::<f32>()));
            }
            // A brighter state stays the brighter one.
            for w in old_light.windows(2).filter(|w| !free(id) && (w[1].0 - w[0].0).abs() > 24.) {
                assert_eq!(w[1].0 > w[0].0, w[1].1 > w[0].1, "{id:#x}");
            }
        }
    }

    /// Every picture a message can show has a new one, with the original's colours where it is opaque.
    #[test]
    fn messages_have_new_pictures() {
        let Some(gd) = crate::gamedata::test_game_data() else { return };
        let res = ResArchive::parse(&gd.read(&["2047", "data", "Text", "Level.res"]).unwrap()).unwrap();
        let ids: std::collections::BTreeSet<u32> = PLACES.keys().map(|k| k.0).filter(|id| *id >= LEVEL).collect();
        assert_eq!(ids.len(), 160);
        for id in ids {
            let img = res.pic(id).unwrap_or_else(|| panic!("no {id:#x}"));
            let (w, h) = (usize::from(img.width), usize::from(img.height));
            assert!(has(id, 0, w as u32, h as u32), "{id:#x}");
            let (old, new) = (img.decode_rgba().unwrap(), pixels(id, 0).unwrap());
            let (mut sum, mut n) = ([0.; 3], 0.);
            for (i, p) in old.as_chunks::<4>().0.iter().enumerate().filter(|(_, p)| p[3] == 255) {
                let q = &new[4 * (2 * (i / w) * 2 * w + 2 * (i % w))..][..4];
                if q[3] == 255 {
                    n += 1.;
                    (0..3).for_each(|c| sum[c] += f32::from(p[c]) - f32::from(q[c]));
                }
            }
            assert!(n > 0.1 * (w * h) as f32, "{id:#x}: {n} opaque");
            assert!(sum.iter().all(|s| (s / n).abs() < 6.), "{id:#x}: {sum:?} over {n}");
        }
    }

    /// The colour-blind palette finds the green and red of the cursors in the new pictures too.
    #[test]
    fn cursors_change_as_much_for_the_colour_blind() {
        let Some(res) = originals() else { return };
        let changed = |mut px: Vec<u8>| {
            let old = px.clone();
            crate::accessibility::remap_cursor_rgba(&mut px);
            let n = old.as_chunks::<4>().0.iter().zip(px.as_chunks::<4>().0).filter(|(a, b)| a[3] > 127 && a != b).count();
            n as f32 * 4. / px.len() as f32
        };
        for (id, _, frames) in res.cursors() {
            let (old, new) = (changed(frames[0].decode_rgba().unwrap()), changed(pixels(id, 0).unwrap()));
            assert!((old - new).abs() < 0.06 && (old < 0.02 || new > old * 0.5), "{id:#x}: {old} became {new}");
        }
    }
}
