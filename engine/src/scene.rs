//! A loaded mission turned into drawable, animated sprites (no SDL here).

use crate::anim::{self, AnimTable, Route, Stride};
use crate::formats::actors::{Actor, ActorKind, parse_actors};
use crate::formats::backdrop::{Image565, PendingBackdrop};
use crate::formats::level::{Element, Level};
use crate::formats::mission::Mission;
use crate::formats::profile::Profiles;
use crate::formats::rhs::{Rhs, RhsGroup, RhsObject};
use crate::gamedata::GameData;
use crate::nav::NavMesh;
use crate::orders::Mover;
use anyhow::{Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// Length of one game/animation tick in seconds: 40 ms (Game.exe frame limiter, see `anim`).
pub const TICK_SECONDS: f64 = anim::TICK_MS as f64 / 1000.0;
pub const PICK_TOLERANCE: f32 = 5.0;

/// [eng]
pub const PICK_CHARACTER_PX: f32 = 24.0;
/// [eng]
pub const PICK_ITEM_PX: f32 = 20.0;
pub const PICK_EXACT_ZOOM: f32 = 1.0;
pub const PICK_FULL_SLACK_ZOOM: f32 = 0.75;

/// [eng]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PickSlack {
    pub character: f32,
    pub item: f32,
}

impl PickSlack {
    pub fn for_zoom(zoom: f32) -> PickSlack {
        let z = zoom.max(0.05);
        let ramp = ((PICK_EXACT_ZOOM - z) / (PICK_EXACT_ZOOM - PICK_FULL_SLACK_ZOOM)).clamp(0.0, 1.0);
        PickSlack { character: PICK_CHARACTER_PX * ramp / z, item: PICK_ITEM_PX * ramp / z }
    }

    pub fn is_exact(&self) -> bool {
        self.character <= 0.0 && self.item <= 0.0
    }
}

/// Map rectangle `(x, y, w, h)` of `sprite`'s frame at `tick` (as the renderer places it).
pub fn sprite_rect_at(sprite: &Sprite, frame_sizes: &[(u16, u16)], tick: u64) -> Option<(f32, f32, f32, f32)> {
    let pl = sprite.placement_at(tick)?;
    let &(w, h) = frame_sizes.get(pl.bank_frame as usize)?;
    Some((pl.x as f32, pl.y as f32, w as f32, h as f32))
}

/// Distance from `p` to the centre of `sprite`'s frame at `tick`.
pub fn sprite_centre_distance(sprite: &Sprite, frame_sizes: &[(u16, u16)], p: (f32, f32), tick: u64) -> Option<f32> {
    let (x, y, w, h) = sprite_rect_at(sprite, frame_sizes, tick)?;
    Some((p.0 - (x + w / 2.0)).hypot(p.1 - (y + h / 2.0)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpriteKind {
    Element,
    Patch,
    Hero,
    Actor,
    /// [obs, visual]
    Target,
    Scroll,
    Bonus,
    Cart,
}

#[derive(Clone)]
pub struct Sprite {
    pub kind: SpriteKind,
    pub label: String,
    pub rhs: Arc<Rhs>,
    pub object: usize,
    pub group: usize,
    pub pos: (i32, i32),
    pub origin: (i32, i32),
    pub sort_y: i32,
    pub anim: u16,
    pub walk: Option<Rc<Walk>>,
    pub hidden: bool,
    pub anim_start: u64,
    pub anim_hold: bool,
    pub motion: Option<Box<Mover>>,
}

pub struct Walk {
    pub route: Route,
    pub stride: Stride,
    pub table: AnimTable,
    /// Ticks of head start, so that walkers on the same path do not move in lockstep.
    pub offset: u64,
}

/// Where a walking sprite is at a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkState {
    pub pos: (i32, i32),
    pub dir: u8,
    pub group: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub bank_frame: u32,
    pub x: i32,
    pub y: i32,
}

impl Sprite {
    pub fn object(&self) -> &RhsObject {
        &self.rhs.objects[self.object]
    }
    pub fn group(&self) -> &RhsGroup {
        &self.object().groups[self.group]
    }
    /// Position, facing and group of a walking sprite at `tick`.
    pub fn walk_state(&self, tick: u64) -> Option<WalkState> {
        if let Some(m) = self.motion.as_deref() {
            return m.is_moving().then_some(WalkState {
                pos: m.feet(),
                dir: m.dir,
                group: m.group,
            });
        }
        let w = self.walk.as_ref()?;
        let t = tick + w.offset;
        let (pos, dir) = w.route.at(w.stride.distance_at(t));
        let group = w.table.group(self.object(), self.anim, dir)?;
        Some(WalkState { pos, dir, group })
    }

    /// Depth-sort key at `tick` (walkers sort by their current feet).
    pub fn sort_y_at(&self, tick: u64) -> i32 {
        self.walk_state(tick).map_or(self.sort_y, |w| w.pos.1)
    }

    pub fn placement_at(&self, tick: u64) -> Option<Placement> {
        if let Some(m) = self.motion.as_deref().filter(|m| m.is_moving()) {
            let a = self.object().anchor;
            let g = self.object().groups.get(m.group)?;
            let f = g
                .frames
                .get(m.frame.min(g.frames.len().saturating_sub(1)))?;
            let (x, y) = m.feet();
            return Some(Placement {
                bank_frame: f.bank_frame,
                x: x - a.0 as i32 + f.x as i32,
                y: y - a.1 as i32 + f.y as i32,
            });
        }
        let (group, origin, t) = match self.walk_state(tick) {
            Some(w) => {
                let a = self.object().anchor;
                let t = tick + self.walk.as_ref().map_or(0, |w| w.offset);
                (
                    &self.object().groups[w.group],
                    (w.pos.0 - a.0 as i32, w.pos.1 - a.1 as i32),
                    t,
                )
            }
            None => (
                self.group(),
                self.origin,
                tick.saturating_sub(self.anim_start),
            ),
        };
        let fi = if self.anim_hold && t >= anim::group_ticks(group) {
            group.frames.len().checked_sub(1)?
        } else {
            anim::frame_index_at(group, t)?
        };
        let f = &group.frames[fi];
        Some(Placement {
            bank_frame: f.bank_frame,
            x: origin.0 + f.x as i32,
            y: origin.1 + f.y as i32,
        })
    }

    /// Map position of the object canvas origin (feet − anchor, lift included) and the group drawn at `tick`.
    pub fn canvas_at(&self, tick: u64) -> Option<((i32, i32), &RhsGroup)> {
        let a = self.object().anchor;
        match self.walk_state(tick) {
            Some(w) => Some(((w.pos.0 - a.0 as i32, w.pos.1 - a.1 as i32), self.object().groups.get(w.group)?)),
            None => Some((self.origin, self.object().groups.get(self.group)?)),
        }
    }

    /// FUN_00478e50 FUN_00478c20 [bin] FUN_005bdd30 FUN_005bfef0 [bin + data]
    pub fn head_point_at(&self, tick: u64, pose: HeadPose) -> Option<(f32, f32)> {
        let (o, g) = self.canvas_at(tick)?;
        let a = self.object().anchor;
        let feet = ((o.0 + a.0 as i32) as f32, (o.1 + a.1 as i32) as f32);
        if pose == HeadPose::Lying {
            let authored = |g: &RhsGroup| g.point != (0, 0) && g.point != a;
            // Orders 0x30, 0x6c and 0x73 count as lying (`0x47ac60`) [bin].
            let lying_group = || {
                let obj = self.object();
                let gi = obj.groups.iter().position(|x| std::ptr::eq(x, g))?;
                let dir = obj.groups[..=gi].iter().rev().take_while(|x| x.anim_id == g.anim_id).count() - 1;
                LYING_HEAD_ANIMS.iter().find_map(|&id| obj.group_for(id, dir).filter(|x| authored(x)))
            };
            if let Some(g) = Some(g).filter(|g| authored(g)).or_else(lying_group) {
                let (px, py) = (g.point.0 as i32, g.point.1 as i32);
                return Some(((o.0 + px) as f32, (o.1 + py) as f32));
            }
            return Some((feet.0, feet.1 - HEAD_Z_LYING));
        }
        let (ahead, z) = match pose {
            HeadPose::Crouched => ((0.0, 0.0), HEAD_Z_CROUCHED),
            HeadPose::Rider => ((0.0, 0.0), HEAD_Z_RIDER),
            HeadPose::OnHands => ((0.0, 0.0), HEAD_Z_ON_HANDS),
            HeadPose::Bent(dir) => (crate::actions::items::dir_offset(dir, HEAD_BENT_AHEAD), HEAD_Z_STANDING),
            HeadPose::Standing | HeadPose::Lying => ((0.0, 0.0), HEAD_Z_STANDING),
        };
        Some((feet.0 + ahead.0, feet.1 + ahead.1 - z))
    }
}

/// The posture cases of the head point `FUN_00478c20` (jump table `0x478de4` on `sprite+0x8c`) [bin].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadPose {
    /// 1, 4, 5, 6, 9, 0xb, 0xe, 0xf, 0x15, 0x17, 0x18 (`0x478c78`).
    Standing,
    /// The same postures with vfunc `+0xf4` (rider) true.
    Rider,
    /// 8, 10, 0x14, 0x16 (`0x478cde`).
    Crouched,
    /// 3, 0xc, 0xd, 0x11, 0x12 (`0x478cfd`; `FUN_00478e50` takes the group point instead).
    Lying,
    /// 0x10, on Little John's hands (`0x478cbf`).
    OnHands,
    /// 0x13, an archer bent over the parapet, facing `dir` (`0x478d6d`).
    Bent(u8),
}

/// FUN_00478c20 0x478c20 [bin]
pub const HEAD_Z_STANDING: f32 = 45.0;
/// Posture 0x10 (on Little John's hands): `z + 85` (`0x478cbf`, `[0x677b44]`) [bin].
pub const HEAD_Z_ON_HANDS: f32 = 85.0;
/// Posture 0x13 (bent archer): 40 px along the facing (`0x478d77`: `FUN_005fc580(FUN_004135b0(), 40.0)`, the
/// facing vector of `FUN_005fcd40(dir, 0.5736)`), then `z + 45` [bin].
pub const HEAD_BENT_AHEAD: f32 = 40.0;
/// Standing head height of a rider (`vfunc +0xf4` true, `0x478c20` tail: `z + 60` instead of 45) [bin].
pub const HEAD_Z_RIDER: f32 = 60.0;
pub const HEAD_Z_CROUCHED: f32 = 25.0;
pub const HEAD_Z_LYING: f32 = 5.0;
/// [data]
const LYING_HEAD_ANIMS: [u16; 2] = [48, 0x6c];

pub fn sprite_contains_point(
    sprite: &Sprite,
    frame_sizes: &[(u16, u16)],
    p: (f32, f32),
    tick: u64,
    tolerance: f32,
) -> bool {
    let Some(placement) = sprite.placement_at(tick) else {
        return false;
    };
    let Some(&(w, h)) = frame_sizes.get(placement.bank_frame as usize) else {
        return false;
    };
    p.0 >= placement.x as f32 - tolerance
        && p.0 <= placement.x as f32 + w as f32 + tolerance
        && p.1 >= placement.y as f32 - tolerance
        && p.1 <= placement.y as f32 + h as f32 + tolerance
}

pub(crate) fn pickup_hit(
    sprite: &Sprite,
    frame_sizes: &[(u16, u16)],
    bank: Option<&crate::formats::bank::SpriteBank>,
    p: (f32, f32),
    tick: u64,
) -> bool {
    let Some(pl) = sprite.placement_at(tick) else { return false };
    let (x, y) = (p.0.floor() as i32 - pl.x, p.1.floor() as i32 - pl.y);
    if let Some(bank) = bank {
        use crate::formats::{KEY_TRANSPARENT, KEY_TRANSPARENT_ALT};
        return !matches!(bank.pixel(pl.bank_frame, x, y), None | Some(KEY_TRANSPARENT | KEY_TRANSPARENT_ALT));
    }
    frame_sizes.get(pl.bank_frame as usize).is_some_and(|&(w, h)| {
        (0..w as i32).contains(&x) && (0..h as i32).contains(&y)
    })
}

/// Without a bank (missing or unmappable `.bks`), the sizes still come from the `.dic` index so frame-rectangle
/// picking keeps working.
fn open_sprite_frames(
    gd: &GameData,
    warnings: &mut Vec<String>,
) -> (Option<Arc<crate::formats::bank::SpriteBank>>, Vec<(u16, u16)>) {
    use crate::formats::bank::SpriteBank;
    match SpriteBank::open_game_shared(gd) {
        Ok(bank) => {
            let sizes = bank.frames.iter().map(|f| (f.width, f.height)).collect();
            (Some(bank), sizes)
        }
        Err(e) => {
            warnings.push(format!("sprite bank not opened: {e:#}"));
            let sizes = gd
                .read(&["DATA", "robinhood.dic"])
                .and_then(|d| SpriteBank::frame_dimensions(&d))
                .map_err(|e| warnings.push(format!("sprite frame sizes not read: {e:#}")))
                .unwrap_or_default();
            (None, sizes)
        }
    }
}

pub type Crossing = (usize, (f32, f32), bool);

/// A character as an obstacle ([`Scene::body`]).
struct Body {
    at: (f32, f32),
    area: usize,
    size: (f32, f32),
    down: bool,
}

/// Farther off than this nobody is within reach of a stride ([`crate::avoid`]'s sight, a radius and the stride itself).
const CROWD: f32 = 100.0;

/// Who and what walker `i` has to mind on his way; `meant` = is the walk to that person?
///
/// The original leaves out only the person the walk goes to (`+0x120`, `0x5612e5..0x5612ed`). Orders carry no such
/// person here **[eng]**: everybody at the end of the walk is left out, unless it is a walk to a place
/// ([`crate::avoid::Avoid::to_place`]) or that of an NPC after somebody else.
fn others_around(
    m: &Mover,
    i: usize,
    bodies: &[Option<Body>],
    melee: bool,
    load: Option<usize>,
    meant: impl Fn(usize, bool) -> bool,
    carts: &[Vec<(f32, f32)>],
) -> Vec<crate::avoid::Shape> {
    use crate::avoid::{Circle, Shape};
    if m.climb.transit.is_some() || m.climb.at_link.is_some() || m.climb.shaft.is_some() {
        return Vec::new();
    }
    let Some(goal) = m.path.last().map(|p| p.pos) else { return Vec::new() };
    let people = bodies.iter().enumerate()
        .filter(|&(j, _)| j != i && Some(j) != load)
        .filter_map(|(j, b)| Some((j, b.as_ref()?)))
        .filter(|(_, b)| (b.at.0 - m.pos.0).abs() <= CROWD && (b.at.1 - m.pos.1).abs() <= CROWD)
        .filter(|(_, b)| Some(b.area) == m.area && b.at != m.pos && !(melee && b.down))
        .map(|(j, b)| (meant(j, b.down), Circle::new(b.at, b.size)))
        .filter(|(meant, c)| !meant || (c.at.0 - goal.0).hypot(c.at.1 - goal.1) > c.rim)
        .map(|(_, c)| Shape::Round(c));
    // `0x4ecc60`: the footprints within reach (`[0x677554]`).
    let near = |p: &&Vec<(f32, f32)>| {
        let off = |v: fn(&(f32, f32)) -> f32, at: f32| {
            p.iter().map(v).fold(f32::MAX, f32::min) <= at + 64.0 && p.iter().map(v).fold(f32::MIN, f32::max) >= at - 64.0
        };
        off(|q| q.0, m.pos.0) && off(|q| q.1, m.pos.1)
    };
    people.chain(carts.iter().filter(near).flat_map(|p| Shape::cart(p))).collect()
}

fn element_sort_y(e: &Element, obj: &RhsObject) -> i32 {
    if e.poly.is_empty() && e.flags[2] == 0 && e.z == 0 {
        i32::MIN + 1
    } else if let Some(max) = e.poly.iter().map(|p| p.1 as i32).max() {
        max
    } else if obj.anchor != (0, 0) {
        e.y as i32 + obj.anchor.1 as i32
    } else {
        e.y as i32 + obj.max_size.1 as i32
    }
}

pub struct Scene {
    pub mission_name: String,
    pub mission: Mission,
    pub level: Level,
    pub backdrop: Arc<Image565>,
    pub backdrop_path: PathBuf,
    pub frame_sizes: Vec<(u16, u16)>,
    /// FUN_005b9e30
    pub bank: Option<Arc<crate::formats::bank::SpriteBank>>,
    pub sprites: Vec<Sprite>,
    pub actors: Vec<Actor>,
    pub warnings: Vec<String>,
    pub nav: Option<NavMesh>,
    pub ai: crate::ai::Ai,
    pub actions: crate::actions::Actions,
    pub world: crate::world::WorldObjects,
    pub repulsive_points: Vec<((f32, f32), f32, f32, i32)>,
    /// Heroes of the last group order whose spot had no room (not saved).
    pub no_room: Vec<usize>,
    /// FUN_005bd050 FUN_005b5de0 [obs]
    pub blip_rhs: Option<Arc<Rhs>>,
    blip_table: Option<AnimTable>,
    /// [obs]
    blipped: Vec<bool>,
    sprite_actor: Vec<Option<usize>>,
    /// `(sprite, SCOT start point)` of the heroes placed on one.
    starts: Vec<(usize, u16)>,
    /// Map elements (`FLIM`) not marked as needed.
    optional_scenery: Vec<bool>,
    /// Options row 50, see [`Self::scenery_off`].
    pub background_animations: bool,
    /// Options row 49, config `+0x53`: with it off walkers make no splashes (`0x5c2ef0`) [bin].
    pub effect_animations: bool,
    /// Splashes on water still playing (not saved: they last [`SPLASH_FRAMES`] ticks).
    pub splashes: Vec<Splash>,
    /// Tick at which a soldier last chose a blow at a hero: he flashes yellow (not saved).
    pub strike_flash: std::collections::BTreeMap<usize, u64>,
    /// [eng]
    pub pick_slack: PickSlack,
    pub script_absent: std::collections::BTreeSet<usize>,
    pub campaign_money: Option<i32>,
    /// [eng]
    pub timeless: bool,
    /// Men called in for fallen merry men (`crate::reinforce`).
    pub reinforce: crate::reinforce::Reinforcements,
}

impl Scene {
    pub fn load(gd: &GameData, mission_name: &str) -> Result<Scene> {
        Scene::load_with_team(gd, mission_name, None)
    }

    pub fn load_with_team(
        gd: &GameData,
        mission_name: &str,
        team: Option<&[String]>,
    ) -> Result<Scene> {
        let stem = mission_name.strip_suffix(".rhm").unwrap_or(mission_name);
        let (rhm, mission) = load_mission_cached(gd, stem)?;
        let (level, mut nav, nav_warn) = load_level_nav_cached(gd, &mission.level)?;
        let backdrop_path = gd
            .backdrop_path(&mission.level, mission.mode)
            .with_context(|| {
                format!(
                    "no backdrop for level {} mode {:#x}",
                    mission.level, mission.mode
                )
            })?;
        // Decode while building navigation, sprite tables and world objects.
        let backdrop = PendingBackdrop::start(&backdrop_path)
            .with_context(|| format!("reading {}", backdrop_path.display()))?;
        let mut warnings = Vec::new();
        if let Some(w) = nav_warn {
            warnings.push(w);
        }
        if level.proto_id != mission.proto_id {
            warnings.push(format!(
                "proto level and mission mismatch ({} vs {})",
                level.proto_id, mission.proto_id
            ));
        }
        let (bank, frame_sizes) = open_sprite_frames(gd, &mut warnings);

        let mut loader = RhsLoader {
            gd,
            mode: mission.mode,
            cache: HashMap::new(),
        };
        let blip_rhs = loader.character_rhs("Blip00");
        let blip_table = blip_rhs
            .as_deref()
            .and_then(|r| r.objects.first())
            .map(AnimTable::new);
        let mut sprites = Vec::new();
        let mut blipped = Vec::new();
        let mut sprite_actor: Vec<Option<usize>> = Vec::new();
        let mut optional_scenery = Vec::new();
        let elements = level
            .elements
            .iter()
            .map(|e| (SpriteKind::Element, e))
            .chain(
                level
                    .patches
                    .iter()
                    .map(|p| (SpriteKind::Patch, &p.element)),
            )
            .chain(
                mission
                    .patches
                    .iter()
                    .map(|p| (SpriteKind::Patch, &p.element)),
            );
        for (kind, e) in elements {
            let Some(rhs) = loader.map_rhs(&e.rhs) else {
                warnings.push(format!("missing animation file {}.rhs", e.rhs));
                continue;
            };
            let Some(oi) = rhs.objects.iter().position(|o| o.name == e.object) else {
                warnings.push(format!("{}.rhs has no object {:?}", e.rhs, e.object));
                continue;
            };
            let obj = &rhs.objects[oi];
            if obj.groups.is_empty() {
                continue;
            }
            sprites.push(Sprite {
                kind,
                label: e.object.clone(),
                sort_y: element_sort_y(e, obj),
                rhs: rhs.clone(),
                object: oi,
                group: 0,
                pos: (e.x as i32, e.y as i32),
                origin: (e.x as i32, e.y as i32),
                anim: obj.groups[0].anim_id,
                walk: None,
                hidden: false,
                anim_start: 0,
                anim_hold: false,
                motion: None,
            });
            blipped.push(false);
            sprite_actor.push(None);
            optional_scenery.push(kind == SpriteKind::Element && e.z == 0 && e.flags[2] == 0);
        }
        let actors = match Profiles::open_game(gd).and_then(|p| parse_actors(&mission, &p)) {
            Ok(a) => a,
            Err(e) => {
                warnings.push(format!("actors not decoded: {e:#}"));
                Vec::new()
            }
        };
        let lasts = anim::scot_last_bytes(&rhm).unwrap_or_default();
        let lasts: Vec<u8> = (0..mission.heroes.len())
            .map(|i| lasts.get(i).copied().unwrap_or(0))
            .collect();
        let team: Vec<Option<String>> = match team {
            Some(t) => crate::campaign::assign_team(&lasts, t),
            None => anim::assign_heroes(&lasts)
                .into_iter()
                .map(|s| Some(s.to_string()))
                .collect(),
        };
        let mut starts = Vec::new();
        for (point, (h, name)) in mission.heroes.iter().zip(team).enumerate() {
            let Some(name) = name else { continue };
            let name = name.as_str();
            let label = format!("{name} ({})", h.name.as_deref().unwrap_or("start"));
            let pos = (h.x as i32, h.y as i32);
            let req = CharReq { kind: SpriteKind::Hero, stem: name, label, pos, dir: h.dir as u8, action: h.b };
            let at = (h.area as i16 as i32, h.layer);
            if let Some(s) = hero_sprite(&mut loader, &mut warnings, nav.as_ref(), req, at) {
                starts.push((sprites.len(), point as u16));
                sprites.push(s);
                blipped.push(false);
                sprite_actor.push(None);
            }
        }
        for (ai, a) in actors.iter().enumerate() {
            if a.kind == ActorKind::Hero {
                continue;
            }
            let pos = (a.x as i32, a.y as i32);
            let Some(stem) = a.rhs.as_deref() else {
                continue;
            };
            // 0x4a0f10 FUN_004d8460 [bin]
            if a.kind == ActorKind::Pc {
                let label = format!("{stem} ({})", a.class_code.as_deref().unwrap_or("toto"));
                let req = CharReq { kind: SpriteKind::Hero, stem, label, pos, dir: a.facing, action: a.action };
                if let Some(s) = hero_sprite(&mut loader, &mut warnings, nav.as_ref(), req, (a.area as i32, a.layer)) {
                    sprites.push(s);
                    blipped.push(false);
                    sprite_actor.push(Some(ai));
                }
                continue;
            }
            if a.kind != ActorKind::Target {
                let label = format!("{} {}", a.class_code.as_deref().unwrap_or("?"), stem);
                let req = CharReq {
                    kind: SpriteKind::Actor,
                    stem,
                    label,
                    pos,
                    dir: a.facing,
                    action: a.action,
                };
                if let Some(mut s) = character_sprite(&mut loader, &mut warnings, req) {
                    s.walk = patrol(&mission, a, &s, sprites.len() as u64);
                    if s.walk.is_some() {
                        s.anim = anim::ids::WALK;
                    }
                    // City levels (`SPOK.flag == 0`) start enemy soldiers and civilians blipped
                    // (`FUN_00462010` + `FUN_004863f0` + `FUN_005bd050`; allies auto-unblip at
                    // `0x487e52` because `vfunc +0x130 == 0`). Forest levels never blip [obs].
                    let starts_blipped = !level.forest
                        && (a.kind == ActorKind::Civilian
                            || (a.kind == ActorKind::Soldier && !a.ally));
                    sprites.push(s);
                    blipped.push(starts_blipped);
                    sprite_actor.push(Some(ai));
                }
                continue;
            }
            let object = a.object.as_deref().unwrap_or("");
            let rhs = match loader.character_rhs(stem) {
                Some(r) if r.object(object).is_some() => r,
                _ => match loader.map_rhs(stem) {
                    Some(r) => r,
                    None => {
                        warnings.push(format!("missing target file {stem}.rhs"));
                        continue;
                    }
                },
            };
            let Some(oi) = rhs.objects.iter().position(|o| o.name == object) else {
                warnings.push(format!("{stem}.rhs has no object {object:?}"));
                continue;
            };
            let obj = &rhs.objects[oi];
            let Some(gi) = group_index(obj, a.anim, a.facing as usize)
                .or((!obj.groups.is_empty()).then_some(0))
            else {
                continue;
            };
            let origin = (pos.0 - obj.anchor.0 as i32, pos.1 - obj.anchor.1 as i32);
            let sort_y = a.poly.iter().map(|p| p.1 as i32).min().unwrap_or(pos.1);
            sprites.push(Sprite {
                kind: SpriteKind::Target,
                label: object.to_string(),
                rhs: rhs.clone(),
                object: oi,
                group: gi,
                pos,
                origin,
                sort_y,
                anim: a.anim,
                walk: None,
                hidden: false,
                anim_start: 0,
                anim_hold: false,
                motion: None,
            });
            blipped.push(false);
            sprite_actor.push(Some(ai));
        }
        let mut world = crate::world::WorldObjects::attach(
            gd,
            &level,
            &mission,
            stem,
            &mut sprites,
            nav.as_mut(),
            &mut warnings,
        );
        blipped.resize(sprites.len(), false);
        sprite_actor.resize(sprites.len(), None);
        optional_scenery.resize(sprites.len(), false);
        let mut start_point: Vec<Option<u16>> = vec![None; sprites.len()];
        for (i, point) in starts {
            start_point[i] = Some(point);
        }
        let scenery = optional_scenery.into_iter().zip(start_point);
        let mut rows: Vec<_> = sprites.into_iter().zip(blipped.into_iter().zip(sprite_actor).zip(scenery)).collect();
        rows.sort_by_key(|(s, _)| s.sort_y);
        let (sprites, ((blipped, sprite_actor), (optional_scenery, start_point))): (Vec<Sprite>, ((Vec<_>, Vec<_>), (Vec<_>, Vec<_>))) =
            rows.into_iter().unzip();
        let starts = start_point.into_iter().enumerate().filter_map(|(i, p)| Some((i, p?))).collect();
        world.rebind_sprites(&sprites);
        let ai = crate::ai::Ai::default();
        let backdrop = backdrop.finish()
            .with_context(|| format!("decoding {}", backdrop_path.display()))?;
        let mut scene = Scene {
            mission_name: stem.to_string(),
            mission,
            level,
            backdrop,
            backdrop_path,
            frame_sizes,
            bank,
            sprites,
            actors,
            warnings,
            nav,
            ai,
            actions: Default::default(),
            world,
            repulsive_points: Vec::new(),
            no_room: Vec::new(),
            blip_rhs,
            blip_table,
            blipped,
            sprite_actor,
            starts,
            optional_scenery,
            background_animations: true,
            effect_animations: true,
            splashes: Vec::new(),
            strike_flash: Default::default(),
            pick_slack: PickSlack::default(),
            script_absent: Default::default(),
            campaign_money: None,
            timeless: false,
            reinforce: Default::default(),
        };
        scene.ai = crate::ai::Ai::attach(&mut scene, &rhm);
        scene.world.targets.approach = scene.target_approaches();
        scene.world.scrolls.approach = scene.scroll_approaches();
        scene.world.beggars =
            crate::world::BeggarSystem::from_actors(&scene.actors, &scene.sprite_actor);
        crate::actions::attach(&mut scene, gd);
        Ok(scene)
    }

    /// A hero who joins while the mission runs (`crate::reinforce`). His sprite comes after all others, so no
    /// index changes.
    pub(crate) fn add_hero(
        &mut self, gd: &GameData, stem: &str, pos: (f32, f32), (area, layer): (i32, u16), dir: u8,
    ) -> Option<usize> {
        let mut loader = RhsLoader { gd, mode: self.mission.mode, cache: HashMap::new() };
        let label = format!("{stem} (reinforcement)");
        let at = (pos.0.round() as i32, pos.1.round() as i32);
        let action = anim::ids::STAND.into();
        let req = CharReq { kind: SpriteKind::Hero, stem, label, pos: at, dir, action };
        let mut s = character_sprite(&mut loader, &mut self.warnings, req)?;
        // He stands off the map: the area is the one he walks into.
        let flat = |n: &NavMesh| n.areas.iter().position(|a| !a.interior && i32::from(a.flat) == area);
        let area = self.nav.as_ref().and_then(|n| flat(n).or_else(|| n.areas.iter().position(|a| !a.interior && a.layer == layer)));
        s.motion = Some(Box::new(Mover::new(pos, area, layer, dir, s.anim, s.group)));
        let i = self.sprites.len();
        self.sprites.push(s);
        self.blipped.push(false);
        self.sprite_actor.push(None);
        crate::actions::attach_joined_hero(self, gd, i);
        Some(i)
    }

    pub fn heroes(&self) -> Vec<usize> {
        (0..self.sprites.len())
            .filter(|&i| {
                self.sprites[i].kind == SpriteKind::Hero
                    && self.sprites[i].motion.is_some()
                    && self.hero_in_play(i)
            })
            .collect()
    }

    /// Sprite `i` is hidden only because it walked into a building (`climb.inside`), not because the
    /// script took it out of the game or somebody carries it.
    pub fn inside_building(&self, i: usize) -> bool {
        self.sprites.get(i).and_then(|s| s.motion.as_deref()).is_some_and(|m| m.climb.inside) && !self.script_absent.contains(&i)
    }

    pub fn hero_in_play(&self, i: usize) -> bool {
        self.sprites.get(i).is_some_and(|s| !s.hidden) || self.inside_building(i)
    }

    /// Whether sprite `i` is a TOTO (`RHPC` level element) player character rather than a SCOT start hero.
    /// 0x4a0f10 0x455ce0 0x57afe0 0x4522e0 [bin]
    pub fn is_toto_pc(&self, i: usize) -> bool {
        self.actor_of_sprite(i).is_some_and(|a| a.kind == ActorKind::Pc)
    }

    pub fn campaign_heroes(&self) -> Vec<usize> {
        self.heroes().into_iter().filter(|&h| !self.is_toto_pc(h)).collect()
    }

    /// The SCOT start point hero `h` was placed on.
    pub fn start_point_of(&self, h: usize) -> Option<u16> {
        self.starts.iter().find(|s| s.0 == h).map(|s| s.1)
    }

    /// The hero placed on SCOT start point `point`.
    pub fn hero_at_start(&self, point: u16) -> Option<usize> {
        self.starts.iter().find(|s| s.1 == point).map(|s| s.0)
    }

    /// [eng]
    pub fn start_hero(&self) -> Option<usize> {
        let heroes = self.heroes();
        heroes.iter().copied().find(|&h| !self.is_toto_pc(h)).or(heroes.first().copied())
    }

    pub(crate) fn character_at(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.actions
            .heroes
            .keys()
            .chain(self.actions.npcs.keys())
            .copied()
            .filter(|&i| {
                let s = &self.sprites[i];
                !s.hidden
                    && !self
                        .actions
                        .npcs
                        .get(&i)
                        .is_some_and(|n| n.carried_by.is_some())
                    && sprite_contains_point(s, &self.frame_sizes, p, tick, PICK_TOLERANCE)
            })
            .max_by_key(|&i| (self.sprites[i].sort_y_at(tick), i))
    }

    /// Hero whose rendered frame covers map point `p`, unless a front-most NPC covers it.
    pub fn hero_at(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        let i = self.character_at(p, tick)?;
        self.actions.heroes.contains_key(&i).then_some(i)
    }

    pub fn door_user_of(&self, i: usize) -> crate::nav::DoorUser {
        door_user(&self.actions, &self.ai, i)
    }

    pub(crate) fn caps_of(&self, i: usize) -> crate::nav::Caps {
        self.actions
            .heroes
            .get(&i)
            .and_then(|h| h.stats.as_ref())
            .map_or(crate::nav::Caps::ALL, |st| crate::nav::Caps::from_skills(&st.skills))
    }

    pub fn crossing_at(&self, h: usize, p: (f32, f32)) -> Option<Crossing> {
        self.group_crossing_at(&[h], p)
    }

    pub(crate) fn group_crossing_at(&self, selected: &[usize], p: (f32, f32)) -> Option<Crossing> {
        let nav = self.nav.as_ref()?;
        // 0x4e2150 [bin] stops at the first selected PC with skill 0x16.
        if let Some(&h) = selected.iter().find(|&&h| self.caps_of(h).jump)
            && let Some(m) = self.sprites.get(h)?.motion.as_deref()
            && let Some(area) = m.area
        {
            return nav.jump_at(area, m.pos, p).map(|(end, up)| (end.area, end.pos, up));
        }
        None
    }

    /// Where Little John has to give a boost for the jump under the pointer: the take-off of a jump onto a high end,
    /// unless the jumper is on his hands already (`0x4cc753..0x4cc849`) [bin].
    pub fn boost_spot(&self, selected: &[usize], p: (f32, f32)) -> Option<(f32, f32)> {
        let nav = self.nav.as_ref()?;
        let &h = selected.iter().find(|&&h| self.caps_of(h).jump)?;
        let m = self.sprites.get(h)?.motion.as_deref()?;
        let (li, side, up) = nav.jump_pick(m.area?, m.pos, p)?;
        let l = &nav.links[li];
        (up && l.legup[side] && !self.on_legup_hands(h)).then(|| if side == 0 { l.a.pos } else { l.b.pos })
    }

    /// The door whose sector lies under the pointer (`FUN_004debf0`: sector flag 0x1000, its door `+0x58`) [bin]; near a door
    /// also counts, [`crate::game::near_pick`] [eng].
    pub fn door_at(&self, p: (f32, f32)) -> Option<usize> {
        self.door_hit(p).or_else(|| match crate::game::near_pick(self, p, self.actions.now) {
            Some(crate::game::NearPick::Door(l)) => Some(l),
            _ => None,
        })
    }

    pub(crate) fn door_polygons(&self) -> impl Iterator<Item = (usize, &crate::formats::level::Door)> {
        self.level.buildings.iter().flat_map(|b| &b.doors).enumerate().filter(|(_, d)| d.poly.len() >= 3)
    }

    fn active_door(&self, di: usize) -> Option<usize> {
        use crate::nav::LinkKind;
        let nav = self.nav.as_ref()?;
        let li = (*nav.door_links.get(di)?)?;
        let link = &nav.links[li];
        (matches!(link.kind, LinkKind::Door | LinkKind::BuildingDoor) && link.trigger_active).then_some(li)
    }

    pub(crate) fn hot_doors(&self) -> impl Iterator<Item = (usize, &[crate::formats::level::Point])> + '_ {
        self.door_polygons().filter_map(|(di, d)| Some((self.active_door(di)?, d.poly.as_slice())))
    }

    pub(crate) fn door_hit(&self, p: (f32, f32)) -> Option<usize> {
        self.nav.as_ref()?;
        self.door_polygons()
            .filter(|(_, d)| crate::formats::level::point_in_poly(&d.poly, p.0, p.1))
            .filter_map(|(di, d)| {
                let li = self.active_door(di)?;
                let (dx, dy) = (p.0 - d.door_point.0 as f32, p.1 - d.door_point.1 as f32);
                Some((li, dx.hypot(dy)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    /// World point of a character in the air (`sprite+0x8c` = 9), whom other masks hide: a jumper
    /// ([`crate::climb::ClimbState::airborne`]) or somebody knocked over, until he lies
    /// (`0x483c4f`, `0x48432f`, anims of `0x477c51..0x477d50`) [bin].
    pub fn airborne(&self, i: usize, tick: u64) -> Option<(f32, f32, f32)> {
        use crate::actions::ids::{FALL_KO, FALL_KO_BOW, FALL_KO_SWORD, KNOCKED_FLAT};
        let s = self.sprites.get(i)?;
        if let (Some(m), Some(nav)) = (s.motion.as_deref(), &self.nav)
            && m.climb.transit.is_some()
        {
            return if m.climb.vaulting() { Some(self.foot3(i)) } else { m.climb.airborne(nav, m.pos) };
        }
        if !matches!(s.anim, FALL_KO | FALL_KO_SWORD | FALL_KO_BOW | KNOCKED_FLAT) {
            return None;
        }
        let g = s.group();
        let since = tick.checked_sub(s.anim_start)?;
        let whole: u64 = g.frames.iter().map(crate::anim::frame_ticks).sum();
        (since < whole).then(|| self.foot3(i))
    }

    pub(crate) fn patch_data(&self) -> impl Iterator<Item = &crate::formats::level::Patch> {
        self.level.patches.iter().chain(&self.mission.patches)
    }

    /// The zone standing for patch `k` as it is now: `+0x150` while inactive, `+0x154` while active (`0x4a868d`) [bin].
    pub(crate) fn patch_zone(&self, k: usize) -> Option<&[crate::formats::level::Point]> {
        let active = self.world.patches.patches.get(k)?.active;
        self.patch_data().nth(k)?.polys.get(if active { 2 } else { 0 }).map(Vec::as_slice)
    }

    /// The patch whose zone lies at `p`: the pointer means the patch, a click its point `+0x140` in the area `+0x13e`
    /// (`0x4e90a4`, `0x4decdb`). A floor above the zone hides it (`0x4e9760`) [bin].
    pub fn patch_at(&self, p: (f32, f32)) -> Option<usize> {
        use crate::formats::level::point_in_poly;
        let k = (0..self.world.patches.patches.len()).find(|&k| {
            self.patch_zone(k).is_some_and(|z| point_in_poly(z, p.0, p.1))
                || self.patch_data().nth(k).and_then(|d| d.polys.get(4)).is_some_and(|z| point_in_poly(z, p.0, p.1))
        })?;
        let nav = self.nav.as_ref()?;
        let layer = self.patch_data().nth(k)?.zone_to.1;
        nav.locate(p, None).is_none_or(|a| nav.areas[a].layer <= layer).then_some(k)
    }

    /// Where a click on the zone of patch `k` sends the heroes; `None`: refused, remark 0xe (`0x4ccd9a`, `0x4cd36b`,
    /// [`Self::set_patch_flag_c`]) [bin].
    pub fn patch_goal(&self, k: usize) -> Option<(usize, (f32, f32))> {
        let d = self.patch_data().nth(k)?;
        if self.world.patches.patches[k].flag_c {
            return None;
        }
        let area = self.nav.as_ref()?.flat.get(usize::from(d.zone_to.0)).copied().flatten()?;
        Some((area, (f32::from(d.pos.0), f32::from(d.pos.1))))
    }

    /// A locked door that leads nowhere, picked by its sector like the others (`FUN_004debf0`) [bin].
    pub fn locked_door_frame_at(&self, p: (f32, f32)) -> Option<usize> {
        let nav = self.nav.as_ref()?;
        let patches = &self.world.patches;
        self.door_polygons()
            .find(|&(di, d)| {
                nav.door_links.get(di).copied().flatten().is_none()
                    && patches.is_gate_open(di)
                    && patches.gate_flag(di, 0)
                    && crate::formats::level::point_in_poly(&d.poly, p.0, p.1)
            })
            .map(|(di, _)| di)
    }

    /// Refused (0) for a door whose trigger sector is deactivated (`SetDoorActivation` #191): the original
    /// never picks it, so the click-through-door order (`0x4cc6a0`) can't be issued **[obs]**.
    pub fn order_through_door(&mut self, who: &[usize], link: usize, run: bool) -> usize {
        let Some(l) = self.nav.as_ref().and_then(|n| n.links.get(link)).cloned() else {
            return 0;
        };
        if !l.trigger_active {
            return 0;
        }
        let Some(m) = who.first().and_then(|&h| self.sprites[h].motion.as_deref()) else {
            return 0;
        };
        let near_a = (m.pos.0 - l.a.pos.0).hypot(m.pos.1 - l.a.pos.1) <= (m.pos.0 - l.b.pos.0).hypot(m.pos.1 - l.b.pos.1);
        let far = if m.area == Some(l.a.area) || (m.area != Some(l.b.area) && near_a) { l.b } else { l.a };
        // [eng]
        if l.kind == crate::nav::LinkKind::BuildingDoor
            && far.area == l.b.area
            && let Some(exit_link) = self.other_open_building_exit(link, l.b.area)
        {
            return self.order_through_passage(who, link, exit_link, run);
        }
        self.order_move_into(who, far.area, far.pos, run)
    }

    fn other_open_building_exit(&self, enter_link: usize, interior_area: usize) -> Option<usize> {
        let nav = self.nav.as_ref()?;
        let open_pc = crate::nav::DoorUser::Pc { pick: false };
        if !nav.areas.get(interior_area).is_some_and(|a| a.interior) || !nav.is_link_open(enter_link, open_pc) {
            return None;
        }
        let mut exits = nav.links.iter().enumerate().filter(|&(i, o)| {
            i != enter_link
                && o.kind == crate::nav::LinkKind::BuildingDoor
                && o.b.area == interior_area
                && o.trigger_active
                && nav.is_link_open(i, open_pc)
        });
        let (first, _) = exits.next()?;
        exits.next().is_none().then_some(first)
    }

    fn order_through_passage(&mut self, who: &[usize], enter_link: usize, exit_link: usize, run: bool) -> usize {
        let Some((exit_area, exit_pos)) = self
            .nav
            .as_ref()
            .and_then(|n| n.links.get(exit_link))
            .map(|e| (e.a.area, e.a.pos))
        else {
            return 0;
        };
        self.move_group(who, exit_area, exit_pos, run, Some((enter_link, exit_link)))
    }

    /// A walk to a place, not up to somebody: who stands there is in the way ([`crate::avoid::Avoid::to_place`]).
    fn order_go(&mut self, who: &[usize], ta: usize, tp: (f32, f32), run: bool) -> usize {
        let n = self.order_move_into(who, ta, tp, run);
        for &i in who {
            if let Some(m) = self.sprites[i].motion.as_deref_mut() {
                m.avoid.to_place = m.is_moving();
            }
        }
        n
    }

    pub fn order_move(&mut self, who: &[usize], target: (f32, f32), run: bool) -> usize {
        let Some(nav) = self.nav.as_ref() else {
            return 0;
        };
        // FUN_004debf0 -> FUN_004e9760 [bin]
        let Some((ta, tp)) = nav.resolve(target, None, 32) else {
            return 0;
        };
        self.order_go(who, ta, tp, run)
    }

    /// `FUN_004debf0` (`0x4dec92..0x4decb6`) -> `FUN_004e9920` [bin]: move with "Go behind house"
    /// held, skipping the topmost walk layer at `target` to land on the next layer underneath.
    pub fn order_move_behind(&mut self, who: &[usize], target: (f32, f32), run: bool) -> usize {
        let Some(nav) = self.nav.as_ref() else {
            return 0;
        };
        let Some((ta, tp)) = nav.resolve_below_top(target, 32) else {
            return 0;
        };
        self.order_go(who, ta, tp, run)
    }

    /// [eng]
    pub fn can_walk_to(&self, h: usize, area: usize, goal: (f32, f32)) -> bool {
        let Some(nav) = self.nav.as_ref() else { return false };
        let Some(m) = self.sprites[h].motion.as_deref() else { return false };
        let (from, start) = m.plan_from();
        let from = from.or_else(|| nav.resolve(start, Some(m.layer), 32).map(|p| p.0));
        !self.hero_down(h) && !self.hero_netted(h)
            && from.is_some_and(|a| nav.find_path_caps(a, start, area, goal, self.caps_of(h)).is_some())
    }

    pub fn order_move_into(&mut self, who: &[usize], ta: usize, tp: (f32, f32), run: bool) -> usize {
        self.move_group(who, ta, tp, run, None)
    }

    fn move_group(
        &mut self, who: &[usize], ta: usize, tp: (f32, f32), run: bool, passage: Option<(usize, usize)>,
    ) -> usize {
        let (taken, rest) = self.legup_take_moves(who, ta, tp, run);
        let (taken2, rest) = self.disguise_take_moves(&rest, ta, tp, run);
        let taken = taken + taken2;
        let who = &rest[..];
        let Some(nav) = self.nav.as_ref() else {
            return if passage.is_some() { taken } else { 0 };
        };
        let who: Vec<usize> = who.iter().copied().filter(|&i| !self.hero_down(i) && !self.hero_netted(i)).collect();
        let from: Vec<_> = who.iter().map(|&i| self.feet_of(i)).collect();
        let targets = crate::orders::group_targets(nav, ta, tp, &from);
        let area = ta;
        let mut n = 0;
        let mut moved = Vec::new();
        let mut no_room = Vec::new();
        for (&i, &goal) in who.iter().zip(&targets) {
            let Some(goal) = goal else {
                no_room.push(i);
                continue;
            };
            let s = &self.sprites[i];
            let Some(m) = s.motion.as_deref() else {
                continue;
            };
            let bowed = self.npc_bowed(i);
            let (start_area, start) = m.plan_from();
            let from_area = start_area.or_else(|| nav.resolve(start, Some(m.layer), 32).map(|r| r.0));
            let Some(fa) = from_area else { continue };
            let caps = self.caps_of(i);
            let path = match passage {
                Some((enter, exit)) => nav.find_path_through_passage(fa, start, enter, exit, area, goal, caps),
                None => nav.find_path_caps(fa, start, area, goal, caps),
            };
            let Some(mut path) = path else { continue };
            crate::ai::keep_pc_out_of_repulsive_points(nav, &mut path, &self.repulsive_points);
            let rhs = s.rhs.clone();
            let obj = &rhs.objects[s.object];
            let table = AnimTable::new(obj);
            let s = &mut self.sprites[i];
            let m = s.motion.as_deref_mut().unwrap();
            if m.follow(path, run, obj, &table) {
                n += 1;
                s.anim = m.anim;
                s.anim_hold = false;
                // Taken before `follow` changed the sprite's animation.
                moved.push((i, bowed));
            } else if s.anim != m.anim {
                sync_motion(s);
            }
        }
        self.no_room = no_room;
        for (i, bowed) in moved {
            if bowed {
                self.npc_straighten(i);
            }
            self.world.scrolls.cancel_pending(i);
            self.world.targets.cancel_pending(Some(i));
            self.world.bonuses.cancel_pending(i);
            self.drop_paused_walk(i);
        }
        n + taken
    }

    pub fn order_stop(&mut self, who: &[usize]) {
        for &i in who {
            if self.hero_down(i) {
                // A crossing under way is still finished.
                if let Some(m) = self.sprites[i].motion.as_deref_mut() {
                    m.path.clear();
                    m.next = 0;
                    m.climb.pick = None;
                    m.climb.at_link = None;
                }
                continue;
            }
            let s = &mut self.sprites[i];
            let obj = &s.rhs.objects[s.object];
            let table = obj.anim_table();
            if let Some(m) = s.motion.as_deref_mut()
                && m.is_moving()
            {
                m.stop(obj, table);
                sync_motion(s);
            }
        }
    }

    /// `SetActorLocation(actor, point)` (#96, `0x5718d0`) on the character of sprite `i`: the mover jumps to `pos`
    /// with the location's layer and walk area (`flat_area`: GULP index, `-1` = the area under the point), and his
    /// order is left alone (`0x5719cd..0x571a2d`) [bin]. Game.exe's walker then heads on from there along the
    /// waypoints it had; the engine plans the rest of the walk from the new spot to the same goal instead, keeping the
    /// old waypoints only when no route exists **[eng]**. A door, ladder or jump under way is dropped.
    pub fn relocate(&mut self, i: usize, pos: (f32, f32), flat_area: i16, layer: u16) {
        let hero = self.actions.heroes.contains_key(&i);
        let caps = if hero { self.caps_of(i) } else { crate::nav::Caps::npc(self.door_user_of(i)) };
        let nav = self.nav.as_ref();
        let Some(s) = self.sprites.get_mut(i) else { return };
        let obj = &s.rhs.objects[s.object];
        let table = obj.anim_table();
        let Some(m) = s.motion.as_deref_mut() else { return };
        let goal = m.is_moving().then(|| m.path.last().copied()).flatten();
        let area = nav.and_then(|n| n.area_of(pos, i32::from(flat_area), layer));
        m.climb.transit = None;
        (m.climb.at_link, m.climb.pick, m.climb.lift) = (None, None, 0.0);
        (m.pos, m.area) = (pos, area);
        m.layer = area.and_then(|a| Some(nav?.areas[a].layer)).unwrap_or(layer);
        m.climb.shaft = area.and_then(|a| crate::climb::shaft_of(nav?, a));
        // `+0xe0` is the location's area: bit 13 (a building interior) hides him (`FUN_00489680`).
        if let Some(inside) = area.and_then(|a| Some(nav?.areas[a].interior)) {
            m.climb.inside = inside;
        }
        // He goes on to the next corner of his way (`0x5b8953`) [bin]; a wall in between gives him a new one **[eng]**.
        let on = m.path.get(m.next).is_some_and(|p| {
            Some(p.area) == area && nav.is_some_and(|n| n.areas[p.area].segment_free(pos, p.pos, n.half))
        });
        if on && goal.is_some() {
            let (rest, running) = (m.path.split_off(m.next), m.running);
            m.follow(rest, running, obj, table);
        } else if let (Some(goal), Some(nav)) = (goal, nav) {
            let route = area.and_then(|a| nav.find_path_caps(a, pos, goal.area, goal.pos, caps));
            if let Some(mut path) = route {
                if hero {
                    crate::ai::keep_pc_out_of_repulsive_points(nav, &mut path, &self.repulsive_points);
                }
                let running = m.running;
                if !m.follow(path, running, obj, table) {
                    m.stop(obj, table);
                }
            }
        }
        sync_motion(s);
    }

    /// Area and inside point of the building door nearest to `p`, within 300 px (`RecordEnterBuilding`, `0x574860`) [bin].
    pub fn door_inside_near(&self, p: (f32, f32)) -> Option<(usize, (f32, f32))> {
        let links = self.nav.as_ref()?.links.iter().filter(|l| l.kind == crate::nav::LinkKind::BuildingDoor);
        let far = |l: &&crate::nav::Link| (l.a.pos.0 - p.0).hypot(l.a.pos.1 - p.1);
        let door = links.min_by(|a, b| far(a).total_cmp(&far(b))).filter(|l| far(l) <= 300.0)?;
        Some((door.b.area, door.b.pos))
    }

    /// Character `i` and `to` are on different walk areas with no way between them.
    pub fn no_way_to(&self, i: usize, to: (f32, f32)) -> bool {
        let way = || {
            let (nav, m) = (self.nav.as_ref()?, self.sprites[i].motion.as_deref()?);
            let (area, start) = m.plan_from();
            let area = area.or_else(|| nav.resolve(start, Some(m.layer), 32).map(|r| r.0))?;
            let (to_area, goal) = nav.resolve(to, None, 32)?;
            Some(area == to_area || nav.find_path_caps(area, start, to_area, goal, self.caps_of(i)).is_some())
        };
        way() == Some(false)
    }

    /// Puts the character of sprite `i` inside building `building` (`GetBuilding` index), at its first door's inside
    /// point: `PutActorInBuilding` (#156, `0x5781f0`) and the mission's house tenants (`0x57e680`) [bin].
    pub fn put_in_building(&mut self, i: usize, building: usize) -> bool {
        let Some(nav) = self.nav.as_ref() else { return false };
        let Some(area) = nav.areas.iter().position(|a| a.building == Some(building)) else { return false };
        let door = nav.links.iter().find(|l| l.kind == crate::nav::LinkKind::BuildingDoor && l.b.area == area);
        let Some(at) = door.map(|l| l.b.pos) else { return false };
        let layer = nav.areas[area].layer;
        let Some(s) = self.sprites.get_mut(i) else { return false };
        let obj = &s.rhs.objects[s.object];
        let table = obj.anim_table();
        let Some(m) = s.motion.as_deref_mut() else { return false };
        m.stop(obj, table);
        m.climb = crate::climb::ClimbState { inside: true, ..Default::default() };
        (m.pos, m.area, m.layer) = (at, Some(area), layer);
        sync_motion(s);
        s.hidden = true;
        true
    }

    /// What sprite `i` is to those who walk past (`0x5612c0..0x561497`, `0x47a520`) [bin].
    fn body(&self, i: usize) -> Option<Body> {
        use crate::avoid::{LYING, RIDER, STANDING};
        let s = &self.sprites[i];
        let m = s.motion.as_deref()?;
        let npc = self.actions.npcs.get(&i);
        if s.hidden || m.climb.inside || m.climb.transit.is_some() || npc.is_some_and(|n| n.carried_by.is_some()) {
            return None;
        }
        let area = m.area?;
        // Nobody stands in the way on a ladder or wall (postures 4, 5).
        if self.nav.as_ref().is_some_and(|n| matches!(n.areas[area].lift, 2 | 3)) {
            return None;
        }
        let down = npc.map_or_else(|| self.hero_down(i), |n| n.down());
        let size = if npc.is_some_and(|n| n.rider) {
            RIDER
        } else if down {
            LYING
        } else if self.ai.has_opponents(self, i) {
            // Half the third distance of his weapon (`0x5c1b50(2)`).
            (STANDING.0, self.sword_of(i).map_or(STANDING.1, |w| f32::from(w.dist[2]) * 0.5))
        } else {
            STANDING
        };
        Some(Body { at: m.pos, area, size, down })
    }

    /// Advance ordered movement by one 40 ms tick (`tick` = the clock after this step).
    pub fn step(&mut self, tick: u64) {
        if self.timeless {
            for n in self.actions.npcs.values_mut() {
                if let crate::actions::NpcState::KnockedOut { until } = &mut n.state {
                    *until = until.saturating_add(1);
                }
            }
        } else {
            let mut ai = std::mem::take(&mut self.ai);
            ai.step(self, tick);
            self.ai = ai;
        }
        let mut shield_walkers = self.shield_walkers();
        shield_walkers.extend(self.sword_walkers());
        // FUN_00468f40
        let gaits = self.gait_overrides();
        // Heroes with melee opponents (`+0x268`) hop with 97 / 99 / 98 (`FUN_0049dbc0`) [bin].
        let melee: Vec<bool> = (0..self.sprites.len())
            .map(|i| self.sprites[i].kind == SpriteKind::Hero && self.ai.has_opponents(self, i))
            .collect();
        let mut bodies: Vec<_> = (0..self.sprites.len()).map(|i| self.body(i)).collect();
        let mut aims = vec![None; self.sprites.len()];
        for n in &self.ai.npcs {
            aims[n.sprite] = n.target;
        }
        let carts: Vec<_> = self.world.carts.carts.iter()
            .filter(|c| !c.parts.iter().any(|p| self.sprites[p.sprite].hidden))
            .map(|c| c.transformed_poly())
            .collect();
        let mut unlocked = Vec::new();
        let mut passed = Vec::new();
        let mut stepped_on = Vec::new();
        let mut landed = Vec::new();
        let mut waded = Vec::new();
        for (i, s) in self.sprites.iter_mut().enumerate() {
            let Some(m) = s.motion.as_deref_mut() else {
                continue;
            };
            m.climb.glow.0 = m.climb.glow.0.saturating_sub(1);
            let hero = self.actions.heroes.get(&i);
            let down = hero.is_some_and(|h| h.down());
            let crossing = m.climb.transit.is_some() && (down || self.actions.npcs.get(&i).is_some_and(|n| n.down()));
            if !down && !crossing && (!m.is_moving() || m.changing_weapon()) {
                m.ticks = tick;
                continue;
            }
            if (self.timeless && hero.is_none())
                || self.actions.npcs.get(&i).is_some_and(|n| n.leaves_parapet() || n.straightens_up())
            {
                // Resumes from here: the mover restarts its step clock on the next live tick.
                m.ticks = tick;
                continue;
            }
            let obj = &s.rhs.objects[s.object];
            let table = obj.anim_table();
            if down || crossing {
                m.path.clear();
                m.next = 0;
                m.climb.pick = None;
                m.climb.at_link = None;
                m.ticks = tick;
                // Orders of a class above the crossing's wait for its end.
                // FUN_00467a50 case 0x13 [bin]
                if crossing {
                    m.climb.vis_change = None;
                    let dropped = m.climb.falls.is_some();
                    crate::climb::step(m, obj, table);
                    passed.extend(m.climb.passed.take());
                    if m.climb.transit.is_none() {
                        landed.extend(m.climb.fall.take().map(|anim| (i, anim, m.dir, dropped)));
                    }
                    sync_motion(s);
                }
                continue;
            }
            m.ticks = tick.saturating_sub(1);
            if let Some(nav) = self.nav.as_ref() {
                let user = door_user(&self.actions, &self.ai, i);
                if !crate::climb::prepare(m, nav, obj, table, user, melee[i]) {
                    m.stop(obj, table);
                    sync_motion(s);
                    continue;
                }
            }
            let from = m.pos;
            let own_gait = shield_walkers.contains_key(&i) || gaits.contains_key(&i) && m.climb.pick.is_none();
            let meant = |j: usize, down: bool| match hero {
                Some(_) => !m.avoid.to_place,
                None => down || aims[i] == Some(j),
            };
            m.avoid.around = others_around(m, i, &bodies, melee[i], hero.and_then(|h| h.carrying), meant, &carts);
            match shield_walkers.get(&i) {
                // 0x496510
                Some(&w) => crate::actions::shield::step_mover(m, obj, table, w),
                None => match gaits.get(&i).filter(|_| m.climb.pick.is_none()) {
                    Some(&a) => crate::actions::legup::step_gait(m, obj, table, a),
                    None => m.step(obj, table),
                },
            }
            if let Some(d) = m.avoid.due.take()
                && let Some((nav, area)) = self.nav.as_ref().zip(m.area)
            {
                let goes_on = m.step_around(d, &nav.areas[area], nav.half);
                if !goes_on || !m.is_moving() {
                    m.path.clear();
                    m.next = 0;
                    if own_gait { m.go_idle(obj, table) } else { m.end_gait(obj, table) }
                }
            }
            m.avoid.around.clear();
            if let Some(b) = bodies[i].as_mut() {
                b.at = m.pos;
            }
            unlocked.extend(m.climb.unlocked.take());
            passed.extend(m.climb.passed.take());
            if hero.is_some() && m.pos != from {
                stepped_on.extend(self.world.patches.stepped_on(m.layer, from, m.pos));
            }
            // The walk step on ground material 5, `0x5b8c7c..0x5b8cc3` [bin].
            if std::mem::take(&mut m.climb.stride) > SPLASH_STRIDE && self.ai.materials.at(m.pos) == 5 {
                m.climb.wading = (m.climb.wading + 1) % SPLASH_EVERY;
                if m.climb.wading == 0 {
                    waded.push(i);
                }
            }
            sync_motion(s);
        }
        for (i, anim, dir, dropped) in landed {
            if dropped {
                self.lie_after_drop(i, dir);
            } else {
                self.play(i, anim, dir, true);
            }
        }
        // FUN_00496510 [bin]
        for li in unlocked {
            if let Some(nav) = self.nav.as_mut()
                && let Some(di) = nav.door_of_link(li)
            {
                for slot in 0..4 {
                    self.world.patches.set_gate_flag(di, slot, false, Some(nav));
                }
            }
        }
        for patch in stepped_on {
            self.activate_patch(patch, tick);
        }
        for li in passed {
            let door = self.nav.as_ref().and_then(|n| n.door_of_link(li));
            if let Some(patch) = door.and_then(|d| self.world.patches.patch_of_door(d)) {
                self.activate_patch(patch, tick);
            }
        }
        self.step_actions(tick);
        self.step_legup(tick);
        self.step_disguise(tick);
        self.step_bush(tick);
        for (target_sprite, shooter_sprite) in self.drain_target_arrow_hits() {
            self.world
                .targets
                .on_arrow_hit_sprite(target_sprite, shooter_sprite);
        }
        let mut world = std::mem::take(&mut self.world);
        world.step(tick, &mut self.sprites, self.nav.as_mut());
        self.world = world;
        self.crush_in_closed_holes();
        self.apply_collected_bonuses();
        self.splashes.retain(|s| s.frame(tick).is_some());
        if self.effect_animations {
            for i in waded {
                let p = self.foot3(i);
                self.splashes.push(Splash::new(tick, self.feet_of(i), p.2));
            }
        }
        // A missile lost in water (type 11, `0x4b871e`) splashes with the option off, too.
        self.splashes.extend(self.actions.splashes_at(tick).map(|p| Splash::new(tick, p, 0.0)));
    }

    /// Rocks, logs and traps kill whoever stands where they come to lie: 1000 health, 1000 KO
    /// (`0x4d2a53..0x4d2a9e`) [bin].
    fn crush_in_closed_holes(&mut self) {
        for (area, hole) in std::mem::take(&mut self.world.patches.crushing) {
            for i in 0..self.sprites.len() {
                let hit = self.sprites[i].motion.as_deref().is_some_and(|m| m.area == Some(area) && crate::nav::in_poly(&hole, m.pos));
                if hit && self.health_of(i).is_some_and(|h| h > 0) {
                    self.on_hit(i, None, crate::actions::Hit { health: 1000, ko: 1000 });
                }
            }
        }
    }

    pub fn bush_at(&self, p: (f32, f32)) -> Option<usize> {
        self.world.bushes.bush_at(p, None)
    }

    pub fn bush_at_layer(&self, p: (f32, f32), layer: u16) -> Option<usize> {
        self.world.bushes.bush_at(p, Some(layer))
    }

    pub fn is_in_bush(&self, p: (f32, f32), layer: Option<u16>) -> bool {
        self.world.bushes.is_in_bush(p, layer)
    }

    pub fn archery_at(&self, p: (f32, f32)) -> Option<usize> {
        self.world.bushes.archery_at(p)
    }

    pub fn scroll_at(&self, p: (f32, f32)) -> Option<usize> {
        self.scroll_at_tick(p, self.actions.now)
    }

    pub fn scroll_at_tick(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.scroll_hit(p, tick).or_else(|| match crate::game::near_pick(self, p, tick) {
            Some(crate::game::NearPick::Scroll(i)) => Some(i),
            _ => None,
        })
    }

    pub(crate) fn scroll_hit(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.world.scrolls.scroll_at(p, &self.sprites, &self.frame_sizes, self.bank.as_deref(), tick)
    }

    /// [eng]
    pub fn set_pick_zoom(&mut self, zoom: f32) {
        self.pick_slack = PickSlack::for_zoom(zoom);
    }

    pub fn order_collect_scroll(&mut self, hero: usize, scroll_idx: usize) -> bool {
        self.world.targets.cancel_pending(Some(hero));
        let Some(s) = self.world.scrolls.scrolls.get(scroll_idx) else {
            return false;
        };
        if (s.collected && s.consumable) || s.sprite.is_some_and(|i| self.sprites[i].hidden) {
            return false;
        }
        let target = (s.x as f32, s.y as f32);
        // FUN_004b26a0 0x678898 [bin]
        if let Some((a, q)) = self.world.scrolls.approach_of(scroll_idx) {
            if self.hero_down(hero) || self.sprites.get(hero).is_none_or(|h| h.kind != SpriteKind::Hero || h.hidden) {
                return false;
            }
            if self.world.scrolls.in_reach(scroll_idx, &self.sprites[hero]) {
                self.cancel_actions(&[hero]);
                return self.world.scrolls.collect_now(hero, scroll_idx, &mut self.sprites).is_some();
            }
            if self.order_move_into(&[hero], a, q, false) == 0 {
                return false;
            }
            self.world.scrolls.order_pickup(hero, scroll_idx);
            return true;
        }
        if self.sprites.get(hero).is_some_and(|h| self.world.scrolls.in_reach(scroll_idx, h)) {
            self.cancel_actions(&[hero]);
            return self.world.scrolls.collect_now(hero, scroll_idx, &mut self.sprites).is_some();
        }
        match self.order_walk_to_pickup(hero, target, None, 0.0, crate::world::SCROLL_PICKUP_REACH) {
            Some(true) => self
                .world
                .scrolls
                .collect_now(hero, scroll_idx, &mut self.sprites)
                .is_some(),
            Some(false) => {
                self.world.scrolls.order_pickup(hero, scroll_idx);
                true
            }
            None => false,
        }
    }

    pub fn drain_scroll_events(&mut self) -> Vec<crate::world::ScrollEvent> {
        self.world.scrolls.drain_events()
    }

    pub fn bonus_at(&self, p: (f32, f32)) -> Option<usize> {
        self.bonus_at_tick(p, self.actions.now)
    }

    pub fn bonus_at_tick(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.bonus_hit(p, tick).or_else(|| match crate::game::near_pick(self, p, tick) {
            Some(crate::game::NearPick::Bonus(i)) => Some(i),
            _ => None,
        })
    }

    pub(crate) fn bonus_hit(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.world.bonuses.bonus_at(p, &self.sprites, &self.frame_sizes, self.bank.as_deref(), tick)
    }

    pub fn order_collect_bonus(&mut self, hero: usize, bonus_idx: usize) -> bool {
        self.world.targets.cancel_pending(Some(hero));
        let Some(b) = self.world.bonuses.bonuses.get(bonus_idx) else {
            return false;
        };
        if b.collected || b.sprite.is_some_and(|si| self.sprites[si].hidden) {
            return false;
        }
        // Bonus vfunc `+0x6c` (`FUN_004a78c0`): a hero who cannot take it is not sent.
        if !self.can_collect_bonus(hero, bonus_idx) {
            return false;
        }
        let target = (b.x as f32, b.y as f32);
        // From the floor it lies on: a hero on the wall does not reach the bag at its foot. Only a drop can lack a free
        // spot there: it moves to the floor found instead [eng].
        let mut layer = b.layer;
        if let Some(nav) = self.nav.as_ref()
            && nav.spot_near(target, layer, crate::world::BONUS_PICKUP_REACH).is_none()
            && let Some((a, _)) = nav.resolve(target, None, 96)
        {
            layer = nav.areas[a].layer;
            self.world.bonuses.bonuses[bonus_idx].layer = layer;
        }
        let reach = crate::world::BONUS_PICKUP_REACH;
        match self.order_walk_to_pickup(hero, target, Some(layer), reach, reach) {
            Some(true) => self.start_pick_up(hero, bonus_idx),
            Some(false) => {
                self.world.bonuses.order_pickup(hero, bonus_idx);
                true
            }
            None => false,
        }
    }

    pub fn target_at(&self, p: (f32, f32)) -> Option<usize> {
        self.target_at_tick(p, self.actions.now)
    }

    pub fn target_at_tick(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.target_hit(p, tick).or_else(|| match crate::game::near_pick(self, p, tick) {
            Some(crate::game::NearPick::Target(i)) => Some(i),
            _ => None,
        })
    }

    pub(crate) fn target_hit(&self, p: (f32, f32), tick: u64) -> Option<usize> {
        self.world.targets.target_at(p, u32::MAX, &self.sprites, &self.frame_sizes, self.bank.as_deref(), tick)
    }

    /// Target flags `hero` can use with the plain action cursor ([`crate::world::action_mask`], `0x4baeb0`) [bin].
    pub fn target_action_mask(&self, hero: usize) -> u32 {
        crate::world::action_mask(|sk| self.hero_has_skill(hero, sk), self.named_hero(hero))
    }

    /// The target the plain action cursor takes at `p` for the selection: `0x4bb240` (pick mode 3) has a PC only
    /// when exactly one is selected (`engine+0x4a00 == 1`, `0x4ccb46..0x4ccb65`), then keeps a target only if it has
    /// one of that PC's [`Self::target_action_mask`] bits, before the pixel test. Anything else is ground [bin].
    pub fn action_target_at(&self, selected: &[usize], p: (f32, f32), tick: u64) -> Option<usize> {
        let &[hero] = selected else { return None };
        let mask = self.target_action_mask(hero);
        let exact = self.world.targets.target_at(p, mask, &self.sprites, &self.frame_sizes, self.bank.as_deref(), tick);
        exact.or_else(|| match crate::game::near_pick(self, p, tick) {
            Some(crate::game::NearPick::Target(i)) if self.world.targets.targets[i].flags & mask != 0 => Some(i),
            _ => None,
        })
    }

    pub fn hero_has_skill(&self, hero: usize, skill: u32) -> bool {
        self.actions
            .heroes
            .get(&hero)
            .and_then(|h| h.stats.as_ref())
            .is_some_and(|st| st.has_skill(skill))
    }

    pub fn target_interact_kind(
        &self,
        hero: usize,
        target: usize,
    ) -> Option<crate::world::TargetInteractKind> {
        self.world
            .targets
            .interact_kind(target, |sk| self.hero_has_skill(hero, sk), self.named_hero(hero))
    }

    pub fn order_interact_target(
        &mut self,
        hero: usize,
        target_idx: usize,
        kind: crate::world::TargetInteractKind,
    ) -> bool {
        if self.hero_down(hero) {
            return false;
        }
        {
            let Some(t) = self.world.targets.targets.get(target_idx) else {
                return false;
            };
            if !t.active || t.sprite.is_some_and(|si| self.sprites[si].hidden) {
                return false;
            }
        }
        let reach = crate::world::TARGET_REACH;
        let interact_now = |s: &mut Scene| {
            s.cancel_actions(&[hero]);
            s.world.targets.cancel_pending(Some(hero));
            s.world.targets.events.push(crate::world::TargetEvent::Interact { target: target_idx, hero, kind });
            true
        };
        self.cancel_actions(&[hero]);
        self.drop_paused_walk(hero);
        match self.world.targets.approach.get(target_idx).copied().flatten() {
            Some((a, q)) => {
                let hpos = self.feet_of(hero);
                if (q.0 - hpos.0).hypot(q.1 - hpos.1) <= reach {
                    return interact_now(self);
                }
                self.order_move_into(&[hero], a, q, false) > 0
                    && self.world.targets.order_walk_to_interact_kind(hero, target_idx, kind)
            }
            None => {
                let t = &self.world.targets.targets[target_idx];
                let target_pos = (t.x as f32, t.y as f32);
                match self.order_walk_to_pickup(hero, target_pos, None, reach, reach) {
                    Some(true) => interact_now(self),
                    Some(false) => self.world.targets.order_walk_to_interact_kind(hero, target_idx, kind),
                    None => false,
                }
            }
        }
    }

    /// `FUN_004bb3a0` asks for a path to the target's `stand` point (`0x582640`) [bin]. All 63 usable targets of the
    /// missions have it on free ground [data]; otherwise the nearest free spot [eng].
    fn target_approaches(&self) -> Vec<Option<(usize, (f32, f32))>> {
        let Some(nav) = self.nav.as_ref() else { return Vec::new() };
        self.world
            .targets
            .targets
            .iter()
            .map(|t| {
                let a = nav.flat.get(usize::try_from(t.area).ok()?).copied().flatten()?;
                let p = (t.stand.0 as f32, t.stand.1 as f32);
                let q = nav.areas[a].nearest_free(p, nav.half, 96)?;
                Some((a, q))
            })
            .collect()
    }

    /// Likewise for scrolls (`FUN_004b26a0`).
    fn scroll_approaches(&self) -> Vec<Option<(usize, (f32, f32))>> {
        let Some(nav) = self.nav.as_ref() else { return Vec::new() };
        self.world
            .scrolls
            .scrolls
            .iter()
            .map(|s| {
                let a = nav.flat.get(usize::try_from(s.area).ok()?).copied().flatten()?;
                let q = nav.areas[a].nearest_free((s.x as f32, s.y as f32), nav.half, 96)?;
                Some((a, q))
            })
            .collect()
    }

    /// True if `hero` is a named hero (`vfunc +0xf8`) who may deal with beggars.
    pub fn named_hero(&self, hero: usize) -> bool {
        self.actions
            .heroes
            .get(&hero)
            .and_then(|h| h.stats.as_ref())
            .is_some_and(|st| st.named)
    }

    /// 0x470310 [bin] checks for more information to choose a bark. Also use it to stop
    /// offering payments once all remaining lists are empty or already known [eng].
    fn beggar_has_info(&self, sprite: usize) -> bool {
        self.world.beggars.of_sprite(sprite).is_some_and(|b| {
            b.remaining().any(|i| self.world.scrolls.can_reveal(&self.mission, self.difficulty(), i))
        })
    }

    /// Standing beggar that `hero` can pay right now except for the purse (`FUN_00470e50`
    /// without the 50 gold test): a named hero, the beggar alive, conscious, and holding no
    /// scroll (`+0x500 == 0`) [obs].
    pub fn beggar_for(&self, hero: usize, sprite: usize) -> bool {
        self.beggar_has_info(sprite)
            && !self.world.beggars.is_holding(sprite)
            && self.named_hero(hero)
            && !self.hero_down(hero)
            && self.actions.npcs.get(&sprite).is_some_and(|n| !n.down())
            && !self.sprites.get(sprite).is_none_or(|s| s.hidden)
    }

    /// FUN_00452030
    pub fn band_money(&self) -> i32 {
        match self.campaign_money {
            Some(base) => base.saturating_add(self.actions.purse).max(0),
            None => self.actions.purse,
        }
    }

    /// FUN_00470f70 [obs]
    pub fn beggar_cursor(&self, hero: usize, sprite: usize) -> Option<bool> {
        let b = self.world.beggars.is_beggar(sprite)
            && self.named_hero(hero)
            && self.actions.npcs.get(&sprite).is_some_and(|n| !n.down());
        (b && (self.world.beggars.is_holding(sprite) || self.beggar_has_info(sprite)))
            .then_some(self.band_money() >= crate::world::BEGGAR_PRICE)
    }

    /// FUN_0048af40 0x48b1b0 FUN_0048be40 0x4a4aa0 0x4a4bf6 0x48af40 0x4a4c30 0x4a4d51 0x48be40
    pub fn npc_scroll_for(&self, hero: usize, npc: usize) -> Option<usize> {
        let scroll = self.world.beggars.held_scroll(npc)?;
        let npc_st = self.actions.npcs.get(&npc)?;
        let hero_is_robin = self
            .sprites
            .get(hero)
            .is_some_and(|s| s.label.starts_with("RobinHood"));
        let ok = !self.hero_down(hero)
            && !self.hero_netted(hero)
            && !npc_st.down()
            && npc_st.netted.is_none()
            && !(npc_st.armoured && !hero_is_robin)
            && !(self.is_hostile_npc(npc) && self.is_blipped(npc))
            && !self.sprites.get(npc).is_none_or(|s| s.hidden)
            && scroll < self.world.scrolls.scrolls.len();
        ok.then_some(scroll)
    }

    /// FUN_0048be40
    pub fn order_take_npc_scroll(&mut self, hero: usize, npc: usize) -> Result<(), &'static str> {
        let scroll = self.npc_scroll_for(hero, npc).ok_or("holds no scroll to take")?;
        self.world.targets.cancel_pending(Some(hero));
        self.world.scrolls.cancel_pending(hero);
        let Some(ns) = self.sprites.get(npc) else { return Err("not a character") };
        let target = ns.motion.as_deref().map_or((ns.pos.0 as f32, ns.pos.1 as f32), |m| m.pos);
        let hero_pos = self.feet_of(hero);
        match self.order_walk_to_pickup(hero, target, None, crate::world::NPC_SCROLL_REACH, crate::world::NPC_SCROLL_SLACK) {
            Some(true) => {
                self.world.beggars.take_pending = None;
                let mut ai = std::mem::take(&mut self.ai);
                ai.halt_and_face(self, npc, hero_pos);
                self.ai = ai;
                let w = &mut self.world;
                w.beggars.take_now(hero, scroll, &mut w.scrolls, &mut self.sprites);
                Ok(())
            }
            Some(false) => {
                self.world.beggars.take_pending = Some((hero, npc));
                let mut ai = std::mem::take(&mut self.ai);
                ai.halt_and_face(self, npc, hero_pos);
                self.ai = ai;
                Ok(())
            }
            None => Err("cannot reach"),
        }
    }

    /// Never a pickpocket or a punch.
    /// FUN_00470e50 FUN_0048be40 [obs] 0x470ec3
    pub fn order_beggar_or_scroll(
        &mut self,
        hero: usize,
        npc: usize,
        modifier: bool,
    ) -> Option<Result<(), &'static str>> {
        if modifier {
            return None;
        }
        if self.npc_scroll_for(hero, npc).is_some() {
            return Some(self.order_take_npc_scroll(hero, npc));
        }
        if self.world.beggars.is_beggar(npc) && !self.world.beggars.is_holding(npc)
            && self.named_hero(hero) && self.actions.npcs.get(&npc).is_some_and(|n| !n.down())
        {
            return Some(self.order_give_money(hero, npc));
        }
        None
    }

    /// [obs]
    pub fn order_give_money(&mut self, hero: usize, beggar: usize) -> Result<(), &'static str> {
        if !self.world.beggars.is_beggar(beggar) {
            return Err("not a beggar");
        }
        if !self.beggar_for(hero, beggar) {
            return Err("cannot pay this beggar");
        }
        if self.band_money() < crate::world::BEGGAR_PRICE {
            return Err("not enough money");
        }
        if self.hero_netted(hero) {
            return Err("trapped in a net");
        }
        self.world.targets.cancel_pending(Some(hero));
        self.drop_paused_walk(hero);
        self.start_give_money(
            hero,
            beggar,
            crate::world::BEGGAR_REACH,
            crate::world::GIVE_MONEY_ANIM,
        );
        Ok(())
    }

    /// FUN_00496510 FUN_00471090 [obs]
    pub(crate) fn beggar_paid(&mut self, hero: usize, beggar: usize) {
        let price = crate::world::BEGGAR_PRICE;
        let near = crate::actions::ground_dist(self.feet_of(hero), self.feet_of(beggar))
            <= crate::world::BEGGAR_REACH * 2.0;
        if !near || !self.beggar_for(hero, beggar) || self.band_money() < price {
            return;
        }
        let difficulty = self.difficulty();
        let Some((reveal, bark, priority)) = self.world.beggars.sell_info(beggar, |i| {
            self.world.scrolls.can_reveal(&self.mission, difficulty, i)
        }) else {
            return;
        };
        self.actions.purse -= price;
        self.actions.stolen.push((usize::MAX, -price));
        for &(scroll, mut status) in &reveal {
            // 0x4ba550 / 0x4ba5d0 [bin]: Easy substitutes a clover for a disabled parchment.
            if difficulty == 0 && self.mission.scrolls[scroll].enabled[0] == 0 {
                status = 2;
                self.world.bonuses.reveal_clover(&mut self.world.scrolls.scrolls[scroll], &mut self.sprites);
            }
            self.world.scrolls.set_status(scroll, status, &mut self.sprites);
            self.world.beggars.script_sync.push((scroll, status));
        }
        self.world.beggars.events.push(crate::world::BeggarEvent::Paid {
            hero,
            beggar,
            revealed: reveal.into_iter().map(|(s, _)| s).collect(),
            bark,
            priority,
        });
        // Game.exe reveals at the key frame of 265, once 264 is over (`0x4710fe`) [eng: at once].
        self.npc_beggar_thanks(beggar);
    }

    fn apply_collected_bonuses(&mut self) {
        // 0x49795b
        for (hero, bonus) in self.world.bonuses.take_arrivals() {
            self.start_pick_up(hero, bonus);
        }
        for ev in self.world.bonuses.drain_action_effects() {
            let crate::world::BonusEvent::Collected { hero, kind, value, .. } = ev;
            self.apply_bonus_effect(hero, kind, value);
        }
    }

    pub fn drain_bonus_events(&mut self) -> Vec<crate::world::BonusEvent> {
        self.world.bonuses.drain_events()
    }

    /// `Some(true)` if `hero` is already within `reach` of `target`, `Some(false)` if walking
    /// toward `target` started, or `None` if `hero` cannot walk there.
    /// `layer`: the floor he has to be on, by default his own if it comes near.
    /// `approach`: how far from `target` an approach point on that floor may lie
    /// (the arrival check must accept a stopped hero that far away).
    fn order_walk_to_pickup(&mut self, hero: usize, target: (f32, f32), layer: Option<u16>, reach: f32, approach: f32) -> Option<bool> {
        let Some(hs) = self.sprites.get(hero) else {
            return None;
        };
        if hs.kind != SpriteKind::Hero || hs.hidden || self.hero_down(hero) || self.hero_netted(hero) {
            return None;
        }
        let hpos = hs
            .motion
            .as_deref()
            .map_or((hs.pos.0 as f32, hs.pos.1 as f32), |m| m.pos);
        let hlayer = hs.motion.as_deref().map(|m| m.layer);
        let here = layer.is_none_or(|l| hlayer.is_none_or(|h| h == l));
        if here && crate::actions::ground_dist(hpos, target) <= reach {
            self.cancel_actions(&[hero]);
            return Some(true);
        }
        let own = hlayer.and_then(|h| self.nav.as_ref()?.spot_near(target, layer.unwrap_or(h), approach));
        if let Some((a, q)) = own {
            if here && (q.0 - hpos.0).hypot(q.1 - hpos.1) < 2.0 {
                self.cancel_actions(&[hero]);
                return Some(true);
            }
            return (self.order_move_into(&[hero], a, q, false) > 0).then_some(false);
        }
        let destination = self
            .nav
            .as_ref()
            .and_then(|nav| {
                nav.resolve(target, layer.or(hlayer), 96).map(|(_, p)| p)
            })
            .unwrap_or(target);
        let walks = self.order_move(&[hero], destination, false) > 0;
        if let Some(m) = self.sprites[hero].motion.as_deref_mut() {
            m.avoid.to_place = false; // he has something to do there
        }
        walks.then_some(false)
    }

    pub fn set_patch_active(&mut self, patch_idx: usize, active: bool, tick: u64) -> bool {
        self.world.patches.set_patch_active(
            patch_idx,
            active,
            tick,
            &mut self.sprites,
            self.nav.as_mut(),
        )
    }

    /// 0x550150
    pub fn activate_patch(&mut self, patch_idx: usize, tick: u64) -> Option<bool> {
        self.world
            .patches
            .activate_patch(patch_idx, tick, &mut self.sprites, self.nav.as_mut())
    }

    pub fn set_patch_anim_active(&mut self, patch_idx: usize, active: bool) -> bool {
        self.world
            .patches
            .set_patch_anim_active(patch_idx, active, &mut self.sprites)
    }

    pub fn set_patch_flag_c(&mut self, patch_idx: usize, value: bool) -> bool {
        self.world.patches.set_patch_flag_c(patch_idx, value)
    }

    pub fn is_patch_active(&self, patch_idx: usize) -> bool {
        self.world.patches.is_patch_active(patch_idx)
    }

    pub fn set_gate_open(&mut self, gate_idx: usize, open: bool) -> bool {
        self.world
            .patches
            .set_gate_open(gate_idx, open, self.nav.as_mut())
    }

    pub fn is_gate_open(&self, gate_idx: usize) -> bool {
        self.world.patches.is_gate_open(gate_idx)
    }

    pub fn set_cart_active(&mut self, cart_idx: usize, active: bool) -> bool {
        self.world.carts.set_cart_active(cart_idx, active)
    }

    pub fn cart_at(&self, p: (f32, f32)) -> Option<usize> {
        self.world
            .carts
            .cart_at(p, &self.sprites, &self.frame_sizes, self.actions.now)
    }

    pub fn board_cart(&mut self, cart_idx: usize, hero: usize) -> bool {
        self.world
            .carts
            .board_cart(cart_idx, hero, &mut self.sprites)
    }

    pub fn disembark_cart(&mut self, cart_idx: usize, hero: usize) -> bool {
        self.world
            .carts
            .disembark_cart(cart_idx, hero, &mut self.sprites)
    }

}

/// `ai` is passed apart because [`Scene::step`] takes it out of the scene while it runs.
pub(crate) fn door_user(actions: &crate::actions::Actions, ai: &crate::ai::Ai, i: usize) -> crate::nav::DoorUser {
    use crate::nav::{Caps, DoorUser};
    if let Some(h) = actions.heroes.get(&i) {
        return h.stats.as_ref().map_or(Caps::ALL, |st| Caps::from_skills(&st.skills)).user;
    }
    if ai.npc_of(i).is_some_and(|k| ai.npcs[k].role == crate::ai::Role::Civilian) {
        return DoorUser::Civilian;
    }
    if actions.npcs.get(&i).is_some_and(|n| n.rider) { DoorUser::Rider } else { DoorUser::Soldier }
}

pub(crate) fn sync_feet(s: &mut Sprite) {
    let Some(m) = s.motion.as_deref() else { return };
    let a = s.rhs.objects[s.object].anchor;
    s.pos = m.feet();
    s.origin = (s.pos.0 - a.0 as i32, s.pos.1 - a.1 as i32 - m.climb.lift.round() as i32);
    s.sort_y = s.pos.1;
}

fn sync_motion(s: &mut Sprite) {
    sync_feet(s);
    let Some(m) = s.motion.as_deref() else { return };
    s.group = m.group;
    s.anim = m.anim;
    if let Some(v) = m.climb.vis_change {
        s.hidden = !v;
    }
    if !m.is_moving() {
        s.anim_start = m.anim_start;
    }
}

impl Scene {
    /// [obs]
    pub fn is_blipped(&self, sprite_idx: usize) -> bool {
        self.blipped.get(sprite_idx).copied().unwrap_or(false)
    }

    pub fn set_blipped(&mut self, sprite_idx: usize, blipped: bool) {
        if sprite_idx >= self.blipped.len() {
            if !blipped || sprite_idx >= self.sprites.len() {
                return;
            }
            self.blipped.resize(sprite_idx + 1, false);
        }
        self.blipped[sprite_idx] = blipped;
    }

    pub fn actor_of_sprite(&self, sprite_idx: usize) -> Option<&Actor> {
        let ai = self.sprite_actor.get(sprite_idx).copied().flatten()?;
        self.actors.get(ai)
    }

    /// A civilian or soldier the level lays out dead: initial action 45 / 47 (`FUN_00414550`, AI
    /// state (0, 1), health zeroed through actor vfunc `+0xc4`, actor `+0x490 = 1`) [bin]. The H02
    /// hanged man taken down and carried home is one. `+0x490` keeps a dead civilian from losing the mission (`0x4c7382`) [bin].
    pub fn placed_dead(&self, sprite_idx: usize) -> bool {
        self.actor_of_sprite(sprite_idx).is_some_and(Actor::placed_dead)
    }

    /// FUN_005b5de0 FUN_005b5e00 [obs]
    pub fn sprite_placement_at(&self, sprite_idx: usize, tick: u64) -> Option<Placement> {
        let s = self.sprites.get(sprite_idx)?;
        if self.is_blipped(sprite_idx)
            && let (Some(blip_rhs), Some(blip_table)) = (self.blip_rhs.as_deref(), self.blip_table.as_ref())
            && let Some(blip_obj) = blip_rhs.objects.first()
            && let Some(p) = blip_placement_at(s, blip_obj, blip_table, tick)
        {
            return Some(p);
        }
        // The crash's final frame drops the team of horses. The separate moving
        // cart can appear a few ticks later, so hold the preceding pose until then.
        if s.kind == SpriteKind::Target && s.anim_hold && s.anim == 160
            && let Some(prefix) = s.object().name.strip_suffix("_b2")
            && prefix.starts_with("chariot")
            && let Some(last) = s.group().total_ticks().checked_sub(1)
            && (last..=last + 5).contains(&tick.saturating_sub(s.anim_start))
            && self.world.carts.carts.iter().any(|c| c.parts.iter().any(|part| {
                let horse = &self.sprites[part.sprite];
                horse.hidden && horse.object().name.strip_suffix("_cart") == Some(prefix)
            }))
        {
            return s.placement_at(s.anim_start + last.saturating_sub(1));
        }
        s.placement_at(tick)
    }

    /// With "Background animations" off (config byte 0) the ground scenery not marked as needed (`FLIM` flag
    /// `+0xd0`: torches, candles, fires, flags) is not drawn: rivers, bubbles, smoke. `0x4aa930` [bin]
    pub fn scenery_off(&self, sprite_idx: usize) -> bool {
        !self.background_animations && self.optional_scenery.get(sprite_idx) == Some(&true)
    }

    /// FUN_00478e50
    pub fn head_point(&self, sprite_idx: usize, tick: u64) -> Option<(f32, f32)> {
        let s = self.sprites.get(sprite_idx)?;
        let lying = self.is_down(sprite_idx)
            || self.actions.npcs.get(&sprite_idx).is_some_and(|n| matches!(n.state, crate::actions::NpcState::KnockedOut { .. }));
        let crouched = s.motion.as_deref().is_some_and(|m| m.crouched);
        let rider = self.actions.npcs.get(&sprite_idx).is_some_and(|n| n.rider);
        // Posture 0x10 is set at 128 (`0x498141`, `FUN_0046bcf0(0x10)` at `0x4981dd`) and kept through the get-off
        // 129, whose case (`0x498367`) sets posture 1 only when `FUN_005b8050` returns 3, the animation's end
        // (`0x498404` → `0x498416`) [bin]. So the whole get-off counts as on the hands.
        let on_hands = matches!(
            self.legup_of(sprite_idx),
            Some(crate::actions::legup::LegUp::Rider {
                phase: crate::actions::legup::RiderPhase::Mount
                    | crate::actions::legup::RiderPhase::OnHands
                    | crate::actions::legup::RiderPhase::GetOff,
                ..
            })
        );
        let pose = if lying {
            HeadPose::Lying
        } else if crouched {
            HeadPose::Crouched
        } else if on_hands {
            HeadPose::OnHands
        } else if self.npc_bent(sprite_idx) {
            HeadPose::Bent(s.motion.as_deref().map_or(0, |m| m.dir))
        } else if rider {
            HeadPose::Rider
        } else {
            HeadPose::Standing
        };
        s.head_point_at(tick, pose)
    }

    /// Bank frames to draw at `tick`, back to front (walkers are re-sorted by their current feet).
    pub fn placements(&self, tick: u64) -> impl Iterator<Item = (&Sprite, Placement)> {
        let mut v: Vec<(i32, &Sprite, Placement)> = self
            .sprites
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.hidden)
            .filter_map(|(i, s)| self.sprite_placement_at(i, tick).map(|p| (s.sort_y_at(tick), s, p)))
            .collect();
        v.sort_by_key(|e| e.0);
        v.into_iter().map(|(_, s, p)| (s, p))
    }

    pub fn default_focus(&self) -> (i32, i32) {
        self.mission
            .heroes
            .first()
            .map(|h| (h.x as i32, h.y as i32))
            .unwrap_or((
                self.backdrop.width as i32 / 2,
                self.backdrop.height as i32 / 2,
            ))
    }
}

/// A splash on water (titbit types 7 and 11, group 9 = `DEFAULT.RES` [`SPLASH_PICC`]) [bin].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Splash {
    pub born: u64,
    /// Screen point it is centred on (`0x5c64f5`).
    pub at: (f32, f32),
    /// World y plus 0.01 (`0x5c327f`), in the draw order of the characters.
    pub depth: f32,
}

pub const SPLASH_PICC: u32 = 0x21;
pub const SPLASH_FRAMES: u64 = 7;
/// A stride longer than this splashes (`0x6774f4`) [bin].
const SPLASH_STRIDE: f32 = 2.0;
/// Every third such stride does (`sprite+0x228`, `0x5b8c96`) [bin].
const SPLASH_EVERY: u8 = 3;

impl Splash {
    fn new(born: u64, at: (f32, f32), height: f32) -> Splash {
        Splash { born, at, depth: at.1 + height + 0.01 }
    }

    /// One frame a tick (`0x5c7cdc`). The titbits step after the characters of the same tick, so the first
    /// frame drawn is 1 [bin].
    pub fn frame(&self, tick: u64) -> Option<usize> {
        let f = tick.checked_sub(self.born)? + 1;
        (f < SPLASH_FRAMES).then_some(f as usize)
    }
}

/// Resolve a blipped sprite's current frame from `Blip00.rhs` (`"Blip 00"`, `sprite+0x158/+0x160`),
/// preserving facing, animation id (with fallback to `STAND`/`IDLE_REST`), feet position, and lift.
fn blip_placement_at(
    s: &Sprite,
    blip_obj: &RhsObject,
    blip_table: &AnimTable,
    tick: u64,
) -> Option<Placement> {
    let pick_group = |anim_id: u16, dir: u8, fallback_walk: bool| -> Option<&RhsGroup> {
        let gi = blip_table
            .group(blip_obj, anim_id, dir)
            .or_else(|| fallback_walk.then(|| blip_table.group(blip_obj, anim::ids::WALK, dir)).flatten())
            .or_else(|| blip_table.group(blip_obj, anim::ids::STAND, dir))
            .or_else(|| blip_table.group(blip_obj, anim::ids::IDLE_REST, dir))
            .or_else(|| (!blip_obj.groups.is_empty()).then_some(0))?;
        blip_obj.groups.get(gi)
    };
    let a = blip_obj.anchor;
    if let Some(m) = s.motion.as_deref().filter(|m| m.is_moving()) {
        let g = pick_group(m.anim, m.dir, true)?;
        if g.frames.is_empty() {
            return None;
        }
        let f = &g.frames[m.frame % g.frames.len()];
        let (x, y) = m.feet();
        let lift = m.climb.lift.round() as i32;
        return Some(Placement {
            bank_frame: f.bank_frame,
            x: x - a.0 as i32 + f.x as i32,
            y: y - a.1 as i32 - lift + f.y as i32,
        });
    }
    let (g, pos, lift, t) = if let Some(w) = s.walk_state(tick) {
        let g = pick_group(s.anim, w.dir, true)?;
        let t = tick + s.walk.as_ref().map_or(0, |w| w.offset);
        (g, w.pos, 0, t)
    } else {
        let dir = if let Some(m) = s.motion.as_deref() {
            m.dir
        } else {
            let obj = s.object();
            (obj.groups
                .iter()
                .take(s.group)
                .filter(|g| g.anim_id == s.anim)
                .count()
                % 16) as u8
        };
        let lift = s.motion.as_deref().map_or(0, |m| m.climb.lift.round() as i32);
        let g = pick_group(s.anim, dir, false)?;
        (g, s.pos, lift, tick.saturating_sub(s.anim_start))
    };
    let fi = if s.anim_hold && t >= anim::group_ticks(g) {
        g.frames.len().checked_sub(1)?
    } else {
        anim::frame_index_at(g, t)?
    };
    let f = &g.frames[fi];
    Some(Placement {
        bank_frame: f.bank_frame,
        x: pos.0 - a.0 as i32 + f.x as i32,
        y: pos.1 - a.1 as i32 - lift + f.y as i32,
    })
}

fn group_index(obj: &RhsObject, anim: u16, dir: usize) -> Option<usize> {
    let idx: Vec<usize> = (0..obj.groups.len())
        .filter(|&i| obj.groups[i].anim_id == anim)
        .collect();
    (!idx.is_empty()).then(|| idx[dir % idx.len()])
}

fn patrol(m: &Mission, a: &Actor, s: &Sprite, salt: u64) -> Option<Rc<Walk>> {
    if !matches!(a.kind, ActorKind::Soldier | ActorKind::Civilian) || !matches!(a.action, 0 | 3) {
        return None;
    }
    let path = m.paths.get(a.path? as usize)?;
    let pts: Vec<(i32, i32)> = path.iter().map(|w| (w.x as i32, w.y as i32)).collect();
    let route = Route::new(&pts)?;
    let table = AnimTable::new(s.object());
    let walk = &s.object().groups[table.group(s.object(), anim::ids::WALK, 0)?];
    let stride = Stride::new(walk);
    if stride.cycle_distance() <= 0.0 || route.length() < 1.0 {
        return None;
    }
    let start = (0..route.length() as u32)
        .min_by_key(|&d| {
            let (p, _) = route.at(d as f32);
            (p.0 - a.x as i32).pow(2) + (p.1 - a.y as i32).pow(2)
        })
        .unwrap_or(0) as f32;
    let per_tick = stride.cycle_distance() / stride.cycle_ticks() as f32;
    let offset = (start / per_tick) as u64 + (salt % 7);
    Some(Rc::new(Walk {
        route,
        stride,
        table,
        offset,
    }))
}

struct CharReq<'a> {
    kind: SpriteKind,
    stem: &'a str,
    label: String,
    pos: (i32, i32),
    dir: u8,
    action: u32,
}

pub fn initial_anim(obj: &RhsObject, action: u32) -> Option<u16> {
    let t = AnimTable::new(obj);
    [action, anim::ids::STAND as u32, anim::ids::IDLE_REST as u32]
        .into_iter()
        .filter_map(|a| u16::try_from(a).ok())
        .find(|&a| t.has(a))
        .or_else(|| obj.groups.iter().map(|g| g.anim_id).min())
}

/// A hero standing at its start: on the nav area found from the file's `(area, layer)`.
fn hero_sprite(
    loader: &mut RhsLoader,
    warnings: &mut Vec<String>,
    nav: Option<&NavMesh>,
    req: CharReq,
    (area, layer): (i32, u16),
) -> Option<Sprite> {
    let (p, dir) = ((req.pos.0 as f32, req.pos.1 as f32), req.dir);
    let mut s = character_sprite(loader, warnings, req)?;
    let area = nav.and_then(|n| n.area_of(p, area, layer));
    let layer = area.and_then(|a| nav.map(|n| n.areas[a].layer)).unwrap_or(layer);
    s.motion = Some(Box::new(Mover::new(p, area, layer, dir, s.anim, s.group)));
    Some(s)
}

fn character_sprite(
    loader: &mut RhsLoader,
    warnings: &mut Vec<String>,
    req: CharReq,
) -> Option<Sprite> {
    let CharReq {
        kind,
        stem,
        label,
        pos,
        dir,
        action,
    } = req;
    let Some(rhs) = loader.character_rhs(stem) else {
        warnings.push(format!("missing character {stem}.rhs"));
        return None;
    };
    let obj = rhs.objects.first()?;
    let anim = initial_anim(obj, action)?;
    let Some(gi) = AnimTable::new(obj)
        .group(obj, anim, dir)
        .or_else(|| group_index(obj, anim, dir as usize))
    else {
        warnings.push(format!("{stem}.rhs has no groups"));
        return None;
    };
    Some(Sprite {
        anim,
        walk: None,
        hidden: false,
        anim_start: 0,
        anim_hold: false,
        motion: None,
        kind,
        label,
        origin: (pos.0 - obj.anchor.0 as i32, pos.1 - obj.anchor.1 as i32),
        sort_y: pos.1,
        rhs: rhs.clone(),
        object: 0,
        group: gi,
        pos,
    })
}

struct RhsLoader<'a> {
    gd: &'a GameData,
    mode: u32,
    cache: HashMap<String, Option<Arc<Rhs>>>,
}

impl RhsLoader<'_> {
    fn load(&mut self, key: String, path: Option<PathBuf>) -> Option<Arc<Rhs>> {
        self.cache
            .entry(key)
            .or_insert_with(|| {
                let p = path?;
                match Rhs::load_shared(&p) {
                    Ok(r) => Some(r),
                    Err(e) => {
                        eprintln!("warning: {}: {e:#}", p.display());
                        None
                    }
                }
            })
            .clone()
    }
    fn map_rhs(&mut self, stem: &str) -> Option<Arc<Rhs>> {
        let p = self.gd.animation_path(stem, self.mode);
        self.load(format!("anim:{}", stem.to_ascii_lowercase()), p)
    }
    fn character_rhs(&mut self, stem: &str) -> Option<Arc<Rhs>> {
        let p = self.gd.character_path(stem);
        self.load(format!("char:{}", stem.to_ascii_lowercase()), p)
    }
}

fn load_mission_cached(gd: &GameData, stem: &str) -> Result<(Arc<Vec<u8>>, Mission)> {
    #[cfg(test)]
    {
        use std::sync::{Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<HashMap<(PathBuf, String), (Arc<Vec<u8>>, Mission)>>> = OnceLock::new();
        let key = (gd.root.clone(), stem.to_ascii_lowercase());
        let lock = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some((bytes, mission)) = lock.lock().unwrap().get(&key) {
            return Ok((Arc::clone(bytes), mission.clone()));
        }
        let rhm = gd.read(&["DATA", "Levels", &format!("{stem}.rhm")])?;
        let mission = Mission::parse(&rhm).with_context(|| format!("parsing mission {stem}"))?;
        let bytes = Arc::new(rhm);
        lock.lock().unwrap().entry(key).or_insert_with(|| (Arc::clone(&bytes), mission.clone()));
        return Ok((bytes, mission));
    }
    #[cfg(not(test))]
    {
        let rhm = gd.read(&["DATA", "Levels", &format!("{stem}.rhm")])?;
        let mission = Mission::parse(&rhm).with_context(|| format!("parsing mission {stem}"))?;
        Ok((Arc::new(rhm), mission))
    }
}

fn load_level_nav_cached(gd: &GameData, level_name: &str) -> Result<(Level, Option<NavMesh>, Option<String>)> {
    #[cfg(test)]
    {
        use std::sync::{Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<HashMap<(PathBuf, String), (Level, Option<NavMesh>, Option<String>)>>> =
            OnceLock::new();
        let key = (gd.root.clone(), level_name.to_ascii_lowercase());
        let lock = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(entry) = lock.lock().unwrap().get(&key) {
            return Ok(entry.clone());
        }
        let rhp = gd.read(&["DATA", "Levels", &format!("{level_name}.rhp")])?;
        let level = Level::parse(&rhp).with_context(|| format!("parsing level {level_name}"))?;
        let (nav, warn) = match NavMesh::build(&level, &rhp) {
            Ok(n) => (Some(n), None),
            Err(e) => (None, Some(format!("pathfinder graph not built: {e:#}"))),
        };
        let entry = (level, nav, warn);
        lock.lock().unwrap().entry(key).or_insert_with(|| entry.clone());
        return Ok(entry);
    }
    #[cfg(not(test))]
    {
        let rhp = gd.read(&["DATA", "Levels", &format!("{level_name}.rhp")])?;
        let level = Level::parse(&rhp).with_context(|| format!("parsing level {level_name}"))?;
        let (nav, warn) = match NavMesh::build(&level, &rhp) {
            Ok(n) => (Some(n), None),
            Err(e) => (None, Some(format!("pathfinder graph not built: {e:#}"))),
        };
        Ok((level, nav, warn))
    }
}

#[cfg(test)]
impl Scene {
    pub(crate) fn test_load(mission: &str) -> Option<Self> {
        Some(Self::load(&crate::gamedata::test_game_data()?, mission).unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gamedata::test_game_data;

    #[test]
    fn placed_dead_does_not_spread_to_a_living_actor_at_the_same_position() {
        let Some(gd) = test_game_data() else { return };
        let mut s = Scene::load(&gd, "H02_Not_EC").unwrap();
        let body = *s.actions.npcs.keys().find(|&&i| s.placed_dead(i)).unwrap();
        let live = *s.actions.npcs.keys().find(|&&i| !s.placed_dead(i)).unwrap();
        let (x, y) = s.sprites[body].pos;
        let actor = s.sprite_actor[live].unwrap();
        (s.actors[actor].x, s.actors[actor].y) = (x as i16, y as i16);
        s.sprites[live].pos = (x, y);
        crate::actions::attach(&mut s, &gd);
        assert_eq!(s.npc_state(body), Some(crate::actions::NpcState::Dead));
        assert_eq!(s.npc_state(live), Some(crate::actions::NpcState::Active));
    }

    #[test]
    fn loads_emb01() {
        let Some(s) = Scene::test_load("Emb01_FoA_EC") else { return };
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        assert_eq!(
            s.sprites
                .iter()
                .filter(|s| s.kind == SpriteKind::Hero)
                .count(),
            5
        );
        let robin = s
            .sprites
            .iter()
            .find(|s| s.kind == SpriteKind::Hero && s.pos == (1007, 862))
            .unwrap();
        assert_eq!(robin.origin, (857, 712));
        assert!(s.sprites.windows(2).all(|w| w[0].sort_y <= w[1].sort_y));
        let a: Vec<_> = (0..60)
            .filter_map(|t| robin.placement_at(t))
            .map(|p| p.bank_frame)
            .collect();
        assert!(a.iter().any(|&f| f != a[0]));
        assert_eq!(robin.anim, 3);
    }

    #[test]
    fn rendered_character_centres_pick_the_frontmost_actor() {
        let Some(s) = Scene::test_load("H01_Lin_VL") else { return };
        let candidates: Vec<usize> = s
            .actions
            .heroes
            .keys()
            .chain(s.actions.npcs.keys())
            .copied()
            .collect();
        assert!(!candidates.is_empty());
        for &i in &candidates {
            let sp = &s.sprites[i];
            let Some(frame) = sp.placement_at(0) else {
                continue;
            };
            let (w, h) = s.frame_sizes[frame.bank_frame as usize];
            let centre = (
                frame.x as f32 + w as f32 / 2.0,
                frame.y as f32 + h as f32 / 2.0,
            );
            let expected = candidates
                .iter()
                .copied()
                .filter(|&j| {
                    let other = &s.sprites[j];
                    !other.hidden
                        && !s
                            .actions
                            .npcs
                            .get(&j)
                            .is_some_and(|n| n.carried_by.is_some())
                        && sprite_contains_point(other, &s.frame_sizes, centre, 0, PICK_TOLERANCE)
                })
                .max_by_key(|&j| (s.sprites[j].sort_y_at(0), j))
                .unwrap();
            let picked = if s.actions.heroes.contains_key(&expected) {
                s.hero_at(centre, 0)
            } else {
                s.npc_at(centre, 0)
            };
            assert_eq!(
                picked,
                Some(expected),
                "click at frame centre for {}",
                s.sprites[i].label
            );
        }
    }

    #[test]
    fn fixed_heroes_and_patrols() {
        let Some(gd) = test_game_data() else { return };
        // H03: SCOT #2 has last = 4 -> Robin; the others get the default team without him.
        let s = Scene::load(&gd, "H03_Der_MK").unwrap();
        let heroes: Vec<&str> = (0..s.sprites.len())
            .filter(|&i| s.sprites[i].kind == SpriteKind::Hero && s.actor_of_sprite(i).is_none())
            .map(|i| s.sprites[i].label.split(" (").next().unwrap())
            .collect();
        assert_eq!(heroes.len(), 4);
        assert!(
            (0..s.sprites.len()).any(|i| s.sprites[i].kind == SpriteKind::Hero
                && s.actor_of_sprite(i).is_some_and(|a| a.kind == ActorKind::Pc)
                && s.sprites[i].label.starts_with("LadyMarian")),
            "H03's TOTO Marian loads as a hero"
        );
        let robin = s.sprites.iter().find(|x| {
            x.kind == SpriteKind::Hero
                && x.pos == {
                    let h = &s.mission.heroes[2];
                    (h.x as i32, h.y as i32)
                }
        });
        assert!(robin.unwrap().label.starts_with("RobinHood"));
        assert_eq!(heroes.iter().filter(|h| **h == "RobinHood").count(), 1);
        let s = Scene::load(&gd, "H09_Not_VL").unwrap();
        assert!(
            s.sprites
                .iter()
                .any(|x| x.kind == SpriteKind::Hero && x.label.starts_with("LadyMarian"))
        );

        let mut s = s;
        let walkers: Vec<usize> =
            s.ai.npcs
                .iter()
                .filter(|n| n.path.is_some())
                .map(|n| n.sprite)
                .collect();
        assert!(walkers.len() >= 20, "{}", walkers.len());
        let before: Vec<(i32, i32)> = walkers.iter().map(|&i| s.sprites[i].pos).collect();
        for t in 1..=25 {
            s.step(t);
        }
        let mut walking = 0;
        for (&i, b) in walkers.iter().zip(&before) {
            let w = &s.sprites[i];
            assert!(w.walk.is_none() && w.motion.is_some(), "{}", w.label);
            let moved = (((w.pos.0 - b.0).pow(2) + (w.pos.1 - b.1).pow(2)) as f32).sqrt();
            assert!(moved <= 260.0, "{} moved {moved}", w.label);
            if w.motion.as_ref().unwrap().is_moving() {
                walking += 1;
                assert!(
                    w.anim == anim::ids::WALK || w.anim == anim::ids::RUN,
                    "{} anim {}",
                    w.label,
                    w.anim
                );
                assert!(w.placement_at(26).is_some());
            }
        }
        assert!(walking >= 10, "{walking}");
        let ys: Vec<i32> = s.placements(300).map(|(sp, _)| sp.sort_y_at(300)).collect();
        assert!(ys.windows(2).all(|w| w[0] <= w[1]));
    }

    /// Simulate until every hero stops (or `max` ticks); returns the ticks used.
    fn run_until_idle(s: &mut Scene, start: u64, max: u64) -> u64 {
        let mut t = start;
        while t < start + max
            && s.sprites.iter().any(|x| {
                x.kind == SpriteKind::Hero && x.motion.as_ref().is_some_and(|m| m.is_moving())
            })
        {
            t += 1;
            s.step(t);
        }
        t - start
    }

    #[test]
    fn heroes_walk_and_run_to_orders() {
        let Some(mut s) = Scene::test_load("Emb01_FoA_EC") else { return };
        let heroes = s.heroes();
        assert_eq!(heroes.len(), 5);
        let h = heroes[0];
        assert!(s.sprites[h].motion.as_ref().unwrap().area.is_some());
        let start = s.sprites[h].pos;
        let target = (start.0 as f32 + 150.0, start.1 as f32 + 40.0);
        assert_eq!(s.order_move(&[h], target, false), 1);
        let path = s.sprites[h].motion.as_ref().unwrap().path.clone();
        let len = crate::nav::path_length(&path);
        let goal = path.last().unwrap().pos;
        s.step(1);
        assert_eq!(s.sprites[h].anim, anim::ids::WALK);
        assert_eq!(
            s.sprites[h].object().groups[s.sprites[h].walk_state(1).unwrap().group].anim_id,
            anim::ids::WALK
        );
        let ticks = run_until_idle(&mut s, 1, 2000) + 1;
        let m = s.sprites[h].motion.as_ref().unwrap();
        assert!(!m.is_moving());
        assert_eq!(m.pos, goal);
        assert_ne!(s.sprites[h].anim, anim::ids::WALK, "idle after arrival");
        let speed = len / ticks as f32;
        assert!((3.0..=4.2).contains(&speed), "walk speed {speed}");
        let back = (start.0 as f32, start.1 as f32);
        assert_eq!(s.order_move(&[h], back, true), 1);
        let len = crate::nav::path_length(&s.sprites[h].motion.as_ref().unwrap().path);
        s.step(ticks + 1);
        assert_eq!(s.sprites[h].anim, anim::ids::RUN);
        let t2 = run_until_idle(&mut s, ticks + 1, 2000) + 1;
        let speed = len / t2 as f32;
        assert!((5.5..=7.3).contains(&speed), "run speed {speed}");
        let n = s.order_move(&heroes, target, false);
        assert!(n >= 4, "{n} heroes got a path");
        run_until_idle(&mut s, 5000, 3000);
        let feet: Vec<(i32, i32)> = heroes.iter().map(|&i| s.sprites[i].pos).collect();
        for (i, a) in feet.iter().enumerate() {
            for b in &feet[i + 1..] {
                assert!(a != b, "two heroes on the same spot {a:?}");
            }
        }
    }

    #[test]
    fn heroes_change_layer_through_doors_and_stairs() {
        let Some(mut s) = Scene::test_load("H01_Lin_VL") else { return };
        let h = s.heroes()[0];
        let nav = s.nav.as_ref().unwrap();
        let m = s.sprites[h].motion.as_ref().unwrap();
        let (fa, from) = (m.area.unwrap(), m.pos);
        let mut best: Option<(f32, (f32, f32), u16)> = None;
        for (ai, a) in nav.areas.iter().enumerate() {
            if a.layer == m.layer {
                continue;
            }
            let c = ((a.bbox.0 + a.bbox.2) / 2.0, (a.bbox.1 + a.bbox.3) / 2.0);
            let Some(p) = a.nearest_free(c, nav.half, 40) else {
                continue;
            };
            let d = (p.0 - from.0).hypot(p.1 - from.1);
            if best.is_some_and(|b| d >= b.0) || nav.locate(p, None) != Some(ai) {
                continue;
            }
            if nav.find_path(fa, from, ai, p).is_some() {
                best = Some((d, p, a.layer));
            }
        }
        let (_, target, layer) = best.expect("some other layer reachable");
        eprintln!(
            "H01 hero {} at {:?} layer {} -> {target:?} layer {layer}",
            s.sprites[h].label, from, m.layer
        );
        assert_eq!(s.order_move(&[h], target, false), 1);
        run_until_idle(&mut s, 0, 5000);
        let m = s.sprites[h].motion.as_ref().unwrap();
        assert!(!m.is_moving());
        assert_eq!(m.layer, layer);
        assert!(
            (m.pos.0 - target.0).hypot(m.pos.1 - target.1) < 2.0,
            "{:?}",
            m.pos
        );
    }

    #[test]
    fn ground_water_elements_sort_behind_heroes() {
        let Some(s) = Scene::test_load("Sherwood") else { return };
        let hero_min_y = s
            .sprites
            .iter()
            .filter(|sp| sp.kind == SpriteKind::Hero)
            .map(|sp| sp.sort_y)
            .min()
            .unwrap();
        let bg_water_count = s
            .level
            .elements
            .iter()
            .filter(|e| e.poly.is_empty() && e.flags[2] == 0 && e.z == 0)
            .count();
        assert!(bg_water_count > 0);
        assert!(
            s.sprites.iter().any(|sp| sp.kind == SpriteKind::Element && sp.sort_y == i32::MIN + 1),
            "expected background elements to sort at i32::MIN + 1"
        );
        let order: Vec<SpriteKind> = s
            .placements(0)
            .filter(|(sp, _)| {
                (sp.kind == SpriteKind::Element && sp.sort_y == i32::MIN + 1)
                    || sp.kind == SpriteKind::Hero
            })
            .map(|(sp, _)| sp.kind)
            .collect();
        let first_hero = order.iter().position(|&k| k == SpriteKind::Hero).unwrap();
        let last_bg = order.iter().rposition(|&k| k == SpriteKind::Element).unwrap();
        assert!(last_bg < first_hero, "water/ground element sorted after hero (hero_min_y={hero_min_y})");
    }

    #[test]
    fn downed_hero_ignores_move_and_bonus_arrows_refill() {
        let Some(gd) = test_game_data() else { return };
        let mut s = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let h = s.heroes()[0];
        let p = s.feet_of(h);
        s.on_hero_hit(h, None, crate::actions::Hit { health: 0, ko: 1000 });
        assert!(s.hero_down(h));
        let nav = s.nav.as_ref().unwrap();
        let (ga, gp) = nav.resolve((p.0 + 40.0, p.1), None, 32).unwrap();
        assert_eq!(s.order_move_into(&[h], ga, gp, false), 0);
        assert!(!s.sprites[h].motion.as_deref().unwrap().is_moving());

        let mut s2 = Scene::load(&gd, "H01_Lin_VL").unwrap();
        let robin = *s2
            .actions
            .heroes
            .keys()
            .find(|&&i| s2.sprites[i].label.starts_with("RobinHood"))
            .unwrap();
        let arrow_bonus = s2
            .world
            .bonuses
            .bonuses
            .iter()
            .position(|b| b.kind == 0)
            .expect("H01 arrow bonus");
        let bonus = &s2.world.bonuses.bonuses[arrow_bonus];
        let bp = (bonus.x as f32, bonus.y as f32);
        let ba = s2.nav.as_ref().unwrap().locate(bp, None);
        {
            let m = s2.sprites[robin].motion.as_deref_mut().unwrap();
            m.pos = bp;
            m.area = ba;
            m.layer = bonus.layer;
        }
        s2.sprites[robin].pos = (bonus.x as i32, bonus.y as i32);
        let slot = s2.actions.heroes[&robin]
            .stats
            .as_ref()
            .unwrap()
            .slots
            .iter()
            .position(|&id| id == crate::actions::ITEM_BOW)
            .unwrap();
        s2.actions.heroes.get_mut(&robin).unwrap().ammo[slot] = 2;
        assert!(s2.order_collect_bonus(robin, arrow_bonus));
        // 0x49795b [bin + data]
        for t in 1..=30 {
            s2.step(t);
        }
        assert!(s2.actions.heroes[&robin].arrows() > 2);
    }

    /// Playtest: the bag at the foot of the wall is not taken from the wall walk above it.
    #[test]
    fn a_bag_is_taken_from_its_own_floor() {
        let Some(mut s) = Scene::test_load("H02_Not_EC") else { return };
        s.ai.enabled = false;
        let bonus = s.world.bonuses.bonuses.iter().position(|b| (b.x, b.y) == (2066, 1997)).unwrap();
        let at = (2066.0, 1997.0);
        let nav = s.nav.as_ref().unwrap();
        let (wall, p) = nav.spot_near(at, 2, 48.0).expect("the wall walk passes over it on screen");
        let h = s.heroes().into_iter().find(|&h| s.can_collect_bonus(h, bonus)).unwrap();
        let m = s.sprites[h].motion.as_deref_mut().unwrap();
        (m.pos, m.area, m.layer) = (p, Some(wall), 2);
        s.sprites[h].pos = (p.0 as i32, p.1 as i32);
        assert!(s.order_collect_bonus(h, bonus));
        assert!(s.sprites[h].motion.as_deref().unwrap().is_moving(), "he goes down for it");
        for t in 1..4000 {
            s.step(t);
            if s.world.bonuses.bonuses[bonus].collected {
                break;
            }
        }
        assert!(s.world.bonuses.bonuses[bonus].collected);
        assert_eq!(s.sprites[h].motion.as_deref().unwrap().layer, 0);
    }

    #[test]
    fn background_toggle_drops_ground_scenery() {
        let Some(mut s) = Scene::test_load("H01_Lin_VL") else { return };
        let named = |s: &Scene, n: &str| s.sprites.iter().position(|x| x.label.starts_with(n)).unwrap();
        let [river, smoke, candle, pig] =
            ["Lincoln - Riviere_b", "Lincoln - fumee", "Lincoln - bougie", "Lincoln - cochon"].map(|n| named(&s, n));
        assert!([river, smoke, candle, pig].iter().all(|&i| !s.scenery_off(i)));
        s.background_animations = false;
        assert!(s.scenery_off(river) && s.scenery_off(smoke));
        assert!([candle, pig].iter().all(|&i| !s.scenery_off(i)));
        assert!(!s.scenery_off(s.heroes()[0]));
    }

    /// Walking through water splashes every third stride; the effects toggle stops that, but not a missile's.
    #[test]
    fn splashes_follow_strides_through_water() {
        let Some(mut s) = Scene::test_load("H01_Lin_VL") else { return };
        let h = s.heroes()[0];
        let walk = |s: &mut Scene, from: u64| -> Vec<Splash> {
            let p = s.feet_of(h);
            let goal = [(60.0, 0.0), (-60.0, 0.0), (0.0, 60.0), (0.0, -60.0)].into_iter().any(|d| s.order_move(&[h], (p.0 + d.0, p.1 + d.1), true) > 0);
            assert!(goal);
            let mut seen: Vec<Splash> = Vec::new();
            for t in from..from + 40 {
                s.step(t);
                seen.extend(s.splashes.iter().filter(|x| x.born == t));
                assert!(s.splashes.iter().all(|x| x.frame(t).is_some_and(|f| (1..7).contains(&f))));
            }
            seen
        };
        assert!(walk(&mut s, 1).is_empty(), "dry ground");
        s.ai.materials.push_front(5, vec![(-1e4, -1e4), (1e4, -1e4), (1e4, 1e4), (-1e4, 1e4)]);
        let wet = walk(&mut s, 100);
        assert!((2..=5).contains(&wet.len()), "{wet:?}");
        s.effect_animations = false;
        assert!(walk(&mut s, 200).is_empty());
        s.actions.push(crate::actions::ActionEvent::Splash { tick: 300, pos: (10.0, 20.0) });
        s.step(300);
        assert_eq!(s.splashes, [Splash::new(300, (10.0, 20.0), 0.0)]);
    }

    /// WP-4 / P3-2: a rider's standing head point is `z + 60` instead of `z + 45` (`0x478c20`).
    #[test]
    fn rider_head_point_is_sixty_above_feet() {
        let Some(mut s) = Scene::test_load("H01_Lin_VL") else { return };
        let Some(&g) = s.actions.npcs.keys().min() else { return };
        s.actions.npcs.get_mut(&g).unwrap().rider = false;
        let foot = s.head_point(g, 0).unwrap();
        s.actions.npcs.get_mut(&g).unwrap().rider = true;
        let ride = s.head_point(g, 0).unwrap();
        assert_eq!(foot.0, ride.0);
        assert!((foot.1 - ride.1 - (HEAD_Z_RIDER - HEAD_Z_STANDING)).abs() < 1e-3, "{foot:?} vs {ride:?}");
    }

    /// `0x478c20` cases 0x10 (`z + 85`) and 0x13 (40 px along the squashed facing, `z + 45`).
    #[test]
    fn head_point_on_the_hands_and_bent_over_the_parapet() {
        let Some(s) = Scene::test_load("H01_Lin_VL") else { return };
        let g = s.actions.npcs.keys().copied().find(|&g| s.sprites[g].motion.is_some()).unwrap();
        let p = |pose| s.sprites[g].head_point_at(0, pose).unwrap();
        let stand = p(HeadPose::Standing);
        let hands = p(HeadPose::OnHands);
        assert_eq!(hands, (stand.0, stand.1 - (HEAD_Z_ON_HANDS - HEAD_Z_STANDING)));
        for (dir, (dx, dy)) in [(4, (40.0, 0.0)), (8, (0.0, 40.0 * crate::anim::ISO_Y)), (0, (0.0, -40.0 * crate::anim::ISO_Y))] {
            let bent = p(HeadPose::Bent(dir));
            assert!((bent.0 - stand.0 - dx).abs() < 1e-3 && (bent.1 - stand.1 - dy).abs() < 1e-3, "{dir}: {bent:?} {stand:?}");
        }
    }
}
