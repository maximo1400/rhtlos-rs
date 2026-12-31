//! SDL3 drawing of a [`Scene`]. Works on any SDL render target, so the same code draws into a
//! window and into an offscreen surface (headless screenshots, software renderer).

use crate::accessibility::{ColorPalette, draw_cross};
use crate::formats::actors::ActorKind;
use crate::formats::backdrop::Image565;
use crate::formats::bank::SpriteBank;
use crate::formats::{KEY_SHADOW, rgb565_to_rgb888, sprite_pixel_rgba};
use crate::nav::{Caps, LinkKind};
use crate::occlusion::{self, DecodedMask, MaskIndex};
use crate::formats::level::Point;
use crate::scene::{Placement, Scene, SpriteKind};
use crate::ui::Ui;
use anyhow::{Result, anyhow};
use sdl3::pixels::{Color, PixelFormat};
use sdl3::rect::Rect;
use sdl3::render::{BlendMode, Canvas, FPoint, FRect, RenderTarget, ScaleMode, Texture, TextureCreator};
use sdl3::surface::Surface;
use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;
use std::path::{Path, PathBuf};

mod hd;
mod characters;
mod remade;
mod motion;
pub mod profile;
mod informer;
pub use informer::{draw_informer_marks, draw_informer_marks_with_options, informer_targets};
mod stroke;
pub use stroke::stroke;

/// Backdrops are uploaded in tiles so they fit under GPU texture size limits.
const TILE: u32 = 1024;
// HD packs (`hdpack.rs`) are cut on the same grid, tile `i` over tile `i`.
const _: () = assert!(TILE == crate::hdpack::HD_TILE);

/// View onto the map. `x, y` = map pixel at the top-left of the view.
#[derive(Debug, Clone, Copy)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Camera {
    pub fn centered_on(focus: (f32, f32), view: (u32, u32), zoom: f32) -> Camera {
        Camera { x: focus.0 - view.0 as f32 / zoom / 2.0, y: focus.1 - view.1 as f32 / zoom / 2.0, zoom }
    }

    /// Keep the view over the map with comfortable overscroll padding so map corners and edges
    /// can be scrolled toward the center of the screen, out from under the HUD bar and the screen
    /// edges **[eng]**. The padding is [`OVERSCROLL_SHARE`] of the window on each axis in screen
    /// pixels at every zoom (as before the R42 far zoom, which shrank it with the zoom and made
    /// edge play cramped). The allowed range is always centred on the centred map, so a level a
    /// little smaller than the window (e.g. the fitted axis at the zoom-out floor) can still be
    /// nudged by the padding left over, and only a level much smaller than the window (under
    /// `1 - 2 × OVERSCROLL_SHARE` of it) is locked centred.
    pub fn clamp(&mut self, map: (u32, u32), view: (u32, u32)) {
        let vw = view.0 as f32 / self.zoom;
        let vh = view.1 as f32 / self.zoom;
        let fit = |pos: f32, map: f32, v: f32| {
            let pad = v * OVERSCROLL_SHARE;
            let (lo, hi) = (-pad, map - v + pad);
            if lo > hi { (map - v) / 2.0 } else { pos.clamp(lo, hi) }
        };
        self.x = fit(self.x, map.0 as f32, vw);
        self.y = fit(self.y, map.1 as f32, vh);
    }

    /// Centre the map on each axis where the whole map fits the view **[eng]** (R44: at the wide
    /// zoom-out floor the level is smaller than the window; a jump to a point should not leave it
    /// pushed against one side). Axes bigger than the view are left alone.
    pub fn centre_small_axes(&mut self, map: (u32, u32), view: (u32, u32)) {
        let (vw, vh) = (view.0 as f32 / self.zoom, view.1 as f32 / self.zoom);
        if map.0 as f32 <= vw {
            self.x = (map.0 as f32 - vw) / 2.0;
        }
        if map.1 as f32 <= vh {
            self.y = (map.1 as f32 - vh) / 2.0;
        }
    }

    /// Where the game itself puts the view (mission start, script camera): no black border past the map, as in the
    /// original, but the lowest strip may go up from under the hero bar, `tray` pixels high **[eng]**.
    pub fn keep_inside(&mut self, map: (u32, u32), view: (u32, u32), tray: f32) {
        let fit = |pos: f32, map: f32, v: f32, spare: f32| if map > v { pos.clamp(0.0, map - v + spare) } else { pos };
        self.x = fit(self.x, map.0 as f32, view.0 as f32 / self.zoom, 0.0);
        self.y = fit(self.y, map.1 as f32, view.1 as f32 / self.zoom, tray / self.zoom);
    }

    pub fn to_screen(&self, x: f32, y: f32) -> FPoint {
        FPoint::new(((x - self.x) * self.zoom).round(), ((y - self.y) * self.zoom).round())
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> FRect {
        let p = self.to_screen(x, y);
        FRect::new(p.x, p.y, (w * self.zoom).round(), (h * self.zoom).round())
    }

    pub fn center(&self, view: (u32, u32)) -> (f32, f32) {
        (self.x + view.0 as f32 / self.zoom / 2.0, self.y + view.1 as f32 / self.zoom / 2.0)
    }

    /// Scale of the rings and lines round characters
    /// **[eng]**: they follow the zoom in, but never shrink below [`MARKER_MIN_SCALE`] when
    /// zoomed out, so they stay readable from afar.
    pub fn marker_scale(&self) -> f32 {
        self.zoom.max(MARKER_MIN_SCALE)
    }

    /// Screen y of the centre of an icon `h` px high over the map point at screen y `y`, `lift` map px above it by its
    /// centre. Icons over the map keep their size at every zoom, their bottom edge its place over the head **[eng]**.
    pub fn icon_y(&self, y: f32, lift: f32, h: f32) -> f32 {
        y - (lift - h * 0.5) * self.zoom - h * 0.5
    }
}

/// Overscroll padding past each map edge, as a share of the window ([`Camera::clamp`]) **[eng]**.
pub const OVERSCROLL_SHARE: f32 = 0.35;

/// Smallest scale of screen-space markers ([`Camera::marker_scale`]) **[eng]**.
pub const MARKER_MIN_SCALE: f32 = 0.8;

#[derive(Debug, Clone, Copy)]
pub struct DrawOptions {
    pub overlay: bool,
    pub labels: bool,
    pub transparent_shadows: bool,
    pub alpha_fov: bool,
    pub color_palette: ColorPalette,
}

impl Default for DrawOptions {
    fn default() -> Self {
        Self {
            overlay: false,
            labels: false,
            transparent_shadows: true,
            alpha_fov: true,
            color_palette: ColorPalette::Standard,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Style {
    /// Map element / patch with FLIM flag `+0xa8` = 1: translucent (darkening) shadow.
    ElementSoft,
    /// Map element / patch with flag 0: plain keyed blit, shadow key drawn opaque in the level's
    /// shadow colour.
    ElementHard,
    /// Character: tint (unless in a lit zone), FACE masks, translucent shadow.
    Character,
    /// BOOM target: drawn like an element (`0x4a8300`), translucent shadow, no tint or mask; the flag `+0xa8` is 1 for all
    /// of them [bin + data].
    Target,
}

/// Per-sprite data the drawing needs that [`Scene`] does not carry directly.
#[derive(Debug, Clone, Copy)]
struct SpriteInfo {
    style: Style,
    layer: u16,
    /// Outline colour for the silhouette option (`+0x94`).
    outline: u16,
    /// A hostile soldier: gets the occluded-enemy outline ([`SceneRenderer::occluded_outlines`]).
    enemy: bool,
}

/// Texture cache key: frame, style, tint, and shadow/lighting flags; masked frames also carry
/// their map position and outline toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FrameKey {
    original_group: bool,
    frame: u32,
    style: Style,
    tinted: bool,
    transparent_shadows: bool,
    stronger_shadows: bool,
    blipped: bool,
    lighting: bool,
    /// (x, y, layer, outline, outlines_enabled) of a masked placement; `None` when no mask applies.
    masked: Option<(i32, i32, u16, u16, bool)>,
}

impl FrameKey {
    fn frame_unmasked(self) -> Self {
        Self { masked: None, ..self }
    }
}

#[derive(Clone, Copy)]
struct PrepEnv {
    mode: u32,
    remade_on: bool,
    linear: bool,
}

/// CPU-prepared RGBA buffers ready to be uploaded as SDL textures on the render thread.
struct PreparedFrame {
    w: u32,
    h: u32,
    color: Option<Vec<u8>>,
    shadow: Option<((u32, u32), Vec<u8>)>,
}

// Derive padding from the validated texture size, including on cache hits.
fn character_margin(src: FRect, width: i32) -> i32 {
    if src.w > 4. * width as f32 { crate::hdcharacters::MARGIN as i32 } else { 0 }
}

impl PreparedFrame {
    fn bytes(&self) -> usize {
        self.color.as_ref().map_or(0, Vec::len) + self.shadow.as_ref().map_or(0, |(_, v)| v.len())
    }
}

/// Pure-CPU pixel preparation for a frame (tint, masks, RGBA conversion, edge softening, smooth shadow).
fn prepare_frame_pixels<const SCALE: i32>(
    env: PrepEnv,
    key: FrameKey,
    masks: &[&DecodedMask],
    calm_water: Option<&[u8]>,
    (w, h, mut px): (u32, u32, Vec<u16>),
) -> Option<PreparedFrame> {
    if w == 0 || h == 0 {
        return None;
    }
    let mended = env.remade_on && key.style != Style::Character && remade::moving::has(key.frame);
    let lighting = key.lighting;
    if key.tinted
        && let Some(t) = occlusion::tint_for_mode(env.mode)
    {
        px.iter_mut().for_each(|c| *c = occlusion::tint_pixel(*c, t));
    } else if mended && remade::moving::by_day(key.frame) {
        px.iter_mut().for_each(|c| *c = remade::moving::dimmed(*c, env.mode));
    }
    if let Some((fx, fy, _, outline, outlines_enabled)) = key.masked {
        let col = outlines_enabled.then_some(outline);
        for m in masks {
            occlusion::apply_mask_scaled::<SCALE>(&mut px, w as i32, h as i32, fx, fy, m, col);
        }
    }
    let banner = mended && remade::moving::has_wall(key.frame);
    let soft = lighting && key.transparent_shadows && (key.style != Style::ElementHard || banner);
    let hard_shadow = (lighting && !soft).then(|| occlusion::shadow_color(env.mode));
    let mut rgba = Vec::with_capacity(px.len() * 4);
    let shade = ((occlusion::shadow_factor(env.mode, key.blipped) * 255 + 128) / 256) as u8;
    let shade = if key.stronger_shadows {
        (u32::from(shade) * u32::from(STRONGER_SHADOW_MOD) / 152) as u8
    } else {
        shade
    };
    let any_shadow = soft && px.contains(&KEY_SHADOW);
    let will_smooth_shadow = any_shadow && env.remade_on && env.linear && (key.style == Style::Character || banner);
    let build_raw_shadow = any_shadow && !will_smooth_shadow;
    let mut shadow = Vec::with_capacity(if build_raw_shadow { px.len() * 4 } else { 0 });
    for &c in &px {
        let out = match (c, hard_shadow) {
            (KEY_SHADOW, Some(sc)) => {
                let [r, g, b] = rgb565_to_rgb888(sc);
                [r, g, b, 255]
            }
            (KEY_SHADOW, None) if soft => [0, 0, 0, 0],
            _ => sprite_pixel_rgba(c),
        };
        rgba.extend_from_slice(&out);
        if build_raw_shadow {
            let s = if c == KEY_SHADOW { shade } else { 255 };
            shadow.extend_from_slice(&[s, s, s, 255]);
        }
    }
    if env.remade_on
        && matches!(key.style, Style::ElementSoft | Style::ElementHard)
        && remade::is_checkered(&px, w as usize, SCALE as usize)
    {
        remade::smooth_checker(&mut rgba, w as usize, SCALE as usize);
    }
    if let Some(calm) = calm_water.filter(|c| c.len() == rgba.len()) {
        rgba.copy_from_slice(calm);
    }
    let any_color = rgba.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    if any_color && env.linear {
        if SCALE == 4 && key.style == Style::Character {
            characters::filter_four_x(&mut rgba, w as usize);
        }
        bleed_transparent_rgb(&mut rgba, w, h);
        if SCALE == 2 && (matches!(key.style, Style::Character | Style::Target) || mended) {
            characters::soften_edges(&mut rgba, &mut shadow, w as usize);
        }
    }
    let mut shadow_size = (w, h);
    if will_smooth_shadow {
        let k = (2 / SCALE as usize).max(1);
        shadow = characters::smooth_shadow(&px, w as usize, k, shade);
        shadow_size = (w * k as u32, h * k as u32);
    }
    Some(PreparedFrame {
        w,
        h,
        color: any_color.then_some(rgba),
        shadow: any_shadow.then_some((shadow_size, shadow)),
    })
}

/// Colour texture plus an optional multiply (`BlendMode::Mod`) texture for translucent shadows.
struct FrameTex<'tc> {
    src: FRect,
    color: Option<Texture<'tc>>,
    shadow: Option<Texture<'tc>>,
}

struct BackdropTile<'tc> {
    world: FRect,
    /// Made when it is first wanted ([`SceneRenderer::prepare_tiles`]).
    tex: Option<Texture<'tc>>,
}

/// Masked frames are cached by position; past this many entries the ones not drawn for
/// [`MASKED_KEEP_FRAMES`] frames are dropped (all of them only if that is not enough).
const MASKED_CACHE_LIMIT: usize = 2048;
const MASKED_KEEP_FRAMES: u64 = 120;

/// FxHash-style multiplicative hasher for the renderer's small integer keys **[eng]**: the frame
/// caches are probed once or twice per drawn sprite per frame, where SipHash showed up in profiles.
#[derive(Default, Clone, Copy)]
struct FastHasher(u64);

impl FastHasher {
    #[inline]
    fn add(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for c in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            self.add(u64::from_le_bytes(b));
        }
    }
    #[inline]
    fn write_u8(&mut self, v: u8) {
        self.add(v as u64);
    }
    #[inline]
    fn write_u16(&mut self, v: u16) {
        self.add(v as u64);
    }
    #[inline]
    fn write_u32(&mut self, v: u32) {
        self.add(v as u64);
    }
    #[inline]
    fn write_u64(&mut self, v: u64) {
        self.add(v);
    }
    #[inline]
    fn write_usize(&mut self, v: usize) {
        self.add(v as u64);
    }
    #[inline]
    fn write_i32(&mut self, v: i32) {
        self.add(v as u32 as u64);
    }
    #[inline]
    fn write_isize(&mut self, v: isize) {
        self.add(v as u64);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHasher>>;

/// A sprite to draw this frame: (sprite index, placement, frame width, height, screen rect).
type DrawItem = (usize, Placement, i32, i32, FRect);

/// A character who gets an outline if scenery hides him: place in the draw order, FACE masks over him, outline colour.
struct Veiled {
    order: usize,
    at: Placement,
    masks: Vec<usize>,
    colour: u16,
    /// A hero's own uncut picture, to be seen through what hides him.
    ghost: Option<FrameKey>,
}

/// Opacity of a hidden hero's picture over what hides him **[eng]**.
const VEILED_HERO_ALPHA: u8 = 190;
/// Opacity of the outline of a hidden enemy, when there are few of them **[eng]**.
const HIDDEN_ENEMY_ALPHA: usize = 190;

/// Bank frames of the discs over what can be shot at.
const BOW_TARGET: std::ops::RangeInclusive<u32> = 6041..=6061;

/// Per-frame buffers kept between frames so drawing does not allocate.
#[derive(Default)]
struct Scratch {
    baked: Vec<usize>,
    sorted: Vec<(usize, DrawItem)>,
    rest: Vec<(usize, DrawItem)>,
    near: Vec<(usize, Placement)>,
    masks: Vec<usize>,
    veiled: Vec<Veiled>,
    scenery: Vec<(usize, Placement)>,
    /// Targets for the bow.
    marks: Vec<(FrameKey, Placement, FRect)>,
}

/// Optional higher-contrast shadow modulate value (~45 % brightness, 55 % shadow vs original 40 %) **[eng]**.
pub const STRONGER_SHADOW_MOD: u8 = 115;

/// The renderer's own texture format: the first it lists (the software renderer lists its target
/// surface's format first). The creator's default format when SDL gives none.
fn preferred_format<C>(creator: &TextureCreator<C>) -> PixelFormat {
    use sdl3::sys::properties::SDL_GetPointerProperty;
    use sdl3::sys::render::{SDL_GetRendererProperties, SDL_PROP_RENDERER_TEXTURE_FORMATS_POINTER};
    // SAFETY: plain FFI queries on a live renderer; SDL documents the property as a
    // `SDL_PIXELFORMAT_UNKNOWN`-terminated array owned by the renderer.
    let first = unsafe {
        let p = SDL_GetPointerProperty(SDL_GetRendererProperties(creator.raw()), SDL_PROP_RENDERER_TEXTURE_FORMATS_POINTER, std::ptr::null_mut())
            as *const sdl3::sys::pixels::SDL_PixelFormat;
        if p.is_null() { None } else { Some(*p) }
    };
    first
        .filter(|f| *f != sdl3::sys::pixels::SDL_PIXELFORMAT_UNKNOWN)
        // SAFETY: a format value SDL itself listed.
        .map(|f| unsafe { PixelFormat::from_ll(f) })
        .unwrap_or_else(|| creator.default_pixel_format())
}

fn backdrop_tiles<'tc>(img: &Image565) -> Vec<BackdropTile<'tc>> {
    let mut tiles = Vec::new();
    for ty in (0..img.height).step_by(TILE as usize) {
        for tx in (0..img.width).step_by(TILE as usize) {
            let (w, h) = (TILE.min(img.width - tx), TILE.min(img.height - ty));
            tiles.push(BackdropTile { world: FRect::new(tx as f32, ty as f32, w as f32, h as f32), tex: None });
        }
    }
    tiles
}

fn backdrop_texture<'tc, C>(creator: &'tc TextureCreator<C>, img: &Image565, world: FRect, filter: ScaleMode) -> Result<Texture<'tc>> {
    let (tx, ty, w, h) = (world.x as u32, world.y as u32, world.w as u32, world.h as u32);
    let bw = w + 2;
    let bh = h + 2;
    // A one-pixel filtering border samples the neighbouring tile, or
    // repeats the outermost pixel at the edge of the map. Copy whole
    // interior rows instead of clamping and packing every pixel.
    let mut pixels = Vec::with_capacity((bw * bh) as usize);
    let left = tx.saturating_sub(1) as usize;
    let right = (tx + w).min(img.width - 1) as usize;
    for oy in 0..bh {
        let sy = (ty + oy).saturating_sub(1).min(img.height - 1);
        let row = &img.pixels[(sy * img.width) as usize..];
        pixels.push(row[left]);
        pixels.extend_from_slice(&row[tx as usize..(tx + w) as usize]);
        pixels.push(row[right]);
    }
    #[cfg(target_endian = "big")]
    pixels.iter_mut().for_each(|p| *p = p.to_le());
    let bytes = bytemuck::cast_slice_mut(&mut pixels);
    let fmt = preferred_format(creator);
    let mut tex = if fmt.bytes_per_pixel() == 4 && !fmt.is_10bit() && !fmt.is_fourcc() && !fmt.is_indexed() {
        // Stored in the target's own 32-bit format, converted by SDL exactly as it would
        // convert RGB565 itself: a GPU renderer has no 565 textures and expands on upload
        // anyway, and the software renderer then scales straight into its surface instead
        // of converting the visible part of every tile to an intermediate every frame.
        let surf = Surface::from_data(bytes, bw, bh, bw * 2, PixelFormat::RGB565)?.convert_format(fmt)?;
        let mut tex = creator.create_texture_static(fmt, bw, bh)?;
        let pitch = surf.pitch() as usize;
        surf.with_lock(|px| tex.update(None, px, pitch))?;
        profile::texture((bw * bh * 4) as usize);
        tex.set_blend_mode(BlendMode::None);
        tex
    } else {
        let mut tex = creator.create_texture_static(PixelFormat::RGB565, bw, bh)?;
        tex.update(None, bytes, (bw * 2) as usize)?;
        profile::texture(bytes.len());
        tex
    };
    tex.set_scale_mode(filter);
    Ok(tex)
}

/// Copy nearest non-transparent neighbor RGB into `a == 0` pixels (keeping `a = 0`) so GPU
/// bilinear filtering never interpolates toward black around sprite silhouettes.
fn bleed_transparent_rgb(rgba: &mut [u8], w: u32, h: u32) {
    let (wu, hu) = (w as usize, h as usize);
    if wu == 0 || hu == 0 {
        return;
    }
    let px = rgba.as_chunks_mut::<4>().0;
    // Per-row opaque [min_x, max_x] span; rows with no opaque pixels have min_x == wu.
    // Only a == 0 pixels' RGB is written, and only a != 0 pixels' RGB is read, so we work in place.
    let mut spans = Vec::with_capacity(hu);
    let mut any_transparent = false;
    let mut any_opaque = false;
    for row in px.chunks_exact(wu) {
        let first = row.iter().position(|p| p[3] != 0);
        if let Some(lo) = first {
            let hi = row.iter().rposition(|p| p[3] != 0).unwrap();
            any_opaque = true;
            if lo > 0 || hi + 1 < wu || row[lo..=hi].iter().any(|p| p[3] == 0) {
                any_transparent = true;
            }
            spans.push((lo, hi));
        } else {
            any_transparent = true;
            spans.push((wu, 0));
        }
    }
    if !any_transparent || !any_opaque {
        return;
    }
    #[inline(always)]
    fn add(sum: &mut [u32; 3], count: &mut u32, p: [u8; 4]) {
        if p[3] != 0 {
            sum[0] += u32::from(p[0]);
            sum[1] += u32::from(p[1]);
            sum[2] += u32::from(p[2]);
            *count += 1;
        }
    }
    const CARDINAL: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
    const DIAGONAL: [(i32, i32); 4] = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
    let (wi, hi_i) = (w as i32, h as i32);
    let border = |px: &mut [[u8; 4]], x: usize, y: usize| {
        let idx = y * wu + x;
        if px[idx][3] != 0 {
            return;
        }
        let (xi, yi) = (x as i32, y as i32);
        let mut sum = [0u32; 3];
        let mut count = 0u32;
        for &(dx, dy) in &CARDINAL {
            let (nx, ny) = (xi + dx, yi + dy);
            if nx >= 0 && nx < wi && ny >= 0 && ny < hi_i {
                add(&mut sum, &mut count, px[ny as usize * wu + nx as usize]);
            }
        }
        if count == 0 {
            for &(dx, dy) in &DIAGONAL {
                let (nx, ny) = (xi + dx, yi + dy);
                if nx >= 0 && nx < wi && ny >= 0 && ny < hi_i {
                    add(&mut sum, &mut count, px[ny as usize * wu + nx as usize]);
                }
            }
        }
        if count > 0 {
            px[idx][0] = (sum[0] / count) as u8;
            px[idx][1] = (sum[1] / count) as u8;
            px[idx][2] = (sum[2] / count) as u8;
        }
    };
    let row_span = |y: usize| -> Option<(usize, usize)> {
        let mut lo = wu;
        let mut hi = 0;
        for ny in y.saturating_sub(1)..=(y + 1).min(hu - 1) {
            let (a, b) = spans[ny];
            if a < wu {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        (lo < wu).then(|| (lo.saturating_sub(1), (hi + 1).min(wu - 1)))
    };
    if wu < 3 || hu < 3 {
        for y in 0..hu {
            let Some((x_lo, x_hi)) = row_span(y) else { continue };
            for x in x_lo..=x_hi {
                border(px, x, y);
            }
        }
        return;
    }
    if let Some((x_lo, x_hi)) = row_span(0) {
        for x in x_lo..=x_hi {
            border(px, x, 0);
        }
    }
    for y in 1..hu - 1 {
        let Some((x_lo, x_hi)) = row_span(y) else { continue };
        if x_lo == 0 {
            border(px, 0, y);
        }
        let row = y * wu;
        for x in x_lo.max(1)..=x_hi.min(wu - 2) {
            let idx = row + x;
            if px[idx][3] != 0 {
                continue;
            }
            let (l, r, u, d) = (px[idx - 1], px[idx + 1], px[idx - wu], px[idx + wu]);
            let mut sum = [0u32; 3];
            let mut count = 0u32;
            if (l[3] | r[3] | u[3] | d[3]) != 0 {
                add(&mut sum, &mut count, l);
                add(&mut sum, &mut count, r);
                add(&mut sum, &mut count, u);
                add(&mut sum, &mut count, d);
            } else {
                let (ul, ur, dl, dr) = (px[idx - wu - 1], px[idx - wu + 1], px[idx + wu - 1], px[idx + wu + 1]);
                if (ul[3] | ur[3] | dl[3] | dr[3]) == 0 {
                    continue;
                }
                add(&mut sum, &mut count, ul);
                add(&mut sum, &mut count, ur);
                add(&mut sum, &mut count, dl);
                add(&mut sum, &mut count, dr);
            }
            px[idx][0] = (sum[0] / count) as u8;
            px[idx][1] = (sum[1] / count) as u8;
            px[idx][2] = (sum[2] / count) as u8;
        }
        if x_hi == wu - 1 {
            border(px, wu - 1, y);
        }
    }
    if let Some((x_lo, x_hi)) = row_span(hu - 1) {
        for x in x_lo..=x_hi {
            border(px, x, hu - 1);
        }
    }
}

/// Called right after a character is drawn, with his sprite.
type After<'a, T> = dyn FnMut(&mut Canvas<T>, usize) -> Result<()> + 'a;

#[derive(Default)]
struct MarkArt<'tc> {
    /// Frames of a splash on water.
    splash: Vec<(f32, f32, Texture<'tc>)>,
    /// The cross on a spot to hold, and Little John's ghost.
    cross: Option<(f32, f32, Texture<'tc>)>,
    ghost: Option<(f32, f32, Texture<'tc>)>,
}

pub struct SceneRenderer<'tc, C> {
    creator: &'tc TextureCreator<C>,
    bank: &'tc SpriteBank,
    backdrop_size: (u32, u32),
    filter: ScaleMode,
    tiles: Vec<BackdropTile<'tc>>,
    /// Backdrop file the scene loaded (finds its HD pack).
    backdrop_path: PathBuf,
    /// "HD backgrounds" option [eng]: the loaded pack, if on and one exists for this backdrop.
    hd: Option<hd::HdBackdrop<'tc>>,
    /// The option's last requested state (a missing pack is not looked up again until it changes).
    hd_requested: bool,
    hd_characters: Option<characters::Cache<'tc>>,
    pack_reader: crate::hdcharacters::PackReader,
    mended_root: Option<Option<PathBuf>>,
    frame_prep: Option<characters::FramePrep>,
    remade: Option<remade::Remade<'tc>>,
    frames: FastMap<FrameKey, FrameTex<'tc>>,
    /// Masked frames with the draw count they were last drawn at and the masks cut out of them: a
    /// patch can swap those while the character stands still.
    masked: FastMap<FrameKey, (FrameTex<'tc>, u64, Vec<usize>)>,
    info: Vec<SpriteInfo>,
    places: Vec<Option<crate::draw_order::Place>>,
    /// What lies among the characters: the original's pictures, and the new ones.
    marks: [MarkArt<'tc>; 2],
    masks: Vec<Option<DecodedMask>>,
    /// Grid over the level's FACE masks (`masks_hiding` per character without scanning them all).
    mask_index: MaskIndex,
    /// Frames drawn so far (masked-cache ageing).
    draws: u64,
    /// Share of the current tick that has passed, for scenery drawn between its pictures ([`motion`]) **[eng]**.
    pub scenery_fraction: f32,
    scratch: Scratch,
    mode: u32,
    /// Draw hidden parts of characters as a silhouette outline (`FUN_005bc3c0`) instead of
    /// clearing them. In the game this is an option (`FUN_00546050()+0x17`, default 0).
    pub outlines: bool,
    pub occlusion: bool,
    pub lighting: bool,
    pub transparent_shadows: bool,
    pub stronger_shadows: bool,
    /// Readability aid **[eng]**: a hero or an enemy soldier mostly hidden behind scenery (FACE masks, or map
    /// elements drawn over him such as the 50 %-dithered animated tree canopies) gets a thick
    /// outline of his whole silhouette in his outline colour, drawn over everything; a hero himself
    /// also shows through. Game.exe
    /// draws him exactly as hidden (the canopy's checker leaves him a ghost), so this is off
    /// unless the player's "Display outlines" option is on (`MenuSettings::display_outlines`).
    pub occluded_outlines: bool,
    /// Gameplay colour palette for character outlines and overlays **[eng]**.
    pub color_palette: ColorPalette,
    /// Replace blinking boost-spot ghosts with a steady indicator **[eng]**.
    pub reduced_flashes: bool,
    pub highlights: crate::highlight::Highlights,
    /// Opaque-body bitmaps of bank frames (occlusion coverage), built on demand.
    bodies: HashMap<u32, Rc<Body>>,
    /// Occluded-enemy outline textures by (frame, ring width, colour).
    rings: HashMap<(u32, u8, u16), Option<RingTex<'tc>>>,
    /// Occluded-enemy test results by the enemy's (frame, x, y), with the FACE masks and the
    /// scenery over him (frame, x, y) they were computed for.
    hidden: FastMap<(u32, i32, i32), HiddenEntry>,
}

/// Opaque pixels (neither transparent key nor shadow) of a bank frame.
struct Body {
    w: i32,
    h: i32,
    bits: Vec<bool>,
}

impl Body {
    fn from_565(w: u32, h: u32, px: &[u16]) -> Body {
        let bits = px.iter().map(|&c| !is_clear(c)).collect();
        Body { w: w as i32, h: h as i32, bits }
    }

    fn at(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h && self.bits[(y * self.w + x) as usize]
    }
}

fn is_clear(c: u16) -> bool {
    c == crate::formats::KEY_TRANSPARENT || c == crate::formats::KEY_TRANSPARENT_ALT || c == KEY_SHADOW
}

/// Outline of `body` as `FUN_005bb850` paints it: two pixels left and right of every run of a row, in
/// `colour` [bin]. The image is 2 pixels larger than the frame on each side.
fn glow_rgba(body: &Body, colour: [u8; 3]) -> (u32, u32, Vec<u8>) {
    let (w, h) = (body.w + 4, body.h + 4);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..body.h {
        for x in -2..body.w + 2 {
            if !body.at(x, y) && [-2, -1, 1, 2].iter().any(|d| body.at(x + d, y)) {
                let i = (((y + 2) * w + x + 2) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
            }
        }
    }
    (w as u32, h as u32, rgba)
}

/// An occluded-enemy outline texture, `pad` pixels larger than the frame on every side.
struct RingTex<'tc> {
    pad: i32,
    w: u32,
    h: u32,
    tex: Texture<'tc>,
}

type HiddenEntry = (Vec<usize>, Vec<(u32, i32, i32)>, bool);
const HIDDEN_CACHE_LIMIT: usize = 1024;

/// Share of an enemy's body that must be hidden before the occluded-enemy outline shows **[eng]**.
const OCCLUDED_SHARE: f32 = 0.4;
/// Bodies / ring textures kept before the caches are dropped.
const BODY_CACHE_LIMIT: usize = 1024;
const RING_CACHE_LIMIT: usize = 512;

/// Width in sprite pixels of the occluded-enemy outline at `zoom` **[eng]**: about 1.6–2 screen
/// pixels from the far zoom (0.4) to 2×.
pub fn ring_width(zoom: f32) -> u8 {
    (1.6 / zoom.max(0.05)).round().clamp(1.0, 4.0) as u8
}

/// RGBA of the occluded-enemy outline of `body`: pixels outside the body within `r` of it in
/// `colour`, then one more pixel of dark edge for contrast on any ground **[eng]**. The image is
/// `r + 1` pixels larger than the frame on each side; returns `(width, height, rgba)`.
fn ring_rgba(body: &Body, r: i32, colour: [u8; 3]) -> (u32, u32, Vec<u8>) {
    let pad = r + 1;
    let (w, h) = (body.w + 2 * pad, body.h + 2 * pad);
    // Smallest squared distance to the body, only near its edge pixels.
    let mut d2 = vec![i32::MAX; (w * h) as usize];
    let reach = pad;
    for y in 0..body.h {
        for x in 0..body.w {
            if !body.at(x, y) {
                continue;
            }
            let edge = !body.at(x - 1, y) || !body.at(x + 1, y) || !body.at(x, y - 1) || !body.at(x, y + 1);
            if !edge {
                continue;
            }
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (ox, oy) = (x + dx, y + dy);
                    if body.at(ox, oy) {
                        continue;
                    }
                    let i = ((oy + pad) * w + ox + pad) as usize;
                    d2[i] = d2[i].min(dx * dx + dy * dy);
                }
            }
        }
    }
    let core = r * r + r;
    let outer = pad * pad + pad;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (i, &d) in d2.iter().enumerate() {
        let px = if d <= core {
            [colour[0], colour[1], colour[2], 235]
        } else if d <= outer {
            [0, 0, 0, 150]
        } else {
            continue;
        };
        rgba[i * 4..i * 4 + 4].copy_from_slice(&px);
    }
    (w as u32, h as u32, rgba)
}

/// Share of the body of `enemy` (placed at `at`) hidden by FACE `masks` or by the opaque pixels
/// of `over` (bodies drawn after it, each at its placement), sampled every other pixel. A sample
/// counts as hidden when it or its right neighbour is covered, so the 50 % checker of the
/// animated canopies (frames 8793-9057, every other leaf pixel clear) counts as fully hiding.
fn hidden_share(enemy: &Body, at: (i32, i32), masks: &[&DecodedMask], over: &[(&Body, (i32, i32))]) -> f32 {
    let (mut body, mut hidden) = (0u32, 0u32);
    for y in (0..enemy.h).step_by(2) {
        for x in (0..enemy.w).step_by(2) {
            if !enemy.at(x, y) {
                continue;
            }
            body += 1;
            let covered = |mx: i32, my: i32| {
                masks.iter().any(|m| {
                    let (bx, by) = (mx - m.x, my - m.y);
                    bx >= 0 && by >= 0 && bx < m.w && by < m.h && m.bit(bx, by)
                }) || over.iter().any(|(b, p)| b.at(mx - p.0, my - p.1))
            };
            let (mx, my) = (at.0 + x, at.1 + y);
            if covered(mx, my) || covered(mx + 1, my) {
                hidden += 1;
            }
        }
    }
    if body == 0 { 0.0 } else { hidden as f32 / body as f32 }
}

impl<'tc, C> SceneRenderer<'tc, C> {
    pub fn new(creator: &'tc TextureCreator<C>, bank: &'tc SpriteBank, scene: &Scene) -> Result<Self> {
        Self::with_filter(creator, bank, scene, ScaleMode::Linear)
    }

    /// After `Scene::add_hero`.
    pub fn sprite_added(&mut self, scene: &Scene) {
        self.info = sprite_infos(scene);
        self.places = crate::draw_order::places(scene);
    }

    fn with_filter(
        creator: &'tc TextureCreator<C>,
        bank: &'tc SpriteBank,
        scene: &Scene,
        filter: ScaleMode,
    ) -> Result<Self> {
        let tiles = backdrop_tiles(&scene.backdrop);
        let masks = scene
            .level
            .masks
            .iter()
            .enumerate()
            .map(|(i, m)| DecodedMask::new(m).map_err(|e| eprintln!("warning: FACE mask {i}: {e:#}")).ok())
            .collect();
        Ok(SceneRenderer {
            creator,
            bank,
            backdrop_size: (scene.backdrop.width, scene.backdrop.height),
            filter,
            tiles,
            backdrop_path: scene.backdrop_path.clone(),
            hd: None,
            hd_requested: false,
            hd_characters: None,
            pack_reader: crate::hdcharacters::PackReader::default(),
            mended_root: None,
            frame_prep: None,
            remade: None,
            frames: FastMap::default(),
            masked: FastMap::default(),
            info: sprite_infos(scene),
            places: crate::draw_order::places(scene),
            marks: Default::default(),
            masks,
            mask_index: MaskIndex::new(&scene.level),
            draws: 0,
            scenery_fraction: 0.0,
            scratch: Scratch::default(),
            mode: scene.mission.mode,
            outlines: false,
            occlusion: true,
            lighting: true,
            transparent_shadows: true,
            stronger_shadows: false,
            occluded_outlines: false,
            color_palette: ColorPalette::Standard,
            reduced_flashes: false,
            highlights: Default::default(),
            bodies: HashMap::new(),
            rings: HashMap::new(),
            hidden: FastMap::default(),
        })
    }

    /// "HD backgrounds" **[eng]**: draw the backdrop from the AI-upscaled pack under `root`
    /// (`hdpack::default_root()` when `None`) wherever the camera zoom is above 1. Tiles load
    /// lazily as they come into view; without a pack (or with a stale one) the original stays.
    /// Returns a one-line status for logs.
    pub fn set_hd_backgrounds(&mut self, on: bool, root: Option<&Path>) -> String {
        self.hd_requested = on;
        self.set_hd_scenery(on, root);
        if !on {
            self.hd = None;
            return "HD backgrounds off".to_string();
        }
        if let Some(hd) = &self.hd {
            return format!("HD backgrounds on ({})", hd.pack.dir.display());
        }
        let Some(root) = root.map(Path::to_path_buf).or_else(crate::hdpack::default_root) else {
            return "HD backgrounds: no pack directory".to_string();
        };
        match crate::hdpack::HdPack::open(&root, &self.backdrop_path, self.backdrop_size.0, self.backdrop_size.1) {
            Ok(Some(pack)) => {
                let msg = format!(
                    "HD backgrounds: {} ({}/{} tiles, up to {:.0} MB of textures)",
                    pack.dir.display(),
                    pack.present(),
                    pack.tiles.len(),
                    pack.full_texture_bytes() as f64 / (1024.0 * 1024.0)
                );
                self.hd = Some(hd::HdBackdrop::new(pack, hd::max_texture_size(self.creator)));
                msg
            }
            Ok(None) => format!(
                "HD backgrounds: no pack for {} under {} (build one with rhhdpack)",
                crate::hdpack::source_key(&self.backdrop_path),
                root.display()
            ),
            Err(e) => format!("HD backgrounds: pack ignored: {e:#}"),
        }
    }

    pub fn hd_requested(&self) -> bool {
        self.hd_requested
    }

    pub fn preload_hd(&mut self) -> usize {
        let Some(hd) = &mut self.hd else { return 0 };
        (0..hd.pack.tiles.len()).for_each(|i| hd.request(i));
        hd.poll(self.creator, self.filter, 0, true)
    }

    pub fn hd_stats(&self) -> Option<(usize, usize, u64)> {
        self.hd.as_ref().map(|h| h.stats())
    }

    /// Number of HD cache entries and their colour and shadow texture payload in bytes.
    pub fn hd_frame_usage(&self) -> (usize, usize) {
        self.hd_characters.as_ref().map_or((0, 0), |c| (c.frames.len(), c.bytes))
    }

    pub fn cached_frames(&self) -> usize {
        self.frames.len() + self.masked.len() + self.hd_characters.as_ref().map_or(0, |c| c.frames.len())
    }

    #[cfg(test)]
    fn clear_frame_caches(&mut self) {
        self.frames.clear();
        if let Some(c) = &mut self.hd_characters {
            c.clear();
        }
        self.reset_frame_prep();
        self.masked.clear();
        self.hidden.clear();
        self.rings.clear();
    }

    fn body(&mut self, frame: u32) -> Option<Rc<Body>> {
        if let Some(b) = self.bodies.get(&frame) {
            return Some(b.clone());
        }
        let (w, h, px) = self.bank.decode_565(frame).ok()?;
        if self.bodies.len() > BODY_CACHE_LIMIT {
            self.bodies.clear();
        }
        let b = Rc::new(Body::from_565(w, h, &px));
        self.bodies.insert(frame, b.clone());
        Some(b)
    }

    /// Build the outline texture `key` = (frame, ring width, colour); width 0 is [`glow_rgba`]'s.
    fn add_ring(&mut self, key: (u32, u8, u16), body: &Body) {
        if self.rings.contains_key(&key) {
            return;
        }
        let colour = rgb565_to_rgb888(key.2);
        let (pad, (w, h, rgba)) = match key.1 {
            0 => (2, glow_rgba(body, colour)),
            r => (i32::from(r) + 1, ring_rgba(body, i32::from(r), colour)),
        };
        let tex = self.creator.create_texture_static(PixelFormat::RGBA32, w, h).ok().and_then(|mut t| {
            t.update(None, &rgba, (w * 4) as usize).ok()?;
            profile::texture(rgba.len());
            t.set_blend_mode(BlendMode::Blend);
            t.set_scale_mode(self.filter);
            Some(t)
        });
        self.rings.insert(key, tex.map(|tex| RingTex { pad, w, h, tex }));
    }

    /// The outline of sprite `i`. Its runs come from the frame before the FACE masks are cut out of it (`0x5bbbba`,
    /// `0x5bbc7d`): cover never hides it [bin].
    fn draw_outline<T: RenderTarget<Context = C>>(&mut self, canvas: &mut Canvas<T>, i: usize, p: &Placement, cam: &Camera, opacity: f32, colour: Option<u16>) -> Result<()> {
        let Some(colour) = colour.or_else(|| self.info.get(i).map(|x| self.color_palette.outline_rgb565(x.outline))) else { return Ok(()) };
        let Some(body) = self.body(p.bank_frame) else { return Ok(()) };
        let key = (p.bank_frame, 0, colour);
        if self.rings.len() > RING_CACHE_LIMIT {
            self.rings.clear();
        }
        self.add_ring(key, &body);
        if let Some(Some(ring)) = self.rings.get_mut(&key) {
            let dst = cam.rect((p.x - ring.pad) as f32, (p.y - ring.pad) as f32, ring.w as f32, ring.h as f32);
            ring.tex.set_alpha_mod((opacity * 255.0) as u8);
            canvas.copy(&ring.tex, None, dst).map_err(|e| anyhow!("{e}"))?;
            profile::copies(1);
        }
        Ok(())
    }

    /// The outlines of heroes, over all sprites (`0x4d12b5` → `FUN_004913f0`) [bin].
    fn draw_hero_outlines<T: RenderTarget<Context = C>>(&mut self, canvas: &mut Canvas<T>, scene: &Scene, cam: &Camera, tick: u64) -> Result<()> {
        for i in (0..scene.sprites.len()).filter(|&i| scene.sprites[i].kind == SpriteKind::Hero) {
            let Some(opacity) = self.highlights.outline(scene, i, tick) else { continue };
            let Some(p) = scene.sprite_placement_at(i, tick) else { continue };
            self.draw_outline(canvas, i, &p, cam, opacity, None)?;
        }
        Ok(())
    }

    /// The zones of [`crate::highlight::Highlights::fills`] painted `on` a sprite or the ground (`0x57d260` →
    /// `0x5eec00`) [bin].
    fn draw_fills<T: RenderTarget<Context = C>>(
        &self,
        canvas: &mut Canvas<T>,
        fills: &[crate::highlight::Fill],
        on: Option<usize>,
        cam: &Camera,
        (vw, vh): (u32, u32),
    ) -> Result<()> {
        for f in fills.iter().filter(|f| f.after.map(|a| a.0) == on) {
            let ring: Vec<FPoint> = f.poly.iter().map(|&(x, y)| cam.to_screen(f32::from(x), f32::from(y))).collect();
            let mut spans = Vec::new();
            collect_polygon_spans(&ring, &[], vw as i32, vh as i32, &mut spans);
            let [r, g, b, a] = f.colour;
            canvas.set_blend_mode(BlendMode::Blend);
            canvas.set_draw_color(Color::RGBA(r, g, b, a));
            canvas.fill_rects(&spans)?;
            canvas.set_blend_mode(BlendMode::None);
        }
        Ok(())
    }

    fn draw_occluded_outlines<T: RenderTarget<Context = C>>(
        &mut self,
        canvas: &mut Canvas<T>,
        cam: &Camera,
        veiled: &[Veiled],
        scenery: &[(usize, Placement)],
    ) -> Result<()> {
        let r = ring_width(cam.zoom);
        if self.rings.len() > RING_CACHE_LIMIT {
            self.rings.clear();
        }
        if self.hidden.len() > HIDDEN_CACHE_LIMIT {
            self.hidden.clear();
        }
        // One soldier stands out; the outlines of a whole troop would hide the scenery.
        let troop = veiled.iter().filter(|v| v.ghost.is_none()).count();
        let faint = (HIDDEN_ENEMY_ALPHA * 6 / troop.max(6)).max(HIDDEN_ENEMY_ALPHA / 2) as u8;
        for Veiled { order, at: p, masks, colour, ghost } in veiled {
            let Some(body) = self.body(p.bank_frame) else { continue };
            let (x0, y0, x1, y1) = (p.x, p.y, p.x + body.w, p.y + body.h);
            // The scenery drawn over him, as (frame, x, y): with his frame, place and masks it
            // decides the hidden share, which is only worked out again when one of them changes.
            let mut over_key = Vec::new();
            for (_, q) in scenery.iter().filter(|(o, _)| o > order) {
                let Some(info) = self.bank.frame(q.bank_frame) else { continue };
                let (qx1, qy1) = (q.x + info.width as i32, q.y + info.height as i32);
                if q.x < x1 && qx1 > x0 && q.y < y1 && qy1 > y0 {
                    over_key.push((q.bank_frame, q.x, q.y));
                }
            }
            let hkey = (p.bank_frame, p.x, p.y);
            let hidden = match self.hidden.get(&hkey) {
                Some((m, o, h)) if m == masks && *o == over_key => *h,
                _ => {
                    let over: Vec<(Rc<Body>, (i32, i32))> =
                        over_key.iter().filter_map(|&(f, x, y)| Some((self.body(f)?, (x, y)))).collect();
                    let face: Vec<&DecodedMask> = masks.iter().filter_map(|&i| self.masks.get(i)?.as_ref()).collect();
                    let over_refs: Vec<(&Body, (i32, i32))> = over.iter().map(|(b, at)| (b.as_ref(), *at)).collect();
                    let h = hidden_share(&body, (p.x, p.y), &face, &over_refs) >= OCCLUDED_SHARE;
                    self.hidden.insert(hkey, (masks.clone(), over_key, h));
                    h
                }
            };
            if !hidden {
                continue;
            }
            if let Some(key) = *ghost {
                let hd = self.prepare_hd_character(key, &[], cam.zoom);
                if !hd && !self.frames.contains_key(&key) {
                    let Some(tex) = self.build(key, &[]) else { continue };
                    self.frames.insert(key, tex);
                }
                let tex = if hd { self.hd_characters.as_mut().and_then(|c| c.frames.get_mut(&key)).map(|f| &mut f.0) } else { self.frames.get_mut(&key) };
                if let Some(FrameTex { src, color: Some(t), .. }) = tex {
                    t.set_alpha_mod(VEILED_HERO_ALPHA);
                    let pad = character_margin(*src, body.w);
                    let rect = cam.rect((p.x - pad) as f32, (p.y - pad) as f32, (body.w + pad * 2) as f32, (body.h + pad * 2) as f32);
                    let drawn = canvas.copy(t, Some(*src), rect);
                    t.set_alpha_mod(255);
                    drawn.map_err(|e| anyhow!("{e}"))?;
                    profile::copies(1);
                }
            }
            let key = (p.bank_frame, r, *colour);
            self.add_ring(key, &body);
            if let Some(Some(ring)) = self.rings.get_mut(&key) {
                let dst = cam.rect((p.x - ring.pad) as f32, (p.y - ring.pad) as f32, ring.w as f32, ring.h as f32);
                ring.tex.set_alpha_mod(if ghost.is_some() { 255 } else { faint });
                let drawn = canvas.copy(&ring.tex, None, dst);
                ring.tex.set_alpha_mod(255);
                drawn.map_err(|e| anyhow!("{e}"))?;
                profile::copies(1);
            }
        }
        Ok(())
    }

    fn prep_env(&self) -> PrepEnv {
        PrepEnv {
            mode: self.mode,
            remade_on: self.remade.is_some(),
            linear: self.filter == ScaleMode::Linear,
        }
    }

    /// Whether the frame is an animal, flag, cart, sign or the like, whose looks are mended.
    fn is_mended(&self, key: FrameKey) -> bool {
        self.remade.is_some() && key.style != Style::Character && remade::moving::has(key.frame)
    }

    fn build(&mut self, key: FrameKey, masks: &[usize]) -> Option<FrameTex<'tc>> {
        if key.masked.is_none()
            && masks.is_empty()
            && self.remade.as_ref().is_none_or(|r| r.calm_water(key.frame).is_none())
            && let Some(characters::PrepOut::BasePrepared(opt)) = self
                .frame_prep
                .as_ref()
                .and_then(|p| p.take_or_wait(characters::PrepJob::BasePrepared(key)))
        {
            return opt.and_then(|prep| self.upload_prepared(prep));
        }
        let mended = self.is_mended(key);
        if mended {
            let root = self.mended_root.get_or_insert_with(crate::hdpack::default_root).clone();
            if let Some(root) = root.as_deref()
                && let Some(mut frame) = remade::moving::doubled_with(&mut self.pack_reader, root, self.bank, key.frame)
            {
                remade::moving::free_shadow(key.frame, frame.0 as usize, &mut frame.2);
                return self.upload_frame::<2>(key, masks, frame);
            }
        }
        let mut frame = self.bank.decode_565(key.frame).map_err(|e| eprintln!("warning: frame {}: {e:#}", key.frame)).ok()?;
        if mended {
            remade::moving::free_shadow(key.frame, frame.0 as usize, &mut frame.2);
        }
        self.upload_frame::<1>(key, masks, frame)
    }

    fn upload_prepared(&self, prep: PreparedFrame) -> Option<FrameTex<'tc>> {
        let upload = |bytes: &[u8], (w, h): (u32, u32), mode: BlendMode| -> Option<Texture<'tc>> {
            let mut t = self.creator.create_texture_static(PixelFormat::RGBA32, w, h).ok()?;
            t.update(None, bytes, (w * 4) as usize).ok()?;
            profile::texture(bytes.len());
            t.set_blend_mode(mode);
            t.set_scale_mode(self.filter);
            Some(t)
        };
        Some(FrameTex {
            src: FRect::new(0.0, 0.0, prep.w as f32, prep.h as f32),
            color: match prep.color {
                Some(rgba) => Some(upload(&rgba, (prep.w, prep.h), BlendMode::Blend)?),
                None => None,
            },
            shadow: match prep.shadow {
                Some((size, sh)) => Some(upload(&sh, size, BlendMode::Mod)?),
                None => None,
            },
        })
    }

    fn upload_frame<const SCALE: i32>(
        &self, key: FrameKey, masks: &[usize], frame: (u32, u32, Vec<u16>),
    ) -> Option<FrameTex<'tc>> {
        let mask_refs: Vec<&DecodedMask> = if key.masked.is_some() {
            masks.iter().filter_map(|&i| self.masks.get(i)?.as_ref()).collect()
        } else {
            Vec::new()
        };
        let calm = self.remade.as_ref().and_then(|r| r.calm_water(key.frame));
        let prep = prepare_frame_pixels::<SCALE>(self.prep_env(), key, &mask_refs, calm, frame)?;
        self.upload_prepared(prep)
    }

    /// Take the art of what lies among the characters from `DEFAULT.RES`: the splashes, whose blit `0x623f10` uses a
    /// pixel's own blue as its opacity, and the marks on the ground [bin].
    pub fn set_mark_art(&mut self, res: &crate::formats::sres::ResArchive) -> Result<()> {
        let (creator, filter) = (self.creator, self.filter);
        for new in [false, true] {
            let load = |id: u32, frame: usize, alpha: &dyn Fn(&[u8; 4]) -> u8| -> Result<_> {
                let Some(im) = res.picc(id).and_then(|f| f.get(frame)) else { return Ok(None) };
                let (w, h) = (u32::from(im.width), u32::from(im.height));
                let new = new && crate::ui::icons::has(id, frame as u8, w, h);
                let mut rgba = match crate::ui::icons::pixels(id, frame as u8).filter(|_| new) {
                    Some(px) => px,
                    None => im.decode_rgba()?,
                };
                for px in rgba.as_chunks_mut::<4>().0 {
                    // A new picture has its own soft edge, and a new splash its opacity.
                    px[3] = match (new, px[3]) {
                        (true, a) if id == crate::scene::SPLASH_PICC => a,
                        (true, a) => (u16::from(a.saturating_sub(110)) * 255 / 145 * u16::from(alpha(px)) / 255) as u8,
                        (false, 255) => alpha(px),
                        _ => 0,
                    };
                }
                let k = if new { 2 } else { 1 };
                let mut tex = creator.create_texture_static(PixelFormat::RGBA32, k * w, k * h)?;
                tex.update(None, &rgba, (k * w) as usize * 4)?;
                tex.set_blend_mode(BlendMode::Blend);
                tex.set_scale_mode(if new { ScaleMode::Linear } else { filter });
                Ok(Some((w as f32, h as f32, tex)))
            };
            let frames = res.picc(crate::scene::SPLASH_PICC).map_or(0, |f| f.len());
            let splash = (0..frames).filter_map(|i| load(crate::scene::SPLASH_PICC, i, &|px| px[2] & 0xf8).transpose());
            self.marks[usize::from(new)] = MarkArt {
                splash: splash.collect::<Result<_>>()?,
                cross: load(CROSS_PICC, 0, &|_| 255)?,
                ghost: load(GHOST_PICC, GHOST_FRAME, &|_| GHOST_ALPHA)?,
            };
        }
        Ok(())
    }

    fn draw_mark<T: RenderTarget<Context = C>>(&self, canvas: &mut Canvas<T>, cam: &Camera, at: (f32, f32), mark: Mark) -> Result<()> {
        let marks = &self.marks[usize::from(self.remade.is_some())];
        let art = match mark {
            Mark::Splash(frame) => marks.splash.get(frame),
            Mark::Cross => marks.cross.as_ref(),
            Mark::Ghost => marks.ghost.as_ref(),
        };
        if let Some((w, h, tex)) = art {
            // The ghost stands on its point (`0x5c65c8`), the others are centred on it (`0x5c64f5`) [bin].
            let up = if mark == Mark::Ghost { *h } else { h / 2.0 };
            canvas.copy(tex, None, cam.rect(at.0 - w / 2.0, at.1 - up, *w, *h)).map_err(|e| anyhow!("{e}"))?;
        }
        Ok(())
    }

    /// The sprites in draw order (baked patches, then by depth), then the outlines of the hidden.
    #[allow(clippy::too_many_arguments)]
    fn draw_sprites<T: RenderTarget<Context = C>>(
        &mut self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
        opts: DrawOptions,
        (vw, vh): (u32, u32),
        tiles_uploaded: bool,
        sc: &mut Scratch,
        after: &mut After<T>,
    ) -> Result<()> {
        let visible = |r: &FRect| r.x < vw as f32 && r.y < vh as f32 && r.x + r.w > 0.0 && r.y + r.h > 0.0;
        let (mx, my) = (vw as f32 * 0.5, vh as f32 * 0.5);
        let near_view = |r: &FRect| r.x < vw as f32 + mx && r.y < vh as f32 + my && r.x + r.w > -mx && r.y + r.h > -my;
        self.ensure_frame_prep();
        let tints = occlusion::tint_for_mode(self.mode).is_some();
        let remade_on = self.remade.is_some();
        // Open patches whose end frame Game.exe paints into the backdrop (`FUN_0054fc40(1)`, e.g.
        // a lowered drawbridge) are drawn first, under every sorted sprite.
        sc.baked.clear();
        sc.baked.extend(scene.world.patches.baked_sprites());
        let bank = self.bank;
        let highlights = &self.highlights;
        let mut fills = highlights.fills(scene);
        // Hidden sprites only here for the fills on them.
        let hosts: Vec<usize> = fills.iter().filter_map(|f| f.after.filter(|a| a.1 && scene.sprites[a.0].hidden)).map(|a| a.0).collect();
        let visible_sprite = |i| -> Option<DrawItem> {
            let s: &crate::scene::Sprite = &scene.sprites[i];
            if s.hidden && !hosts.contains(&i) && (s.kind != SpriteKind::Actor || highlights.outline(scene, i, tick).is_none()) || scene.scenery_off(i) {
                return None;
            }
            let p = scene.sprite_placement_at(i, tick)?;
            let info = bank.frame(p.bank_frame)?;
            let (fw, fh) = (i32::from(info.width), i32::from(info.height));
            let dst = cam.rect(p.x as f32, p.y as f32, fw as f32, fh as f32);
            visible(&dst).then_some((i, p, fw, fh, dst))
        };
        // Baked sprites first, in their own order (not sorted), then the visible sprites in the
        // original order.
        sc.sorted.clear();
        for &i in &sc.baked {
            if let Some(item) = visible_sprite(i) {
                sc.sorted.push((i, item));
            }
        }
        sc.rest.clear();
        sc.near.clear();
        for i in 0..self.info.len().min(scene.sprites.len()) {
            if sc.baked.contains(&i) {
                continue;
            }
            let s = &scene.sprites[i];
            if s.hidden && !hosts.contains(&i) && (s.kind != SpriteKind::Actor || highlights.outline(scene, i, tick).is_none()) || scene.scenery_off(i) {
                continue;
            }
            let Some(p) = scene.sprite_placement_at(i, tick) else { continue };
            let Some(info) = bank.frame(p.bank_frame) else { continue };
            let (fw, fh) = (i32::from(info.width), i32::from(info.height));
            let dst = cam.rect(p.x as f32, p.y as f32, fw as f32, fh as f32);
            if visible(&dst) {
                sc.rest.push((i, (i, p, fw, fh, dst)));
            } else if !s.hidden && near_view(&dst) {
                let st = self.info[i].style;
                if st == Style::Character || (remade_on && remade::moving::has(p.bank_frame)) {
                    sc.near.push((i, p));
                }
            }
        }
        crate::draw_order::sort(scene, &self.places, tick, &mut sc.rest);
        sc.sorted.append(&mut sc.rest);
        let transparent_shadows = self.transparent_shadows && opts.transparent_shadows;
        // Occluded-enemy outlines [eng]: enemies drawn (with their FACE masks and outline colour)
        // and the scenery drawn after them, in draw order.
        sc.veiled.clear();
        sc.scenery.clear();
        sc.marks.clear();
        fills.retain(|f| f.after.is_none_or(|(s, always)| always || !scene.sprites[s].hidden));
        // On the ground when its sprite is off the screen: some are a single pixel far from their zone.
        for f in &mut fills {
            f.after = f.after.filter(|&(s, _)| sc.sorted.iter().any(|&(i, _)| i == s));
        }
        // The other fills lie on the ground scenery, under everything that is sorted (`0x4d0c7a`, `0x4d116d`) [bin].
        let flat = |i: usize| sc.baked.contains(&i) || matches!(self.places.get(i), Some(Some(crate::draw_order::Place::Flat(_))));
        let ground = sc.sorted.iter().position(|&(i, _)| !flat(i)).unwrap_or(sc.sorted.len());
        if ground == sc.sorted.len() {
            self.draw_fills(canvas, &fills, None, cam, (vw, vh))?;
        }
        let mut last = None;
        // The marks between the characters, by depth (`0x4d11a7`), the rest on top (`0x4d1289`) [bin].
        let mut marks: Vec<_> = scene.splashes.iter().filter_map(|s| Some((s.depth, s.at, Mark::Splash(s.frame(tick)?)))).collect();
        marks.extend(highlights.held_spots(scene).into_iter().map(|p| (p.1 + 0.01, p, Mark::Cross)));
        // Ten ticks on, ten off (`0x5c68c8`) [bin]; steady when reduced_flashes is on [eng].
        marks.extend(highlights.boost.filter(|_| self.reduced_flashes || tick / 10 % 2 == 1).map(|p| (p.1 + 0.01, p, Mark::Ghost)));
        marks.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (order, &(_, (idx, p, fw, fh, dst))) in sc.sorted.iter().enumerate() {
            if last.is_some() {
                self.draw_fills(canvas, &fills, last, cam, (vw, vh))?;
            }
            last = Some(idx);
            if matches!(scene.sprites[idx].kind, SpriteKind::Hero | SpriteKind::Actor) && !marks.is_empty() {
                let depth = scene.depth_at(idx, tick);
                while let Some((_, at, mark)) = marks.pop_if(|m| m.0 <= depth) {
                    self.draw_mark(canvas, cam, at, mark)?;
                }
            }
            if order == ground {
                self.draw_fills(canvas, &fills, None, cam, (vw, vh))?;
            }
            if hosts.contains(&idx) {
                continue;
            }
            let outline = matches!(scene.sprites[idx].kind, SpriteKind::Actor | SpriteKind::Target).then(|| self.highlights.outline(scene, idx, tick)).flatten();
            // Only outlined: somebody in a house.
            if scene.sprites[idx].hidden {
                self.draw_outline(canvas, idx, &p, cam, outline.unwrap_or(1.0), None)?;
                continue;
            }
            // Sprites added after the renderer was built have no info: skip them.
            let Some(mut si) = self.info.get(idx).copied() else { continue };
            let s = &scene.sprites[idx];
            // Ordered heroes change layer on stairs/doors (workstream M): occlude with the current one.
            if let Some(m) = s.motion.as_deref() {
                si.layer = m.layer;
            }
            // A blipped NPC only swaps the sprite object (`FUN_005bd8b0` flips `+0x194`, `FUN_005b5de0` returns `+0x158`
            // instead of `+0x154`): the outline colour `actor+0x94` stays, so soldiers keep a red outline and civilians a
            // blue one behind cover [bin].
            let character = si.style == Style::Character;
            let mut motion = motion::Motion::sample(s, self.bank, tick, self.scenery_fraction, dst);
            sc.masks.clear();
            let mut tinted = false;
            let walk = character.then(|| s.walk_state(tick)).flatten();
            let group = walk.map_or(s.group, |w| w.group);
            if character {
                // Walkers: current feet; others: their placed position.
                let feet = walk.map_or(s.pos, |w| w.pos);
                let feet = (feet.0 as f32, feet.1 as f32);
                if let Some(at) = scene.airborne(idx, tick).filter(|_| self.occlusion) {
                    occlusion::masks_hiding_airborne(&scene.level, &scene.ai.prisms, (p.x, p.y, fw, fh), at, &mut sc.masks);
                    sc.masks.retain(|&i| scene.world.patches.is_mask_enabled(i));
                } else if self.occlusion {
                    self.mask_index.hiding(&scene.level, si.layer, (p.x, p.y, fw, fh), feet, &mut sc.masks);
                    sc.masks.retain(|&i| scene.world.patches.is_mask_enabled(i));
                }
                tinted = tints && self.lighting && !occlusion::in_lit_zone(&scene.level, self.mode, si.layer, feet);
            }
            let outline_color = self.color_palette.outline_rgb565(si.outline);
            // Where a pack lacks part of a movement, all of it stays the original: nobody changes his looks halfway.
            let original_group = character
                && self.hd_characters.as_ref().is_some_and(|cache| !cache.complete_group(&s.object().groups[group]));
            let key = FrameKey {
                original_group,
                frame: p.bank_frame,
                style: si.style,
                tinted,
                transparent_shadows,
                stronger_shadows: self.stronger_shadows,
                blipped: character && scene.is_blipped(idx),
                lighting: self.lighting,
                masked: (!sc.masks.is_empty()).then_some((p.x, p.y, si.layer, outline_color, self.outlines)),
            };
            // Of characters, only a hero under a leaf pile has a new picture: a pile like the one he lies in, which is
            // never cut off by what stands before it either.
            let drew_remade = (!character || sc.masks.is_empty() || remade::is_pile(p.bank_frame))
                && self.draw_remade(canvas, &p, cam, tick, motion::Way::of(s, tick, self.scenery_fraction))?;
            let tex = if drew_remade {
                None
            } else if self.prepare_hd_character(key, &sc.masks, cam.zoom) {
                Some(&self.hd_characters.as_ref().unwrap().frames[&key].0)
            } else if key.masked.is_some() {
                if self.masked.get(&key).is_none_or(|e| e.2 != sc.masks) {
                    let Some(tex) = self.build(key, &sc.masks) else { continue };
                    self.masked.insert(key, (tex, 0, sc.masks.clone()));
                }
                let e = self.masked.get_mut(&key).expect("inserted");
                e.1 = self.draws;
                Some(&e.0)
            } else {
                if !self.frames.contains_key(&key) {
                    let Some(tex) = self.build(key, &[]) else { continue };
                    self.frames.insert(key, tex);
                }
                Some(&self.frames[&key])
            };
            if character && let Some(tex) = tex {
                let pad = character_margin(tex.src, fw);
                if pad > 0 {
                    motion.dst = cam.rect((p.x - pad) as f32, (p.y - pad) as f32, (fw + pad * 2) as f32, (fh + pad * 2) as f32);
                }
            }
            // Shadow and colour pixels are disjoint, so the two passes equal the original single blit.
            let fade = motion.fade.filter(|_| tex.is_some());
            let [colour, shadow] = fade.map_or([1.; 2], |f| f.now);
            for (t, opacity) in tex.iter().flat_map(|x| [(&x.shadow, shadow), (&x.color, colour)]) {
                let Some(t) = t else { continue };
                motion.copy(canvas, t, opacity)?;
                profile::copies(1);
            }
            if !drew_remade && (character || self.is_mended(key)) {
                self.prefetch_movement(s, group, p.bank_frame, key, cam.zoom);
            }
            if let Some(fade) = fade {
                let key = FrameKey { frame: fade.next, ..key };
                if !self.frames.contains_key(&key)
                    && let Some(tex) = self.build(key, &[])
                {
                    self.frames.insert(key, tex);
                }
                let [colour, shadow] = fade.then;
                for (t, opacity) in self.frames.get(&key).iter().flat_map(|x| [(&x.shadow, shadow), (&x.color, colour)]) {
                    let Some(t) = t.as_ref().filter(|_| opacity > 0.) else { continue };
                    motion::quad(canvas, t, fade.dst, fade.corners, opacity)?;
                    profile::copies(1);
                }
            }
            self.draw_leaves_over_water(canvas, scene, &p, cam, tick)?;
            if let Some(opacity) = outline {
                self.draw_outline(canvas, idx, &p, cam, opacity, self.highlights.colour(scene, idx, tick))?;
            }
            if character {
                after(canvas, idx)?;
            }
            if self.occluded_outlines {
                // Who lies in ambush shows his portrait instead ([`state_icons`]).
                let hero = scene.sprites[idx].kind == SpriteKind::Hero && !scene.ambush_posture(idx) && !scene.contest_posture(idx);
                let enemy = si.enemy && !scene.is_blipped(idx) && scene.npc_state(idx) != Some(crate::actions::NpcState::Dead);
                if character && (hero || enemy) {
                    let ghost = hero.then_some(FrameKey { masked: None, ..key });
                    sc.veiled.push(Veiled { order, at: p, masks: sc.masks.clone(), colour: outline_color, ghost });
                } else if matches!(si.style, Style::ElementSoft | Style::ElementHard) && !sc.veiled.is_empty() {
                    sc.scenery.push((order, p));
                } else if BOW_TARGET.contains(&p.bank_frame) && !sc.veiled.is_empty() {
                    sc.marks.push((key, p, dst));
                }
            }
        }
        if last.is_some() {
            self.draw_fills(canvas, &fills, last, cam, (vw, vh))?;
        }
        while let Some((_, at, mark)) = marks.pop() {
            self.draw_mark(canvas, cam, at, mark)?;
        }
        if !sc.near.is_empty() && !tiles_uploaded && self.draws.is_multiple_of(2) {
            self.prefetch_near(scene, &sc.near, tick, transparent_shadows, cam.zoom);
        }
        if !sc.veiled.is_empty() {
            self.draw_occluded_outlines(canvas, cam, &sc.veiled, &sc.scenery)?;
            // The outlines must not hide what is to be shot at.
            for (key, p, dst) in &sc.marks {
                if !self.draw_remade(canvas, p, cam, tick, None)?
                    && let Some(FrameTex { src, color: Some(t), .. }) = self.frames.get(key)
                {
                    canvas.copy(t, Some(*src), *dst).map_err(|e| anyhow!("{e}"))?;
                }
            }
        }
        Ok(())
    }

    pub fn draw<T: RenderTarget<Context = C>>(
        &mut self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
        opts: DrawOptions,
    ) -> Result<()> {
        self.draw_with(canvas, scene, cam, tick, opts, &mut |_, _| Ok(()))
    }

    /// Make the textures of the tiles in view, and on idle frames pre-upload one off-screen tile.
    /// Returns `true` if any tile texture was uploaded on this frame.
    fn prepare_tiles(&mut self, img: &Image565, cam: &Camera, view: (u32, u32), visible: impl Fn(&FRect) -> bool) -> Result<bool> {
        let seen = |r: &FRect| visible(&cam.rect(r.x, r.y, r.w, r.h));
        if let Some(mut tiles) = self.remade.as_mut().and_then(|r| r.tiles.take()) {
            let res = tiles.prepare(self, cam, view, seen);
            self.remade.as_mut().expect("just seen").tiles = Some(tiles);
            return res;
        }
        let mut more = true;
        let mut uploaded = false;
        for tile in self.tiles.iter_mut().filter(|t| t.tex.is_none()) {
            if seen(&tile.world) || std::mem::take(&mut more) {
                tile.tex = Some(backdrop_texture(self.creator, img, tile.world, self.filter)?);
                uploaded = true;
            }
        }
        Ok(uploaded)
    }

    /// [`Self::draw`], with `after` called right after each character is drawn, for the marks over his head.
    pub fn draw_with<T: RenderTarget<Context = C>>(
        &mut self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
        opts: DrawOptions,
        after: &mut After<T>,
    ) -> Result<()> {
        let frame_start = std::time::Instant::now();
        let (vw, vh) = canvas.output_size()?;
        let visible = |r: &FRect| r.x < vw as f32 && r.y < vh as f32 && r.x + r.w > 0.0 && r.y + r.h > 0.0;
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        // HD backgrounds [eng]: only magnified views use the 2x pack (at zoom <= 1 the original is
        // as sharp and minifying the pack would alias). Tiles within half a tile of the view are
        // requested; up to two decoded tiles are uploaded per frame.
        let hd_on = cam.zoom > 1.0 && self.hd.is_some() && !self.has_new_ground();
        if let Some(hd) = self.hd.as_mut().filter(|_| hd_on) {
            let m = TILE as f32 / 2.0 * cam.zoom;
            let near = |r: &FRect| r.x < vw as f32 + m && r.y < vh as f32 + m && r.x + r.w > -m && r.y + r.h > -m;
            for (i, tile) in self.tiles.iter().enumerate() {
                if near(&cam.rect(tile.world.x, tile.world.y, tile.world.w, tile.world.h)) {
                    hd.request(i);
                }
            }
            hd.poll(self.creator, self.filter, 2, false);
        }
        let tiles_uploaded = self.prepare_tiles(&scene.backdrop, cam, (vw, vh), visible)?;
        if !hd_on && let Some(tiles) = self.remade.as_ref().and_then(|r| r.tiles.as_ref()) {
            for (i, &r) in tiles.world(cam.zoom).iter().enumerate() {
                let p0 = cam.to_screen(r.x, r.y);
                let p1 = cam.to_screen(r.x + r.w, r.y + r.h);
                let dst = FRect::new(p0.x, p0.y, p1.x - p0.x, p1.y - p0.y);
                if visible(&dst)
                    && let Some((tex, src)) = tiles.get(i, cam.zoom)
                {
                    canvas.copy(tex, Some(src), dst).map_err(|e| anyhow!("{e}"))?;
                    profile::copies(1);
                }
            }
        } else {
            for (i, tile) in self.tiles.iter().enumerate() {
                let r = tile.world;
                let p0 = cam.to_screen(r.x, r.y);
                let p1 = cam.to_screen(r.x + r.w, r.y + r.h);
                let dst = FRect::new(p0.x, p0.y, p1.x - p0.x, p1.y - p0.y);
                if visible(&dst) {
                    let hd = self.hd.as_ref().filter(|_| hd_on).and_then(|hd| hd.tile(i));
                    let new = || self.remade.as_ref()?.tiles.as_ref()?.get(i, cam.zoom);
                    let old = || Some((tile.tex.as_ref()?, FRect::new(1., 1., r.w, r.h)));
                    let Some((tex, src)) = hd.or_else(new).or_else(old) else { continue };
                    canvas.copy(tex, Some(src), dst).map_err(|e| anyhow!("{e}"))?;
                    profile::copies(1);
                }
            }
        }
        // Who waits off the map (reinforcements, carts to come) stays unseen: the original's view
        // never leaves the map, ours does ([`Camera::clamp`]) **[eng]**.
        let clip = canvas.clip_rect();
        if let Some(map) = map_clip((scene.backdrop.width, scene.backdrop.height), cam, (vw, vh)) {
            canvas.set_clip_rect(map);
        }
        self.draw_swaying_ground(canvas, scene, cam, tick)?;
        let r = self.draw_on_map(canvas, scene, cam, tick, opts, (vw, vh), tiles_uploaded, after);
        canvas.set_clip_rect(clip);
        if r.is_ok() {
            self.preupload_ready(frame_start, tiles_uploaded);
        }
        r
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_on_map<T: RenderTarget<Context = C>>(
        &mut self,
        canvas: &mut Canvas<T>,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
        opts: DrawOptions,
        (vw, vh): (u32, u32),
        tiles_uploaded: bool,
        after: &mut After<T>,
    ) -> Result<()> {
        self.draws += 1;
        if self.masked.len() > MASKED_CACHE_LIMIT {
            let keep = self.draws.saturating_sub(MASKED_KEEP_FRAMES);
            self.masked.retain(|_, (_, used, _)| *used >= keep);
            if self.masked.len() > MASKED_CACHE_LIMIT / 2 {
                self.masked.clear();
            }
        }
        let mut sc = std::mem::take(&mut self.scratch);
        let r = self.draw_sprites(canvas, scene, cam, tick, opts, (vw, vh), tiles_uploaded, &mut sc, after);
        sc.veiled.clear();
        self.scratch = sc;
        r?;
        self.draw_hero_outlines(canvas, scene, cam, tick)?;
        if opts.overlay {
            let palette = if opts.color_palette.is_colorblind() { opts.color_palette } else { self.color_palette };
            draw_overlay_with_palette(canvas, scene, cam, opts.alpha_fov, palette)?;
        }
        if opts.labels || opts.overlay {
            canvas.set_draw_color(Color::RGB(255, 255, 255));
            for s in scene.sprites.iter().filter(|s| s.kind == SpriteKind::Hero) {
                let p = cam.to_screen(s.pos.0 as f32, s.pos.1 as f32);
                canvas.draw_debug_text(&s.label, FPoint::new(p.x - 4.0 * s.label.len() as f32, p.y + 6.0))?;
            }
        }
        Ok(())
    }
}

/// The part of the window that shows the map; `None` when the map fills it or is out of view.
pub fn map_clip(map: (u32, u32), cam: &Camera, view: (u32, u32)) -> Option<Rect> {
    let (p0, p1) = (cam.to_screen(0.0, 0.0), cam.to_screen(map.0 as f32, map.1 as f32));
    let (x0, y0) = (p0.x.round().max(0.0) as i32, p0.y.round().max(0.0) as i32);
    let (x1, y1) = (p1.x.round().min(view.0 as f32) as i32, p1.y.round().min(view.1 as f32) as i32);
    let whole = (x0, y0, x1, y1) == (0, 0, view.0 as i32, view.1 as i32);
    (!whole && x1 > x0 && y1 > y0).then(|| Rect::new(x0, y0, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// `DEFAULT.RES` `PICC` of the knock-out stars for KO meter `meter` (`RHtitbit.cpp`): the titbit
/// renderer (`FUN_005c3fc0`, titbit type 1, posted by the KO setter `FUN_00471c00` through
/// `FUN_005c2ec0(.., 1, actor, ..)` when the meter passes 69) shows group `min(meter / 50, 4) + 1`,
/// and the titbit sprite's groups 1..=5 are built from `PICC 0x0d, 0x0c, 0x0b, 0x0a, 0x09`
/// (`FUN_005c2570`), each a 10-frame ring of 30×27 stars from small to large [bin + data]. So the
/// bigger the stars, the longer until the victim comes to.
pub fn ko_star_picc(meter: u16) -> u32 {
    const PICCS: [u32; 5] = [0x0d, 0x0c, 0x0b, 0x0a, 0x09];
    PICCS[(meter / 50).min(4) as usize]
}

/// `DEFAULT.RES` `PICC` of the melee-exhaustion titbit (`RHtitbit.cpp`, titbit type 2):
/// `FUN_00481d40` (`0x481d8e`) spawns titbit type 2 when `human +0x1cc >= 100` (panting order
/// `0x65`), and `FUN_005c3fc0` case 2 (`0x5c44d9` → `0x5c452a`) sets sprite group `1`, which
/// `FUN_005c2570` (`0x5c2618`) fills from `DEFAULT.RES PICC 0x0d` (the smallest 10-frame ring of
/// 30×27 stars), centred 10 px above `FUN_00478e50` (head point) [bin + data].
pub const EXHAUSTED_TITBIT_PICC: u32 = 0x0d;

/// Sleeping indicator 4 (0x4147fa, 0x419fb0) → group 14, head −12 (0x5c5261),
/// from DEFAULT.RES PICC 0x39 (0x5c2885..0x5c28a3): ten rising green Z frames [bin+obs].
const NAPPING_PICC: u32 = 0x39;

/// Ticks per star-ring frame [bin]: `FUN_005c2570` builds every titbit group with frame duration
/// `2` (`FUN_005bb180(.., 2, 0, ..)`), and each draw of an entry (`FUN_005c3fc0` → `FUN_005b7f60`
/// → `FUN_005b7820` mode 0) adds one tick and moves on when the tick count exceeds the duration,
/// so a frame lasts 3 ticks (120 ms; one draw per 40 ms tick **[eng]**), frozen while paused
/// (`+0x4d84`). The starting frame is random per entry (`rand() % frames`).
const KO_STAR_FRAME_TICKS: u64 = 3;

/// Titbits are centred this many pixels above the head point (`FUN_005c3fc0`, `- 10.0`) [bin].
const TITBIT_ABOVE_HEAD: f32 = 10.0;

/// Lying KO loops that show the stars (`FUN_0047ac60`: current action 0x30, 0x6c or 0x73) [bin].
pub const KO_STAR_ACTIONS: [u16; 3] = [crate::actions::ids::KO_LIE, crate::actions::ids::KO_LIE_SWORD, crate::actions::ids::KO_LIE_BOW];

/// The type-1 titbit gate (`FUN_005c3fc0` case 1 → `FUN_0047ac60`): the actor's current action is
/// one of [`KO_STAR_ACTIONS`], so no stars while the actor is still falling [bin]. The engine holds
/// the fall (44 / 46, ending on the 48 pose) instead of moving on to 48, so a held fall anim that
/// has played to its end counts as the lying loop **[eng]**.
pub fn ko_lying_pose(scene: &Scene, i: usize, tick: u64) -> bool {
    let Some(s) = scene.sprites.get(i) else { return false };
    if KO_STAR_ACTIONS.contains(&s.anim) {
        return true;
    }
    s.anim_hold
        && s.object().groups.get(s.group).is_some_and(|g| tick.saturating_sub(s.anim_start) >= crate::anim::group_ticks(g))
}

/// Knocked-out characters lying in their KO loop (meter above the wake-up threshold):
/// `(sprite, KO meter)`. See [`ko_lying_pose`].
pub fn ko_star_targets(scene: &Scene, tick: u64) -> Vec<(usize, u16)> {
    let npcs = scene.actions.npcs.iter().filter_map(|(&i, n)| {
        // A tied body's action is the tie pose 219, never 0x30 / 0x6c / 0x73 (`FUN_0047ac60`) [bin].
        (matches!(n.state, crate::actions::NpcState::KnockedOut { .. }) && n.carried_by.is_none() && !n.tied)
            .then_some((i, n.ko_meter))
    });
    let heroes = scene.actions.heroes.iter().filter_map(|(&i, h)| {
        matches!(h.state, Some(crate::actions::NpcState::KnockedOut { .. })).then_some((i, h.ko_meter))
    });
    let mut v: Vec<(usize, u16)> = npcs
        .chain(heroes)
        .filter(|&(i, _)| scene.sprites.get(i).is_some_and(|s| !s.hidden) && ko_lying_pose(scene, i, tick))
        .collect();
    v.sort_unstable();
    v
}

/// Fighters currently panting from melee exhaustion (`human +0x1cc >= 100` -> order `0x65`,
/// `FUN_00481d40`), eligible for titbit type 2 (`FUN_005c3fc0` case 2 at `0x5c44d9`) [bin].
pub fn exhausted_titbit_targets(scene: &Scene) -> Vec<usize> {
    let mut v: Vec<usize> = scene
        .actions
        .exhausted_sprites()
        .into_iter()
        .filter(|&i| !scene.is_down(i) && scene.sprites.get(i).is_some_and(|s| !s.hidden))
        .collect();
    v.sort_unstable();
    v
}

/// `(sprite, picc, first frame, frames, lift)` of the icon over each soldier's head (`0x419e40`,
/// `crate::ai::marker`): `?`, `!`, the weather markers or the suspicion indicator.
pub fn head_icons(scene: &Scene, tick: u64) -> Vec<(usize, u32, usize, usize, f32)> {
    use crate::ai::marker::{HeadIcon, SUSPICION, marker_art};
    scene
        .ai
        .npcs
        .iter()
        .filter(|n| {
            let i = n.sprite;
            // The parchment over his head takes their place: both sit at the same spot [eng].
            !scene.npc_disabled(i) && !scene.sprites[i].hidden && !scene.is_blipped(i) && !shows_scroll(scene, i)
        })
        .filter_map(|n| {
            let (kind, level) = match n.head_icon(tick)? {
                HeadIcon::Marker(kind) => (kind, None),
                HeadIcon::Suspicion(level) => (SUSPICION, Some(usize::from(level))),
            };
            let (picc, lift) = marker_art(kind)?;
            // The suspicion indicator holds 8 frames per size; a marker is one loop.
            let (first, count) = level.map_or((0, usize::MAX), |l| (l * 8, 8));
            Some((n.sprite, picc, first, count, lift))
        })
        .collect()
}

/// Something drawn among the characters that is not one.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    Splash(usize),
    Cross,
    Ghost,
}

/// Titbit types 10 and 12: groups 0x18 and 0x15 of `0x5c2570`, the latter's frame 7 (`0x5c63bd`) at 70 % (`0x5c68fa`) [bin].
const CROSS_PICC: u32 = 0xf9;
const GHOST_PICC: u32 = 0xd0;
const GHOST_FRAME: usize = 7;
const GHOST_ALPHA: u8 = 179;
/// Titbit types 13, 14 and 15: flies round a soldier an apple hit, for as long as wasps like him (`0x4a5810`); the
/// parchment over who holds a scroll (`0x48ec59`); the portrait of a hero nobody sees (`0x4a1505`, `0x576618`) [bin].
const FLIES_PICC: u32 = 0xdc;
const SCROLL_PICC: u32 = 0xdd;
const UNSEEN_PICC: u32 = 0xfa;

fn shows_scroll(scene: &Scene, i: usize) -> bool {
    scene.world.beggars.held_scroll(i).is_some() && scene.actions.npcs.get(&i).is_some_and(|n| !n.down() && n.netted.is_none())
}

/// Those three: sprite, `PICC`, first frame and frame count, px above the head point.
fn state_icons(scene: &Scene, tick: u64) -> Vec<(usize, u32, usize, usize, f32)> {
    let mut out = Vec::new();
    for (&i, n) in &scene.actions.npcs {
        // `0x4860b0`
        if n.down() || n.netted.is_some() || scene.npc_disabled(i) || scene.sprites[i].hidden || scene.is_blipped(i) {
            continue;
        }
        if n.apple_until > tick {
            out.push((i, FLIES_PICC, 0, usize::MAX, TITBIT_ABOVE_HEAD));
        }
        if shows_scroll(scene, i) {
            out.push((i, SCROLL_PICC, 0, usize::MAX, TITBIT_ABOVE_HEAD));
        }
    }
    for h in scene.heroes() {
        let s = &scene.sprites[h];
        if !s.hidden && (scene.ambush_posture(h) || scene.contest_posture(h)) {
            // 74 px over the feet standing (posture 0x15), else 35 (`0x5c40f7`); the head point is 45.
            let lift = if s.anim == crate::actions::bush::HIDE_START { 74.0 } else { 35.0 };
            out.push((h, UNSEEN_PICC, portrait(&s.label), 1, lift - crate::scene::HEAD_Z_STANDING));
        }
    }
    out
}

/// Frame of `PICC 0xfa` by name (`0x5c2ff1..0x5c3250`) [bin].
fn portrait(label: &str) -> usize {
    let names = ["LittleJohn", "WillScarlet", "Friar", "Stuteley", "LadyMarian", "MerryManA", "MerryManB", "MerryManC"];
    names.iter().position(|n| label.starts_with(n)).map_or(0, |k| k + 1)
}

/// The marks over heads: KO stars, melee exhaustion, napping, the state and soldiers' head icons and the camp's work
/// icons. Each is drawn right after its character, so who stands in front covers it (depth + 0.01, `0x5c33a5`) [bin].
/// They keep their size at every zoom ([`Camera::icon_y`]); zoomed far out they go on top of everything **[eng]**.
#[derive(Default)]
pub struct HeadMarks {
    marks: std::collections::BTreeMap<usize, Vec<HeadMark>>,
}

/// `PICC` (or `PIC`) id, first frame and frame count, px of its centre above the head point.
type HeadMark = (u32, usize, usize, f32);

impl HeadMarks {
    pub fn new(scene: &Scene, rt: Option<&crate::script::runtime::ScriptRuntime>, tick: u64) -> Self {
        let mut marks: std::collections::BTreeMap<usize, Vec<HeadMark>> = Default::default();
        let mut add = |i: usize, id, first, count, lift| marks.entry(i).or_default().push((id, first, count, lift));
        // The two star groups sit 10 px above the head point, the sleeping Z 12 px [bin].
        for (i, meter) in ko_star_targets(scene, tick) {
            add(i, ko_star_picc(meter), 0, usize::MAX, TITBIT_ABOVE_HEAD);
        }
        for i in exhausted_titbit_targets(scene) {
            add(i, EXHAUSTED_TITBIT_PICC, 0, usize::MAX, TITBIT_ABOVE_HEAD);
        }
        let hidden = |i: usize| scene.npc_disabled(i) || scene.sprites[i].hidden || scene.is_blipped(i);
        for n in scene.ai.npcs.iter().filter(|n| n.napping() && !hidden(n.sprite)) {
            add(n.sprite, NAPPING_PICC, 0, usize::MAX, 12.0);
        }
        for (i, id, first, count, lift) in state_icons(scene, tick).into_iter().chain(head_icons(scene, tick)) {
            add(i, id, first, count, lift);
        }
        for (i, id) in rt.map(|rt| crate::ui::workplaces::work_icons(scene, rt)).unwrap_or_default() {
            add(i, id, 0, 1, 24.0);
        }
        Self { marks }
    }

    /// Draws and takes away the marks of character `i`; zoomed far out they wait for [`Self::rest`].
    pub fn after<T: RenderTarget>(&mut self, ui: &mut Ui<T>, scene: &Scene, cam: &Camera, tick: u64, i: usize) -> Result<()> {
        if cam.zoom < MARKER_MIN_SCALE {
            return Ok(());
        }
        self.marks.remove(&i).map_or(Ok(()), |m| draw_head_marks(ui, scene, cam, tick, i, &m))
    }

    /// Draws what is left.
    pub fn rest<T: RenderTarget>(self, ui: &mut Ui<T>, scene: &Scene, cam: &Camera, tick: u64) -> Result<()> {
        self.marks.iter().try_for_each(|(&i, m)| draw_head_marks(ui, scene, cam, tick, i, m))
    }
}

fn draw_head_marks<T: RenderTarget>(ui: &mut Ui<T>, scene: &Scene, cam: &Camera, tick: u64, i: usize, marks: &[HeadMark]) -> Result<()> {
    let (vw, vh) = ui.canvas.output_size()?;
    let Some(head) = scene.head_point(i, tick) else { return Ok(()) };
    let sys = ui.sys;
    for &(id, first, count, lift) in marks {
        let res = &sys.default_res;
        let Some(frames) = res.picc(id).or_else(|| res.pic(id).map(std::slice::from_ref)) else { continue };
        let count = count.min(frames.len().saturating_sub(first));
        if count == 0 {
            continue;
        }
        let k = first + ((tick / KO_STAR_FRAME_TICKS) as usize + i) % count;
        let (w, h) = (f32::from(frames[k].width), f32::from(frames[k].height));
        // `FUN_005c3fc0` cases 1/2: centre (half the frame, `0.5`) on (x, y − z − 10) of the head point.
        let c = cam.to_screen(head.0, head.1);
        let dst = FRect::new(c.x - w * 0.5, cam.icon_y(c.y, lift, h) - h * 0.5, w, h);
        if dst.x <= vw as f32 && dst.y <= vh as f32 && dst.x + dst.w >= 0.0 && dst.y + dst.h >= 0.0 {
            ui.image(id, k as u8, &frames[k], dst)?;
        }
    }
    Ok(())
}

/// Draws `scene` with the marks over heads.
#[allow(clippy::too_many_arguments)]
pub fn draw_scene<'tc, C, T: RenderTarget<Context = C>>(
    renderer: &mut SceneRenderer<'tc, C>,
    ui: &mut Ui<'_, 'tc, T>,
    scene: &Scene,
    rt: Option<&crate::script::runtime::ScriptRuntime>,
    cam: &Camera,
    tick: u64,
    opts: DrawOptions,
) -> Result<()> {
    let mut marks = HeadMarks::new(scene, rt, tick);
    let (tex, sys) = (&mut *ui.tex, ui.sys);
    renderer.draw_with(ui.canvas, scene, cam, tick, opts, &mut |canvas, i| {
        marks.after(&mut Ui { canvas, tex: &mut *tex, sys }, scene, cam, tick, i)
    })?;
    let clip = ui.canvas.clip_rect();
    if let Some(map) = map_clip((scene.backdrop.width, scene.backdrop.height), cam, ui.canvas.output_size()?) {
        ui.canvas.set_clip_rect(map);
    }
    let r = marks.rest(ui, scene, cam, tick);
    ui.canvas.set_clip_rect(clip);
    r
}

/// Outline colours (`+0x94`, set by the actor constructors) [bin]: soldiers red (`FUN_004a5c30`),
/// purple for armoured soldiers (profile `+0x5c & 8`) and VIP civilians (`FUN_00470ce0` at
/// `0x470574`); civilians blue (ctor `FUN_0046ffe0` `0x4700f7`); player characters green (ctor
/// `FUN_0048f280` `0x48f62a`, called by the PC factory `0x4a109f`). Script overrides
/// (`FUN_005788a0`) use the same green / red / blue. `FUN_004a5c30` does not look at the side, so allied
/// soldiers are red too [bin].
const OUTLINE_ENEMY: u16 = occlusion::rgb565(0xff, 0, 0);
const OUTLINE_PC: u16 = occlusion::rgb565(0xa5, 0xff, 0x52);
const OUTLINE_CIVILIAN: u16 = occlusion::rgb565(0, 0xbe, 0xff);
const OUTLINE_SPECIAL: u16 = occlusion::rgb565(0x73, 0x28, 0xcb);

/// Recover each sprite's layer / element flag from the level and mission data (matched by position).
fn sprite_infos(scene: &Scene) -> Vec<SpriteInfo> {
    let lv = &scene.level;
    let element_flag = |s: &crate::scene::Sprite| {
        lv.elements
            .iter()
            .chain(lv.patches.iter().map(|p| &p.element))
            .chain(scene.mission.patches.iter().map(|p| &p.element))
            .find(|e| (e.x as i32, e.y as i32) == s.pos && e.object == s.label)
            .map(|e| e.flags[0])
            .unwrap_or(1)
    };
    scene
        .sprites
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let npc = scene.actions.npcs.get(&i);
            let mut enemy = false;
            let (style, layer, outline) = match s.kind {
                SpriteKind::Element | SpriteKind::Patch => {
                    let st = if element_flag(s) != 0 { Style::ElementSoft } else { Style::ElementHard };
                    (st, 0, 0)
                }
                // 0x4bad32
                SpriteKind::Target => (Style::Target, 0, OUTLINE_ENEMY),
                SpriteKind::Scroll | SpriteKind::Bonus => (Style::Target, 0, 0),
                SpriteKind::Cart => (Style::ElementSoft, 0, 0),
                SpriteKind::Hero => {
                    let layer = scene
                        .mission
                        .heroes
                        .iter()
                        .find(|h| (h.x as i32, h.y as i32) == s.pos)
                        .map_or(0, |h| h.layer);
                    (Style::Character, layer, OUTLINE_PC)
                }
                SpriteKind::Actor => {
                    let a = scene
                        .actors
                        .iter()
                        .find(|a| a.kind != ActorKind::Hero && a.kind != ActorKind::Target && (a.x as i32, a.y as i32) == s.pos);
                    let special = npc.is_some_and(|n| n.armoured || n.vip_civilian);
                    let outline = match a {
                        Some(a) if a.kind == ActorKind::Pc => OUTLINE_PC,
                        _ if special => OUTLINE_SPECIAL,
                        Some(a) if a.kind == ActorKind::Soldier => OUTLINE_ENEMY,
                        _ => OUTLINE_CIVILIAN,
                    };
                    enemy = a.is_some_and(|a| a.kind == ActorKind::Soldier && !a.ally);
                    (Style::Character, a.map_or(0, |a| a.layer), outline)
                }
            };
            SpriteInfo { style, layer, outline, enemy }
        })
        .collect()
}

const LAYER_COLORS: [(u8, u8, u8); 14] = [
    (255, 255, 0),
    (0, 255, 255),
    (255, 0, 255),
    (0, 255, 0),
    (255, 128, 0),
    (128, 128, 255),
    (255, 255, 255),
    (255, 0, 0),
    (0, 128, 255),
    (128, 255, 128),
    (255, 128, 192),
    (192, 192, 0),
    (0, 192, 192),
    (192, 0, 192),
];

fn poly<T: RenderTarget>(canvas: &mut Canvas<T>, cam: &Camera, pts: &[Point], closed: bool) -> Result<()> {
    if pts.len() < 2 {
        return Ok(());
    }
    let mut v: Vec<FPoint> = pts.iter().map(|&(x, y)| cam.to_screen(x as f32, y as f32)).collect();
    if closed {
        v.push(v[0]);
    }
    canvas.draw_lines(v.as_slice())?;
    Ok(())
}

fn dot<T: RenderTarget>(canvas: &mut Canvas<T>, cam: &Camera, x: f32, y: f32, r: f32, c: Color) -> Result<()> {
    let p = cam.to_screen(x, y);
    canvas.set_draw_color(c);
    canvas.fill_rect(FRect::new(p.x - r, p.y - r, 2.0 * r + 1.0, 2.0 * r + 1.0))?;
    Ok(())
}

pub fn draw_overlay_with_alpha<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    alpha_fov: bool,
) -> Result<()> {
    draw_overlay_with_palette(canvas, scene, cam, alpha_fov, ColorPalette::Standard)
}

pub fn draw_overlay_with_palette<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    alpha_fov: bool,
    palette: ColorPalette,
) -> Result<()> {
    let lv = &scene.level;
    canvas.set_blend_mode(BlendMode::None);
    for o in &lv.obstacles {
        canvas.set_draw_color(Color::RGB(150, 150, 150));
        let pts: Vec<Point> = o.points.iter().map(|p| (p[0] as i16, p[1] as i16)).collect();
        poly(canvas, cam, &pts, true)?;
    }
    for (li, areas) in lv.walk.layers.iter().enumerate() {
        let (r, g, b) = LAYER_COLORS[li % LAYER_COLORS.len()];
        for a in areas {
            canvas.set_draw_color(Color::RGB(r, g, b));
            poly(canvas, cam, &a.poly, true)?;
            canvas.set_draw_color(Color::RGB(255, 0, 0));
            for h in &a.holes {
                poly(canvas, cam, &h.poly, true)?;
            }
        }
    }
    for m in &lv.masks {
        canvas.set_draw_color(Color::RGB(90, 0, 120));
        let (x0, y0, x1, y1) = (m.x, m.y, m.x.saturating_add(m.w), m.y.saturating_add(m.h));
        poly(canvas, cam, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], true)?;
        canvas.set_draw_color(Color::RGB(200, 60, 255));
        poly(canvas, cam, &m.front, false)?;
    }
    canvas.set_draw_color(Color::RGB(255, 230, 0));
    for z in lv.dark_zones.iter().filter(|z| z.modes & scene.mission.mode != 0) {
        poly(canvas, cam, &z.poly, true)?;
    }
    canvas.set_draw_color(Color::RGB(255, 255, 255));
    for e in &lv.elements {
        poly(canvas, cam, &e.poly, false)?;
    }
    canvas.set_draw_color(Color::RGB(255, 128, 0));
    for b in &lv.bonds {
        poly(canvas, cam, &[b.p0, b.p1], false)?;
    }
    for d in lv.buildings.iter().flat_map(|b| &b.doors) {
        dot(canvas, cam, d.door_point.0 as f32, d.door_point.1 as f32, 3.0, Color::RGB(0, 0, 255))?;
    }
    let m = &scene.mission;
    for path in &m.paths {
        let pts: Vec<Point> = path.iter().map(|w| (w.x, w.y)).collect();
        canvas.set_draw_color(Color::RGB(0, 255, 0));
        poly(canvas, cam, &pts, false)?;
        for p in &pts {
            dot(canvas, cam, p.0 as f32, p.1 as f32, 1.0, Color::RGB(0, 160, 0))?;
        }
    }
    canvas.set_draw_color(Color::RGB(255, 0, 255));
    for s in &m.script_sectors {
        poly(canvas, cam, &s.poly, true)?;
    }
    for b in &scene.world.bonuses.bonuses {
        if !b.collected {
            dot(canvas, cam, b.x as f32, b.y as f32, 3.0, Color::RGB(255, 215, 0))?;
        }
    }
    for b in &scene.world.bushes.bushes {
        dot(canvas, cam, b.x as f32, b.y as f32, 3.0, Color::RGB(40, 200, 80))?;
    }
    for nlip in &scene.world.bushes.archery {
        canvas.set_draw_color(Color::RGB(255, 180, 40));
        poly(canvas, cam, &nlip.poly, true)?;
        let pts: Vec<Point> = nlip.points.iter().map(|pt| (pt.x as i16, pt.y as i16)).collect();
        canvas.set_draw_color(Color::RGB(255, 130, 0));
        poly(canvas, cam, &pts, false)?;
        for pt in &nlip.points {
            let col = if pt.shoot { Color::RGB(255, 255, 100) } else { Color::RGB(200, 100, 0) };
            dot(canvas, cam, pt.x as f32, pt.y as f32, if pt.shoot { 3.5 } else { 2.0 }, col)?;
        }
    }
    for s in &scene.world.scrolls.scrolls {
        if !s.collected || !s.consumable {
            dot(canvas, cam, s.x as f32, s.y as f32, 3.0, Color::RGB(255, 255, 160))?;
        }
    }
    for c in &scene.world.carts.carts {
        let pts: Vec<Point> = c.transformed_poly().into_iter().map(|(x, y)| (x.round() as i16, y.round() as i16)).collect();
        canvas.set_draw_color(Color::RGB(180, 110, 50));
        poly(canvas, cam, &pts, true)?;
        dot(canvas, cam, c.pos.0, c.pos.1, 4.0, Color::RGB(180, 110, 50))?;
    }
    for h in &m.heroes {
        dot(canvas, cam, h.x as f32, h.y as f32, 5.0, Color::RGB(255, 255, 255))?;
        dot(canvas, cam, h.x as f32, h.y as f32, 3.0, Color::RGB(0, 0, 255))?;
    }
    for a in scene.actors.iter().filter(|a| a.kind != ActorKind::Hero) {
        let (x, y) = (a.x as f32, a.y as f32);
        if let Some(wp) = a.path.and_then(|p| m.paths.get(p as usize)).and_then(|p| p.first()) {
            canvas.set_draw_color(Color::RGB(0, 110, 0));
            canvas.draw_line(cam.to_screen(x, y), cam.to_screen(wp.x as f32, wp.y as f32))?;
        }
        let c = match a.kind {
            ActorKind::Pc => Color::RGB(0, 255, 255),
            ActorKind::Civilian => Color::RGB(255, 255, 255),
            ActorKind::Soldier if a.ally => Color::RGB(160, 255, 60),
            ActorKind::Soldier => Color::RGB(255, 30, 30),
            _ => Color::RGB(255, 140, 0),
        };
        let ang = a.facing as f32 * std::f32::consts::PI / 8.0;
        canvas.set_draw_color(c);
        canvas.draw_line(cam.to_screen(x, y), cam.to_screen(x + 12.0 * ang.sin(), y - 6.0 * ang.cos()))?;
        dot(canvas, cam, x, y, 2.0, c)?;
    }
    crate::ai::overlay::draw_with_palette(canvas, scene, &scene.ai, cam, alpha_fov, true, palette)?;
    Ok(())
}

/// Even-odd scanline fill of `outline` minus `holes` at pixel-centre rows, clipped to the view,
/// appended to `out` as rects. Rows whose spans equal the previous row's extend those rects
/// downwards instead of adding new ones (same pixels, fewer rects to submit). Edges enter and
/// leave an active list as the scan passes their ends, so each row only intersects the edges
/// that cross it.
fn collect_polygon_spans(
    outline: &[FPoint],
    holes: &[Vec<FPoint>],
    vw: i32,
    vh: i32,
    out: &mut Vec<FRect>,
) {
    if outline.len() < 3 || vw <= 0 || vh <= 0 {
        return;
    }
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for p in outline {
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    if max_x <= 0.0 || min_x >= vw as f32 || max_y <= 0.0 || min_y >= vh as f32 {
        return;
    }
    SPAN_SCRATCH.with_borrow_mut(|sc| {
        let SpanScratch { edges, active, xs, prev } = sc;
        edges.clear();
        for ring in std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)) {
            if ring.len() < 2 {
                continue;
            }
            for i in 0..ring.len() {
                let a = ring[i];
                let b = ring[(i + 1) % ring.len()];
                if (a.y - b.y).abs() > 1e-6 {
                    edges.push((a, b));
                }
            }
        }
        if edges.is_empty() {
            return;
        }
        // An edge crosses row centre `y` when `min(a.y, b.y) <= y < max(a.y, b.y)`.
        edges.sort_unstable_by(|e, f| e.0.y.min(e.1.y).total_cmp(&f.0.y.min(f.1.y)));
        active.clear();
        prev.clear();
        let mut next = 0;
        // First rect of the previous row's spans in `out`, when that row had spans.
        let mut prev_at: Option<usize> = None;
        let y0 = (min_y.floor() as i32).max(0);
        let y1 = (max_y.ceil() as i32).min(vh);
        for iy in y0..y1 {
            let y = iy as f32 + 0.5;
            while next < edges.len() && edges[next].0.y.min(edges[next].1.y) <= y {
                active.push(next);
                next += 1;
            }
            active.retain(|&e| edges[e].0.y.max(edges[e].1.y) > y);
            xs.clear();
            for &e in active.iter() {
                let (a, b) = edges[e];
                xs.push(a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y));
            }
            if xs.len() < 2 {
                prev_at = None;
                continue;
            }
            xs.sort_by(f32::total_cmp);
            let start = out.len();
            let mut n = 0;
            for pair in xs.chunks_exact(2) {
                let x0 = pair[0].clamp(0.0, vw as f32);
                let x1 = pair[1].clamp(0.0, vw as f32);
                if x1 > x0 {
                    out.push(FRect::new(x0, iy as f32, x1 - x0, 1.0));
                    n += 1;
                }
            }
            let row = &out[start..];
            if let Some(p) = prev_at
                && prev.len() == n
                && row.iter().zip(prev.iter()).all(|(r, &(x, w))| r.x.to_bits() == x && r.w.to_bits() == w)
            {
                out.truncate(start);
                out[p..p + n].iter_mut().for_each(|r| r.h += 1.0);
                continue;
            }
            prev.clear();
            prev.extend(out[start..].iter().map(|r| (r.x.to_bits(), r.w.to_bits())));
            prev_at = (n > 0).then_some(start);
        }
    });
}

#[derive(Default)]
struct SpanScratch {
    edges: Vec<(FPoint, FPoint)>,
    active: Vec<usize>,
    xs: Vec<f32>,
    /// Previous row's spans as `(x, w)` bits.
    prev: Vec<(u32, u32)>,
}

thread_local! {
    static SPAN_SCRATCH: std::cell::RefCell<SpanScratch> = std::cell::RefCell::new(SpanScratch::default());
}

fn draw_screen_ring<T: RenderTarget>(canvas: &mut Canvas<T>, pts: &[FPoint]) -> Result<()> {
    if pts.len() < 2 {
        return Ok(());
    }
    let mut closed = Vec::with_capacity(pts.len() + 1);
    closed.extend_from_slice(pts);
    closed.push(pts[0]);
    stroke(canvas, closed.as_slice())?;
    Ok(())
}

/// Walkable areas in screen space, `(outline, holes, reachable)`: filled, then outlined.
fn draw_walk_areas<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    areas: impl Iterator<Item = (Vec<FPoint>, Vec<Vec<FPoint>>, bool)>,
    vw: i32,
    vh: i32,
    palette: ColorPalette,
) -> Result<()> {
    // [reachable, unreachable]
    let mut spans = [Vec::new(), Vec::new()];
    let mut outlines = [Vec::new(), Vec::new()];
    let mut hole_outlines = Vec::new();
    for (outline, holes, reachable) in areas {
        let k = usize::from(!reachable);
        collect_polygon_spans(&outline, &holes, vw, vh, &mut spans[k]);
        outlines[k].push(outline);
        hole_outlines.extend(holes);
    }
    for (spans, fill) in spans.iter().zip(palette.walk_area_fills()) {
        if !spans.is_empty() {
            canvas.set_draw_color(fill);
            canvas.fill_rects(spans)?;
        }
    }
    let lines = palette.walk_area_lines();
    for (rings, line) in outlines.iter().chain([&hole_outlines]).zip(lines) {
        canvas.set_draw_color(line);
        for r in rings {
            draw_screen_ring(canvas, r)?;
        }
    }
    Ok(())
}

pub fn draw_accessible_overlay<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    selected: &[usize],
) -> Result<()> {
    draw_accessible_overlay_with_palette(canvas, scene, cam, selected, ColorPalette::Standard)
}

pub fn draw_accessible_overlay_with_palette<T: RenderTarget>(
    canvas: &mut Canvas<T>,
    scene: &Scene,
    cam: &Camera,
    selected: &[usize],
    palette: ColorPalette,
) -> Result<()> {
    let (vw_u, vh_u) = canvas.output_size()?;
    let (vw, vh) = (vw_u as i32, vh_u as i32);
    // A long jump can cross the viewport with both endpoints off screen.
    let intersects_view = |a: FPoint, b: FPoint| {
        a.x.max(b.x) >= -24. && a.x.min(b.x) <= vw as f32 + 24.
            && a.y.max(b.y) >= -24. && a.y.min(b.y) <= vh as f32 + 24.
    };

    canvas.set_blend_mode(BlendMode::Blend);

    let Some(nav) = scene.nav.as_ref() else {
        // Fallback if a scene has no NavMesh: render raw STAT walkable polygons & holes.
        let ring = |poly: &[Point]| poly.iter().map(|&(x, y)| cam.to_screen(x as f32, y as f32)).collect();
        let areas = scene.level.walk.layers.iter().flatten().map(|a| {
            (ring(&a.poly), a.holes.iter().filter(|h| h.id == 0).map(|h| ring(&h.poly)).collect(), true)
        });
        draw_walk_areas(canvas, areas, vw, vh, palette)?;
        canvas.set_blend_mode(BlendMode::None);
        return Ok(());
    };

    let (caps, start_area) = selected
        .iter()
        .copied()
        .find_map(|h| {
            let s = scene.sprites.get(h)?;
            if s.hidden {
                return None;
            }
            let caps = scene.caps_of(h).with_legup(scene.on_legup_hands(h));
            let area = if let Some(m) = s.motion.as_deref() {
                m.area.or_else(|| nav.resolve(m.pos, Some(m.layer), 32).map(|r| r.0))
            } else {
                nav.resolve((s.pos.0 as f32, s.pos.1 as f32), None, 32).map(|r| r.0)
            };
            area.map(|a| (caps, Some(a)))
        })
        .unwrap_or((Caps::ALL, None));

    // Match the planner, including the live lock flags (0x51abe0 [bin]) and picking skill.
    // #191 only switches the mouse trigger. It does not block a route.
    let usable = |li| nav.is_link_open(li, caps.user) && caps.allows(nav.links[li].kind);
    let reachable = if let Some(start) = start_area {
        let mut vis = vec![false; nav.areas.len()];
        let mut q = VecDeque::new();
        vis[start] = true;
        q.push_back(start);
        while let Some(area) = q.pop_front() {
            for &li in &nav.areas[area].links {
                let link = &nav.links[li];
                if !usable(li) {
                    continue;
                }
                if link.a.area == area && caps.can_enter(link, 0) && !vis[link.b.area] {
                    vis[link.b.area] = true;
                    q.push_back(link.b.area);
                }
                if link.b.area == area && caps.can_enter(link, 1) && !vis[link.a.area] {
                    vis[link.a.area] = true;
                    q.push_back(link.a.area);
                }
            }
        }
        vis
    } else {
        vec![true; nav.areas.len()]
    };

    let areas = nav.areas.iter().enumerate().filter_map(|(ai, area)| {
        // Building interiors are hidden route nodes, not walkable ground (`NavMesh::add_interior`).
        let b0 = cam.to_screen(area.bbox.0, area.bbox.1);
        let b1 = cam.to_screen(area.bbox.2, area.bbox.3);
        if area.interior || b1.x < 0.0 || b0.x > vw as f32 || b1.y < 0.0 || b0.y > vh as f32 {
            return None;
        }
        let ring = |poly: &[(f32, f32)]| poly.iter().map(|&(x, y)| cam.to_screen(x, y)).collect();
        Some((ring(&area.outline), area.holes.iter().map(|h| ring(h)).collect(), reachable[ai]))
    });
    draw_walk_areas(canvas, areas, vw, vh, palette)?;

    for (li, link) in nav.links.iter().enumerate() {
        let pa = cam.to_screen(link.a.pos.0, link.a.pos.1);
        let pb = cam.to_screen(link.b.pos.0, link.b.pos.1);
        let pm = link.door.map(|d| cam.to_screen(d.0, d.1));
        if !intersects_view(pa, pb) && pm.is_none_or(|m| !intersects_view(m, m)) {
            continue;
        }
        let usable = usable(li);
        let allowed = [caps.can_enter(link, 0), caps.can_enter(link, 1)];
        let (col, blocked_cross) = match link.kind {
            LinkKind::Door | LinkKind::BuildingDoor => (palette.walk_door(usable), !usable),
            LinkKind::Jump { .. } => {
                // A drop can be open even when the ascent from the selected area is blocked.
                let blocked_here = (start_area == Some(link.a.area) && !allowed[0])
                    || (start_area == Some(link.b.area) && !allowed[1]);
                (palette.walk_jump(blocked_here, usable), blocked_here || !usable)
            }
            LinkKind::Lift { kind } => (palette.walk_lift(usable, kind), !usable),
        };
        canvas.set_draw_color(col);
        // The transition itself: a short segment between its two ends (plus the door marker).
        if let Some(m) = pm {
            canvas.fill_rect(FRect::new(m.x - 3.5, m.y - 3.5, 7.0, 7.0))?;
            if palette.is_colorblind() && blocked_cross {
                draw_cross(canvas, m.x, m.y, 6.0)?;
            }
        } else if palette.is_colorblind() && blocked_cross {
            draw_cross(canvas, (pa.x + pb.x) * 0.5, (pa.y + pb.y) * 0.5, 5.0)?;
        }
        stroke(canvas, &[pa, pb])?;
        canvas.fill_rect(FRect::new(pa.x - 2.5, pa.y - 2.5, 5.0, 5.0))?;
        canvas.fill_rect(FRect::new(pb.x - 2.5, pb.y - 2.5, 5.0, 5.0))?;
        if link.oneway && allowed[0] != allowed[1] {
            let (from, to) = if allowed[0] { (pa, pb) } else { (pb, pa) };
            let dx = to.x - from.x;
            let dy = to.y - from.y;
            let len = dx.hypot(dy);
            if len > 6.0 {
                let (ux, uy) = (dx / len, dy / len);
                let tip = FPoint::new(to.x - ux * 4.0, to.y - uy * 4.0);
                let left = FPoint::new(tip.x - ux * 6.0 - uy * 4.0, tip.y - uy * 6.0 + ux * 4.0);
                let right = FPoint::new(tip.x - ux * 6.0 + uy * 4.0, tip.y - uy * 6.0 - ux * 4.0);
                stroke(canvas, &[tip, left])?;
                stroke(canvas, &[tip, right])?;
            }
        }
    }

    canvas.set_blend_mode(BlendMode::None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_game_data;

    #[test]
    fn map_clip_leaves_out_the_border() {
        let view = (1000, 500);
        let cam = |x, y, zoom| Camera { x, y, zoom };
        assert_eq!(map_clip((2000, 2000), &cam(100.0, 100.0, 1.0), view), None);
        assert_eq!(map_clip((2000, 2000), &cam(1200.0, -50.0, 1.0), view), Some(Rect::new(0, 50, 800, 450)));
        assert_eq!(map_clip((1000, 600), &cam(-200.0, 0.0, 0.5), view), Some(Rect::new(100, 0, 500, 300)));
    }

    #[test]
    fn state_icons_show_the_unseen_the_scroll_and_the_flies() {
        let Some(mut s) = Scene::test_load("H01_Lin_VL") else { return };
        let robin = s.heroes()[0];
        assert_eq!(state_icons(&s, 0), [(robin, UNSEEN_PICC, 0, 1, 74.0 - crate::scene::HEAD_Z_STANDING)], "Robin starts in ambush");
        s.sprites[robin].anim = 0;
        let guard = s.ai.npcs.iter().map(|n| n.sprite).find(|&i| !s.sprites[i].hidden).unwrap();
        s.set_blipped(guard, false);
        s.actions.npcs.get_mut(&guard).unwrap().apple_until = 10;
        s.world.beggars.held.push((guard, 0));
        let of = |s: &Scene, tick| state_icons(s, tick).iter().map(|i| (i.0, i.1)).collect::<Vec<_>>();
        assert_eq!(of(&s, 9), [(guard, FLIES_PICC), (guard, SCROLL_PICC)]);
        assert_eq!(of(&s, 10), [(guard, SCROLL_PICC)]);
        // The parchment stands in the place of `?` and `!`.
        let k = s.ai.npcs.iter().position(|n| n.sprite == guard).unwrap();
        s.ai.npcs[k].meter = 100.0;
        let marked = |s: &Scene| head_icons(s, 0).iter().any(|i| i.0 == guard);
        assert!(!marked(&s));
        s.world.beggars.held.clear();
        assert!(marked(&s));
    }

    #[test]
    fn icons_keep_their_size_and_their_place_over_the_head() {
        for zoom in [0.4, 1.0, 2.5] {
            let cam = Camera { x: 0.0, y: 0.0, zoom };
            let bottom = cam.icon_y(100.0, 10.0, 12.0) + 6.0;
            assert!((100.0 - bottom - 4.0 * zoom).abs() < 1e-3, "zoom {zoom}: {bottom}");
        }
    }

    #[test]
    fn views_set_by_the_game_stay_inside_the_map() {
        let mut cam = Camera { x: -300.0, y: 1900.0, zoom: 0.5 };
        cam.keep_inside((3000, 2000), (1000, 800), 80.0);
        assert_eq!((cam.x, cam.y), (0.0, 560.0));
        // A map smaller than the window stays centred.
        let mut cam = Camera { x: -100.0, y: 10.0, zoom: 1.0 };
        cam.keep_inside((800, 1000), (1000, 800), 80.0);
        assert_eq!((cam.x, cam.y), (-100.0, 10.0));
    }

    #[test]
    fn camera_clamp_allows_overscroll_padding_and_centers_small_maps() {
        let mut cam = Camera { x: -5000.0, y: -5000.0, zoom: 1.0 };
        cam.clamp((2000, 1500), (1000, 800));
        assert!((cam.x - (-350.0)).abs() < 1e-3, "got {}", cam.x);
        assert!((cam.y - (-280.0)).abs() < 1e-3, "got {}", cam.y);

        cam.x = 5000.0;
        cam.y = 5000.0;
        cam.clamp((2000, 1500), (1000, 800));
        assert!((cam.x - 1350.0).abs() < 1e-3, "got {}", cam.x);
        assert!((cam.y - 980.0).abs() < 1e-3, "got {}", cam.y);

        cam.x = -120.0;
        cam.y = 900.0;
        cam.clamp((2000, 1500), (1000, 800));
        assert!((cam.x - (-120.0)).abs() < 1e-3);
        assert!((cam.y - 900.0).abs() < 1e-3);

        let mut small = Camera { x: 400.0, y: -300.0, zoom: 1.0 };
        small.clamp((250, 200), (1024, 768));
        assert!((small.x - (-387.0)).abs() < 1e-3, "{small:?}");
        assert!((small.y - (-284.0)).abs() < 1e-3, "{small:?}");
        let mut near = Camera { x: 400.0, y: -300.0, zoom: 1.0 };
        near.clamp((800, 600), (1024, 768));
        assert!((near.x - (800.0 - 1024.0 + 358.4)).abs() < 1e-2, "{near:?}");
        assert!((near.y - (-268.8)).abs() < 1e-2, "{near:?}");
    }

    /// Playtest R42: the padding is the same share of the window in screen pixels at every zoom
    /// (the far zoom shrank it and edge play felt cramped), and the axis that exactly fits at the
    /// zoom-out floor can still be scrolled out from under the HUD.
    #[test]
    fn camera_clamp_padding_is_constant_in_screen_pixels() {
        for zoom in [0.4f32, 0.6, 1.0, 2.0] {
            let mut cam = Camera { x: -1e6, y: 1e6, zoom };
            cam.clamp((6000, 4000), (1000, 800));
            // Map edge on screen: left edge 350 px in, bottom edge 280 px above the window bottom.
            assert!(((0.0 - cam.x) * zoom - 350.0).abs() < 1e-2, "zoom {zoom}: {cam:?}");
            assert!(((cam.y + 800.0 / zoom - 4000.0) * zoom - 280.0).abs() < 1e-2, "zoom {zoom}: {cam:?}");
        }
        // 2500x2000 level at the 0.4 floor in 1000x800: y fits exactly, yet scrolls by the padding.
        let mut cam = Camera { x: 0.0, y: 1e6, zoom: 0.4 };
        cam.clamp((2500, 2000), (1000, 800));
        assert!((cam.y - 700.0).abs() < 1e-2, "{cam:?}");
    }

    /// Occluded-enemy outline [eng]: about 1.6-2 screen pixels wide at every zoom.
    #[test]
    fn ring_width_stays_readable_across_zooms() {
        for (zoom, want) in [(0.4f32, 4u8), (0.6, 3), (1.0, 2), (2.0, 1)] {
            assert_eq!(ring_width(zoom), want, "zoom {zoom}");
            let screen = ring_width(zoom) as f32 * zoom;
            assert!((1.2..=2.4).contains(&screen), "zoom {zoom}: {screen} px");
        }
    }

    #[test]
    fn ring_surrounds_the_body_in_colour_then_dark_edge() {
        let mut bits = vec![false; 25];
        for y in 1..4 {
            for x in 1..4 {
                bits[y * 5 + x] = true;
            }
        }
        let body = Body { w: 5, h: 5, bits };
        let (w, h, rgba) = ring_rgba(&body, 2, [255, 0, 0]);
        assert_eq!((w, h), (11, 11));
        let px = |x: u32, y: u32| &rgba[((y * w + x) * 4) as usize..((y * w + x) * 4 + 4) as usize];
        // Frame (0,0) is at (3,3); the body spans 4..=6. Body pixels stay clear.
        assert_eq!(px(5, 5)[3], 0);
        assert_eq!(px(7, 5), &[255, 0, 0, 235]);
        assert_eq!(px(8, 5), &[255, 0, 0, 235]);
        assert_eq!(px(9, 5), &[0, 0, 0, 150]);
        assert_eq!(px(0, 0)[3], 0);
    }

    #[test]
    fn hidden_share_counts_masks_and_scenery_drawn_over() {
        let body = Body { w: 4, h: 4, bits: vec![true; 16] };
        assert_eq!(hidden_share(&body, (10, 10), &[], &[]), 0.0);
        // A 50 % checker of leaves over the whole body hides it all, whatever its parity.
        for parity in [0, 1] {
            let leaves = Body { w: 4, h: 4, bits: (0..16).map(|i| (i % 4 + i / 4) % 2 == parity).collect() };
            assert_eq!(hidden_share(&body, (10, 10), &[], &[(&leaves, (10, 10))]), 1.0, "parity {parity}");
        }
        // Scenery covering the right half.
        let half = Body { w: 2, h: 4, bits: vec![true; 8] };
        assert_eq!(hidden_share(&body, (10, 10), &[], &[(&half, (12, 10))]), 0.5);
        // A FACE mask over the top rows.
        let m = DecodedMask { x: 10, y: 10, w: 4, h: 2, stride: 1, bits: vec![0xf0, 0xf0] };
        assert_eq!(hidden_share(&body, (10, 10), &[&m], &[]), 0.5);
    }

    #[test]
    fn bleed_transparent_rgb_copies_neighbor_color_preserving_zero_alpha() {
        let mut rgba = vec![0u8; 3 * 3 * 4];
        let center = (1 * 3 + 1) * 4;
        rgba[center..center + 4].copy_from_slice(&[200, 80, 40, 255]);

        bleed_transparent_rgb(&mut rgba, 3, 3);

        for y in 0..3 {
            for x in 0..3 {
                let o = (y * 3 + x) * 4;
                assert_eq!(&rgba[o..o + 3], &[200, 80, 40], "pixel ({x},{y}) RGB should match center");
                if (x, y) == (1, 1) {
                    assert_eq!(rgba[o + 3], 255);
                } else {
                    assert_eq!(rgba[o + 3], 0, "transparent alpha must remain 0");
                }
            }
        }
    }

    #[test]
    fn bleed_transparent_rgb_matches_reference() {
        fn bleed_ref(rgba: &mut [u8], w: u32, h: u32) {
            let (wu, hu) = (w as usize, h as usize);
            let px = rgba.as_chunks_mut::<4>().0;
            let src = px.to_vec();
            let (wi, hi) = (w as i32, h as i32);
            const CARDINAL: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
            const DIAGONAL: [(i32, i32); 4] = [(-1, -1), (1, -1), (-1, 1), (1, 1)];
            for y in 0..hu {
                for x in 0..wu {
                    let idx = y * wu + x;
                    if src[idx][3] != 0 {
                        continue;
                    }
                    let mut sum = [0u32; 3];
                    let mut count = 0u32;
                    for &(dx, dy) in &CARDINAL {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx >= 0 && nx < wi && ny >= 0 && ny < hi {
                            let p = src[ny as usize * wu + nx as usize];
                            if p[3] != 0 {
                                (0..3).for_each(|c| sum[c] += u32::from(p[c]));
                                count += 1;
                            }
                        }
                    }
                    if count == 0 {
                        for &(dx, dy) in &DIAGONAL {
                            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                            if nx >= 0 && nx < wi && ny >= 0 && ny < hi {
                                let p = src[ny as usize * wu + nx as usize];
                                if p[3] != 0 {
                                    (0..3).for_each(|c| sum[c] += u32::from(p[c]));
                                    count += 1;
                                }
                            }
                        }
                    }
                    if count > 0 {
                        (0..3).for_each(|c| px[idx][c] = (sum[c] / count) as u8);
                    }
                }
            }
        }
        for (w, h) in [(1, 1), (2, 2), (3, 3), (17, 13)] {
            let mut a = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    if (x * 7 + y * 13) % 5 == 0 {
                        let o = ((y * w + x) * 4) as usize;
                        a[o..o + 4].copy_from_slice(&[((x * 37) % 256) as u8, ((y * 53) % 256) as u8, 120, 255]);
                    }
                }
            }
            let mut b = a.clone();
            bleed_transparent_rgb(&mut a, w, h);
            bleed_ref(&mut b, w, h);
            assert_eq!(a, b, "{w}x{h}");
        }
    }

    fn read_canvas_rgba<'b>(c: &mut Canvas<Surface<'b>>) -> (usize, usize, Vec<u8>) {
        let shot = c.read_pixels(None).unwrap().convert_format(PixelFormat::RGBA32).unwrap();
        let (w, h, pitch) = (shot.width() as usize, shot.height() as usize, shot.pitch() as usize);
        let data = shot.with_lock(|px| {
            (0..h).flat_map(|y| px[y * pitch..y * pitch + w * 4].to_vec()).collect()
        });
        (w, h, data)
    }

    #[test]
    fn backdrop_tile_seams_have_no_black_gaps_across_fractional_zooms() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let (vw, vh) = (320u32, 240u32);
        let mut canvas = Canvas::from_surface(Surface::new(vw, vh, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();

        // Emb01_FoA_EC (1408x960) tests the vertical x=1024 seam; H01_Lin_VL (2944x2176) tests the
        // 4-tile intersection at (1024, 1024) for both horizontal and vertical seams.
        for &(mission, seam_x, seam_y) in &[
            ("Emb01_FoA_EC", TILE as f32, 480.0f32),
            ("H01_Lin_VL", TILE as f32, TILE as f32),
        ] {
            let scene = Scene::load(&gd, mission).unwrap();
            assert!(scene.backdrop.width > TILE, "{mission} must span x={TILE}");
            let mut renderer = SceneRenderer::new(&creator, &bank, &scene).unwrap();

            for &zoom in &[1.0f32, 0.73, 1.37, 1.85] {
                // Place the tile seam inside the viewport with fractional camera coordinates,
                // keeping the entire viewport strictly within the backdrop bounds.
                let cam = Camera {
                    x: seam_x - 157.37 / zoom,
                    y: seam_y - 118.61 / zoom,
                    zoom,
                };
                assert!(cam.x >= 0.0 && cam.x + vw as f32 / zoom <= scene.backdrop.width as f32);
                assert!(cam.y >= 0.0 && cam.y + vh as f32 / zoom <= scene.backdrop.height as f32);

                renderer.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
                assert!(renderer.tiles.iter().flat_map(|t| &t.tex).all(|t| t.scale_mode() == ScaleMode::Linear));
                let (w, h, px) = read_canvas_rgba(&mut canvas);

                for y in 0..h {
                    let black_in_row = (0..w)
                        .filter(|&x| {
                            let o = (y * w + x) * 4;
                            px[o] == 0 && px[o + 1] == 0 && px[o + 2] == 0
                        })
                        .count();
                    assert!(
                        black_in_row < w / 2,
                        "horizontal black seam gap on {mission} at y={y} ({black_in_row}/{w} black px) zoom={zoom}"
                    );
                }
                for x in 0..w {
                    let black_in_col = (0..h)
                        .filter(|&y| {
                            let o = (y * w + x) * 4;
                            px[o] == 0 && px[o + 1] == 0 && px[o + 2] == 0
                        })
                        .count();
                    assert!(
                        black_in_col < h / 2,
                        "vertical black seam gap on {mission} at x={x} ({black_in_col}/{h} black px) zoom={zoom}"
                    );
                }
            }
        }
    }

    /// The pre-AET scanline fill: every edge tested on every row, one rect per span per row.
    fn spans_reference(outline: &[FPoint], holes: &[Vec<FPoint>], vw: i32, vh: i32) -> Vec<(i32, u32, u32)> {
        let mut out = Vec::new();
        if outline.len() < 3 {
            return out;
        }
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for p in outline {
            (min_x, max_x, min_y, max_y) = (min_x.min(p.x), max_x.max(p.x), min_y.min(p.y), max_y.max(p.y));
        }
        if max_x <= 0.0 || min_x >= vw as f32 || max_y <= 0.0 || min_y >= vh as f32 {
            return out;
        }
        let mut edges = Vec::new();
        for ring in std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)) {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                if (a.y - b.y).abs() > 1e-6 {
                    edges.push((a, b));
                }
            }
        }
        for iy in (min_y.floor() as i32).max(0)..(max_y.ceil() as i32).min(vh) {
            let y = iy as f32 + 0.5;
            let mut xs: Vec<f32> = edges
                .iter()
                .filter(|(a, b)| (a.y <= y && b.y > y) || (b.y <= y && a.y > y))
                .map(|(a, b)| a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y))
                .collect();
            if xs.len() < 2 {
                continue;
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.chunks_exact(2) {
                let (x0, x1) = (pair[0].clamp(0.0, vw as f32), pair[1].clamp(0.0, vw as f32));
                if x1 > x0 {
                    out.push((iy, x0.to_bits(), (x1 - x0).to_bits()));
                }
            }
        }
        out
    }

    /// The active-edge scan with merged rows covers exactly the rows and spans of the reference.
    #[test]
    fn polygon_spans_match_reference_scan() {
        let Some(gd) = test_game_data() else { return };
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let nav = scene.nav.as_ref().unwrap();
        let (vw, vh) = (900, 700);
        let mut checked = 0;
        for (zoom, cx, cy) in [(1.0f32, 1500.0f32, 1100.0f32), (0.37, 1400.0, 1000.0), (1.93, 800.0, 1700.0), (0.61, 2400.0, 600.0)] {
            let cam = Camera::centered_on((cx, cy), (vw as u32, vh as u32), zoom);
            for area in &nav.areas {
                let ring = |poly: &[(f32, f32)]| poly.iter().map(|&(x, y)| cam.to_screen(x, y)).collect::<Vec<_>>();
                let (outline, holes) = (ring(&area.outline), area.holes.iter().map(|h| ring(h)).collect::<Vec<_>>());
                let want = spans_reference(&outline, &holes, vw, vh);
                let mut rects = Vec::new();
                collect_polygon_spans(&outline, &holes, vw, vh, &mut rects);
                let mut got: Vec<(i32, u32, u32)> = rects
                    .iter()
                    .flat_map(|r| (0..r.h as i32).map(move |k| (r.y as i32 + k, r.x.to_bits(), r.w.to_bits())))
                    .collect();
                let mut want_sorted = want.clone();
                got.sort_unstable();
                want_sorted.sort_unstable();
                assert_eq!(got, want_sorted, "zoom {zoom}");
                assert!(rects.iter().all(|r| r.h.fract() == 0.0 && r.y.fract() == 0.0));
                checked += want.len();
            }
        }
        assert!(checked > 1000, "{checked} spans");
    }

    #[test]
    fn prison_facade_covers_cell_door_until_cutaway() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        for (mission, dir, iron, wood) in [
            ("H02_Not_EC", "Night", 16973, 16974),
            ("H07_Not_MK", "Custom1", 5064, 5065),
            ("H09_Not_VL", "Fog", 13691, 13692),
            ("H12_Not_MP", "Day", 5064, 5065),
            ("S01_Not_VL", "Day", 5064, 5065),
        ] {
            let mut scene = Scene::load(&gd, mission).unwrap();
            assert!(scene.backdrop_path.parent().unwrap().ends_with(dir));
            // [obs] notpatch.rhs already references mode-specific art. Custom1 uses Day patches.
            for (patch, expected) in [(7, iron), (6, wood)] {
                let sp = scene.world.patches.patches[patch].sprite.unwrap();
                assert_eq!(scene.sprites[sp].placement_at(0).unwrap().bank_frame, expected, "{mission}");
            }
            let cell = scene.world.patches.patches[6].sprite.unwrap();
            assert_eq!(scene.sprites[cell].label, "Nottingham - prison02_porte");
            let cam = Camera::centered_on((566., 2166.), (24, 24), 1.);
            let mut canvas = Canvas::from_surface(Surface::new(24, 24, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut renderer = SceneRenderer::new(&creator, &bank, &scene).unwrap();
            let mut pixels = |scene: &mut Scene, hide_cell| {
                scene.sprites[cell].hidden = hide_cell;
                renderer.draw(&mut canvas, scene, &cam, 0, DrawOptions::default()).unwrap();
                read_canvas_rgba(&mut canvas).2
            };
            assert_eq!(pixels(&mut scene, false), pixels(&mut scene, true), "iron outer door covers wood");
            assert_eq!(scene.activate_patch(7, 1), Some(true));
            assert_ne!(pixels(&mut scene, false), pixels(&mut scene, true), "cell door revealed");
        }
    }

    #[test]
    fn walk_overlay_follows_live_door_locks() {
        let Some(gd) = test_game_data() else { return };
        let mut s = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let h = s.start_hero().unwrap();
        let mut canvas = Canvas::from_surface(Surface::new(64, 64, PixelFormat::RGBA32).unwrap()).unwrap();
        let mut redder_than_green = |s: &Scene, point| {
            canvas.set_draw_color(Color::RGB(0, 0, 0));
            canvas.clear();
            let cam = Camera::centered_on(point, (64, 64), 1.);
            draw_accessible_overlay(&mut canvas, s, &cam, &[h]).unwrap();
            let px = read_canvas_rgba(&mut canvas).2;
            let i = (32 * 64 + 32) * 4;
            px[i] > px[i + 1]
        };
        // H01 StartUp #186 locks gate 20. #191 controls only the frame trigger.
        for locked in [true, false] {
            s.world.patches.set_gate_flag(20, 0, locked, s.nav.as_mut());
            assert_eq!(redder_than_green(&s, (518., 1359.)), locked);
        }
        // Stand on the courtyard side of the drawbridge. Flat 37 is unreachable
        // until at least one of the three courtyard links is unlocked.
        let nav = s.nav.as_ref().unwrap();
        let end = nav.links[nav.door_links[11].unwrap()].b;
        s.sprites[h].motion.as_mut().unwrap().area = Some(end.area);
        assert!(redder_than_green(&s, (1113., 1874.)));
        s.world.patches.set_gate_flag(11, 0, false, s.nav.as_mut());
        assert!(!redder_than_green(&s, (1113., 1874.)));

        // Colour-blind walk overlay uses sky blue for open doors and vermilion-orange for locked doors.
        let mut draw_cb = |s: &Scene, point| {
            canvas.set_draw_color(Color::RGB(0, 0, 0));
            canvas.clear();
            let cam = Camera::centered_on(point, (64, 64), 1.);
            draw_accessible_overlay_with_palette(&mut canvas, s, &cam, &[h], ColorPalette::ColorBlind).unwrap();
            let px = read_canvas_rgba(&mut canvas).2;
            let i = (32 * 64 + 32) * 4;
            (px[i], px[i + 1], px[i + 2])
        };
        s.world.patches.set_gate_flag(20, 0, false, s.nav.as_mut());
        let open_rgb = draw_cb(&s, (518., 1359.));
        assert!(open_rgb.2 > open_rgb.0 + 100, "open door should be blue in cb mode: {open_rgb:?}");
        s.world.patches.set_gate_flag(20, 0, true, s.nav.as_mut());
        let shut_rgb = draw_cb(&s, (518., 1359.));
        assert!(shut_rgb.0 > shut_rgb.2 + 100, "locked door should be orange in cb mode: {shut_rgb:?}");
    }

    #[test]
    fn nottingham_overlay_distinguishes_blocked_ascent_from_open_drop() {
        let Some(mut s) = Scene::test_load("H02_Not_EC") else { return };
        let h = s.start_hero().unwrap();
        let mut canvas = Canvas::from_surface(Surface::new(64, 64, PixelFormat::RGBA32).unwrap()).unwrap();
        let cam = Camera::centered_on((670., 1455.), (64, 64), 1.);
        for (flat, blocked) in [(88, true), (107, false)] {
            s.sprites[h].motion.as_mut().unwrap().area = s.nav.as_ref().unwrap().flat[flat];
            canvas.set_draw_color(Color::RGB(0, 0, 0));
            canvas.clear();
            draw_accessible_overlay(&mut canvas, &s, &cam, &[h]).unwrap();
            let px = read_canvas_rgba(&mut canvas).2;
            let line = px.chunks_exact(4).max_by_key(|c| c[0]).unwrap();
            assert!(line[0] > 200);
            assert_eq!(line[1] < 100, blocked, "flat {flat}: {line:?}");
        }
    }

    #[test]
    fn transparent_shadows_toggle_changes_rendered_shadow_pixels_live() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let focus = scene.default_focus();
        let cam = Camera::centered_on((focus.0 as f32, focus.1 as f32), (320, 240), 1.0);

        let mut canvas = Canvas::from_surface(Surface::new(320, 240, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut renderer = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        assert!(renderer.transparent_shadows);

        fn render_pixels<'a, 'b>(
            r: &mut SceneRenderer<'a, sdl3::surface::SurfaceContext<'b>>,
            c: &mut Canvas<Surface<'b>>,
            scene: &Scene,
            cam: &Camera,
            opts: DrawOptions,
        ) -> Vec<u8> {
            r.draw(c, scene, cam, 0, opts).unwrap();
            read_canvas_rgba(c).2
        }

        let soft_px = render_pixels(&mut renderer, &mut canvas, &scene, &cam, DrawOptions::default());

        renderer.transparent_shadows = false;
        let hard_px = render_pixels(&mut renderer, &mut canvas, &scene, &cam, DrawOptions::default());
        assert_ne!(soft_px, hard_px, "disabling transparent_shadows should change shadow pixels live");

        renderer.transparent_shadows = true;
        let soft_again = render_pixels(&mut renderer, &mut canvas, &scene, &cam, DrawOptions::default());
        assert_eq!(soft_px, soft_again);

        let hard_via_opts = render_pixels(
            &mut renderer,
            &mut canvas,
            &scene,
            &cam,
            DrawOptions { transparent_shadows: false, ..Default::default() },
        );
        assert_eq!(hard_px, hard_via_opts);
    }

    #[test]
    fn stronger_shadows_darkens_character_and_element_shadows_live() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();

        let check = |label: &str, scene: &Scene, idx: usize| {
            let p = scene.sprite_placement_at(idx, 0).unwrap();
            let (fw, fh, _) = bank.decode_565(p.bank_frame).unwrap();
            let focus = (p.x as f32 + fw as f32 * 0.5, p.y as f32 + fh as f32 * 0.5);
            let cam = Camera::centered_on(focus, (160, 160), 1.0);
            let mut canvas = Canvas::from_surface(Surface::new(160, 160, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut renderer = SceneRenderer::new(&creator, &bank, scene).unwrap();
            assert!(!renderer.stronger_shadows);

            renderer.draw(&mut canvas, scene, &cam, 0, DrawOptions::default()).unwrap();
            let normal = read_canvas_rgba(&mut canvas).2;

            renderer.stronger_shadows = true;
            renderer.draw(&mut canvas, scene, &cam, 0, DrawOptions::default()).unwrap();
            let stronger = read_canvas_rgba(&mut canvas).2;

            let mut darker = 0usize;
            for (a, b) in normal.chunks_exact(4).zip(stronger.chunks_exact(4)) {
                if a != b {
                    assert!(b[0] <= a[0] && b[1] <= a[1] && b[2] <= a[2], "{label}: pixel got brighter {a:?} -> {b:?}");
                    if b[0] < a[0] || b[1] < a[1] || b[2] < a[2] {
                        darker += 1;
                    }
                }
            }
            assert!(darker > 0, "{label}: stronger_shadows did not darken any pixels");

            renderer.stronger_shadows = false;
            renderer.draw(&mut canvas, scene, &cam, 0, DrawOptions::default()).unwrap();
            let reverted = read_canvas_rgba(&mut canvas).2;
            assert_eq!(normal, reverted, "{label}: toggling stronger_shadows back off must restore pixels");
        };

        let has_shadow = |scene: &Scene, i: usize| {
            !scene.sprites[i].hidden
                && scene
                    .sprite_placement_at(i, 0)
                    .is_some_and(|p| bank.decode_565(p.bank_frame).is_ok_and(|(_, _, px)| px.contains(&KEY_SHADOW)))
        };

        // City mission: both an unblipped hero shadow and a blipped guard silhouette follow stronger_shadows.
        let h01 = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let h01_infos = sprite_infos(&h01);
        let hero_idx = (0..h01.sprites.len())
            .find(|&i| h01_infos[i].style == Style::Character && !h01.is_blipped(i) && has_shadow(&h01, i))
            .expect("H01_Lin_VL has an unblipped character with shadow pixels");
        let blip_idx = (0..h01.sprites.len())
            .find(|&i| h01_infos[i].style == Style::Character && h01.is_blipped(i) && has_shadow(&h01, i))
            .expect("H01_Lin_VL has a blipped silhouette with shadow pixels");
        check("character", &h01, hero_idx);
        check("blipped", &h01, blip_idx);

        // Soft-shadow map element / cart / target (e.g. cart or element in Emb01_FoA_EC).
        let emb = Scene::load(&gd, "Emb01_FoA_EC").unwrap();
        let emb_infos = sprite_infos(&emb);
        let elem_idx = (0..emb.sprites.len())
            .find(|&i| matches!(emb_infos[i].style, Style::ElementSoft | Style::Target) && has_shadow(&emb, i))
            .expect("Emb01_FoA_EC has a map element/cart/target with shadow pixels");
        check("element", &emb, elem_idx);
    }

    #[test]
    fn blip_silhouette_swaps_to_real_sprite_on_red_scroll_unblip() {
        use crate::script::ScriptRuntime;
        use crate::text::TextSystem;
        use crate::ui::hud::{Hud, MinimapDotKind};

        let Some(gd) = test_game_data() else { return };
        // Forest levels (`SPOK.flag == 1`) never start actors blipped (`0x462156`).
        let forest = Scene::load(&gd, "Emb01_FoA_EC").unwrap();
        assert!(forest.level.forest);
        assert!(
            (0..forest.sprites.len()).all(|i| !forest.is_blipped(i)),
            "forest level must have no blipped sprites"
        );

        // City level (`SPOK.flag == 0`): enemy soldiers start blipped as `Blip00.rhs` silhouettes,
        // and collecting red info scroll `Scroll_treffle_800003c1` runs `RecordUnBlip` on actors 109..=111.
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let mut scene = Scene::load(&gd, "H03_Der_MK").unwrap();
        assert!(!scene.level.forest);
        let blip_rhs = scene.blip_rhs.as_ref().expect("Blip00.rhs loaded").clone();
        let blip_frames: std::collections::HashSet<u32> = blip_rhs.objects[0]
            .groups
            .iter()
            .flat_map(|g| g.frames.iter().map(|f| f.bank_frame))
            .collect();

        let mut rt = ScriptRuntime::load(&gd, &scene).unwrap().expect("H03_Der_MK.scb");
        rt.start(&scene);
        rt.apply(&mut scene);

        let target_ent = 109usize;
        assert!(rt.host.world.entities[target_ent].blipped, "actor 109 starts blipped");
        let target_sp = rt.host.world.entities[target_ent].sprite.expect("actor 109 sprite");
        assert!(scene.is_blipped(target_sp));

        let blipped_frame = scene.sprite_placement_at(target_sp, 0).expect("blipped placement");
        let real_frame = scene.sprites[target_sp].placement_at(0).expect("real placement");
        assert!(
            blip_frames.contains(&blipped_frame.bank_frame),
            "blipped soldier must draw a Blip00.rhs bank frame (got {})",
            blipped_frame.bank_frame
        );
        assert_ne!(
            blipped_frame.bank_frame, real_frame.bank_frame,
            "Blip00 frame must differ from the soldier's real sprite frame"
        );

        // Minimap marks blipped NPCs with grey `MinimapDotKind::Blipped` dots before UnBlip.
        let sys = TextSystem::load(&gd).unwrap();
        let mut hud = Hud::new(&gd, &sys, &scene).unwrap();
        hud.sync_from_scene(&scene, &[], 0);
        let blipped_dots_before = hud
            .actor_dots
            .iter()
            .filter(|&&(_, k)| k == MinimapDotKind::Blipped)
            .count();
        assert!(blipped_dots_before >= 3, "expected blipped minimap dots before UnBlip");

        let focus = scene.sprites[target_sp].pos;
        let cam = Camera::centered_on((focus.0 as f32, focus.1 as f32), (160, 160), 1.0);
        let mut canvas = Canvas::from_surface(Surface::new(160, 160, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut renderer = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        renderer.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
        let (_, _, blipped_px) = read_canvas_rgba(&mut canvas);

        let scroll_idx = scene
            .world
            .scrolls
            .scrolls
            .iter()
            .position(|s| s.script.as_deref() == Some("Scroll_treffle_800003c1"))
            .expect("Scroll_treffle_800003c1");
        let hero = scene.heroes()[0];
        scene.world.scrolls.collect_now(hero, scroll_idx, &mut scene.sprites);
        for t in 1..250u64 {
            rt.tick(&mut scene);
            if !scene.is_blipped(target_sp) {
                break;
            }
            let _ = t;
        }
        assert!(rt.errors.is_empty(), "{:?}", rt.errors);
        for ent in [109usize, 110, 111] {
            assert!(!rt.host.world.entities[ent].blipped, "actor {ent} should be unblipped by scroll");
            let sp = rt.host.world.entities[ent].sprite.unwrap();
            assert!(!scene.is_blipped(sp), "sprite {sp} should be unblipped in scene");
        }

        let unblipped_frame = scene.sprite_placement_at(target_sp, 0).expect("unblipped placement");
        assert_eq!(
            unblipped_frame.bank_frame, real_frame.bank_frame,
            "after RecordUnBlip the soldier must draw its real sprite frame"
        );

        renderer.draw(&mut canvas, &scene, &cam, 0, DrawOptions::default()).unwrap();
        let (_, _, unblipped_px) = read_canvas_rgba(&mut canvas);
        assert_ne!(
            blipped_px, unblipped_px,
            "rendered pixels must change when soldier swaps from Blip00 silhouette to real sprite"
        );

        hud.sync_from_scene(&scene, &[], 0);
        let blipped_dots_after = hud
            .actor_dots
            .iter()
            .filter(|&&(_, k)| k == MinimapDotKind::Blipped)
            .count();
        assert!(
            blipped_dots_after < blipped_dots_before,
            "minimap blipped dot count should drop after RecordUnBlip ({blipped_dots_before} -> {blipped_dots_after})"
        );
    }

    #[test]
    fn sleeping_guard_has_a_green_z_above_his_head() {
        let Some(gd) = test_game_data() else { return };
        // S01's sentry beside the arch in the playtest report.
        let mut scene = Scene::load(&gd, "S01_Not_VL").unwrap();
        let i = scene.ai.npcs.iter().find(|n| scene.feet_of(n.sprite) == (1266., 2278.)).unwrap().sprite;
        assert!(scene.ai.npcs[scene.ai.npc_of(i).unwrap()].napping());
        scene.set_blipped(i, false);
        let tick = 12;
        let c = scene.feet_of(i);
        let head = scene.head_point(i, tick).unwrap();
        assert!(head.1 < c.1);
        let sys = crate::text::TextSystem::load(&gd).unwrap();
        let frames = sys.default_res.picc(NAPPING_PICC).unwrap();
        assert_eq!(frames.len(), 10);
        assert!(frames.iter().all(|f| (f.width, f.height) == (26, 26)));

        let Ok(dir) = std::env::var("RH_SHOT_DIR") else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let (vw, vh) = (480u32, 400u32);
        let mut canvas = Canvas::from_surface(Surface::new(vw, vh, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut sr = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        let mut tex = crate::ui::UiTextures::new(&creator);
        let cam = Camera::centered_on((c.0, c.1 - 35.), (vw, vh), 2.0);
        let mut ui = Ui { canvas: &mut canvas, tex: &mut tex, sys: &sys };
        draw_scene(&mut sr, &mut ui, &scene, None, &cam, tick, DrawOptions::default()).unwrap();
        crate::ui::paint::save_canvas_png(&canvas, &std::path::Path::new(&dir).join("s01_nap.png")).unwrap();
        crate::ai::overlay::draw_with_alpha(&mut canvas, &scene, &scene.ai, &cam, true, true).unwrap();
        crate::ui::paint::save_canvas_png(&canvas, &std::path::Path::new(&dir).join("s01_nap_ai.png")).unwrap();
    }

    /// Knock-out stars sit 10 px above the head point: for a lying victim that is the canvas origin
    /// plus the lying group's `point` (`FUN_00478e50`), i.e. a few px from the feet, not the top of
    /// the frame. `RH_SHOT_DIR=dir` also writes `ko_stars_head.png` there for a visual check.
    #[test]
    fn ko_stars_anchor_on_lying_head_point() {
        let Some(gd) = test_game_data() else { return };
        let mut scene = Scene::load(&gd, "Emb01_FoA_EC").unwrap();
        scene.ai.enabled = false;
        let mut ids: Vec<usize> = scene.actions.npcs.keys().copied().collect();
        ids.sort_unstable();
        let f = scene.default_focus();
        ids.sort_by_key(|&i| {
            let p = scene.feet_of(i);
            ((p.0 - f.0 as f32).abs() + (p.1 - f.1 as f32).abs()) as i64
        });
        let victims: Vec<usize> = ids.into_iter().take(3).collect();
        for (&v, ko) in victims.iter().zip([250u16, 120, 75]) {
            let n = scene.actions.npcs.get_mut(&v).unwrap();
            n.ko_scale = 100;
            n.ko_period = u16::MAX;
            scene.on_npc_hit(v, None, crate::actions::Hit { health: 0, ko });
        }
        for t in 1..=60 {
            scene.step(t);
        }
        let tick = 60;
        let mut checked = 0;
        for &v in &victims {
            if !matches!(scene.npc_state(v), Some(crate::actions::NpcState::KnockedOut { .. })) {
                continue;
            }
            let feet = scene.feet_of(v);
            let head = scene.head_point(v, tick).unwrap();
            // Lying: the head lies within the facing ellipse (≈ 24 × 11 px) of the feet.
            assert!((head.0 - feet.0).abs() <= 30.0 && (head.1 - feet.1).abs() <= 15.0, "{head:?} vs {feet:?}");
            assert!(head != (feet.0, feet.1 - crate::scene::HEAD_Z_LYING), "no authored head point used");
            checked += 1;
        }
        assert!(checked > 0, "no lying KO victim");
        // Stars only once the fall is over (`FUN_0047ac60`): none on the falling frames.
        let lying = ko_star_targets(&scene, tick);
        assert!(!lying.is_empty(), "stars over the lying victims");
        let (tied, _) = lying[0];
        scene.actions.npcs.get_mut(&tied).unwrap().tied = true;
        assert!(!ko_star_targets(&scene, tick).iter().any(|&(i, _)| i == tied), "no stars over a tied body");
        let mut s2 = Scene::load(&gd, "Emb01_FoA_EC").unwrap();
        s2.ai.enabled = false;
        let v = victims[0];
        let n = s2.actions.npcs.get_mut(&v).unwrap();
        (n.ko_scale, n.ko_period) = (100, u16::MAX);
        s2.on_npc_hit(v, None, crate::actions::Hit { health: 0, ko: 250 });
        s2.step(1);
        assert!(matches!(s2.npc_state(v), Some(crate::actions::NpcState::KnockedOut { .. })));
        assert!(!ko_star_targets(&s2, 1).iter().any(|&(i, _)| i == v), "no stars while still falling ({})", s2.sprites[v].anim);

        let Ok(dir) = std::env::var("RH_SHOT_DIR") else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let sys = crate::text::TextSystem::load(&gd).unwrap();
        let (vw, vh) = (480u32, 360u32);
        let mut canvas = Canvas::from_surface(Surface::new(vw, vh, PixelFormat::RGBA32).unwrap()).unwrap();
        let creator = canvas.texture_creator();
        let mut sr = SceneRenderer::new(&creator, &bank, &scene).unwrap();
        let mut tex = crate::ui::UiTextures::new(&creator);
        let c = scene.feet_of(victims[0]);
        let cam = Camera::centered_on(c, (vw, vh), 2.0);
        let mut ui = Ui { canvas: &mut canvas, tex: &mut tex, sys: &sys };
        draw_scene(&mut sr, &mut ui, &scene, None, &cam, tick, DrawOptions::default()).unwrap();
        crate::ui::paint::save_canvas_png(&canvas, &std::path::Path::new(&dir).join("ko_stars_head.png")).unwrap();
    }
    /// H01 drawbridge tower (`Lincoln - Patch01`, anim flags `[1, 0, 0]`, zone `ZP01TourPtLevis`
    /// → `ActivatePatch(5)`): inactive, the patch is the closed front wall and its first FACE list
    /// (2,23) is on; once activated the wall sprite is hidden (`0x550150`, `+9 == 0`) and the second
    /// list (2,24)/(2,25) is on, so a hero in the cutaway room is drawn (playtest: he vanished
    /// behind the wall exactly when he entered). `RH_SHOT_DIR=dir` writes
    /// `h01_tower_closed.png` / `h01_tower_cutaway.png`.
    #[test]
    fn h01_drawbridge_tower_cutaway_shows_the_hero() {
        let Some(gd) = test_game_data() else { return };
        let mut s = Scene::load(&gd, "H01_Lin_VL").unwrap();
        s.ai.enabled = false;
        let patch = s.world.patches.patches.iter().position(|p| p.name == "Lincoln - Patch01").unwrap();
        let wall = s.world.patches.patches[patch].sprite.unwrap();
        let nav = s.nav.clone().unwrap();
        let (area, _) = nav.resolve((1260.0, 1765.0), Some(2), 32).unwrap();
        let feet = nav.areas[area].nearest_free((1260.0, 1765.0), nav.half, 16).unwrap();
        let h = s.heroes()[0];
        {
            let sp = &mut s.sprites[h];
            let a = sp.object().anchor;
            let m = sp.motion.as_deref_mut().unwrap();
            (m.pos, m.area, m.layer) = (feet, Some(area), nav.areas[area].layer);
            sp.pos = m.feet();
            sp.origin = (sp.pos.0 - a.0 as i32, sp.pos.1 - a.1 as i32);
            sp.sort_y = sp.pos.1;
        }
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        // Fraction of the hero's opaque pixels removed by the enabled FACE masks.
        let hidden = |s: &Scene| {
            let p = s.sprite_placement_at(h, 1).unwrap();
            let (w, hh, mut px) = bank.decode_565(p.bank_frame).unwrap();
            let opaque = |px: &[u16]| px.iter().filter(|&&c| c != crate::formats::KEY_TRANSPARENT && c != crate::formats::KEY_TRANSPARENT_ALT).count();
            let before = opaque(&px);
            let layer = s.sprites[h].motion.as_deref().unwrap().layer;
            for i in occlusion::masks_hiding(&s.level, layer, (p.x, p.y, w as i32, hh as i32), feet) {
                if s.world.patches.is_mask_enabled(i) {
                    occlusion::apply_mask(&mut px, w as i32, hh as i32, p.x, p.y, &DecodedMask::new(&s.level.masks[i]).unwrap(), None);
                }
            }
            1.0 - opaque(&px) as f32 / before as f32
        };
        assert!(!s.is_patch_active(patch));
        assert!(!s.sprites[wall].hidden, "inactive single-group patch = closed wall, drawn");
        assert!(hidden(&s) > 0.95, "inside the closed tower the hero is hidden ({})", hidden(&s));
        let shot = |s: &Scene, name: &str| {
            let Ok(dir) = std::env::var("RH_SHOT_DIR") else { return };
            let (vw, vh) = (640u32, 480u32);
            let mut canvas = Canvas::from_surface(Surface::new(vw, vh, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut sr = SceneRenderer::new(&creator, &bank, s).unwrap();
            let cam = Camera::centered_on(feet, (vw, vh), 1.5);
            sr.draw(&mut canvas, s, &cam, 1, DrawOptions::default()).unwrap();
            let (w, hh, rgba) = read_canvas_rgba(&mut canvas);
            crate::text::write_rgba_png(&std::path::Path::new(&dir).join(name), w as u32, hh as u32, &rgba).unwrap();
        };
        shot(&s, "h01_tower_closed.png");
        assert_eq!(s.activate_patch(patch, 1), Some(true));
        assert!(s.sprites[wall].hidden, "activated single-group patch hides the wall overlay");
        assert!(hidden(&s) < 0.5, "cutaway open: the hero is drawn ({})", hidden(&s));
        shot(&s, "h01_tower_cutaway.png");

        // A renderer that already drew him redraws him when only the enabled masks change, at every
        // distinct mask-transition pattern in the room.
        let mut swaps = 0;
        let mut seen_transitions: std::collections::BTreeSet<(Vec<usize>, Vec<usize>)> =
            std::collections::BTreeSet::new();
        let mut spots_to_render = Vec::new();
        for (dx, dy) in (-60..=60).step_by(20).flat_map(|x| (-60..=60).step_by(20).map(move |y| (x, y))) {
            let a = s.sprites[h].object().anchor;
            let sp = &mut s.sprites[h];
            sp.motion.as_deref_mut().unwrap().pos = (feet.0 + dx as f32, feet.1 + dy as f32);
            sp.pos = sp.motion.as_deref().unwrap().feet();
            sp.origin = (sp.pos.0 - a.0 as i32, sp.pos.1 - a.1 as i32);
            sp.sort_y = sp.pos.1;
            let mut sets = Vec::new();
            for on in [false, true] {
                s.world.patches.set_patch_active(patch, on, 1, &mut s.sprites, s.nav.as_mut());
                let p = s.sprite_placement_at(h, 1).unwrap();
                let f = bank.frame(p.bank_frame).unwrap();
                let layer = s.sprites[h].motion.as_deref().unwrap().layer;
                let at = s.sprites[h].walk_state(1).map_or(s.sprites[h].pos, |w| w.pos);
                let mut m = occlusion::masks_hiding(&s.level, layer, (p.x, p.y, f.width.into(), f.height.into()), (at.0 as f32, at.1 as f32));
                m.retain(|&i| s.world.patches.is_mask_enabled(i));
                sets.push(m);
            }
            swaps += usize::from(sets[0] != sets[1] && sets.iter().all(|m| !m.is_empty()));
            if seen_transitions.insert((sets.remove(0), sets.remove(0))) {
                spots_to_render.push((dx, dy));
            }
        }
        assert!(swaps > 0, "no spot where one mask replaces another");

        let cam = Camera::centered_on(feet, (256, 256), 1.0);
        let new_canvas = || Canvas::from_surface(Surface::new(256, 256, PixelFormat::RGBA32).unwrap()).unwrap();
        let (mut canvas, mut fresh) = (new_canvas(), new_canvas());
        let (creator, fresh_creator) = (canvas.texture_creator(), fresh.texture_creator());
        let mut kept = SceneRenderer::new(&creator, &bank, &s).unwrap();
        let mut sr = SceneRenderer::new(&fresh_creator, &bank, &s).unwrap();
        for (dx, dy) in spots_to_render {
            let a = s.sprites[h].object().anchor;
            let sp = &mut s.sprites[h];
            sp.motion.as_deref_mut().unwrap().pos = (feet.0 + dx as f32, feet.1 + dy as f32);
            sp.pos = sp.motion.as_deref().unwrap().feet();
            sp.origin = (sp.pos.0 - a.0 as i32, sp.pos.1 - a.1 as i32);
            sp.sort_y = sp.pos.1;
            for on in [false, true] {
                s.world.patches.set_patch_active(patch, on, 1, &mut s.sprites, s.nav.as_mut());
                kept.draw(&mut canvas, &s, &cam, 1, DrawOptions::default()).unwrap();
                sr.clear_frame_caches();
                sr.draw(&mut fresh, &s, &cam, 1, DrawOptions::default()).unwrap();
                assert!(read_canvas_rgba(&mut canvas) == read_canvas_rgba(&mut fresh), "stale hero at {dx},{dy}, open: {on}");
            }
        }
    }

    /// Multi-group patches after `ActivatePatch` (`0x550150`): group 149 plays once (`+0xb`), then
    /// `FUN_00550070` (from the element tick `FUN_004aa2f0`) shows group 150 when the patch has one;
    /// otherwise the element is hidden, after painting 149's last frame into the backdrop when
    /// `flags[1]` is set (`FUN_0054fc40(1)`). H01's drawbridge (`Pont_levis`, `[1, 1, 0]`,
    /// `flags[1] = 1`) thus stays lowered under every character, its mechanism (`[1, 1, 1]`) shows
    /// group 150, and Tac19's `hiding Pc` (`[1, 1, 0]`, `flags[1] = 0`) vanishes.
    #[test]
    fn multi_group_patches_finish_opening() {
        let Some(gd) = test_game_data() else { return };
        let mut s = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let find = |s: &Scene, name: &str| s.world.patches.patches.iter().position(|p| p.name == name).unwrap();
        let (bridge, mech) = (find(&s, "Lincoln - Pont_levis"), find(&s, "Lincoln - mecanisme"));
        let bs = s.world.patches.patches[bridge].sprite.unwrap();
        let len = crate::anim::group_ticks(&s.sprites[bs].object().groups[1]);
        assert!(len > 1);
        for p in [bridge, mech] {
            s.world.patches.set_patch_active(p, true, 10, &mut s.sprites, s.nav.as_mut());
            assert!(s.world.patches.patches[p].opening);
        }
        s.world.step(10 + len - 1, &mut s.sprites, s.nav.as_mut());
        assert!(s.world.patches.patches[bridge].opening, "149 still playing");
        assert_eq!((s.sprites[bs].group, s.sprites[bs].hidden), (1, false));
        assert!(s.world.patches.baked_sprites().is_empty());
        s.world.step(10 + len + 100, &mut s.sprites, s.nav.as_mut());
        assert!(!s.world.patches.patches[bridge].opening);
        assert!(s.world.patches.is_baked(bridge), "bridge end frame painted into the backdrop");
        assert_eq!(s.world.patches.baked_sprites(), vec![bs]);
        let last = s.sprites[bs].object().groups[1].frames.last().unwrap().bank_frame;
        assert_eq!(s.sprite_placement_at(bs, 10 + len + 500).unwrap().bank_frame, last, "lowered bridge kept");
        let ms = s.world.patches.patches[mech].sprite.unwrap();
        assert!(!s.world.patches.is_baked(mech));
        assert_eq!((s.sprites[ms].group, s.sprites[ms].hidden), (2, false), "mechanism shows group 150");
        // Deactivation wipes the baked frame (`FUN_0054fc40(0)`) and shows group 148 again.
        s.world.patches.set_patch_active(bridge, false, 900, &mut s.sprites, s.nav.as_mut());
        assert!(!s.world.patches.is_baked(bridge));
        assert_eq!((s.sprites[bs].group, s.sprites[bs].hidden), (0, false));

        let mut t = Scene::load(&gd, "Tac19_FoB_EC").unwrap();
        let hide = t.world.patches.patches.iter().position(|p| p.name.ends_with("hiding Pc") && !p.bakes && p.multi_group).unwrap();
        let hs = t.world.patches.patches[hide].sprite.unwrap();
        t.world.patches.set_patch_active(hide, true, 5, &mut t.sprites, t.nav.as_mut());
        assert!(!t.sprites[hs].hidden, "149 plays first");
        t.world.step(5000, &mut t.sprites, t.nav.as_mut());
        assert!(t.sprites[hs].hidden, "no 150 and nothing painted: the element is hidden");
    }

    /// WP-4 / P3-2: outline colours follow the actor constructors (`+0x94`) [bin]: PCs green,
    /// civilians blue, soldiers of either side red (`FUN_004a5c30`), armoured soldiers / VIP civilians purple.
    #[test]
    fn outline_colours_follow_actor_constructors() {
        let Some(gd) = test_game_data() else { return };
        let scene = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let infos = sprite_infos(&scene);
        for h in scene.heroes() {
            assert_eq!(infos[h].outline, OUTLINE_PC, "hero {h}");
        }
        for (&i, n) in &scene.actions.npcs {
            let a = scene.actors.iter().find(|a| (a.x as i32, a.y as i32) == scene.sprites[i].pos && a.kind != ActorKind::Hero && a.kind != ActorKind::Target);
            let Some(a) = a else { continue };
            let want = match a.kind {
                ActorKind::Pc => OUTLINE_PC,
                _ if n.armoured || n.vip_civilian => OUTLINE_SPECIAL,
                ActorKind::Soldier => OUTLINE_ENEMY,
                _ => OUTLINE_CIVILIAN,
            };
            assert_eq!(infos[i].outline, want, "sprite {i} {:?}", a.kind);
        }
        assert!(infos.iter().any(|x| x.outline == OUTLINE_ENEMY));
    }

    /// A hero under a tree shows through it, unless he lies in ambush.
    #[test]
    fn a_hidden_hero_shows_through() {
        let Some(gd) = test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let mut scene = Scene::load(&gd, "Tac03_FoC_MP").unwrap();
        let h = scene.heroes()[0];
        let shot = |scene: &Scene, on: bool| {
            let mut canvas = Canvas::from_surface(sdl3::surface::Surface::new(200, 200, PixelFormat::RGBA32).unwrap()).unwrap();
            let creator = canvas.texture_creator();
            let mut r = SceneRenderer::new(&creator, &bank, scene).unwrap();
            r.occluded_outlines = on;
            r.draw(&mut canvas, scene, &Camera::centered_on((960., 400.), (200, 200), 1.), 0, DrawOptions::default()).unwrap();
            canvas.read_pixels(None).unwrap().with_lock(|px| px.to_vec())
        };
        let s = &mut scene.sprites[h];
        let m = s.motion.as_deref_mut().unwrap();
        (m.pos, m.layer, m.anim) = ((960., 430.), 0, 0);
        s.anim = 0;
        s.pos = (960, 430);
        s.sort_y = 430;
        let a = s.object().anchor;
        s.origin = (960 - a.0 as i32, 430 - a.1 as i32);
        assert!(!scene.ambush_posture(h));
        let changed = |scene: &Scene| shot(scene, true).chunks(4).zip(shot(scene, false).chunks(4)).filter(|(a, b)| a != b).count();
        let shown = changed(&scene);
        assert!(shown > 400, "{shown} pixels of him and his outline");
        scene.sprites[h].anim = crate::actions::bush::HIDE_START;
        assert!(scene.ambush_posture(h));
        let lying = changed(&scene);
        assert!(lying + 200 < shown, "{lying} of {shown}");
    }
}
