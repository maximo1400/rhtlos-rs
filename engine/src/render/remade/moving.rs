//! What moves or turns, and signs and targets: thousands of frames, too many to paint. Drawn from the HD pack if there
//! is one, whatever its options say, with a softened outline.

use crate::formats::bank::SpriteBank;
use crate::formats::{KEY_SHADOW, KEY_TRANSPARENT, KEY_TRANSPARENT_ALT, rgb565_to_rgb888};
use crate::{hdcharacters, hdpack, occlusion};
use std::ops::RangeInclusive;

/// Bank frames of butterflies, hens, cows and their flies, ducks, pigs, pigeons, frogs, crows and woodpeckers, of flags,
/// carts, rolling logs, falling rocks and windmills, of torches, braziers, cages, signs, a rope and what is shot at: the
/// day's, up to [`LAST_BY_DAY`], then those for fog and night, and some twice more among the characters [data].
#[rustfmt::skip]
const FRAMES: [RangeInclusive<u32>; 40] = [
    0..=2445, 2522..=2602, 2720..=2839, 3257..=3662, 3895..=4159, 4278..=4372, 4548..=4578, 4790..=4819, 4870..=4970,
    5068..=5552, 5728..=6040, 7101..=7132, 7143..=7250, 7601..=7700, 8168..=8203, 8240..=8276, 8601..=8646, 8693..=8729,
    9069..=9089, 9496..=9515, 9617..=9982, 12573..=12653, 12905..=12999, 13175..=13205, 13417..=13446, 13497..=13597,
    13712..=13752, 13761..=13873, 14280..=14299, 14401..=14682, 14687..=14770, 14847..=14927, 15462..=15867,
    16218..=16312, 16699..=16728, 16779..=16879, 16978..=17114, 17122..=17266, 17673..=17692, 387_641..=387_733,
];
const LAST_BY_DAY: u32 = 9982;

pub(in crate::render) fn has(frame: u32) -> bool {
    FRAMES.iter().any(|r| r.contains(&frame))
}

/// Whether it was made for daylight. Where a town has no other, the original shows it as it is in fog and at night;
/// here it gets [`dimmed`].
pub(in crate::render) fn by_day(frame: u32) -> bool {
    frame <= LAST_BY_DAY
}

/// A daylight colour in fog or at night. Unlike the tint of the people it leaves black nearly black: these pictures
/// have their shadow painted in, which would become paler than the ground.
pub(in crate::render) fn dimmed(c: u16, mode: u32) -> u16 {
    // Share of each colour kept, in percent, and the haze added.
    let (keep, haze): ([u32; 3], [u32; 3]) = match mode {
        occlusion::MODE_FOG => ([68; 3], [27, 23, 27]),
        occlusion::MODE_NIGHT => ([55, 60, 75], [0; 3]),
        _ => return c,
    };
    if matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT | KEY_SHADOW) {
        return c;
    }
    let rgb = rgb565_to_rgb888(c);
    let [r, g, b] = std::array::from_fn(|i| (u32::from(rgb[i]) * keep[i] / 100 + haze[i]) as u8);
    // Pure green and blue are the keys: a colour that comes out as one stays what it was.
    let out = occlusion::rgb565(r, g, b);
    if matches!(out, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT | KEY_SHADOW) { c } else { out }
}

/// The frame at twice its size, if the pack has it.
pub(in crate::render) fn doubled(bank: &SpriteBank, frame: u32) -> Option<(u32, u32, Vec<u16>)> {
    hdpack::default_root().and_then(|root| hdcharacters::load(&root, bank, frame).ok())
}

/// The frame at twice its size using a reusable pack reader.
pub(in crate::render) fn doubled_with(
    reader: &mut hdcharacters::PackReader,
    root: &std::path::Path,
    bank: &SpriteBank,
    frame: u32,
) -> Option<(u32, u32, Vec<u16>)> {
    reader.load(root, bank, frame).ok()
}

/// The long banner of Nottingham's castle, by day, in fog and at night, and the three over the gate at the contest: left
/// of the cloth they bring the wall it darkens, cut from the original's own picture of the town [data].
const CASTLE_BANNER: [RangeInclusive<u32>; 3] = [4870..=4889, 13497..=13516, 16779..=16798];
const GATE_BANNERS: RangeInclusive<u32> = 5533..=5552;

pub(in crate::render) fn has_wall(frame: u32) -> bool {
    GATE_BANNERS.contains(&frame) || CASTLE_BANNER.iter().any(|r| r.contains(&frame))
}

/// Turns that piece of wall into a shadow, which falls on whatever wall is there. `px`: the frame, `w` wide, at any size.
pub(in crate::render) fn free_shadow(frame: u32, w: usize, px: &mut [u16]) {
    if !has_wall(frame) || w == 0 {
        return;
    }
    let h = px.len() / w;
    let clear = |c: u16| matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT | KEY_SHADOW);
    if !GATE_BANNERS.contains(&frame) {
        // The shadow starts lower than the cloth, whose left edge hangs straight.
        let (top, end) = (h / 10, h * 2 / 5);
        let cloth = |x: &usize| (top..end).filter(|y| !clear(px[y * w + x])).count() * 5 >= (end - top) * 4;
        let Some(edge) = (0..w).find(cloth) else { return };
        for row in px.chunks_exact_mut(w) {
            row[..edge].iter_mut().filter(|c| !clear(**c)).for_each(|c| *c = KEY_SHADOW);
        }
        return;
    }
    // Stone is brown, and what is around it is stone too. So are the lions' shades, on the second cloth.
    let lions = |x: usize, y: usize| (48..62).contains(&(x * 100 / w)) && y * 100 < h * 53;
    let stone = |c: u16| {
        let [r, g, b] = rgb565_to_rgb888(c).map(i32::from);
        !clear(c) && r + 4 >= g && g > b && (r - g) * 5 <= (g - b) * 8 + 40 && r.max(g) < 165
    };
    let reach = (w / 60).max(1);
    let stride = w + 1;
    let mut all_sat = vec![0u32; (h + 1) * stride];
    let mut stone_sat = vec![0u32; (h + 1) * stride];
    for y in 0..h {
        let (mut row_all, mut row_stone) = (0u32, 0u32);
        let src = &px[y * w..(y + 1) * w];
        let prev = y * stride;
        let cur = (y + 1) * stride;
        for x in 0..w {
            let c = src[x];
            if !clear(c) {
                row_all += 1;
                if stone(c) {
                    row_stone += 1;
                }
            }
            all_sat[cur + x + 1] = all_sat[prev + x + 1] + row_all;
            stone_sat[cur + x + 1] = stone_sat[prev + x + 1] + row_stone;
        }
    }
    for y in 0..h {
        let r0 = y.saturating_sub(reach) * stride;
        let r1 = (y + reach + 1).min(h) * stride;
        let row = &mut px[y * w..(y + 1) * w];
        for (x, c) in row.iter_mut().enumerate() {
            if clear(*c) || lions(x, y) {
                continue;
            }
            let x0 = x.saturating_sub(reach);
            let x1 = (x + reach + 1).min(w);
            let all = all_sat[r1 + x1] + all_sat[r0 + x0] - all_sat[r1 + x0] - all_sat[r0 + x1];
            let stones = stone_sat[r1 + x1] + stone_sat[r0 + x0] - stone_sat[r1 + x0] - stone_sat[r0 + x1];
            if stones * 2 > all {
                *c = KEY_SHADOW;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::rhs::Rhs;
    use crate::gamedata::test_game_data;

    #[test]
    fn the_frames_are_all_that_moves_and_nothing_else() {
        const NAMES: [&str; 25] = ["papillon", "poule", "vache", "mouches", "canard", "cochon", "pigeon", "grenouille", "corbeau", "drapeau",
            "chariot", "rocher01_b", "buche01_b", "buches01_b",
            "picvert", "moulin", "torche", "brasero", "cage", "panneau", "cible", "targets", "cordeeglise", "target_mat", "fleche"];
        let Some(gd) = test_game_data() else { return };
        let mut seen = 0;
        for time in ["Day", "Fog", "Night"] {
            for file in std::fs::read_dir(gd.find(&["DATA", "Animations", time]).unwrap()).unwrap().flatten() {
                // A person.
                if file.file_name().to_string_lossy().contains("SickChild") {
                    continue;
                }
                let Ok(rhs) = Rhs::parse(&std::fs::read(file.path()).unwrap()) else { continue };
                for o in &rhs.objects {
                    let name = o.name.to_lowercase();
                    let moves = NAMES.iter().any(|n| name.contains(n));
                    for f in o.groups.iter().flat_map(|g| &g.frames) {
                        assert_eq!(has(f.bank_frame), moves, "{time} {name} {}", f.bank_frame);
                        assert!(!moves || by_day(f.bank_frame) == (time == "Day"), "{time} {name} {}", f.bank_frame);
                        seen += usize::from(moves);
                    }
                }
            }
        }
        assert!(seen > 5000, "{seen}");
    }

    #[test]
    fn the_wall_beside_a_banner_becomes_its_shadow() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        for frame in CASTLE_BANNER.into_iter().chain([GATE_BANNERS]).flatten() {
            let (w, h, old) = bank.decode_565(frame).unwrap();
            let (w, h) = (w as usize, h as usize);
            let mut px = old.clone();
            free_shadow(frame, w, &mut px);
            let count = |rows: std::ops::Range<usize>, of: &dyn Fn(u16) -> bool| px[rows.start * w..rows.end * w].iter().filter(|c| of(**c)).count();
            let (dark, solid) = (count(0..h, &|c| c == KEY_SHADOW), count(0..h, &|c| !matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT)));
            assert!((solid / 5..solid * 3 / 5).contains(&dark), "{frame}: {dark} of {solid}");
            if CASTLE_BANNER[0].contains(&frame) {
                // The lions stay; by night they are not gold.
                let gold = |c: u16| { let [r, g, b] = rgb565_to_rgb888(c); c != KEY_SHADOW && r > b.saturating_add(30) && g > b };
                assert!(count(0..h / 2, &gold) > 200, "{frame}");
            }
        }
    }

    #[test]
    fn dimmed_shadows_stay_dark_and_clear_stays_clear() {
        for mode in [occlusion::MODE_FOG, occlusion::MODE_NIGHT] {
            assert!(rgb565_to_rgb888(dimmed(0, mode)).iter().all(|v| *v < 0x25));
            let [r, _, _] = rgb565_to_rgb888(dimmed(0xffff, mode));
            assert!((130..220).contains(&r));
            assert_eq!(dimmed(KEY_TRANSPARENT, mode), KEY_TRANSPARENT);
        }
        assert_eq!(dimmed(0x1234, 0), 0x1234);
    }

    #[test]
    fn free_shadow_gate_banner_matches_naive_box_scan() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let frame = *GATE_BANNERS.start();
        let (w, h, old) = bank.decode_565(frame).unwrap();
        let (w, h) = (w as usize, h as usize);
        let mut fast = old.clone();
        free_shadow(frame, w, &mut fast);
        let clear = |c: u16| matches!(c, KEY_TRANSPARENT | KEY_TRANSPARENT_ALT | KEY_SHADOW);
        let lions = |x: usize, y: usize| (48..62).contains(&(x * 100 / w)) && y * 100 < h * 53;
        let stone = |c: u16| {
            let [r, g, b] = rgb565_to_rgb888(c).map(i32::from);
            !clear(c) && r + 4 >= g && g > b && (r - g) * 5 <= (g - b) * 8 + 40 && r.max(g) < 165
        };
        let reach = (w / 60).max(1);
        let mut naive = old;
        let wall: Vec<bool> = (0..naive.len())
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let near = (y.saturating_sub(reach)..(y + reach + 1).min(h))
                    .flat_map(|v| &naive[v * w..][x.saturating_sub(reach)..(x + reach + 1).min(w)]);
                let (all, stones) = near.filter(|c| !clear(**c)).fold((0, 0), |(a, s), &c| (a + 1, s + usize::from(stone(c))));
                !clear(naive[i]) && !lions(x, y) && stones * 2 > all
            })
            .collect();
        naive.iter_mut().zip(wall).filter(|(_, w)| *w).for_each(|(c, _)| *c = KEY_SHADOW);
        assert_eq!(fast, naive);
    }
}
