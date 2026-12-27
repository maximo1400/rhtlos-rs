//! In-game HUD: leafy frame, hero portraits with their slots, minimap, buttons, objectives, cursors.
//!
//! Frame and buttons keep the sizes of the `DEFAULT.RES` art; the middle of the top edge stays free
//! for the 496 px wide [`crate::text::Popups`].

use super::UiAction;
use super::assets::*;
use super::paint::{Rgba, Ui};
use crate::accessibility::{self, ColorPalette, VoiceCaptions};
use crate::actions::{ITEM_PURSE, Order, PURSE_COST, quick};
use crate::campaign::ManName;
use crate::formats::actors::ActorKind;
use crate::formats::backdrop::{Image565, read_images};
use crate::formats::bfn::BitmapFont;
use crate::gamedata::{GameData, mode_dir};
use crate::render::Camera;
use crate::scene::{Scene, SpriteKind};
use crate::script::world::Objective;
use crate::text::{TextSystem, mission_to_red_code};
use anyhow::Result;
use sdl3::event::{Event, WindowEvent};
use sdl3::keyboard::Keycode;
use sdl3::mouse::MouseButton;
use sdl3::render::{FPoint, FRect, RenderTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorKind {
    #[default]
    Default,
    HoverUi,
    SelectHero(u8),
    Walk,
    /// Ground no selected hero can get to.
    Blocked,
    /// Ground while a selected hero has melee opponents.
    Melee,
    /// A ladder, or a wall every selected hero can climb.
    Climb,
    /// [`Self::Default`] / [`Self::Blocked`] while "Go behind house" is held.
    Behind(bool),
    Attack,
    AttackRed,
    Knockout,
    Revive,
    Mount,
    SelfAction,
    Shield { small: bool, over_hero: bool },
    ShieldAim { small: bool },
    Bow,
    Interact,
    Tie,
    /// Finishing blow, a bloody dagger ([`super::dagger`]): true with Ctrl held, false (grey) as a hint
    /// that the key is missing **[eng, user choice]**.
    Finish(bool),
    /// A bonus the hero cannot take.
    InteractDisabled,
    Talk,
    Door,
    Locked,
    /// Locked door the only selected hero, a lock picker (skill 0x1c), can open.
    PickLock,
    PickLockNo,
    Target,
    TargetRed,
    /// Armed item, green (true) or red.
    Item(Order, bool),
    /// Armed bow over a character out of range: the hero walks into range, then shoots **[eng]**
    /// (Game.exe shows `TargetRed` and refuses).
    TargetWalk,
    Cancel,
    /// A jump the lead hero can take up or down.
    JumpUp,
    JumpDown,
    /// Pay a beggar 50 gold for information.
    GiveMoney,
    GiveMoneyShort,
    /// `BOOM` targets in order of priority (`RHElementTarget::vfunc+0x1c` `0x4bb320` → `FUN_004baff0`,
    /// `target+0x168` flags) [bin]: for skill `0x17`,
    TargetSkill,
    /// to kick (`CUR 0x112`, a boot) for a hero who is not named (MerryManC),
    TargetKick,
    /// the same for a named hero (PC `vfunc+0xf8`: Little John): `CUR 0xb6`, a fist,
    TargetPush,
    /// lever, drawbridge or portcullis (the scripts answer `ActivatedBySword`),
    TargetMechanism,
    /// handle or search; a take target keeps [`Self::Interact`].
    TargetHandle,
}

impl CursorKind {
    /// The `CUR ` in `DEFAULT.RES`.
    pub fn cur_id(self) -> u32 {
        match self {
            Self::Default => CUR_DEFAULT,
            Self::HoverUi => CUR_HOVER_UI,
            Self::SelectHero(slot) => 0xca + u32::from(slot.min(4)),
            Self::Walk => CUR_WALK,
            Self::TargetKick => 0x112, // a boot
            Self::TargetPush => 0xb6,
            // `0x4cc588..0x4cc69a`, `0x4cc8e3..0x4cc91d` [bin].
            Self::Blocked => 0x23,
            Self::Melee => 0x40,
            Self::Climb => 0x24,
            Self::Behind(true) => 0x1c,
            Self::Behind(false) => 0x1d,
            Self::Attack => 0xc4,
            Self::AttackRed | Self::TargetMechanism => 0xc5,
            Self::TargetHandle => 0xc6,
            Self::Knockout => 0x5e,
            Self::Mount => 0x63, // 0x490ede [bin]
            Self::Revive => 0x5d, // 0x483846 [bin]
            Self::SelfAction => 0x16, // 0x4ddeff [bin]
            // Item 6 / 7 before selecting a protégé (0x4ddca9..0x4ddd10) [bin].
            Self::Shield { small, over_hero: true } => if small { 0xf5 } else { 0x62 },
            Self::Shield { small, over_hero: false } => 0x10c + u32::from(small),
            Self::ShieldAim { small } => 0xf6 + u32::from(small), // 0x4ddd15 [bin]
            Self::Bow | Self::Target | Self::TargetWalk => 0x34,
            Self::TargetRed => 0x35,
            Self::Interact => 0x5b,
            // `RHElementBonus::vfunc+0x1c` `0x4b2a55`, when `vfunc+0x6c` `FUN_004a78c0` returns false.
            Self::InteractDisabled => 0x5c,
            // Two hands with a rope (`FUN_0048c380`, `0x48c496`) [bin].
            Self::Tie => 0x66,
            Self::Finish(true) => super::dagger::CUR_FINISH,
            Self::Finish(false) => super::dagger::CUR_FINISH_NO_KEY,
            Self::Talk => 0xf8,
            Self::Door => 0x10e,
            // `FUN_004cc970` (`0x110` / `0x111` are padlocks it never returns) [bin].
            Self::Locked => 0x10f,
            Self::PickLock => 0x60,
            Self::PickLockNo => 0x61,
            Self::Item(order, ok) => item_cursor(order).map_or(0x5b, |green| if ok { green } else { green + 1 }),
            Self::Cancel => 0x1d,
            Self::JumpUp => 0x42,
            Self::JumpDown => 0x43,
            // `FUN_00470f70` [obs].
            Self::GiveMoney => 0x67,
            Self::GiveMoneyShort => 0x68,
            Self::TargetSkill => 0x70,
        }
    }

    /// A second `CUR ` with its scale, at the lower left corner of a composite cursor **[eng]**: the
    /// 22x32 sandal leaves the centre of the 46x51 target free.
    pub fn badge(self) -> Option<(u32, f32)> {
        (self == Self::TargetWalk).then_some((CUR_WALK, 0.75))
    }

    /// Whether this cursor represents a paired green/ok (`Some(true)`) or red/cannot (`Some(false)`)
    /// action state, for colour-blind cursor remapping and `×` badge cues **[eng]**.
    pub fn availability(self) -> Option<bool> {
        match self {
            Self::Attack
            | Self::Bow
            | Self::Target
            | Self::TargetWalk
            | Self::Interact
            | Self::Door
            | Self::PickLock
            | Self::GiveMoney
            | Self::Behind(true)
            | Self::Finish(true)
            | Self::Item(_, true) => Some(true),
            Self::AttackRed
            | Self::TargetRed
            | Self::InteractDisabled
            | Self::Locked
            | Self::PickLockNo
            | Self::GiveMoneyShort
            | Self::Behind(false)
            | Self::Finish(false)
            | Self::Item(_, false)
            | Self::Blocked
            | Self::Cancel => Some(false),
            _ => None,
        }
    }
}

/// Green `CUR ` of an armed item; the red one is the next (`FUN_004dd410`) [bin].
pub fn item_cursor(order: Order) -> Option<u32> {
    Some(match order {
        Order::ThrowPurse => 0x64,
        Order::Heal => 0x69,
        Order::Strangle => 0xa9,
        Order::SetAle => 0xab,
        Order::ThrowNet => 0xad,
        Order::ThrowWasps => 0xaf,
        Order::ThrowApple => 0xb1,
        Order::Catapult => 0xb3,
        Order::Punch => 0x5e,
        _ => return None,
    })
}

/// How the HUD shows a character.
#[derive(Debug)]
pub struct Portrait {
    /// Parts of the sprite label that name him.
    stems: &'static [&'static str],
    /// 112x50 button (`0x492280`) and the crossed swords over it in a fight (`0x492730`) [bin].
    pub bttn: u32,
    fight: u32,
    /// His name in `TEXT 0xf443b` (`0x55bf00`) [bin].
    name: usize,
    /// RDO ids by character and slot (0 for a missing third slot), FUN_00492f50.
    slots: [u32; 3],
}

/// `Merry Man` in the table of names.
const NAME_MERRY_MAN: usize = 98;

/// The last three are the peasants A, B and C, by the last letter of the label; A stands for any other.
const PORTRAITS: [Portrait; 9] = {
    const fn row(
        stems: &'static [&'static str], bttn: u32, fight: u32, name: usize, slots: [u32; 3],
    ) -> Portrait {
        Portrait { stems, bttn, fight, name, slots }
    }
    [
        row(&["robin"], 0x47, 0x12b, 144, [0x4c, 0x4d, 0x4e]),
        row(&["tuck"], 0x48, 0x12f, 148, [0x4f, 0x50, 0x51]),
        row(&["marian"], 0x49, 0x130, 149, [0x52, 0x53, 0x54]),
        row(&["john"], 0x2a, 0x12e, 147, [0x2b, 0x2c, 0x2d]),
        row(&["scarlet", "will"], 0x4b, 0x12d, 146, [0x58, 0x59, 0x5a]),
        row(&["stute"], 0x4a, 0x12c, 150, [0x55, 0x56, 0x57]),
        row(&[], 0x72, 0x132, NAME_MERRY_MAN, [0x74, 0x75, 0]),
        row(&[], 0x73, 0x133, NAME_MERRY_MAN, [0xc2, 0xc3, 0]),
        row(&[], 0x71, 0x131, NAME_MERRY_MAN, [0xc0, 0xc1, 0]),
    ]
};

/// The portrait of the character with sprite label `label`: his `.rhs` stem, and in a mission more in brackets.
pub fn hero_portrait(label: &str) -> &'static Portrait {
    let lower = label.split(" (").next().unwrap_or(label).to_ascii_lowercase();
    let named = PORTRAITS.iter().find(|p| p.stems.iter().any(|s| lower.contains(s)));
    named.unwrap_or(match lower.chars().last() {
        Some('b') => &PORTRAITS[6],
        Some('c') => &PORTRAITS[7],
        _ => &PORTRAITS[8],
    })
}

/// The name of the character with sprite label `stem`; `man` is a merry man's own (`0x55bf00`) [bin].
pub fn pc_name(sys: &TextSystem, stem: &str, man: Option<ManName>) -> String {
    let text = hero_portrait(stem).name;
    match man {
        Some([first, last]) if text == NAME_MERRY_MAN => {
            format!("{} {}", menu_text(sys, 100 + usize::from(first)), menu_text(sys, 122 + usize::from(last)))
        }
        _ => menu_text(sys, if stem.to_ascii_lowercase().contains("robintown") { 145 } else { text }).to_string(),
    }
}

/// The off half of a blink of `period` ticks each (`0x5c9320`) [bin].
fn blink_off(tick: u64, period: u64) -> bool {
    (tick / period) & 1 == 1
}

impl Portrait {
    fn slot_button(&self, slot: usize) -> Option<u32> {
        self.slots.get(slot).copied().filter(|&id| id != 0)
    }
}

#[derive(Debug, Clone)]
pub struct HudHero {
    pub sprite_idx: usize,
    label: String,
    man: Option<ManName>,
    /// He has melee opponents (`+0x268`).
    fighting: bool,
    pub portrait: &'static Portrait,
    pub hp: f32,
    pub max_hp: f32,
    pub selected: bool,
    pub lucky: bool,
    /// Where the enemy holding this lucky hero is (`Scene::lucky_captor`): the clover button then
    /// shows him instead (`0x5d8dfa..0x5d8eb2`).
    pub captor: Option<(f32, f32)>,
    /// A fallen merry man whose place another one can take (`[portrait+0x7bc]`).
    pub reinforcement: bool,
    /// Icon of each filled QuickAction slot (`DEFAULT.RES PICC 0x10` frame: the sub-type of the
    /// slot's marker titbit, `0x5c7fb0(+0x538[slot])`) [bin].
    pub quick_icon: [Option<u16>; 3],
    pub world_pos: (f32, f32),
    /// Experience levels in combat and, for a hero with a bow, archery (`0x51d4e0`, member object
    /// `+0x1c4`), for the tooltip **[eng: Game.exe displays no level]**.
    pub levels: Option<(i32, Option<i32>)>,
}

impl HudHero {
    fn name(&self, sys: &TextSystem) -> String {
        pc_name(sys, &self.label, self.man)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudActionSlot {
    pub hero: usize,
    /// Slot index 0..=2 (profile `+0x48 + slot * 4`).
    pub slot: usize,
    /// Item / action number in the slot (1 bow, 3 strong punch, 16 heal, ...).
    pub item: u32,
    /// Ammunition left and at the start (profile `+0x54 + slot * 2`) of an item that is used up.
    pub count: Option<(u16, u16)>,
    /// The engine implements this slot's order (`Scene::slot_order`) and the hero is up.
    pub usable: bool,
    pub armed: bool,
    /// The `RDO` button showing the slot.
    icon: Option<u32>,
    /// `(x offset, width)` of the button under the portrait.
    tile: (i32, i32),
}

/// Height of the slot buttons right under a portrait, which share its x and width (`FUN_005d6940`:
/// portrait at `y = H − 111 .. H − 61`, slots at `H − 61 .. H − 26`) **[bin]**.
const SLOT_STRIP_H: i32 = 35;
/// Ammunition row at H − 26 .. H − 3 (0x5d6cbf..0x5d6ce3).
const SLOT_STRIP_BOTTOM: i32 = 26;
/// Left end of the portrait row, right of Select All, and the space for the horn at its right **[eng]**.
const PORTRAIT_MIN_X: i32 = 144;
const PORTRAIT_RIGHT_MARGIN: i32 = 72;
/// Portrait card (`RHWidgetPortrait`, `FUN_005d6940`) [bin].
const PORTRAIT_W: i32 = 112;
const PORTRAIT_H: i32 = 50;
/// Size of the carousel arrows `BTTN 0xb8` / `0xb9` [obs].
const PORTRAIT_ARROW_W: i32 = 31;
const PORTRAIT_ARROW_H: i32 = 72;

/// The portrait row: `(hero index, card)` from left to right, and the carousel arrows of a band
/// that does not fit.
#[derive(Debug, Default)]
struct PortraitLayout {
    cards: Vec<(usize, RectI)>,
    arrows: Option<(RectI, RectI)>,
}

/// Slot buttons `(x offset, width)` under a portrait (`FUN_005d6940`): three, or two wider ones when
/// the third slot is empty (`FUN_0048fa30` → `FUN_005d9920` when `profile+0x50 == 0`) **[bin]**.
fn slot_tiles(two: bool) -> &'static [(i32, i32)] {
    if two { &[(0, 56), (56, 56)] } else { &[(0, 40), (40, 32), (72, 40)] }
}

/// Portrait RDO vtable 0x67a3d0 + 0x24 → FUN_005da970. A fresh left press checks the
/// button and sets state 9 (0x5dad18). An already checked button keeps its hover state.
fn slot_rdo_state(usable: bool, armed: bool, hover: bool, pressed: bool) -> u8 {
    match (usable, armed, hover, pressed) {
        (false, ..) => 0,
        (true, true, true, _) => 4,
        (true, true, false, _) | (true, false, true, true) => 3,
        (true, false, true, false) => 2,
        (true, false, false, _) => 1,
    }
}

/// FUN_005d8430 draws one decimal count in the lower row, insetting the outer edges by 8.
fn slot_count_rect(r: RectI, slot: usize) -> RectI {
    let left = if slot == 0 { 8 } else { 0 };
    let right = if slot == 2 || (slot == 1 && r.w == PORTRAIT_W / 2) { 8 } else { 0 };
    RectI::new(r.x + left, r.y + r.h + 2, r.w - left - right, SLOT_STRIP_BOTTOM - 5)
}

/// Menu string naming an action item (`FUN_00492d30`: "Use bow", "Knock out an enemy", ...).
fn action_item_tooltip(item: u32) -> Option<usize> {
    Some(match item {
        1 => 304,
        2 | 3 => 309,
        4 => 305,
        5 => 308,
        6 | 7 => 314,
        8 => 310,
        10 => 317,
        11 => 307,
        12 => 313,
        13 | 14 => 312,
        15 => 316,
        16 => 311,
        17 => 306,
        18 => 318,
        19 => 315,
        20 => 319,
        _ => return None,
    })
}

/// Items used up as they are used, whose slot shows the ammunition left (`TEXT 0xF443B` [89..97]).
fn action_item_counted(item: u32) -> bool {
    matches!(item, 1 | 4 | 5 | 11 | 12 | 13 | 14 | 16 | 17 | 19)
}

#[derive(Debug, Clone)]
pub struct HudObjective {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HudBtnId {
    Crouch,
    Stand,
    SelectAll,
    Menu,
    Objectives,
    PlanQuickAction,
    MinimapToggle,
    EnemyFov,
    WalkOverlay,
    ZoomIn,
    ZoomOut,
    Horn,
    LeaveMission,
    /// "Select mission" or "Select team" in the Sherwood HQ ([`Hud::hq_campaign`]).
    Campaign,
    /// Rotate the portrait row by one (`hud+0x1c48` / `+0x1d14`, `FUN_0055ed40` / `FUN_0055ed70`) [bin].
    PortraitsLeft,
    PortraitsRight,
}

/// What a press or the pointer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Minimap,
    /// Action slot `.1` of hero sprite `.0`.
    Slot(usize, usize),
    /// Clover / show-captor button of portrait `.0` (`[portrait+0x5fc]` / `[portrait+0x6c8]`), or the
    /// reinforcement button (`[portrait+0x7bc]`).
    Clover(usize),
    /// QuickAction slot `.1` of portrait `.0` (`[portrait+0x97c + slot * 0x104]`).
    Quick(usize, usize),
    /// Portrait `.0`.
    Hero(usize),
    Button(HudBtnId),
}

struct HudButton<'a> {
    id: HudBtnId,
    /// `BTTN` in `DEFAULT.RES`, 0 = drawn by the engine.
    art: u32,
    rect: RectI,
    tip: &'a str,
    /// Shown pressed.
    on: bool,
}

/// Minimap dot (`RHminimap.cpp` `0x54b8ee..0x54bb27`; frame of `PICC 0x1e`) [obs].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimapDotKind {
    /// Not seen through yet (`actor+8 != 0`, 3).
    Blipped,
    /// Soldier (4).
    Enemy,
    /// Armoured enemy (7).
    Boss,
    /// Allied soldier or extra PC (10).
    Ally,
    /// 13.
    Civilian,
}

/// Ticks before each scroll is revealed (`FUN_0054a440` / `FUN_0054b4c0`: `+0xdc = 0x19`) [obs].
const REVEAL_STEP_TICKS: u32 = 25;
/// Ticks after the last one (`+0xdc = 0x32`) [obs].
const REVEAL_LAST_TICKS: u32 = 50;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RevealEntry {
    pub scroll: usize,
    /// Map position (the list holds the scroll itself, `0x54a463`, so it follows an NPC carrying it) [bin].
    pub pos: (f32, f32),
    /// Marker drawn (`entry+4`).
    pub shown: bool,
}

/// Scrolls a beggar sold, shown one by one on the minimap (`RHminimap.cpp`) [obs]: `FUN_0054a440`
/// queues each once (`FUN_0054ae90`), `FUN_00549f50` opens a hidden minimap in the middle of the
/// screen (`FUN_0054b150(1, 0)`), `FUN_0054b4c0` counts down and, after the last, closes it again
/// (`FUN_0054b150(0, 0)`). The camera does not move.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MinimapReveal {
    pub entries: Vec<RevealEntry>,
    /// Ticks to the next step (`+0xdc`).
    pub timer: u32,
    /// The minimap was hidden and is shown centred for this reveal (`+0xe0` / `+0xe1`).
    pub popped: bool,
}

/// Fraction of its full size at which the minimap is drawn, `since` ticks after it was toggled
/// (`+0x124` = 1 − size, `0x54aa68..0x54aac3`) [bin]: opening halves the rest each frame and snaps
/// under 0.05; closing doubles from 0.1 and vanishes past 0.8.
fn minimap_size(shown: bool, since: Option<u64>) -> f32 {
    let Some(k) = since else { return f32::from(u8::from(shown)) };
    let k = k.min(8) as i32 + 1;
    if shown {
        let rest = 0.5f32.powi(k);
        if rest < 0.05 { 1.0 } else { 1.0 - rest }
    } else {
        let rest = 0.1 * 2f32.powi(k);
        if rest > 0.8 { 0.0 } else { 1.0 - rest }
    }
}

impl MinimapReveal {
    /// True while scrolls are queued.
    pub fn active(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Queue `scrolls`; returns true if any was new.
    pub fn push(&mut self, scrolls: &[(usize, (f32, f32))]) -> bool {
        let before = self.entries.len();
        for &(scroll, pos) in scrolls {
            if self.entries.iter().all(|e| e.scroll != scroll) {
                self.entries.push(RevealEntry { scroll, pos, shown: false });
                self.timer = REVEAL_STEP_TICKS;
            }
        }
        self.entries.len() > before
    }

    /// One tick. Returns true when a minimap opened for the queue must close.
    pub fn tick(&mut self) -> bool {
        let mut close = false;
        if self.timer == 0 && self.active() {
            if let Some(i) = self.entries.iter().position(|e| !e.shown) {
                self.entries[i].shown = true;
                self.timer = if i + 1 == self.entries.len() { REVEAL_LAST_TICKS } else { REVEAL_STEP_TICKS };
            } else {
                self.entries.clear();
                close = std::mem::take(&mut self.popped);
            }
        }
        self.timer = self.timer.saturating_sub(1);
        close
    }
}

#[derive(Default)]
pub struct Hud {
    mission_name: String,
    pub map_size: (u32, u32),
    pub minimap: Option<Image565>,
    minimap_key: String,
    pub heroes: Vec<HudHero>,
    previous_heroes: Vec<HudHero>,
    /// Slots of every hero, those of the lead hero (the one G/H/J arm first) in front.
    pub action_slots: Vec<HudActionSlot>,
    /// Bearer and protected PC, between the two clicks (0x4e101b, saved at 0x4c5fe1).
    pub shield_aim: Option<(usize, usize)>,
    action_owner: Option<usize>,
    pub actor_dots: Vec<((f32, f32), MinimapDotKind)>,
    pub objectives: Vec<HudObjective>,
    pub show_objectives: bool,
    pub show_minimap: bool,
    /// Whether the minimap was shown at the last draw, and the tick it last changed.
    minimap_seen: Option<(bool, Option<u64>)>,
    pub reveal: MinimapReveal,
    /// Places of the scrolls sold by beggars and not read yet.
    sold_scrolls: Vec<(f32, f32)>,
    /// Short caption for the spoken reply, including with voices muted [eng].
    beggar_caption: Option<(String, u32)>,
    /// Accessibility options mirrored from [`super::MenuSettings`] **[eng]**.
    pub color_palette: ColorPalette,
    pub reduced_flashes: bool,
    pub captions: VoiceCaptions,
    pub crouching: bool,
    pub show_enemy_fov: bool,
    pub show_walk_overlay: bool,
    /// Show the leave-the-mission button: after a victory (`FUN_0050eca0(1)`, `VictoryGate`).
    pub leave_mission: bool,
    /// In the Sherwood HQ, whether a mission was picked on the campaign map (`campaign+0x17c != 0`).
    /// `0x514424` then shows "Select team" (`+0x21e4`), else "Select mission" (`+0x22b0`, opens the
    /// campaign map: `0x510cc8` → `FUN_0050e880` → `FUN_00525de0`), both in one place (`0x50d0ae` /
    /// `0x50d259`) [bin].
    pub hq_campaign: Option<bool>,
    /// The victory flag is set (`game+0x4a50`).
    pub victory_reached: bool,
    pub quick_action_ready: bool,
    pub quick_action_playing: bool,
    quick_planning: Option<usize>,
    pub paused: bool,
    /// Game speed (1 = normal); any other speed is shown in the paused badge's place **[eng]**.
    pub speed: f32,
    /// Whether Robin's purse can be thrown (`FUN_00456d20`: needs `£50` in campaign missions).
    pub purse_available: bool,
    /// Four-leaved clovers of the band (`Scene::clovers`).
    clovers: i32,
    /// The band's money: campaign counter 1 plus this mission's takings less thrown purses.
    pub money: i32,
    pub cursor: CursorKind,
    pub draw_cursor: bool,
    /// Pointer in the HUD's logical coordinates (window pixels divided by [`Self::ui_scale`]).
    pub mouse_pos: (f32, f32),
    /// UI magnification **[eng]** (`MenuSettings::ui_scale`).
    pub ui_scale: f32,
    last_view: (i32, i32),
    pressed: Option<Target>,
    hovered: Option<Target>,
    /// Carousel rotation (`portrait bar +0x34`) [bin]: hero `i` sits in column `(i - scroll) mod n`.
    portrait_scroll: usize,
    /// Heroes selected at the last sync, to scroll to newly selected ones **[eng]**.
    portrait_sel_seen: Vec<usize>,
}

impl Hud {
    pub fn new(gd: &GameData, sys: &TextSystem, scene: &Scene) -> Result<Self> {
        let (level, mode) = (&scene.mission.level, scene.mission.mode);
        let file = format!("{level}.min");
        let minimap = mode_dir(mode).into_iter().chain(["Day"]).find_map(|d| gd.find(&["DATA", "Levels", d, &file]));
        let mut hud = Self {
            mission_name: scene.mission_name.clone(),
            minimap: minimap.and_then(|p| read_images(&std::fs::read(p).ok()?).ok()?.into_iter().next()),
            minimap_key: format!("minimap:{}:{level}:{mode}", scene.mission_name),
            objectives: default_objectives(sys, &scene.mission_name),
            show_objectives: true,
            show_minimap: true,
            minimap_seen: None,
            purse_available: true,
            money: scene.campaign_money.unwrap_or(0).max(0),
            draw_cursor: true,
            mouse_pos: (512.0, 384.0),
            ui_scale: 1.0,
            last_view: (1024, 768),
            speed: 1.0,
            ..Self::default()
        };
        hud.sync_from_scene(scene, &[], 0);
        if let Some(first) = hud.heroes.first_mut() {
            first.selected = true;
        }
        Ok(hud)
    }

    pub fn set_view_size(&mut self, width: u32, height: u32) {
        self.last_view = (width.max(1) as i32, height.max(1) as i32);
    }

    /// Caption the result, not a transcription of a particular CVMT voice variant [eng].
    pub fn beggar_reply(&mut self, scene: &Scene, scrolls: &[usize], bark: u16) {
        use crate::world::beggars::{BARK_NOTHING_MORE, BARK_REVEALED_MORE};
        let mark = match scrolls {
            [] => "Nothing new to mark.",
            [i] if scene.difficulty() == 0 && scene.mission.scrolls[*i].enabled[0] == 0 =>
                "I marked a clover on your map.",
            [i] if scene.world.beggars.carried_scrolls.contains(i) =>
                "I marked the scroll carrier on your map.",
            [_] => "I marked a scroll on your map.",
            _ => "I marked the locations on your map.",
        };
        let more = if matches!(bark, BARK_REVEALED_MORE | BARK_NOTHING_MORE) {
            "I know more."
        } else {
            "That's all I know."
        };
        self.beggar_caption = Some((format!("Beggar: {mark} {more}"), 100));
        self.reveal_scrolls(scene, scrolls);
    }

    /// A beggar sold scroll locations (`BeggarEvent::Paid`): queue them, and open a hidden minimap
    /// until the reveal ends (`FUN_00549f50`).
    pub fn reveal_scrolls(&mut self, scene: &Scene, scrolls: &[usize]) {
        let pos = |&i: &usize| scene.world.scrolls.scrolls.get(i).map(|s| (i, (s.x as f32, s.y as f32)));
        if self.reveal.push(&scrolls.iter().filter_map(pos).collect::<Vec<_>>()) && !self.show_minimap {
            self.show_minimap = true;
            self.reveal.popped = true;
        }
    }

    /// Advance the minimap reveal by one tick.
    pub fn tick_reveal(&mut self) {
        self.captions.tick();
        if let Some((_, ticks)) = &mut self.beggar_caption {
            *ticks -= 1;
            if *ticks == 0 {
                self.beggar_caption = None;
            }
        }
        if self.reveal.tick() {
            self.show_minimap = false;
        }
    }

    /// Restore a saved reveal queue (`FUN_00549650` load path).
    pub fn restore_reveal(&mut self, reveal: MinimapReveal) {
        self.show_minimap |= reveal.popped && reveal.active();
        self.reveal = reveal;
    }

    pub fn set_cursor(&mut self, cursor: CursorKind) {
        self.cursor = cursor;
    }

    pub fn set_hero_health(&mut self, hero_slot: usize, hp: f32, max_hp: f32) {
        if let Some(h) = self.heroes.get_mut(hero_slot) {
            h.max_hp = max_hp.max(1.0);
            h.hp = hp.clamp(0.0, h.max_hp);
        }
    }

    pub fn sync_from_scene(&mut self, scene: &Scene, selected_sprites: &[usize], tick: u64) {
        self.map_size = (scene.backdrop.width.max(1), scene.backdrop.height.max(1));
        self.clovers = scene.clovers();
        let walk_pos = |i: usize| {
            let s = &scene.sprites[i];
            let pos = s.walk_state(tick).map_or(s.pos, |w| w.pos);
            (pos.0 as f32, pos.1 as f32)
        };
        std::mem::swap(&mut self.previous_heroes, &mut self.heroes);
        self.heroes.clear();
        let before = &self.previous_heroes;
        for i in scene.heroes().into_iter().filter(|&i| scene.sprites[i].kind == SpriteKind::Hero && !scene.reinforce.replaced(i)) {
            let (hp, max_hp) = before.iter().find(|h| h.sprite_idx == i).map_or((100.0, 100.0), |h| (h.hp, h.max_hp));
            let stats = scene.actions.heroes.get(&i).and_then(|h| h.stats.as_ref());
            let bow = stats.is_some_and(|st| st.slots.contains(&1));
            self.heroes.push(HudHero {
                sprite_idx: i,
                label: scene.sprites[i].label.to_string(),
                man: scene.actions.heroes.get(&i).and_then(|h| h.name),
                fighting: scene.ai.has_opponents(scene, i),
                portrait: hero_portrait(&scene.sprites[i].label),
                hp,
                max_hp,
                selected: selected_sprites.contains(&i),
                lucky: scene.hero_lucky(i),
                captor: scene.lucky_captor(i).map(|c| scene.feet_of(c)),
                reinforcement: scene.reinforce.offered.contains(&i),
                quick_icon: [None; 3],
                world_pos: walk_pos(i),
                levels: scene.actions.experience.get(&i).map(|e| (e.level[0], bow.then_some(e.level[1]))),
            });
        }
        self.follow_selection(selected_sprites);

        for e in &mut self.reveal.entries {
            if let Some(sc) = scene.world.scrolls.scrolls.get(e.scroll) {
                e.pos = (sc.x as f32, sc.y as f32);
            }
        }

        // The scrolls a beggar sold stay marked until somebody has read them [eng]: the original only flashes them.
        let queued = |i: usize| self.reveal.entries.iter().any(|e| e.scroll == i);
        self.sold_scrolls = scene.world.beggars.beggars.iter().flat_map(|b| b.sold())
            .filter(|&i| !queued(i))
            .filter_map(|i| scene.world.scrolls.scrolls.get(i))
            .filter(|s| s.status == 1 && !s.collected && s.sprite.is_some_and(|si| !scene.sprites[si].hidden))
            .map(|s| (s.x as f32, s.y as f32))
            .collect();

        self.actor_dots.clear();
        if !self.show_minimap || self.minimap.is_none() {
            return;
        }
        for (i, s) in scene.sprites.iter().enumerate().filter(|(_, s)| s.kind == SpriteKind::Actor && !s.hidden) {
            let kind = match scene.actor_of_sprite(i) {
                _ if scene.is_blipped(i) => MinimapDotKind::Blipped,
                Some(a) if a.kind == ActorKind::Civilian => MinimapDotKind::Civilian,
                Some(a) if a.ally || a.kind == ActorKind::Pc => MinimapDotKind::Ally,
                Some(a) if a.class_code.as_deref().is_some_and(|c| c.starts_with("VP")) => MinimapDotKind::Boss,
                _ => MinimapDotKind::Enemy,
            };
            self.actor_dots.push((s.motion.as_deref().map_or_else(|| walk_pos(i), |m| m.pos), kind));
        }
    }

    /// Fill the slots of every hero (children of his `RHWidgetPortrait`, `FUN_0048fa30`) **[bin]**,
    /// those of the lead (first selected hero with an implemented slot) in front. `armed` marks the
    /// slot with the armed order on the hero who would fire it.
    pub fn sync_action_slots(&mut self, scene: &Scene, selected: &[usize], armed: Option<Order>) {
        let implemented = |h: usize| (0..3).any(|k| scene.slot_order(h, k).is_some());
        let lead = selected.iter().copied().find(|&h| implemented(h)).or_else(|| selected.first().copied());
        self.action_owner = lead;
        let armed_hero = armed.and_then(|o| scene.armed_hero(selected, o));
        self.action_slots.clear();
        let (first, others): (Vec<_>, Vec<_>) = self.heroes.iter().partition(|h| Some(h.sprite_idx) == lead);
        for HudHero { sprite_idx, portrait, .. } in first.into_iter().chain(others) {
            let h = *sprite_idx;
            let Some(hero) = scene.actions.heroes.get(&h) else { continue };
            let Some(stats) = hero.stats.as_ref() else { continue };
            for (k, &tile) in slot_tiles(stats.slots[2] == 0).iter().enumerate().filter(|&(k, _)| stats.slots[k] != 0) {
                let item = stats.slots[k];
                let order = scene.slot_order(h, k);
                let affordable = order != Some(Order::ThrowPurse) || self.purse_available;
                let usable = !hero.down() && order.is_some() && affordable;
                let fires = order == armed && armed_hero == Some(h);
                self.action_slots.push(HudActionSlot {
                    hero: h,
                    slot: k,
                    item,
                    count: (action_item_counted(item) && hero.ammo[k] != u16::MAX).then(|| (hero.ammo[k], stats.ammo[k].max(hero.ammo[k]))),
                    usable,
                    // A raised shield, and a stance item (disguise, listen, leg-up) for as long as the
                    // stance lasts (HUD events 0x16 / 0x17, `Scene::item_stance`) [bin].
                    armed: usable
                        && (fires
                            || (order == Some(Order::Shield) && scene.shield_raised(h))
                            || (order.is_some() && scene.item_stance(h) == order)),
                    icon: portrait.slot_button(k),
                    tile,
                });
            }
        }
    }

    /// Rectangle of a slot of the lead hero.
    pub fn action_slot_rect(&self, slot: usize) -> Option<RectI> {
        self.hero_slot_rect(self.action_owner?, slot)
    }

    pub fn hero_slot_rect(&self, hero: usize, slot: usize) -> Option<RectI> {
        self.action_slot_rects().into_iter().find(|(s, _)| (s.hero, s.slot) == (hero, slot)).map(|(_, r)| r)
    }

    /// The slots of the shown portraits.
    fn action_slot_rects(&self) -> Vec<(HudActionSlot, RectI)> {
        let cards = self.portrait_rects();
        let placed = self.action_slots.iter().filter_map(|s| {
            let (_, card) = cards.iter().find(|c| self.heroes[c.0].sprite_idx == s.hero)?;
            Some((*s, RectI::new(card.x + s.tile.0, card.y + card.h, s.tile.1, SLOT_STRIP_H)))
        });
        placed.collect()
    }

    fn slot_hit(&self, x: f32, y: f32) -> Option<HudActionSlot> {
        self.action_slot_rects().into_iter().find(|(_, r)| r.contains(x, y)).map(|(s, _)| s)
    }

    pub fn sync_objectives(&mut self, objectives: &[Objective], sys: &TextSystem) {
        if objectives.is_empty() {
            return;
        }
        let red = mission_to_red_code(&self.mission_name).and_then(|c| sys.briefing(c));
        let text = |o: &Objective| red.and_then(|b| sys.text(b.objectives.text_id, o.text as usize));
        self.objectives.resize_with(objectives.len(), || HudObjective { text: String::new(), done: false });
        for (dst, o) in self.objectives.iter_mut().zip(objectives) {
            dst.done = o.done;
            if let Some(label) = text(o) {
                if label != dst.text {
                    label.clone_into(&mut dst.text);
                }
            } else {
                dst.text = format!("Objective #{}", o.text);
            }
        }
    }

    pub fn update_cursor_for_scene(
        &mut self,
        scene: &Scene,
        cam: &Camera,
        tick: u64,
        selected: &[usize],
        armed: Option<Order>,
        modifier: bool,
        finish_key: bool,
    ) {
        let (mx, my) = self.mouse_pos;
        // Slots come and go with the selection: keep their hover current under a still mouse.
        if let Some(s) = self.slot_hit(mx, my) {
            self.hovered = Some(Target::Slot(s.hero, s.slot));
        } else {
            self.hovered.take_if(|t| matches!(t, Target::Slot(..)));
        }
        if armed == Some(Order::Heal)
            && let Some(Target::Hero(patient)) = self.portrait_at(mx, my)
            && let Some(healer) = scene.armed_hero(selected, Order::Heal)
        {
            let patient = self.heroes[patient].sprite_idx;
            self.cursor = CursorKind::Item(Order::Heal, scene.can_order(healer, Order::Heal, patient).is_ok());
            return;
        }
        if self.hits_ui(mx, my) || matches!(self.hovered, Some(Target::Button(_))) {
            self.cursor = CursorKind::HoverUi;
            return;
        }
        let (mx, my) = (mx * self.ui_scale, my * self.ui_scale);
        let p = (cam.x + mx / cam.zoom.max(0.01), cam.y + my / cam.zoom.max(0.01));
        self.cursor = crate::game::context_cursor_with_modifier(scene, self, selected, armed, p, tick, modifier);
        // The dagger, or its grey hint where the plain click has nothing to do.
        if armed.is_none()
            && (finish_key || self.cursor == CursorKind::Cancel)
            && crate::game::finish_target(scene, selected, p, tick).is_some()
        {
            self.cursor = CursorKind::Finish(finish_key);
        }
    }

    /// Only follow the pointer of a mouse event: the cursor keeps moving while a modal popup takes
    /// the events **[eng]**.
    pub fn track_pointer(&mut self, event: &Event) {
        if let Event::MouseMotion { x, y, .. } | Event::MouseButtonDown { x, y, .. } | Event::MouseButtonUp { x, y, .. } = *event {
            self.mouse_pos = (x, y);
        }
    }

    /// Forget a press, except on a portrait's small buttons.
    pub fn cancel_mouse_press(&mut self) {
        self.pressed.take_if(|t| !matches!(t, Target::Clover(_) | Target::Quick(..)));
    }

    /// Where the minimap is; empty when hidden.
    pub fn minimap_rect(&self) -> RectI {
        if self.show_minimap { self.minimap_place() } else { RectI::default() }
    }

    /// Where the minimap is, or would be, fully open.
    fn minimap_place(&self) -> RectI {
        let Some(mm) = self.minimap.as_ref() else { return RectI::default() };
        let (vw, vh) = self.last_view;
        let (w, h) = (mm.width as i32, mm.height as i32);
        if self.reveal.popped { RectI::new(0, 0, vw, vh).centre(w, h) } else { RectI::new(vw - w - 16, 66, w, h) }
    }

    /// The hero whose show-captor button the pointer is on (`0x5d83ce`: the captor is outlined) [bin].
    pub fn captor_button(&self) -> Option<usize> {
        match self.hovered {
            Some(Target::Clover(i)) => self.heroes.get(i).map(|h| h.sprite_idx),
            _ => None,
        }
    }

    pub fn hits_ui(&self, x: f32, y: f32) -> bool {
        let mm = self.minimap_rect();
        let layout = self.portrait_layout();
        y >= (self.last_view.1 - 80) as f32
            || mm.w > 0 && mm.shrink(-4).contains(x, y)
            || layout.cards.iter().any(|(_, r)| r.contains(x, y))
            || layout.arrows.is_some_and(|(l, r)| l.contains(x, y) || r.contains(x, y))
            || self.slot_hit(x, y).is_some()
    }

    pub fn hits_interactive(&self, sys: &TextSystem, x: f32, y: f32) -> bool {
        self.hits_ui(x, y) || self.buttons(sys).iter().any(|b| b.rect.contains(x, y))
    }

    /// The slot, portrait or button at a point.
    fn target_at(&self, sys: &TextSystem, (x, y): (f32, f32)) -> Option<Target> {
        let button = || self.buttons(sys).iter().find(|b| b.rect.contains(x, y)).map(|b| Target::Button(b.id));
        self.slot_hit(x, y).map(|s| Target::Slot(s.hero, s.slot)).or_else(|| self.portrait_at(x, y)).or_else(button)
    }

    pub fn handle_event(&mut self, event: &Event, sys: &TextSystem) -> Option<UiAction> {
        self.track_pointer(event);
        let (x, y) = self.mouse_pos;
        match *event {
            Event::Window { win_event: WindowEvent::Resized(w, h), .. } => {
                let logical = |v: i32| ((v as f32 / self.ui_scale.max(0.01)).round() as i32).max(1);
                self.last_view = (logical(w), logical(h));
            }
            Event::KeyDown { keycode: Some(Keycode::Escape), repeat: false, .. } => return Some(UiAction::OpenPauseMenu),
            Event::MouseMotion { .. } => {
                self.hovered = self.target_at(sys, (x, y));
                if self.pressed == Some(Target::Minimap) {
                    return self.minimap_click_action(x, y);
                }
            }
            Event::MouseButtonDown { mouse_btn: MouseButton::Left, .. } => {
                self.hovered = self.target_at(sys, (x, y));
                self.pressed = self.hovered;
                if self.minimap_rect().contains(x, y) {
                    self.pressed = Some(Target::Minimap);
                    return self.minimap_click_action(x, y);
                }
            }
            // On a QuickAction slot: clear it (msg 3); on the horn: clear every hero's first
            // QuickAction (`0x510d6e`: event 4 → msg 3, no hero, slot 0) [bin].
            Event::MouseButtonDown { mouse_btn: MouseButton::Right, .. } => {
                // 0x5dad62 → 0x5dab00: an active radio button posts its +0xdc message.
                if let Some(slot) = self.slot_hit(x, y).filter(|s| s.armed) {
                    return Some(UiAction::DisarmHeroSlot(slot.hero));
                }
                if let Some(Target::Quick(i, s)) = self.portrait_at(x, y)
                    && self.heroes[i].quick_icon[s].is_some()
                {
                    return Some(UiAction::ClearQuickAction(Some(self.heroes[i].sprite_idx), s));
                }
                if self.buttons(sys).iter().any(|b| b.id == HudBtnId::Horn && b.rect.contains(x, y)) {
                    return Some(UiAction::ClearQuickAction(None, 0));
                }
            }
            Event::MouseButtonUp { mouse_btn: MouseButton::Left, clicks, .. } => {
                self.hovered = self.target_at(sys, (x, y));
                let pressed = self.pressed.take()?;
                // A portrait may be released on its small buttons.
                let same = match (pressed, self.hovered) {
                    (Target::Hero(i), Some(Target::Clover(j) | Target::Quick(j, _))) => i == j,
                    (pressed, at) => Some(pressed) == at,
                };
                return if same { self.activate(pressed, clicks) } else { None };
            }
            _ => {}
        }
        None
    }

    fn activate(&mut self, target: Target, clicks: u8) -> Option<UiAction> {
        use HudBtnId::*;
        let id = match target {
            Target::Minimap => return None,
            Target::Slot(hero, slot) => {
                let usable = self.action_slots.iter().any(|s| (s.hero, s.slot) == (hero, slot) && s.usable);
                return usable.then_some(UiAction::ArmHeroSlot(hero, slot));
            }
            Target::Clover(i) => {
                let h = self.heroes.get(i)?;
                if h.reinforcement {
                    return Some(UiAction::CallReinforcement(h.sprite_idx));
                }
                // `[portrait+0x6c8]`: camera on the captor (`FUN_004c8120(pc+0x5e8)`).
                return Some(h.captor.map_or(UiAction::CloverRevive(h.sprite_idx), |(x, y)| UiAction::MoveCamera(x, y)));
            }
            Target::Quick(_, slot) if self.quick_planning.is_some() => return Some(UiAction::PlanQuickAction(Some(slot))),
            Target::Quick(i, slot) => return Some(UiAction::LaunchQuickAction(Some(self.heroes.get(i)?.sprite_idx), slot)),
            Target::Hero(i) => {
                let hero = self.heroes.get(i)?.sprite_idx;
                return Some(if clicks >= 2 { UiAction::CenterOnHero(hero) } else { UiAction::SelectHero(hero) });
            }
            Target::Button(id) => id,
        };
        Some(match id {
            Crouch | Stand => {
                self.crouching = id == Crouch;
                UiAction::SetCrouch(self.crouching)
            }
            SelectAll => UiAction::SelectAllHeroes,
            Menu => UiAction::OpenPauseMenu,
            Objectives => {
                self.show_objectives = !self.show_objectives;
                UiAction::ToggleObjectives
            }
            // `0x510891`: with a PC selected, the "Save QuickAction" key (`FUN_00513ff0`).
            PlanQuickAction => UiAction::PlanQuickAction(None),
            MinimapToggle => {
                self.show_minimap = !self.show_minimap;
                self.reveal.popped = false;
                UiAction::ToggleMinimap
            }
            EnemyFov => {
                self.show_enemy_fov = !self.show_enemy_fov;
                UiAction::ToggleEnemyFov
            }
            WalkOverlay => {
                self.show_walk_overlay = !self.show_walk_overlay;
                UiAction::ToggleWalkOverlay
            }
            ZoomIn => UiAction::ZoomDelta(0.1),
            ZoomOut => UiAction::ZoomDelta(-0.1),
            Horn => UiAction::SoundHorn,
            LeaveMission => UiAction::LeaveMission,
            Campaign => UiAction::OpenCampaignMap,
            // `0x510c49` / `0x510c61` (left click) and `0x510ead` / `0x510ec5` (event 3) [bin].
            PortraitsLeft | PortraitsRight => {
                self.rotate_portraits(if id == PortraitsLeft { -1 } else { 1 });
                return None;
            }
        })
    }

    fn minimap_click_action(&self, mx: f32, my: f32) -> Option<UiAction> {
        let inner = minimap_inner_rect(Some(self.minimap_rect()).filter(|r| r.w > 0)?);
        let u = ((mx - inner.x as f32) / inner.w as f32).clamp(0.0, 1.0);
        let v = ((my - inner.y as f32) / inner.h as f32).clamp(0.0, 1.0);
        Some(UiAction::MoveCamera(u * self.map_size.0 as f32, v * self.map_size.1 as f32))
    }

    pub fn portrait_rects(&self) -> Vec<(usize, RectI)> {
        self.portrait_layout().cards
    }

    /// A band that fits between Select All and the horn is centred, with gaps of 8 to 2 px **[eng]**.
    /// A bigger one is Game.exe's carousel (`FUN_0055ea80`: more than 5 PCs show 5 columns, with the
    /// arrows at `x = 10` and `x = W − 40`, `FUN_0050a670`) [bin]; here it has as many columns as the
    /// window holds and the arrows beside them **[eng]**.
    fn portrait_layout(&self) -> PortraitLayout {
        let (vw, vh) = self.last_view;
        let n = self.heroes.len() as i32;
        if n == 0 {
            return PortraitLayout::default();
        }
        let left = PORTRAIT_MIN_X;
        let right = (vw - PORTRAIT_RIGHT_MARGIN).max(left + PORTRAIT_W);
        let width = |n: i32, gap: i32| n * PORTRAIT_W + (n - 1) * gap;
        let fits = width(n, 2) <= right - left;
        let (gap, shown, side, scroll) = if fits {
            let gap = (2..=8).rev().find(|&gap| width(n, gap) <= right - left).unwrap_or(2);
            (gap, n, 0, 0)
        } else {
            let side = PORTRAIT_ARROW_W + 4;
            let shown = ((right - left - 2 * side + 6) / (PORTRAIT_W + 6)).clamp(1, n - 1);
            (6, shown, side, self.portrait_scroll as i32)
        };
        let total = width(shown, gap);
        let x = ((vw - total) / 2).max(left + side).min(right - side - total);
        let y = vh - SLOT_STRIP_BOTTOM - SLOT_STRIP_H - PORTRAIT_H;
        let card = RectI::new(x, y, PORTRAIT_W, PORTRAIT_H);
        let cards = (0..shown).map(|col| (((col + scroll) % n) as usize, card.at(col * (PORTRAIT_W + gap), 0))).collect();
        let arrow = RectI::new(x - side, y + (PORTRAIT_H + SLOT_STRIP_H - PORTRAIT_ARROW_H) / 2, PORTRAIT_ARROW_W, PORTRAIT_ARROW_H);
        PortraitLayout { cards, arrows: (!fits).then(|| (arrow, arrow.at(side + total + 4, 0))) }
    }

    /// Rotate the carousel by `step` columns: `-1` is the left arrow. Nothing when the whole band fits.
    pub fn rotate_portraits(&mut self, step: i32) {
        if self.portrait_layout().arrows.is_some() {
            let n = self.heroes.len() as i32;
            self.portrait_scroll = (self.portrait_scroll as i32 + step).rem_euclid(n) as usize;
        }
    }

    /// The mouse wheel over a carousel rotates it (up = left arrow) **[eng]**. True when it did.
    pub fn wheel_portraits(&mut self, x: f32, y: f32, dy: f32) -> bool {
        let layout = self.portrait_layout();
        let Some((l, r)) = layout.arrows else { return false };
        let row = RectI::new(l.x, layout.cards[0].1.y, r.x + r.w - l.x, PORTRAIT_H + SLOT_STRIP_H);
        let turn = dy != 0.0 && row.contains(x, y);
        if turn {
            self.rotate_portraits(if dy > 0.0 { -1 } else { 1 });
        }
        turn
    }

    /// Turn the carousel by the fewest columns that show a newly selected hero **[eng]**.
    pub fn follow_selection(&mut self, selected: &[usize]) {
        let fresh = selected.iter().copied().find(|h| !self.portrait_sel_seen.contains(h));
        self.portrait_sel_seen.clear();
        self.portrait_sel_seen.extend_from_slice(selected);
        let Some(i) = fresh.and_then(|h| self.heroes.iter().position(|x| x.sprite_idx == h)) else { return };
        let layout = self.portrait_layout();
        if layout.arrows.is_none() || layout.cards.iter().any(|c| c.0 == i) {
            return;
        }
        let n = self.heroes.len();
        let turns = |to: &usize| {
            let d = (to + n - self.portrait_scroll % n) % n;
            d.min(n - d)
        };
        // Into the first or the last column.
        self.portrait_scroll = [i, (i + n - (layout.cards.len() - 1)) % n].into_iter().min_by_key(turns).unwrap_or(i);
    }

    /// The button over this portrait, if any: a lucky hero's clover, or the soldier holding him, or the call for
    /// another merry man. All stand in the middle of the card (`0x5d9c30`, `0x5da1f0`) [bin].
    fn card_button(hero: &HudHero, card: RectI) -> Option<(u32, RectI)> {
        let (id, w, h) = match hero {
            HudHero { reinforcement: true, .. } => (BTN_REINFORCEMENT, 94, 31),
            HudHero { lucky: true, captor: Some(_), .. } => (BTN_CAPTOR, 27, 46),
            HudHero { lucky: true, .. } => (BTN_CLOVER, 33, 39),
            _ => return None,
        };
        Some((id, RectI::new(card.x + (card.w - w) / 2, card.y + (card.h - h) / 2, w, h)))
    }

    /// The QuickAction slots on the lower edge of the health plate **[eng: layout]**.
    fn quick_rects(card: RectI) -> [RectI; 3] {
        [52, 71, 90].map(|dx| RectI::new(card.x + dx, card.y + 34, 18, 15))
    }

    /// The portrait at a point, or its button there: the clover of a lucky hero, a QuickAction slot
    /// when filled (`0x5d90c0`) or, while planning, on selected heroes.
    fn portrait_at(&self, x: f32, y: f32) -> Option<Target> {
        let (i, card) = self.portrait_rects().into_iter().find(|(_, r)| r.contains(x, y))?;
        let hero = &self.heroes[i];
        if Self::card_button(hero, card).is_some_and(|(_, r)| r.contains(x, y)) {
            return Some(Target::Clover(i));
        }
        let open = |s: usize| hero.quick_icon[s].is_some() || (self.quick_planning.is_some() && hero.selected);
        let quick = (0..3).find(|&s| open(s) && Self::quick_rects(card)[s].contains(x, y));
        Some(quick.map_or(Target::Hero(i), |s| Target::Quick(i, s)))
    }

    pub fn sync_quick_actions(
        &mut self,
        icons: impl Fn(usize) -> [Option<u16>; 3],
        planning: Option<usize>,
        any_first: bool,
        playing: bool,
    ) {
        for h in &mut self.heroes {
            h.quick_icon = icons(h.sprite_idx);
        }
        self.quick_planning = planning;
        self.quick_action_ready = any_first || planning.is_some();
        self.quick_action_playing = playing;
    }

    /// The QuickAction whose markers the pointer asks for (msg 0xa, `0x5c77f0`) [bin]: a filled slot
    /// of a hero sprite, or the horn = slot 0 of every hero (`0x510d6e` hover event).
    fn quick_preview(&self) -> Option<(Option<usize>, usize)> {
        match self.hovered? {
            Target::Quick(i, s) => {
                let h = self.heroes.get(i)?;
                h.quick_icon[s].map(|_| (Some(h.sprite_idx), s))
            }
            Target::Button(HudBtnId::Horn) => Some((None, 0)),
            _ => None,
        }
    }

    /// Draw the QuickAction markers over the map (titbit type 3, `FUN_005c3fc0` case 3): those of the
    /// selected heroes, and the hovered slot blinking. An icon on a character has its bottom 50 px
    /// above his feet, one on a point is centred on it; cross-layer moves get a copy shifted 3 px
    /// (type 0x11) under it [bin].
    pub fn draw_quick_markers<T: RenderTarget>(
        &self,
        ui: &mut Ui<T>,
        scene: &Scene,
        quick: &quick::QuickActions,
        selected: &[usize],
        cam: &Camera,
        tick: u64,
    ) -> Result<()> {
        use quick::{MARKER_ABOVE_FEET, MARKER_SHADOW_DX, MarkerAnchor, PICC_QUICK_ICONS};
        let (vw, vh) = ui.view();
        for m in quick.markers(scene, selected, self.quick_preview(), tick) {
            let Some(img) = ui.sys.picc_frame(PICC_QUICK_ICONS, m.icon as usize) else { continue };
            let (w, h) = (img.width as f32, img.height as f32);
            let (x, y) = match m.anchor {
                MarkerAnchor::Point(x, y) => {
                    let p = cam.to_screen(x, y);
                    (p.x - w * 0.5, p.y - h * 0.5)
                }
                MarkerAnchor::Sprite(i) => {
                    let f = scene.feet_of(i);
                    let p = cam.to_screen(f.0, f.1);
                    (p.x - w * 0.5, p.y - MARKER_ABOVE_FEET * cam.zoom - h)
                }
            };
            if x > vw as f32 || y > vh as f32 || x + w < 0.0 || y + h < 0.0 {
                continue;
            }
            let copies = if m.shadow { &[MARKER_SHADOW_DX, 0.0][..] } else { &[0.0] };
            for dx in copies {
                ui.image(PICC_QUICK_ICONS, m.icon as u8, img, FRect::new(x + dx, y, w, h))?;
            }
            if let Some(index) = m.sequence {
                let label = index.to_string();
                ui.fill(FRect::new(x + w - 3., y - 4., 8. * label.len() as f32 + 4., 12.), (32, 24, 12, 215))?;
                ui.canvas.set_draw_color((255, 226, 127));
                ui.canvas.draw_debug_text(&label, FPoint::new(x + w - 1., y - 2.))?;
            }
        }
        Ok(())
    }

    fn buttons<'a>(&self, sys: &'a TextSystem) -> Vec<HudButton<'a>> {
        use HudBtnId::*;
        const BTN_HORN: u32 = 0x17;
        const BTN_LEAVE: u32 = 0x119;
        let (vw, vh) = self.last_view;
        let text = |idx| menu_text(sys, idx);
        let sized = |art| bttn_size(sys, art);
        let at = |id, art, x, y, tip| {
            let (w, h) = sized(art);
            HudButton { id, art, rect: RectI::new(x, y, w, h), tip, on: false }
        };
        let on = |b, on| HudButton { on, ..b };

        // The stack at the lower left is the engine's layout **[eng]**; Select All is `hud+0x1de0`,
        // created at `0x50c53c`, click `0x510c69` = order `0xd` [bin].
        let (horn_w, horn_h) = sized(BTN_HORN);
        let mut out = vec![
            on(at(Crouch, 0x02, 18, vh - 131, text(283)), self.crouching),
            on(at(Stand, 0x03, 64, vh - 148, text(284)), !self.crouching),
            at(SelectAll, 0xf0, 8, vh - 80, text(294)),
            // Launch each character's first QuickAction (`0x50dba0`) [bin].
            on(at(Horn, BTN_HORN, vw - horn_w - 10, vh - horn_h - 10, text(287)), self.quick_action_playing),
            // "Clock", HUD `+0x204c` (`0x50c3dd` create, `FUN_0050a670` layout) [bin]; the rest of the
            // row is the engine's layout **[eng]**.
            on(at(PlanQuickAction, 0x01, vw - 60, 13, text(285)), self.quick_planning.is_some()),
            at(Menu, 0x0e, vw - 100, 12, text(12)),
        ];
        // Outside the HQ the engine's minimap toggle has the place and art of "Select mission" **[eng]**.
        out.push(match self.hq_campaign {
            Some(false) => at(Campaign, 0xfb, vw - 178, 6, text(297)),
            Some(true) => at(Campaign, 0xf1, vw - 178, 6, text(299)),
            None => on(at(MinimapToggle, 0xfb, vw - 178, 6, "Toggle minimap"), self.show_minimap),
        });
        let mm = self.minimap_rect();
        let zoom_x = if mm.w > 0 { mm.x - 34 } else { vw - 36 };
        out.extend([
            on(at(EnemyFov, 0x3c, vw - 256, 4, text(288)), self.show_enemy_fov),
            at(ZoomIn, 0x04, zoom_x, 68, text(289)),
            at(ZoomOut, 0x05, zoom_x, 118, text(290)),
        ]);
        let walk = self.walk_overlay_button_rect();
        // The original has no such button: an unused scroll of its art **[eng]**.
        let (w, h) = sized(0x3d);
        let objectives = on(at(Objectives, 0x3d, walk.x - 4 - w, 31 - h / 2, text(269)), self.show_objectives);
        // HUD `+0x27d0`, green check, `0x50dc83` [bin]. Game.exe puts it at `(W - 45, 105)`
        // (`0x50b36e..0x50b40b`); the engine's minimap and zoom buttons are there, so it sits in the top row **[eng]**.
        if self.leave_mission {
            let (w, h) = sized(BTN_LEAVE);
            let x = objectives.rect.x - 4 - w.max(41);
            out.push(at(LeaveMission, BTN_LEAVE, x, 31 - h.max(41) / 2, "Leave the mission"));
        }
        if let Some((l, r)) = self.portrait_layout().arrows {
            out.push(at(PortraitsLeft, BTN_SCROLL_UP, l.x, l.y, text(295)));
            out.push(at(PortraitsRight, BTN_SCROLL_DOWN, r.x, r.y, text(296)));
        }
        let tip = "Walkable areas and pathing graph";
        out.extend([HudButton { id: WalkOverlay, art: 0, rect: walk, tip, on: self.show_walk_overlay }, objectives]);
        out
    }

    fn walk_overlay_button_rect(&self) -> RectI {
        RectI::new(self.last_view.0 - 304, 10, 44, 42)
    }

    pub fn draw<T: RenderTarget>(&mut self, ui: &mut Ui<T>, cam: &Camera, tick: u64) -> Result<()> {
        self.last_view = ui.view();
        self.draw_frame(ui)?;
        self.draw_portraits(ui, cam, tick)?;
        self.draw_action_slots(ui)?;
        let shown = self.show_minimap;
        match self.minimap_seen {
            Some((was, _)) if was != shown => self.minimap_seen = Some((shown, Some(tick))),
            None => self.minimap_seen = Some((shown, None)),
            _ => {}
        }
        self.draw_minimap(ui, cam, tick)?;
        if self.show_objectives && !self.objectives.is_empty() {
            self.draw_objectives(ui)?;
        }
        self.draw_counters(ui)?;
        for b in self.buttons(ui.sys) {
            let target = Some(Target::Button(b.id));
            let state = if self.pressed == target || b.on {
                WidgetState::Pressed
            } else {
                // "Select mission" blinks (`0x50d337`) [bin]; steady when reduced_flashes is on [eng].
                let blink = b.id == HudBtnId::Campaign && self.hq_campaign == Some(false) && !self.reduced_flashes && blink_off(tick, 25);
                WidgetState::of(self.hovered == target || blink, false)
            };
            if b.art == 0 {
                draw_walk_overlay_button(ui, b.rect, state, b.on)?;
                continue;
            }
            ui.bttn(b.art, state, b.rect.x, b.rect.y)?;
            if b.id == HudBtnId::Horn && (self.quick_action_ready || self.quick_action_playing) {
                let color = if self.quick_action_playing { (246, 214, 102, 230) } else { (205, 175, 92, 180) };
                ui.frame(b.rect.shrink(-2), color)?;
            }
        }
        if self.badge_text().is_some() {
            self.draw_paused_badge(ui)?;
        }
        if let Some((text, _)) = &self.beggar_caption {
            let font = ui.sys.font("MenuButtonEnabled");
            let (w, h) = (font.measure_line(text) + 24, font.height as i32 + 14);
            let (vw, vh) = self.last_view;
            let r = RectI::new((vw - w) / 2, vh - 158 - h, w, h);
            ui.panel(r, (20, 17, 12, 235), (205, 168, 88, 240))?;
            ui.centered(font, text, r)?;
        }
        accessibility::draw_voice_captions(ui, &self.captions, self.last_view, self.beggar_caption.is_some(), self.color_palette)?;
        self.draw_tooltip(ui)?;
        if self.draw_cursor {
            self.draw_pointer(ui, tick)?;
        }
        Ok(())
    }

    /// The pointer alone, for a caller that draws something over the HUD (a message scroll).
    pub fn draw_pointer<T: RenderTarget>(&self, ui: &mut Ui<T>, tick: u64) -> Result<()> {
        let (mx, my) = (self.mouse_pos.0.round() as i32, self.mouse_pos.1.round() as i32);
        let id = self.cursor.cur_id();
        let avail = self.cursor.availability();
        ui.cursor_styled(id, mx, my, tick, avail.is_some())?;
        if let Some((badge, scale)) = self.cursor.badge() {
            ui.cursor_badge(id, badge, scale, mx, my)?;
        }
        if self.color_palette.is_colorblind() && avail == Some(false) {
            accessibility::draw_cursor_refused_badge(ui, mx, my)?;
        }
        Ok(())
    }

    /// The foliage round the screen: corners, and the lower edge with a filler beyond 1024 px.
    fn draw_frame<T: RenderTarget>(&self, ui: &mut Ui<T>) -> Result<()> {
        const FILLER: u32 = 0x32;
        let (vw, vh) = self.last_view;
        let centre = (vw - 384) / 2;
        if vw > 1024
            && let Some(img) = ui.sys.pic(FILLER)
        {
            let (tw, th) = (img.width as i32, img.height as f32);
            for (from, to) in [(320, centre), (centre + 384, vw - 320)] {
                for x in (from..to).step_by(tw as usize) {
                    let w = (to - x).min(tw) as f32;
                    ui.image_part(FILLER, 0, img, FRect::new(0.0, 0.0, w, th), FRect::new(x as f32, (vh - 110) as f32, w, th))?;
                }
            }
        }
        for (pic, x, y) in [(0x33, centre, vh - 110), (0x30, 0, vh - 165), (0x31, vw - 320, vh - 165), (0x2e, 0, 0), (0x2f, vw - 46, 0)] {
            ui.pic(pic, x, y)?;
        }
        Ok(())
    }

    fn draw_portraits<T: RenderTarget>(&self, ui: &mut Ui<T>, cam: &Camera, tick: u64) -> Result<()> {
        let font = ui.sys.font("PCPortrait");
        let view = RectI::new(0, 0, self.last_view.0, self.last_view.1).shrink(-20);
        for (slot, card) in self.portrait_rects() {
            let hero = &self.heroes[slot];
            let hovered_here = |t| matches!(t, Target::Hero(i) | Target::Clover(i) | Target::Quick(i, _) if i == slot);
            let state = if self.pressed == Some(Target::Hero(slot)) || hero.selected {
                WidgetState::Pressed
            } else {
                WidgetState::of(self.hovered.is_some_and(hovered_here), false)
            };
            ui.bttn(hero.portrait.bttn, state, card.x, card.y)?;
            // Darken the lost health on the green plate (56 px from x + 50), all of it when dead.
            let frac = (hero.hp / hero.max_hp.max(1.0)).clamp(0.0, 1.0);
            let missing = 56 - (frac * 56.0).round() as i32;
            if frac < 0.999
                && missing > 0
                && let Some(dark) = ui.sys.pic(0x46)
            {
                ui.image(0x46, 0, dark, RectI::new(card.x + 106 - missing, card.y + 11, missing, 29))?;
            }
            if let Some(col) = self.color_palette.portrait_health_strip(frac) {
                let bar = RectI::new(card.x + 50, card.y + 5, 56, 4);
                ui.fill(bar, (16, 14, 12, 235))?;
                let filled = (frac * 56.0).round() as i32;
                if filled > 0 {
                    ui.fill(RectI::new(bar.x, bar.y, filled, bar.h), col)?;
                }
            }
            // His name on the plate, first and last name on lines of their own (`0x5d85a2`, `0x5da340`) [bin].
            let name = hero.name(ui.sys);
            let plate = RectI::new(card.x + 52, card.y + 10, 56, 40);
            for (k, line) in name.splitn(2, ' ').enumerate() {
                ui.centered_at(font, line, plate, plate.y + k as i32 * font.height as i32)?;
            }
            // Crossed swords in a fight, blinking while he is off the screen (`0x5d8cfe`) [bin].
            let at = cam.to_screen(hero.world_pos.0, hero.world_pos.1);
            if hero.fighting && (view.contains(at.x, at.y) || self.reduced_flashes || !blink_off(tick, 10)) {
                ui.pic(hero.portrait.fight, card.x, card.y)?;
            }
            if let Some((id, r)) = Self::card_button(hero, card) {
                let target = Some(Target::Clover(slot));
                let state = if self.pressed == target {
                    WidgetState::Pressed
                } else {
                    // The mission is won but for him: the captor blinks (`0x4c6f6f`, `0x5d9160`) [bin].
                    let blink = self.victory_reached && id == BTN_CAPTOR && !self.reduced_flashes && blink_off(tick, 25);
                    WidgetState::of(self.hovered == target || blink, false)
                };
                ui.bttn(id, state, r.x, r.y)?;
            }

            // QuickAction slots (`[portrait+0x97c/0xa80/0xb84]`, shown when filled `0x5d90c0`; the one
            // being planned is lit, `0x5d8f20`) **[bin: behaviour] [eng: look]**.
            for (s, r) in Self::quick_rects(card).into_iter().enumerate() {
                let planned = self.quick_planning == Some(s) && hero.selected;
                if let Some(icon) = hero.quick_icon[s] {
                    let hot = self.hovered == Some(Target::Quick(slot, s));
                    ui.fill(r, if hot { (250, 226, 130, 240) } else { (205, 165, 70, 230) })?;
                    if let Some(img) = ui.sys.picc_frame(quick::PICC_QUICK_ICONS, icon as usize) {
                        let (w, h) = (img.width as f32, img.height as f32);
                        let (rw, rh) = (r.w as f32, r.h as f32);
                        let k = ((rw - 2.0) / w).min((rh - 2.0) / h).min(1.0);
                        let (w, h) = ((w * k).round(), (h * k).round());
                        let (x, y) = (r.x as f32 + ((rw - w) / 2.0).round(), r.y as f32 + ((rh - h) / 2.0).round());
                        ui.image(quick::PICC_QUICK_ICONS, icon as u8, img, FRect::new(x, y, w, h))?;
                    }
                } else if !planned {
                    continue;
                }
                ui.frame(r, if planned { (255, 250, 210, 255) } else { (60, 40, 18, 230) })?;
            }

            if hero.selected {
                // Around the portrait and its slots, so that the column reads as one hero.
                let strip = if self.action_slots.iter().any(|a| a.hero == hero.sprite_idx) { SLOT_STRIP_H } else { 0 };
                ui.frame(card.with_h(card.h + strip).shrink(-1), (246, 214, 102, 235))?;
            }
        }
        Ok(())
    }

    fn draw_action_slots<T: RenderTarget>(&self, ui: &mut Ui<T>) -> Result<()> {
        let sys = ui.sys;
        let font = sys.font("PCPortrait");
        for (s, r) in self.action_slot_rects() {
            let target = Some(Target::Slot(s.hero, s.slot));
            let usable = s.usable && s.count.is_none_or(|(n, _)| n > 0);
            let state = slot_rdo_state(usable, s.armed, self.hovered == target, self.pressed == target);
            if let Some(id) = s.icon
                && let Some((slot, img)) = sys.default_res.get(id).and_then(|e| slot_for_rdo_index(e, state))
            {
                ui.image(id, slot, img, r)?;
            }
            if let Some((n, _)) = s.count {
                let row = slot_count_rect(r, s.slot);
                ui.centered_at(font, &n.to_string(), row, row.y)?;
            }
        }
        Ok(())
    }

    fn draw_minimap<T: RenderTarget>(&self, ui: &mut Ui<T>, cam: &Camera, tick: u64) -> Result<()> {
        let since = self.minimap_seen.and_then(|s| s.1).map(|t| tick.saturating_sub(t));
        let size = minimap_size(self.show_minimap, since);
        let mut rect = self.minimap_place();
        if size < 1.0 {
            // It grows out of its button and shrinks back into it.
            let (bx, by) = (self.last_view.0 - 141, 32);
            let towards = |from: i32, to: i32| from + ((to - from) as f32 * size).round() as i32;
            rect = RectI::new(towards(bx, rect.x), towards(by, rect.y), towards(0, rect.w), towards(0, rect.h));
        }
        let Some(img) = self.minimap.as_ref().filter(|_| size > 0.0 && rect.w > 0 && rect.h > 0) else { return Ok(()) };
        ui.image565_keyed(&self.minimap_key, img, rect)?;

        let inner = minimap_inner_rect(rect);
        let (x0, y0) = (inner.x as f32, inner.y as f32);
        let sx = inner.w as f32 / self.map_size.0.max(1) as f32;
        let sy = inner.h as f32 / self.map_size.1.max(1) as f32;
        // A map point on the minimap, at least `from` inside its left and top and `to` inside the others.
        let place = |(x, y): (f32, f32), from: f32, to: i32| {
            (x0 + (x * sx).clamp(from, (inner.w - to) as f32), y0 + (y * sy).clamp(from, (inner.h - to) as f32))
        };
        // Only combine adjacent colours: translucent dots can overlap.
        let mut dots = [FRect::new(0.0, 0.0, 3.0, 3.0); 64];
        ui.canvas.set_blend_mode(sdl3::render::BlendMode::Blend);
        for run in self.actor_dots.chunk_by(|a, b| a.1 == b.1) {
            let kind = run[0].1;
            let sz = if self.color_palette.is_colorblind() && kind == MinimapDotKind::Boss { 4.0 } else { 3.0 };
            let off = (sz - 1.0) * 0.5;
            ui.canvas.set_draw_color(self.color_palette.minimap_dot(kind));
            for chunk in run.chunks(dots.len()) {
                for (dst, &(pos, _)) in dots.iter_mut().zip(chunk) {
                    let (x, y) = place(pos, 1.0, 3);
                    *dst = FRect::new(x - off, y - off, sz, sz);
                }
                ui.canvas.fill_rects(&dots[..chunk.len()])?;
            }
        }
        for hero in &self.heroes {
            let (x, y) = place(hero.world_pos, 2.0, 4);
            let color = self.color_palette.minimap_hero(hero.hp <= 0.0, hero.selected);
            ui.fill(FRect::new(x - 3.0, y - 3.0, 6.0, 6.0), (12, 12, 12, 240))?;
            ui.fill(FRect::new(x - 2.0, y - 2.0, 4.0, 4.0), color)?;
        }
        // Scrolls a beggar revealed (`FUN_0054b490` → `FUN_0054b5e0(pos, 0x12)`), centred [obs].
        if let Some(img) = ui.sys.picc_frame(0x1e, 0x12) {
            let shown = self.reveal.entries.iter().filter(|e| e.shown).map(|e| e.pos);
            for pos in shown.chain(self.sold_scrolls.iter().copied()) {
                let (x, y) = place(pos, 0.0, 0);
                let (w, h) = (img.width as f32, img.height as f32);
                // Keep the small parchment legible among actor dots [eng].
                let marker = FRect::new((x - w / 2.0).round() - 2.0, (y - h / 2.0).round() - 2.0, w + 4.0, h + 4.0);
                ui.panel(marker, (20, 17, 12, 215), (255, 221, 90, 255))?;
                ui.image(0x1e, 0x12, img, FRect::new((x - w / 2.0).round(), (y - h / 2.0).round(), w, h))?;
            }
        }
        // The part of the map in view.
        let (vw, vh) = self.last_view;
        let view_w = (vw as f32 * self.ui_scale / cam.zoom.max(0.01)) * sx;
        let view_h = (vh as f32 * self.ui_scale / cam.zoom.max(0.01)) * sy;
        let left = (x0 + cam.x * sx).clamp(x0, (inner.x + inner.w - 2) as f32);
        let top = (y0 + cam.y * sy).clamp(y0, (inner.y + inner.h - 2) as f32);
        let right = (x0 + cam.x * sx + view_w).clamp(left + 2.0, (inner.x + inner.w) as f32);
        let bottom = (y0 + cam.y * sy + view_h).clamp(top + 2.0, (inner.y + inner.h) as f32);
        ui.frame(FRect::new(left, top, right - left, bottom - top), (250, 226, 98, 235))
    }

    fn draw_objectives<T: RenderTarget>(&self, ui: &mut Ui<T>) -> Result<()> {
        let sys = ui.sys;
        let (body, head) = (sys.font("ActiveShortBriefing"), sys.font("MenuButtonEnabled"));
        // Clear of the centred popups (264 px from the left at 1024).
        let w = if self.last_view.0 <= 1120 { 232 } else { 276 };
        let shown = self.objectives.iter().take(5);
        let wrapped: Vec<_> = shown.map(|o| (o.done, ui.wrap(body, &o.text, w - 38, None))).collect();
        let lines: usize = wrapped.iter().map(|(_, lines)| lines.len().max(1)).sum();
        let head_h = head.height as i32 + 8;
        let row_h = body.height as i32 + 3;
        let panel = RectI::new(18, 68, w, 20 + head_h + lines as i32 * row_h + wrapped.len() as i32 * 4);
        ui.panel(panel, (26, 22, 15, 205), (146, 120, 68, 220))?;
        ui.text(head, menu_text(sys, 272), panel.x + 12, panel.y + 6)?;
        let mut y = panel.y + 8 + head_h;
        for (done, lines) in wrapped {
            let bullet = RectI::new(panel.x + 12, y + 3, 6, 6);
            let col = self.color_palette.objective_dot(done);
            if self.color_palette.is_colorblind() && !done {
                ui.frame(bullet, col)?;
            } else {
                ui.fill(bullet, col)?;
            }
            for line in lines.iter() {
                ui.text(body, line, panel.x + 24, y)?;
                y += row_h;
            }
            y += 4;
        }
        Ok(())
    }

    /// Text for what the pointer is on.
    fn tooltip(&self, sys: &TextSystem) -> Option<String> {
        Some(match self.hovered? {
            Target::Minimap => return None,
            Target::Slot(hero, slot) => {
                let s = self.action_slots.iter().find(|s| (s.hero, s.slot) == (hero, slot))?;
                let name = menu_text(sys, action_item_tooltip(s.item)?);
                if matches!(s.item, 6 | 7) {
                    return Some(format!("{name} - press again to lower"));
                }
                if s.item == ITEM_PURSE && !self.purse_available {
                    return Some(format!("{name} (< £{PURSE_COST})"));
                }
                let who = self.heroes.iter().find(|h| h.sprite_idx == hero);
                let who = who.filter(|_| self.action_slots.iter().any(|x| x.hero != hero));
                let who = who.map_or(String::new(), |h| format!("{}: ", h.name(sys)));
                let count = s.count.map_or(String::new(), |(n, max)| format!(" ({n}/{max})"));
                format!("{who}{name}{count}")
            }
            Target::Clover(i) if self.heroes.get(i).is_some_and(|h| h.reinforcement) => "Send another merry man".into(),
            Target::Clover(i) if self.heroes.get(i).is_some_and(|h| h.captor.is_some()) => "Show the enemy holding him".into(),
            Target::Clover(_) => "Use the four-leaved clover".into(),
            Target::Quick(..) => menu_text(sys, if self.quick_planning.is_some() { 285 } else { 286 }).into(),
            Target::Hero(i) => {
                let h = self.heroes.get(i)?;
                let levels = match h.levels {
                    Some((fight, Some(bow))) => format!("  Fighting {fight}  Archery {bow}"),
                    Some((fight, None)) => format!("  Fighting {fight}"),
                    None => String::new(),
                };
                format!("{} ({:.0}/{:.0}){levels}", h.name(sys), h.hp.ceil(), h.max_hp.ceil())
            }
            Target::Button(id) => self.buttons(sys).into_iter().find(|b| b.id == id)?.tip.into(),
        })
    }

    fn draw_tooltip<T: RenderTarget>(&self, ui: &mut Ui<T>) -> Result<()> {
        let Some(text) = self.tooltip(ui.sys) else { return Ok(()) };
        let (vw, vh) = self.last_view;
        let font = ui.sys.font("MenuButtonEnabled");
        let (w, h) = (font.measure_line(&text) + 20, font.height as i32 + 10);
        // One wider than the window starts at its left edge.
        let x = (self.mouse_pos.0 as i32 - w / 2).min(vw - w - 16).max(16.min((vw - w).max(0)));
        let r = RectI::new(x, (vh - 118 - h).max(68), w, h);
        ui.panel(r, (20, 17, 12, 220), (156, 128, 72, 220))?;
        ui.text(font, &text, r.x + 10, r.y + 5).map(drop)
    }

    /// "Money: £1250" and "Clover: 3".
    fn counter_labels(&self, sys: &TextSystem) -> [String; 2] {
        [(244, self.money), (245, self.clovers)].map(|(idx, count)| format_text(menu_text(sys, idx), &[&count]))
    }

    /// Plate of the band's money and clovers, right of the ivy corner and above the objectives
    /// (`FUN_004c8140` draws them at `(0, 0)` and `(0, 15)` through `0x5c8570`) **[bin: content] [eng: plate]**.
    fn counters_rect(&self, sys: &TextSystem) -> RectI {
        let font = sys.font("Titbits");
        let text_w = self.counter_labels(sys).iter().map(|l| font.measure_line(l)).max().unwrap_or(0);
        RectI::new(52, 8, (49 + text_w).max(112), 2 * counter_row_h(font) + 4)
    }

    fn draw_counters<T: RenderTarget>(&self, ui: &mut Ui<T>) -> Result<()> {
        const PURSE: u32 = 0x11d;
        const ICON_W: i32 = 22;
        let sys = ui.sys;
        let font = sys.font("Titbits");
        let row_h = counter_row_h(font);
        let plate = self.counters_rect(sys);
        ui.panel(plate, (22, 19, 13, 210), (156, 128, 72, 230))?;
        let x = plate.x + 10;
        if let Some(img) = sys.pic(PURSE) {
            let (iw, ih) = (img.width as f32, img.height.saturating_sub(8).max(1) as f32);
            let k = (ICON_W as f32 / iw).min((row_h - 4) as f32 / ih);
            let (w, h) = (iw * k, ih * k);
            let dst = FRect::new(x as f32 + (ICON_W as f32 - w) / 2.0, (plate.y + 2) as f32 + (row_h as f32 - h) / 2.0, w, h);
            ui.image_part(PURSE, 0, img, FRect::new(0.0, 0.0, iw, ih), dst)?;
        }
        let h = row_h - 2;
        let w = (h * 33 / 39).min(ICON_W);
        let state = if self.clovers > 0 { WidgetState::Normal } else { WidgetState::Disabled };
        ui.bttn_in(BTN_CLOVER, state, RectI::new(x + (ICON_W - w) / 2, plate.y + 2 + row_h + 1, w, h))?;
        for (label, y) in self.counter_labels(sys).iter().zip((plate.y + 2..).step_by(row_h as usize)) {
            ui.text(font, label, x + ICON_W + 7, y + (row_h - font.height as i32) / 2)?;
        }
        Ok(())
    }

    /// "PAUSED", else the speed when it is not 1x **[eng]**.
    fn badge_text(&self) -> Option<String> {
        if self.paused {
            Some("PAUSED".into())
        } else if self.speed > 0.0 && (self.speed - 1.0).abs() > 0.01 {
            let word = if self.speed < 1.0 { "SLOW" } else { "SPEED" };
            Some(format!("{word} {}X", self.speed))
        } else {
            None
        }
    }

    /// In the middle of the top edge, or below what is there.
    fn paused_badge_rect(&self, sys: &TextSystem) -> RectI {
        let font = sys.font("MissionTitle");
        let text = self.badge_text().unwrap_or_else(|| "PAUSED".into());
        let w = (62 + font.measure_line(&text)).max(140);
        let mut r = RectI::new(((self.last_view.0 - w) / 2).max(8), 14, w, (font.height as i32 + 16).max(34));
        let mut top: Vec<RectI> = self.buttons(sys).iter().map(|b| b.rect).filter(|b| b.y < 64).collect();
        top.push(self.counters_rect(sys));
        if top.iter().any(|b| r.overlaps(*b)) {
            let beside = |b: &&RectI| b.x < r.x + r.w && r.x < b.x + b.w;
            r.y = top.iter().filter(beside).map(|b| b.y + b.h).max().unwrap_or(14) + 8;
        }
        r
    }

    fn draw_paused_badge<T: RenderTarget>(&self, ui: &mut Ui<T>) -> Result<()> {
        const GOLD: Rgba = (246, 214, 102, 245);
        let font = ui.sys.font("MissionTitle");
        let r = self.paused_badge_rect(ui.sys);
        let text = self.badge_text().unwrap_or_else(|| "PAUSED".into());
        ui.fill(r.at(2, 2), (0, 0, 0, 145))?;
        ui.panel(r, (24, 18, 12, 232), GOLD)?;
        ui.frame(r.shrink(2), (156, 128, 72, 210))?;
        // Two bars (paused) or two arrowheads (speed), then the word.
        let x = r.x + (r.w - 22 - font.measure_line(&text)) / 2;
        let bar_h = 14.min(r.h - 12);
        let top = r.y + (r.h - bar_h) / 2;
        for dx in [0, 8] {
            if self.paused {
                ui.fill(RectI::new(x + dx, top, 4, bar_h), (246, 214, 102, 250))?;
            } else {
                // A ">" (fast) or "<" (slow) of one-pixel columns, tallest at its back.
                let w = bar_h / 2;
                for c in 0..w {
                    let col = if self.speed < 1.0 { w - 1 - c } else { c };
                    ui.fill(RectI::new(x + dx + col, top + c, 1, (bar_h - 2 * c).max(1)), (246, 214, 102, 250))?;
                }
            }
        }
        ui.text(font, &text, x + 22, r.y + font.center_offset(r.h)).map(drop)
    }
}

/// Height of one of the two counter lines.
fn counter_row_h(font: &BitmapFont) -> i32 {
    (font.height as i32 + 6).max(22)
}

/// The walk overlay toggle **[eng]**: a plate with an outlined area and a path graph.
fn draw_walk_overlay_button<T: RenderTarget>(ui: &mut Ui<T>, rect: RectI, state: WidgetState, on: bool) -> Result<()> {
    let pick = |lit: Rgba, plain: Rgba| if on { lit } else { plain };
    let r = rect.at(0, (state == WidgetState::Pressed) as i32);
    ui.fill(rect.at(2, 2), (0, 0, 0, 130))?;
    let (fill, border) = match state {
        WidgetState::Pressed => ((22, 74, 62, 240), (246, 214, 102, 250)),
        WidgetState::Hover => ((44, 72, 46, 235), (246, 214, 102, 250)),
        _ => ((28, 38, 24, 225), (156, 128, 72, 230)),
    };
    ui.panel(r, fill, border)?;
    ui.frame(r.shrink(2), pick((72, 245, 200, 235), (96, 82, 48, 200)))?;

    let pt = |(x, y): (f32, f32)| FPoint::new(r.x as f32 + x, r.y as f32 + y);
    let area = [(11.0, 11.0), (34.0, 9.0), (36.0, 29.0), (15.0, 33.0), (8.0, 24.0), (11.0, 11.0)].map(pt);
    ui.fill(RectI::new(r.x + 11, r.y + 12, r.w - 21, r.h - 23), pick((56, 238, 192, 130), (96, 196, 160, 80)))?;
    ui.lines(&area, pick((84, 250, 208, 240), (160, 224, 195, 210)))?;
    let hub = pt((r.w as f32 * 0.52, r.h as f32 * 0.48));
    let ends = [(13.0, 28.0), (32.0, 13.0), (15.0, 14.0)].map(pt);
    for line in [[ends[0], hub], [hub, ends[1]], [hub, ends[2]]] {
        ui.lines(&line, pick((235, 255, 255, 240), (225, 215, 175, 205)))?;
    }
    for p in ends.into_iter().chain([hub]) {
        ui.fill(FRect::new(p.x - 2.0, p.y - 2.0, 4.0, 4.0), pick((255, 226, 92, 255), (240, 200, 108, 235)))?;
    }
    Ok(())
}

/// The map inside the frame of the minimap picture.
fn minimap_inner_rect(mm: RectI) -> RectI {
    RectI::new(mm.x + 14, mm.y + 12, (mm.w - 28).max(16), (mm.h - 24).max(16))
}

/// The briefing's goals, until the script sets its own.
fn default_objectives(sys: &TextSystem, mission: &str) -> Vec<HudObjective> {
    let red = mission_to_red_code(mission).and_then(|code| sys.briefing(code));
    let lines = red.and_then(|red| sys.text_strings(red.objectives.text_id)).unwrap_or(&[]);
    let lines = lines.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(4);
    lines.map(|s| HudObjective { text: s.into(), done: false }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::sres::ResBody;
    use crate::gamedata::test_game_data;
    use crate::ui::paint::headless;

    fn load(mission: &str, view: (u32, u32)) -> Option<(TextSystem, Scene, Hud)> {
        let gd = test_game_data()?;
        let sys = TextSystem::load(&gd).unwrap();
        let scene = Scene::load(&gd, mission).unwrap();
        let mut hud = Hud::new(&gd, &sys, &scene).unwrap();
        hud.set_view_size(view.0, view.1);
        Some((sys, scene, hud))
    }

    /// What a click in the middle of `r` does; the press alone does nothing.
    fn click(hud: &mut Hud, sys: &TextSystem, r: RectI) -> Option<UiAction> {
        let (x, y) = r.mid();
        let mouse_btn = MouseButton::Left;
        let down = Event::MouseButtonDown { timestamp: 0, window_id: 0, which: 0, mouse_btn, clicks: 1, x, y };
        let up = Event::MouseButtonUp { timestamp: 1, window_id: 0, which: 0, mouse_btn, clicks: 1, x, y };
        assert_eq!(hud.handle_event(&down, sys), None);
        hud.handle_event(&up, sys)
    }

    fn button<'a>(hud: &Hud, sys: &'a TextSystem, id: HudBtnId) -> HudButton<'a> {
        hud.buttons(sys).into_iter().find(|b| b.id == id).unwrap_or_else(|| panic!("no {id:?}"))
    }

    fn assert_apart(rects: &[RectI], what: &str) {
        for (i, a) in rects.iter().enumerate() {
            assert!(rects[i + 1..].iter().all(|b| !a.overlaps(*b)), "{what}: {a:?} overlaps");
        }
    }

    #[test]
    fn beggar_caption_and_marker_render_without_audio() {
        let Some((sys, scene, mut hud)) = load("H02_Not_EC", (1024, 768)) else { return };
        hud.show_minimap = false;
        hud.beggar_reply(&scene, &[8], 101);
        assert!(hud.reveal.popped);
        let map = hud.minimap_rect();
        let before = pixels(&mut hud, &sys, map);
        for _ in 0..=REVEAL_STEP_TICKS {
            hud.tick_reveal();
        }
        assert_ne!(before, pixels(&mut hud, &sys, map));
        let caption = RectI::new(100, 560, 824, 55);
        let shown = pixels(&mut hud, &sys, caption);
        assert!(hud.beggar_caption.as_ref().unwrap().0.contains("all I know"));
        for _ in 0..100 {
            hud.tick_reveal();
        }
        assert!(!hud.show_minimap && hud.beggar_caption.is_none());
        assert_ne!(shown, pixels(&mut hud, &sys, caption));
        hud.beggar_reply(&scene, &[], 100);
        assert!(!hud.show_minimap && hud.beggar_caption.as_ref().unwrap().0.contains("more"));
    }

    /// A scroll bought from a beggar stays on the minimap until it is read.
    #[test]
    fn sold_scrolls_stay_marked() {
        let Some((sys, mut scene, mut hud)) = load("H02_Not_EC", (1024, 768)) else { return };
        let b = scene.world.beggars.beggars.iter().position(|b| b.info.first().is_some_and(|l| l.contains(&8))).unwrap();
        let sync = |hud: &mut Hud, scene: &Scene| {
            hud.sync_from_scene(scene, &[], 0);
            hud.sold_scrolls.clone()
        };
        assert!(sync(&mut hud, &scene).is_empty());
        scene.world.beggars.beggars[b].paid = 1;
        assert!(sync(&mut hud, &scene).is_empty(), "not laid out yet");
        scene.world.scrolls.set_status(8, 1, &mut scene.sprites);
        assert_eq!(sync(&mut hud, &scene), [(942.0, 1778.0)]);
        scene.world.scrolls.set_status(8, 3, &mut scene.sprites);
        assert!(sync(&mut hud, &scene).is_empty(), "read");
        let _ = sys;
    }

    #[test]
    fn minimap_reveal_queue_timing() {
        let mut r = MinimapReveal::default();
        assert!(r.push(&[(4, (10.0, 10.0)), (5, (20.0, 20.0)), (4, (0.0, 0.0))]));
        assert!(!r.push(&[(5, (0.0, 0.0))]));
        assert_eq!(r.entries.len(), 2);
        r.popped = true;
        let mut seen = Vec::new();
        for t in 1..=200 {
            let closed = r.tick();
            seen.push((t, r.entries.iter().filter(|e| e.shown).count(), closed));
        }
        seen.dedup_by_key(|s| (s.1, s.2));
        assert_eq!(seen, [(1, 0, false), (26, 1, false), (51, 2, false), (101, 0, true), (102, 0, false)]);
        assert!(!r.active() && !r.popped);
    }

    #[test]
    fn purse_slot_disables_and_blocks_click_when_purse_unavailable() {
        let Some((sys, scene, mut hud)) = load("H01_Lin_VL", (1280, 720)) else { return };
        let robin = *scene.actions.heroes.keys().find(|&&h| scene.sprites[h].label.starts_with("RobinHood")).unwrap();
        let slot = (0..3).find(|&k| scene.slot_order(robin, k) == Some(Order::ThrowPurse)).unwrap();
        hud.sync_from_scene(&scene, &[robin], 0);
        for available in [true, false] {
            hud.purse_available = available;
            hud.sync_action_slots(&scene, &[robin], Some(Order::ThrowPurse));
            let s = *hud.action_slots.iter().find(|s| s.slot == slot).unwrap();
            assert_eq!((s.item, s.usable, s.armed), (ITEM_PURSE, available, available));
            let r = hud.action_slot_rect(slot).unwrap();
            assert_eq!(click(&mut hud, &sys, r), available.then_some(UiAction::ArmHeroSlot(robin, slot)));
        }
    }

    #[test]
    fn a_fight_shows_swords_that_blink_for_a_hero_off_the_screen() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (1024, 768)) else { return };
        let (_, card) = hud.portrait_rects()[0];
        let centre = (hud.map_size.0 as f32 / 2.0, hud.map_size.1 as f32 / 2.0);
        let mut shot = |fighting: bool, on_screen: bool, tick: u64| {
            hud.heroes[0].fighting = fighting;
            hud.heroes[0].world_pos = if on_screen { centre } else { (-5000.0, 300.0) };
            pixels_at(&mut hud, &sys, card, tick)
        };
        let calm = shot(false, true, 0);
        let swords = shot(true, true, 0);
        assert!(calm != swords && shot(true, true, 10) == swords);
        assert!(shot(true, false, 9) == swords && shot(true, false, 10) == calm && shot(true, false, 20) == swords);
        hud.reduced_flashes = true;
        hud.heroes[0].fighting = true;
        hud.heroes[0].world_pos = (-5000.0, 300.0);
        assert_eq!(pixels_at(&mut hud, &sys, card, 10), swords, "reduced_flashes keeps off-screen swords steady");
    }

    #[test]
    fn colorblind_hud_swaps_minimap_portrait_health_and_refused_cursor_badge() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (1024, 768)) else { return };
        let mm = hud.minimap_rect();
        let (_, card) = hud.portrait_rects()[0];
        let std_mm = pixels(&mut hud, &sys, mm);
        let std_card = pixels(&mut hud, &sys, card);
        hud.color_palette = ColorPalette::ColorBlind;
        let cb_mm = pixels(&mut hud, &sys, mm);
        let cb_card = pixels(&mut hud, &sys, card);
        assert_ne!(std_mm, cb_mm, "minimap blips should change in colour-blind mode");
        assert_ne!(std_card, cb_card, "portrait health strip should draw in colour-blind mode");

        // Refused cursor gets an extra orange × badge in colour-blind mode.
        let cursor_box = RectI::new(390, 270, 70, 70);
        hud.mouse_pos = (420.0, 300.0);
        hud.cursor = CursorKind::TargetRed;
        let draw_cursor = |hud: &mut Hud, pal: ColorPalette| {
            hud.color_palette = pal;
            hud.draw_cursor = true;
            let cam = Camera::centered_on((hud.map_size.0 as f32 / 2.0, hud.map_size.1 as f32 / 2.0), (1024, 768), 1.0);
            let (_, px) = headless(&sys, (1024, 768), |ui| {
                ui.tex.color_palette = pal;
                hud.draw(ui, &cam, 0)
            });
            (cursor_box.y..cursor_box.y + cursor_box.h)
                .flat_map(|y| px[((y * 1024 + cursor_box.x) * 4) as usize..][..cursor_box.w as usize * 4].to_vec())
                .collect::<Vec<u8>>()
        };
        assert_ne!(draw_cursor(&mut hud, ColorPalette::Standard), draw_cursor(&mut hud, ColorPalette::ColorBlind));
    }

    #[test]
    fn portraits_name_every_hero_and_man() {
        let Some(gd) = test_game_data() else { return };
        let sys = TextSystem::load(&gd).unwrap();
        let name = |stem, man| pc_name(&sys, stem, man);
        assert_eq!(name("LittleJohn", None), "Little John");
        assert_eq!(name("Stuteley", None), "Stuteley");
        assert_eq!(name("MerryManB", Some([12, 21])), "Much Little");
        assert_eq!((hero_portrait("LittleJohn").bttn, hero_portrait("Stuteley").bttn), (0x2a, 0x4a));
        // In a mission the label goes on after the stem.
        let bttns = ["MerryManA (start)", "MerryManB (start)", "MerryManC (reinforcement)"].map(|l| hero_portrait(l).bttn);
        assert_eq!(bttns, [0x71, 0x72, 0x73]);
    }

    #[test]
    fn plan_quick_action_button_is_bttn_1_at_decoded_spot() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (1280, 720)) else { return };
        let plan = button(&hud, &sys, HudBtnId::PlanQuickAction);
        // `FUN_0050a670`: at `(W - 60, 13)`.
        assert_eq!((plan.art, plan.rect.x, plan.rect.y, plan.tip), (0x01, 1280 - 60, 13, "Plan a QuickAction"));
        assert_eq!(click(&mut hud, &sys, plan.rect), Some(UiAction::PlanQuickAction(None)));
    }

    /// In Sherwood the button at the minimap toggle's place opens the campaign map (`0x514424`).
    #[test]
    fn hq_campaign_button_opens_the_map_not_the_minimap() {
        let Some((sys, _, mut hud)) = load("Sherwood", (1280, 720)) else { return };
        button(&hud, &sys, HudBtnId::MinimapToggle);
        for (chosen, art, tip) in [(false, 0xfb, "Select mission"), (true, 0xf1, "Select team")] {
            hud.hq_campaign = Some(chosen);
            assert!(hud.buttons(&sys).iter().all(|b| b.id != HudBtnId::MinimapToggle));
            let b = button(&hud, &sys, HudBtnId::Campaign);
            assert_eq!((b.art, b.tip), (art, tip));
            let shown = hud.show_minimap;
            assert_eq!(click(&mut hud, &sys, b.rect), Some(UiAction::OpenCampaignMap));
            assert_eq!(hud.show_minimap, shown);
        }
    }

    /// Nothing overlaps in the top row (with the paused badge and the counters) nor at the lower left.
    #[test]
    fn hud_buttons_do_not_overlap() {
        let Some((sys, _, hud)) = &mut load("H01_Lin_VL", (800, 600)) else { return };
        assert_eq!(button(hud, sys, HudBtnId::Objectives).art, 0x3d);
        for (w, h) in [(800, 600), (1024, 768), (1280, 720), (1920, 1080)] {
            hud.set_view_size(w, h);
            let mut top: Vec<RectI> = hud.buttons(sys).iter().map(|b| b.rect).filter(|r| r.y < 64).collect();
            top.extend([hud.paused_badge_rect(sys), hud.counters_rect(sys)]);
            assert_apart(&top, "top");

            let all = button(hud, sys, HudBtnId::SelectAll);
            assert_eq!((all.art, all.rect.w, all.rect.h), (0xf0, 128, 72));
            assert!(all.rect.x >= 0 && all.rect.y + all.rect.h <= h as i32);
            let mut low = vec![all.rect, button(hud, sys, HudBtnId::Crouch).rect, button(hud, sys, HudBtnId::Stand).rect];
            low.extend(hud.portrait_rects().iter().map(|c| c.1));
            assert_apart(&low, "bottom");
        }
    }

    /// 18 heroes: the carousel stays between the buttons, shows everyone in turn and follows the selection.
    #[test]
    fn portrait_carousel_fits_every_ui_size() {
        let Some((sys, _, mut hud)) = load("Sherwood", (800, 600)) else { return };
        let base = hud.heroes.clone();
        for (i, h) in base.iter().cycle().enumerate().skip(base.len()).take(18usize.saturating_sub(base.len())) {
            hud.heroes.push(HudHero { sprite_idx: 10_000 + i, ..h.clone() });
        }
        let n = hud.heroes.len();
        let shows = |hud: &Hud, i| hud.portrait_rects().iter().any(|c| c.0 == i);
        // Windows at 1x, and 1920x1080 at 1.25x and 2x.
        for (w, h) in [(800, 600), (1024, 768), (1280, 720), (1780, 1000), (1920, 1080), (2560, 1440), (1536, 864), (960, 540)] {
            hud.set_view_size(w, h);
            hud.portrait_scroll = 0;
            let lay = hud.portrait_layout();
            let (left, right) = lay.arrows.expect("arrows for 18 portraits");
            let visible = lay.cards.len();
            assert!((1..n).contains(&visible));
            let rect = |id| button(&hud, &sys, id).rect;
            assert_eq!((rect(HudBtnId::PortraitsLeft), rect(HudBtnId::PortraitsRight)), (left, right));
            // Their tooltips are `TEXT [295]` / `[296]` (`0x50c819` / `0x50c85e`).
            let tip = |id| hud.buttons(&sys).iter().find(|b| b.id == id).unwrap().tip;
            assert_eq!([tip(HudBtnId::PortraitsLeft), tip(HudBtnId::PortraitsRight)], ["Previous character", "Next character"]);
            let mut row: Vec<RectI> = lay.cards.iter().map(|c| c.1.with_h(c.1.h + SLOT_STRIP_H)).collect();
            row.extend([left, right]);
            for a in &row {
                assert!(a.x >= PORTRAIT_MIN_X - 1 && a.x + a.w <= w as i32 - PORTRAIT_RIGHT_MARGIN + 1, "{w}x{h}: {a:?}");
                assert!(a.y >= 0 && a.y + a.h <= h as i32, "{w}x{h}: {a:?}");
            }
            row.extend([HudBtnId::SelectAll, HudBtnId::Crouch, HudBtnId::Stand, HudBtnId::Horn].map(rect));
            assert_apart(&row, "carousel");

            // The left arrow brings the last hero into the first column (`FUN_0055ed40`).
            hud.rotate_portraits(-1);
            assert_eq!(hud.portrait_rects()[0].0, n - 1);
            hud.rotate_portraits(1);
            assert_eq!(hud.portrait_rects()[0].0, 0);
            let mut seen = vec![false; n];
            for _ in 0..n {
                hud.portrait_rects().iter().for_each(|c| seen[c.0] = true);
                hud.rotate_portraits(1);
            }
            assert!(seen.iter().all(|&s| s), "{w}x{h}");
            assert_eq!(hud.portrait_scroll, 0);

            hud.portrait_sel_seen.clear();
            let far = n / 2 + visible / 2;
            let sprite = hud.heroes[far].sprite_idx;
            if !shows(&hud, far) {
                hud.follow_selection(&[sprite]);
                assert!(shows(&hud, far), "{w}x{h}: selection not shown");
                let before = hud.portrait_scroll;
                hud.rotate_portraits(1);
                hud.follow_selection(&[sprite]);
                assert_eq!(hud.portrait_scroll, (before + 1) % n);
            }
            let card = lay.cards[0].1.mid();
            let before = hud.portrait_scroll;
            assert!(hud.wheel_portraits(card.0, card.1, -1.0));
            assert_eq!(hud.portrait_scroll, (before + 1) % n);
            assert!(!hud.wheel_portraits(w as f32 / 2.0, h as f32 / 3.0, -1.0));
        }
        hud.heroes.truncate(5);
        hud.set_view_size(1024, 768);
        let lay = hud.portrait_layout();
        assert!(lay.arrows.is_none() && lay.cards.len() == 5);
        hud.rotate_portraits(1);
        assert_eq!(hud.portrait_rects()[0].0, 0);
    }

    #[test]
    fn tooltip_on_narrow_window_does_not_panic() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (800, 600)) else { return };
        for w in [120, 300, 800] {
            hud.set_view_size(w, 600);
            hud.hovered = Some(Target::Button(HudBtnId::Horn));
            hud.mouse_pos = button(&hud, &sys, HudBtnId::Horn).rect.mid();
            headless(&sys, (w, 600), |ui| hud.draw_tooltip(ui));
        }
    }

    #[test]
    fn walk_overlay_button_hits_and_toggles_cleanly() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (1280, 720)) else { return };
        assert!(!hud.paused && !hud.show_walk_overlay);
        let walk = button(&hud, &sys, HudBtnId::WalkOverlay).rect;
        assert!(walk.x + walk.w < button(&hud, &sys, HudBtnId::EnemyFov).rect.x);
        let (x, y) = walk.mid();
        assert!(hud.hits_interactive(&sys, x, y));
        for on in [true, false] {
            assert_eq!(click(&mut hud, &sys, walk), Some(UiAction::ToggleWalkOverlay));
            assert_eq!(hud.show_walk_overlay, on);
        }
    }

    #[test]
    fn minimap_opens_and_closes_over_a_few_frames() {
        let run = |shown| (0..6).map(|k| (minimap_size(shown, Some(k)) * 100.0).round() as i32).collect::<Vec<_>>();
        assert_eq!(run(true), [50, 75, 88, 94, 100, 100]);
        assert_eq!(run(false), [80, 60, 20, 0, 0, 0]);
        assert_eq!((minimap_size(true, None), minimap_size(false, None)), (1.0, 0.0));
    }

    /// The pixels of `r` after drawing the HUD at 1024x768.
    fn pixels(hud: &mut Hud, sys: &TextSystem, r: RectI) -> Vec<u8> {
        pixels_at(hud, sys, r, 0)
    }

    fn pixels_at(hud: &mut Hud, sys: &TextSystem, r: RectI, tick: u64) -> Vec<u8> {
        let cam = Camera::centered_on((hud.map_size.0 as f32 / 2.0, hud.map_size.1 as f32 / 2.0), (1024, 768), 1.0);
        hud.draw_cursor = false;
        let (_, px) = headless(sys, (1024, 768), |ui| hud.draw(ui, &cam, tick));
        (r.y..r.y + r.h).flat_map(|y| px[((y * 1024 + r.x) * 4) as usize..][..r.w as usize * 4].to_vec()).collect()
    }

    #[test]
    fn paused_badge_renders_top_center_when_paused() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (1024, 768)) else { return };
        let mut draw = |paused| {
            hud.paused = paused;
            pixels(&mut hud, &sys, RectI::new(400, 0, 224, 64))
        };
        assert_ne!(draw(false), draw(true));
    }

    #[test]
    fn the_badge_s_word_is_in_its_middle() {
        let Some((mut sys, _, mut hud)) = load("H01_Lin_VL", (1024, 768)) else { return };
        hud.paused = true;
        for new in [true, false] {
            sys.set_remade(new);
            let r = hud.paused_badge_rect(&sys);
            let _ = pixels(&mut hud, &sys, r);
            let r = hud.paused_badge_rect(&sys).shrink(5);
            let px = pixels(&mut hud, &sys, r);
            let lit = |x: i32, y: i32| px[((y * r.w + x) * 4) as usize] > 90;
            let ys: Vec<i32> = (0..r.h).filter(|&y| (r.w / 3..r.w).any(|x| lit(x, y))).collect();
            let xs: Vec<i32> = (0..r.w).filter(|&x| (0..r.h).any(|y| lit(x, y))).collect();
            let gaps = |v: &[i32], n: i32| (v[0], n - 1 - v[v.len() - 1]);
            let ((top, bottom), (left, right)) = (gaps(&ys, r.h), gaps(&xs, r.w));
            // The original's letters stand lower in their line.
            assert!((top - bottom).abs() <= if new { 1 } else { 4 } && (left - right).abs() <= 3, "{new}: {top} {bottom} {left} {right}");
        }
    }

    #[test]
    fn speed_badge_shows_a_speed_other_than_1x() {
        let Some((sys, _, mut hud)) = load("H01_Lin_VL", (1024, 768)) else { return };
        let r = RectI::new(400, 0, 224, 64);
        let mut draw = |speed| {
            hud.speed = speed;
            let px = pixels(&mut hud, &sys, r);
            if let Ok(dir) = std::env::var("RH_DUMP_BADGE") {
                let mut ppm = format!("P6 {} {} 255\n", r.w, r.h).into_bytes();
                ppm.extend(px.chunks(4).flat_map(|c| [c[0], c[1], c[2]]));
                std::fs::write(format!("{dir}/badge_{speed}.ppm"), ppm).unwrap();
            }
            px
        };
        let normal = draw(1.0);
        let (slow, fast) = (draw(0.5), draw(2.0));
        assert!(normal != slow && normal != fast && slow != fast);
        assert_eq!(hud.badge_text().as_deref(), Some("SPEED 2X"));
        hud.paused = true;
        assert_eq!(hud.badge_text().as_deref(), Some("PAUSED"), "a pause outranks the speed");
    }

    /// `"Money: £%i"` over `"Clover: %i"` (`FUN_004c8140`), above the objectives at `y = 68`.
    #[test]
    fn counters_show_money_and_clovers() {
        let Some((sys, mut scene, mut hud)) = load("H01_Lin_VL", (1024, 768)) else { return };
        let h = scene.heroes()[0];
        scene.world.bonuses.clovers = 3;
        scene.world.bonuses.lucky.insert(h);
        hud.sync_from_scene(&scene, &[h], 0);
        hud.money = 1250;
        assert!(hud.heroes[0].lucky);
        assert_eq!(hud.counter_labels(&sys), ["Money: £1250", "Clover: 3"]);
        let r = hud.counters_rect(&sys);
        assert!(r.x >= 46 && r.y + r.h < 68 && r.x + r.w < 264, "{r:?}");
        let three = pixels(&mut hud, &sys, r);
        hud.clovers = 0;
        assert_ne!(three, pixels(&mut hud, &sys, r));
        hud.money = 123_456;
        assert!(hud.counters_rect(&sys).h <= 60);
    }

    /// `FUN_00492f50`: every PC of `profile.cpf` has a 7-state button for each item, as large as its tile.
    #[test]
    fn every_profile_pc_slot_has_its_own_rdo_button() {
        let Some(gd) = test_game_data() else { return };
        let sys = TextSystem::load(&gd).unwrap();
        let raw = gd.read(&["DATA", "Configuration", "profile.cpf"]).unwrap();
        let pcs = crate::actions::stats::Stats::parse(&raw).unwrap().pcs;
        assert!(pcs.len() >= 10);
        for pc in &pcs {
            let p = hero_portrait(&pc.rhs);
            for (k, tile) in slot_tiles(pc.slots[2] == 0).iter().enumerate().filter(|&(k, _)| pc.slots[k] != 0) {
                let id = p.slot_button(k).unwrap_or_else(|| panic!("{} slot {k}", pc.rhs));
                assert_eq!(id, p.slots[k], "{} slot {k}: his own button", pc.rhs);
                let Some(ResBody::Masked { slots, .. }) = sys.default_res.get(id).map(|e| &e.body) else { panic!("{id:#x}") };
                let img = &slots[1].1;
                assert_eq!((slots.len(), img.width as i32, img.height as i32), (7, tile.1, SLOT_STRIP_H), "{id:#x}");
            }
        }
        assert_eq!(hero_portrait("RobinHood").slot_button(1), Some(0x4d));
        assert_eq!(hero_portrait("MerryManA").slot_button(2), None);
    }

    #[test]
    fn portrait_slots_use_the_radio_widget_frames_and_ammo_row() {
        for armed in [false, true] {
            let state = |hover, down| slot_rdo_state(true, armed, hover, down);
            assert_eq!(slot_rdo_state(false, armed, true, true), 0);
            assert_eq!([state(false, false), state(true, false), state(true, true)],
                       if armed { [3, 4, 4] } else { [1, 2, 3] });
        }
        for (two, expected) in [(false, vec![(8, 32), (40, 32), (72, 32)]), (true, vec![(8, 48), (56, 48)])] {
            for (i, &(x, w)) in slot_tiles(two).iter().enumerate() {
                let r = RectI::new(x, 768 - SLOT_STRIP_BOTTOM - SLOT_STRIP_H, w, SLOT_STRIP_H);
                assert_eq!(slot_count_rect(r, i), RectI::new(expected[i].0, 744, expected[i].1, 21));
            }
        }
    }

    /// In every mission (all have a minimap) the shown portraits have all their slots right under them.
    #[test]
    fn every_mission_hero_slot_has_an_icon_under_its_portrait() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let Some(gd) = test_game_data() else { return };
        let sys = TextSystem::load(&gd).unwrap();
        let dir = std::fs::read_dir(gd.find(&["DATA", "Levels"]).unwrap()).unwrap();
        let names: Vec<String> = dir
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter_map(|f| f.strip_suffix(".rhm").map(str::to_string))
            .collect();
        let next = AtomicUsize::new(0);
        let checked = AtomicUsize::new(0);
        let workers = std::thread::available_parallelism().map_or(1, usize::from).min(4).min(names.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    while let Some(m) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let Ok(scene) = Scene::load(&gd, m) else { continue };
                        let mut hud = Hud::new(&gd, &sys, &scene).unwrap();
                        assert!(hud.minimap.is_some(), "{m}: no minimap");
                        let mut local_checked = 0usize;
                        for (w, h) in [(1024, 768), (1280, 720)] {
                            hud.set_view_size(w, h);
                            let first: Vec<usize> = hud.heroes.iter().map(|x| x.sprite_idx).take(1).collect();
                            hud.sync_action_slots(&scene, &first, None);
                            let rects = hud.action_slot_rects();
                            let cards = hud.portrait_rects();
                            for (i, hero) in hud.heroes.iter().enumerate() {
                                let Some(stats) = scene.actions.heroes.get(&hero.sprite_idx).and_then(|x| x.stats.as_ref()) else { continue };
                                let own: Vec<_> = rects.iter().filter(|(s, _)| s.hero == hero.sprite_idx).collect();
                                let Some((_, card)) = cards.iter().find(|c| c.0 == i) else {
                                    assert!(own.is_empty(), "{m}: slots of a hidden portrait");
                                    continue;
                                };
                                assert_eq!(own.len(), stats.slots.iter().filter(|&&i| i != 0).count(), "{m}: {}", hero.label);
                                for (s, r) in own {
                                    assert!(s.icon.is_some_and(|id| sys.default_res.get(id).is_some()), "{m}: no icon for item {}", s.item);
                                    assert!(r.y == card.y + card.h && r.x >= card.x && r.x + r.w <= card.x + card.w, "{m}: {r:?}");
                                    assert!(r.y + r.h <= h as i32, "{m}: slot below the window");
                                }
                            }
                            assert_apart(&rects.iter().map(|(_, r)| *r).collect::<Vec<_>>(), m);
                            local_checked += rects.len();
                        }
                        checked.fetch_add(local_checked, Ordering::Relaxed);
                    }
                });
            }
        });
        assert!(checked.into_inner() > 0);
    }
}
