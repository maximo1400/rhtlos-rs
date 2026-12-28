//! Render-only motion between the pictures of the scenery **[eng]**. Game time and hit tests stay discrete.
use super::*;
use crate::formats::rhs::RhsFrame;
use crate::scene::Sprite;
use sdl3::pixels::FColor;
use sdl3::render::{Vertex, VertexIndices};

/// What goes from place to place: it glides. The rest changes where it is: one picture fades into the next.
const TRAVELLERS: [&str; 9] = ["canard", "corbeau", "papillon", "mouches", "pigeon", "cochon", "poule", "vache", "grenouille"];
/// What can be seen through. Two of these on top of each other would be too dense.
const THIN: [&str; 3] = ["fumee", "bulles", "poussiere"];
/// A picture shown for longer than this many ticks is a rest, not slow travel.
const LONGEST: u64 = 8;
/// The farthest a glide goes, in original pixels: beyond it something has jumped, like a frog into the pond.
const FARTHEST: f32 = 24.;
/// Pictures further apart than this are not the same thing changing.
const NEAR: i32 = 6;

/// How far a sprite is on its way from the picture shown to the next.
#[derive(Clone, Copy)]
pub(super) struct Way {
    /// Bank frame of the next picture.
    pub next: u32,
    /// 0 to 1.
    pub part: f32,
}

impl Way {
    /// `None`: it rests, or is no scenery.
    pub fn of(s: &Sprite, tick: u64, fraction: f32) -> Option<Self> {
        Some(at(s, tick, fraction)?.2)
    }

    /// Something that goes from `now` to its value at the next picture.
    pub fn lerp(self, now: f32, next: f32) -> f32 {
        now + (next - now) * self.part
    }
}

/// The picture shown, the next one, and how far it is between them.
fn at(s: &Sprite, tick: u64, fraction: f32) -> Option<(&RhsFrame, &RhsFrame, Way)> {
    if s.kind != SpriteKind::Element || s.anim_hold || s.walk.is_some() || s.motion.is_some() {
        return None;
    }
    let g = s.group();
    let total = g.total_ticks();
    if total == 0 || g.frames.len() < 2 {
        return None;
    }
    let mut time = tick.saturating_sub(s.anim_start) % total;
    let i = g.frames.iter().position(|f| {
        let here = time < crate::anim::frame_ticks(f);
        time -= if here { 0 } else { crate::anim::frame_ticks(f) };
        here
    })?;
    let (now, next) = (&g.frames[i], &g.frames[(i + 1) % g.frames.len()]);
    let duration = crate::anim::frame_ticks(now);
    let part = (time as f32 + fraction) / duration as f32;
    (duration <= LONGEST).then_some((now, next, Way { next: next.bank_frame, part }))
}

#[derive(Clone, Copy)]
pub(super) struct Motion {
    pub dst: FRect,
    // Shift of the top-left, top-right and bottom-left corners in screen pixels.
    corners: Option<[(f32, f32); 3]>,
    pub fade: Option<Fade>,
}

/// The next picture, drawn over this one.
#[derive(Clone, Copy)]
pub(super) struct Fade {
    pub next: u32,
    pub dst: FRect,
    pub corners: [(f32, f32); 3],
    /// Opacity of the picture shown and of the next: colour, then shadow.
    pub now: [f32; 2],
    pub then: [f32; 2],
}

impl Motion {
    pub fn sample(s: &Sprite, bank: &SpriteBank, tick: u64, fraction: f32, mut dst: FRect) -> Self {
        let still = Self { dst, corners: None, fade: None };
        let Some((f, next, way)) = at(s, tick, fraction) else { return still };
        let name = s.label.as_str();
        let phase = way.part;
        let (Some(size), Some(n)) = (bank.frame(f.bank_frame), bank.frame(next.bank_frame)) else { return still };
        let (w, h) = (size.width as f32, size.height as f32);
        if w == 0. || h == 0. {
            return still;
        }
        let (kx, ky) = (dst.w / w, dst.h / h);
        if name.ends_with(" - moulin") {
            // One frame of blade travel in each mill's projected plane. The coefficients
            // fit the silhouettes of consecutive RHS frames, in object coordinates.
            let shift = |f: &RhsFrame, (w, h): (f32, f32), phase: f32, (u, v): (f32, f32)| {
                let (x, y) = (f.x as f32 + u * w, f.y as f32 + v * h);
                let (dx, dy) = if name.starts_with("Leicester") {
                    (7.53 - 0.0072 * x - 0.0385 * y, -9.42 + 0.0404 * x + 0.0165 * y)
                } else {
                    (9.61 - 0.0165 * x - 0.0520 * y, -10.85 + 0.0572 * x + 0.0197 * y)
                };
                (dx * phase * kx, dy * phase * ky)
            };
            let ends = [(0., 0.), (1., 0.), (0., 1.)];
            // The next picture, turned back to where the blades are now, so that the boards' grain does not jump either.
            let fade = Fade {
                next: next.bank_frame,
                dst: FRect::new(
                    dst.x + (next.x as f32 - f.x as f32) * kx,
                    dst.y + (next.y as f32 - f.y as f32) * ky,
                    n.width as f32 * kx,
                    n.height as f32 * ky,
                ),
                corners: ends.map(|e| shift(next, (n.width as f32, n.height as f32), phase - 1., e)),
                now: [(2. - 2. * phase).min(1.), 1. - phase],
                then: [(2. * phase).min(1.), phase],
            };
            return Self { corners: Some(ends.map(|e| shift(f, (w, h), phase, e))), fade: Some(fade), ..still };
        }
        if TRAVELLERS.iter().any(|t| name.contains(t)) {
            // By their middles: the wings open and close.
            let dx = next.x as f32 - f.x as f32 + (n.width as f32 - w) * 0.5;
            let dy = next.y as f32 - f.y as f32 + (n.height as f32 - h) * 0.5;
            if dx.hypot(dy) < FARTHEST {
                dst.x += dx * phase * kx;
                dst.y += dy * phase * ky;
            }
            return Self { dst, ..still };
        }
        let (dx, dy) = (next.x as i32 - f.x as i32, next.y as i32 - f.y as i32);
        if next.bank_frame == f.bank_frame || dx.abs() > NEAR || dy.abs() > NEAR {
            return still;
        }
        // Of what is solid one of the two is always whole, so that the ground never shines through.
        let thin = [1. - phase, phase];
        let solid = [(2. - 2. * phase).min(1.), (2. * phase).min(1.)];
        let [now, then] = if THIN.iter().any(|t| name.contains(t)) { thin } else { solid };
        let to = FRect::new(dst.x + dx as f32 * kx, dst.y + dy as f32 * ky, n.width as f32 * kx, n.height as f32 * ky);
        Self { fade: Some(Fade { next: next.bank_frame, dst: to, corners: Default::default(), now: [now, thin[0]], then: [then, thin[1]] }), ..still }
    }

    pub fn copy<T: RenderTarget>(self, canvas: &mut Canvas<T>, tex: &Texture, opacity: f32) -> Result<()> {
        if self.corners.is_none() && opacity >= 1. {
            canvas.copy(tex, None, self.dst)?;
            return Ok(());
        }
        let [a, b, c] = self.corners.unwrap_or_default();
        quad(canvas, tex, self.dst, [a, b, c], opacity)
    }
}

/// `tex` over `d`, its corners moved, at this opacity.
pub(super) fn quad<T: RenderTarget>(canvas: &mut Canvas<T>, tex: &Texture, d: FRect, [a, b, c]: [(f32, f32); 3], opacity: f32) -> Result<()> {
    let vertices = [(0., 0.), (1., 0.), (0., 1.), (0., 1.), (1., 0.), (1., 1.)].map(|(u, v)| Vertex {
        position: FPoint::new(
            d.x + a.0 + u * (d.w + b.0 - a.0) + v * (c.0 - a.0),
            d.y + a.1 + v * (d.h + c.1 - a.1) + u * (b.1 - a.1),
        ),
        color: FColor::RGBA(1., 1., 1., opacity),
        tex_coord: FPoint::new(u, v),
    });
    canvas.render_geometry(&vertices, Some(tex), VertexIndices::Sequential)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenery_moves_between_poses() {
        let Some(gd) = crate::gamedata::test_game_data() else { return };
        let bank = SpriteBank::open_game_shared(&gd).unwrap();
        let scene = Scene::load(&gd, "H04_Lei_VL").unwrap();
        let dst = FRect::new(0., 0., 250., 250.);
        let find = |name: &str| scene.sprites.iter().find(|s| s.label.contains(name)).expect(name);
        let mill = Motion::sample(find("moulin"), &bank, 0, 0.5, dst);
        assert!(mill.corners.is_some_and(|corners| corners[0] != corners[1]));
        for name in ["canard", "papillon"] {
            let m = Motion::sample(find(name), &bank, 0, 0.5, dst);
            assert!(m.dst.x != dst.x || m.dst.y != dst.y, "{name}");
            assert!(m.fade.is_none(), "{name}");
        }
        let fade = |name, tick, part| Motion::sample(find(name), &bank, tick, part, dst).fade.expect(name);
        // Three ticks a picture: nothing of the next at first, both whole in the middle, only the next at last.
        assert_eq!((fade("drapeau", 0, 0.).now[0], fade("drapeau", 0, 0.).then[0]), (1., 0.));
        assert_eq!((fade("drapeau", 1, 0.5).now[0], fade("drapeau", 1, 0.5).then[0]), (1., 1.));
        assert!(fade("drapeau", 2, 0.999).now[0] < 0.01);
        let smoke = fade("fumee", 1, 0.5);
        assert_eq!((smoke.now[0], smoke.then[0]), (0.5, 0.5));
    }
}
