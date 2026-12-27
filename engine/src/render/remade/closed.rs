//! Buildings as they look closed **[eng]**, painted like the town whose rooms they hide; York's church, Lincoln's keep and its
//! stairs are closed in the town's own picture, and here open [data]. The original's sprite still gives the outline and,
//! against the same sprite by day, the light of fog and night (`relight.rs`).

use super::ground::Rgb;
use super::relight::relight_all;
use crate::formats::backdrop::Image565;
use crate::formats::bank::SpriteBank;
use crate::formats::{KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
use anyhow::Result;

/// One sprite of a town. The picture is twice its size, rounded up to an even number of its pixels.
pub(super) struct Closed {
    pub(super) name: &'static str,
    at: (i32, i32),
    size: (u16, u16),
    /// The bank frame it was painted from, by day.
    day: u32,
    pub(super) jpeg: &'static [u8],
}

macro_rules! closed {
    ($($name:literal $at:tt $size:tt $day:literal),* $(,)?) => {
        [$(Closed { name: $name, at: $at, size: $size, day: $day, jpeg: include_bytes!(concat!("../../../art/remade/closed/", $name, ".jpg")) }),*]
    };
}

const CLOSED: [Closed; 29] = closed![
    "Derby-Patch01" (637, 598) (419, 363) 2603,
    "Derby-Patch02" (413, 708) (117, 133) 2604,
    "Derby-Patch03" (1238, 983) (357, 267) 2605,
    "Derby-Patch04" (566, 1381) (188, 81) 2606,
    "York-Patch01" (1062, 4) (584, 523) 9517,
    "York-Patch02" (2356, 876) (79, 125) 9518,
    "York-Patch03" (2544, 324) (359, 315) 9519,
    "York-Patch04" (2751, 530) (287, 246) 9520,
    "Lincoln-Patch01" (1173, 1679) (164, 133) 4373,
    "Lincoln-Patch02" (271, 1388) (360, 245) 4374,
    "Lincoln-Patch03" (469, 1153) (370, 412) 4375,
    "Lincoln-Patch04" (1178, 997) (251, 145) 4376,
    "Lincoln-Patch05" (1001, 548) (674, 583) 4378,
    "Lincoln-Patch06" (1476, 444) (336, 263) 4379,
    "Lincoln-Patch07" (1734, 921) (216, 97) 4380,
    "Lincoln-Patch09" (1432, 781) (243, 350) 4455,
    "Leicester-Patch01" (691, 1105) (220, 159) 3667,
    "Leicester-Patch02" (1521, 519) (607, 445) 3663,
    "Leicester-Patch03" (399, 876) (432, 212) 3664,
    "Leicester-Patch04" (97, 709) (225, 288) 3665,
    "Leicester-Patch05" (120, 927) (175, 159) 3666,
    "Leicester-Patch06" (579, 465) (320, 211) 3668,
    "Leicester-Patch07" (685, 91) (239, 218) 3669,
    "Leicester-Patch08" (720, 328) (358, 257) 3670,
    "Nottingham-chateau" (314, 463) (380, 413) 5067,
    "Nottingham-eglise" (1717, 724) (526, 460) 4971,
    "Nottingham-patch_herse" (1002, 1357) (81, 127) 4975,
    "Nottingham-prison" (892, 674) (226, 209) 4972,
    "Nottingham-prison02" (257, 1912) (390, 357) 5064,
];

/// The painting of what lies there in this town, if there is one.
pub(super) fn find(town: &str, at: (i32, i32), size: (u16, u16)) -> Option<&'static Closed> {
    CLOSED.iter().find(|c| c.at == at && c.size == size && c.name.split_once('-').is_some_and(|n| n.0 == town))
}

fn clear(c: u16) -> bool {
    matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT)
}

/// `px`, its clear pixels like the nearest in the row or like the row above, and one more row or column if the size is odd.
fn whole(px: &[u16], w: usize) -> Image565 {
    let (w2, h2) = (w.next_multiple_of(2), (px.len() / w).next_multiple_of(2));
    let mut out: Vec<u16> = Vec::with_capacity(w2 * h2);
    for row in px.chunks_exact(w) {
        match row.iter().find(|c| !clear(**c)) {
            Some(&first) => {
                let mut last = first;
                out.extend(row.iter().map(|&c| {
                    if !clear(c) {
                        last = c;
                    }
                    last
                }));
                out.resize(out.len().next_multiple_of(w2), last);
            }
            None if out.is_empty() => out.resize(w2, 0),
            None => out.extend_from_within(out.len() - w2..),
        }
    }
    if out.len() < w2 * h2 {
        out.extend_from_within(out.len() - w2..);
    }
    Image565 { width: w2 as u32, height: h2 as u32, kind: 0, pixels: out }
}

impl Closed {
    /// The painting in the light of the sprite `px`, `w` wide.
    pub(super) fn painted(&self, bank: &SpriteBank, w: usize, px: &[u16]) -> Result<Rgb> {
        let painted = Rgb::decode(self.jpeg)?;
        let (day_w, _, day) = bank.decode_565(self.day)?;
        if (day_w as usize, day.len()) != (w, px.len()) || day == px {
            return Ok(painted);
        }
        relight_all(&whole(&day, w), &whole(px, w), painted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_game_data;

    #[test]
    fn clear_pixels_become_like_their_neighbours() {
        let k = KEY_TRANSPARENT;
        let made = whole(&[k, 5, k, k, k, k, 7, 8, k], 3);
        assert_eq!((made.width, made.height), (4, 4));
        assert_eq!(made.pixels, [5, 5, 5, 5, 5, 5, 5, 5, 7, 8, 8, 8, 7, 8, 8, 8]);
    }

    /// Each picture has the size of its sprite, and the day's frame is the one it was painted from.
    #[test]
    fn paintings_fit_their_sprites() {
        let bank = test_game_data().map(|gd| SpriteBank::open_game_shared(&gd).unwrap());
        for c in &CLOSED {
            let made = Rgb::decode(c.jpeg).unwrap();
            let even = |v: u16| 2 * usize::from(v).next_multiple_of(2);
            assert_eq!((made.w, made.h), (even(c.size.0), even(c.size.1)), "{}", c.name);
            if let Some(f) = bank.as_ref().map(|b| b.frame(c.day).unwrap()) {
                assert_eq!((f.width, f.height), c.size, "{}", c.name);
            }
        }
    }
}
